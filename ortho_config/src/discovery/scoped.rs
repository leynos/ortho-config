//! Opt-in scope stacking for automatic discovery candidates.
//!
//! [`AutomaticMode::StackScopes`] resolves every requested scope and
//! concatenates the results, so a project file can build on a user file rather
//! than replacing it. Two orderings meet in this module and they run in
//! opposite directions, so each is named here rather than left implicit:
//!
//! * The candidate list is a **preference order**. It is returned
//!   most-preferred first, because index 0 is the location the historic
//!   first-wins scan selects.
//! * A composed layer list is a **precedence order**. A `MergeComposer` applies
//!   layers in the order given and the last one wins, so a later position means
//!   a higher-precedence value.
//!
//! A scope therefore walks its candidates in *reverse* preference order, which
//! is what maps the two onto each other: the least-preferred location is
//! applied first and the most-preferred is applied last, so the latter still
//! wins. That keeps "later applied wins" as the single rule for the whole
//! system while preserving the historic choice *within* a scope. Emitting
//! candidates in preference order instead would let a fallback such as
//! `~/.demo.toml` silently override `$XDG_CONFIG_HOME/demo/config.toml`,
//! inverting established behaviour the moment a second location starts
//! loading.
//!
//! [`AutomaticMode::FirstWins`]: crate::AutomaticMode::FirstWins
//! [`AutomaticMode::StackScopes`]: crate::AutomaticMode::StackScopes

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use crate::{MergeLayer, OrthoError};

use super::candidate_set::{Candidate, CandidateSet};
use super::load::{CandidateFailure, PartitionedErrors};
use super::telemetry;
use super::{AutomaticMode, ConfigDiscovery, DiscoveryLayersOutcome, DiscoveryScope};

/// Every layer one scope contributes, with that scope's diagnostics.
struct ScopeLayers {
    /// Layers contributed by this scope in merge application order.
    layers: Vec<MergeLayer<'static>>,
    /// Required and optional failures encountered while resolving this scope.
    errors: PartitionedErrors,
}

impl ConfigDiscovery {
    /// Compose automatic file layers according to an explicit scope policy.
    ///
    /// [`AutomaticMode::FirstWins`] preserves [`Self::compose_layers`] exactly:
    /// the historic scan takes the first candidate that loads and stops.
    ///
    /// [`AutomaticMode::StackScopes`] loads every requested scope and appends
    /// their layers in scope order, so later scopes override earlier ones
    /// through `MergeComposer`'s existing last-pushed-wins semantics. Each
    /// scope contributes every applicable candidate that loads, not only its
    /// first success, and a scope's layers are emitted least-preferred first —
    /// see the module documentation for why that is the same rule as "later
    /// scopes win" and not its opposite.
    ///
    /// [`AutomaticMode::FirstWins`]: crate::AutomaticMode::FirstWins
    /// [`AutomaticMode::StackScopes`]: crate::AutomaticMode::StackScopes
    pub fn compose_scoped_layers(
        &self,
        mode: AutomaticMode,
        scopes: &[DiscoveryScope],
    ) -> DiscoveryLayersOutcome {
        self.compose_scoped_layers_with_origins(mode, scopes).0
    }

    /// Compose automatic layers and report which scopes actually contributed.
    ///
    /// The scope list a caller passes is a *request*, not a record: a scope can
    /// contribute nothing because none of its candidates loaded, and
    /// [`AutomaticMode::FirstWins`] ignores scopes altogether. The public
    /// signature cannot carry that report, but
    /// [`FileLayerOutcome::origins`](super::FileLayerOutcome::origins) is
    /// documented as the scopes that *contributed*, so `resolve_layers` reads
    /// it from here rather than echoing the request back to the caller.
    pub(super) fn compose_scoped_layers_with_origins(
        &self,
        mode: AutomaticMode,
        scopes: &[DiscoveryScope],
    ) -> (DiscoveryLayersOutcome, Vec<DiscoveryScope>) {
        if matches!(mode, AutomaticMode::FirstWins) {
            // Scope is not a concept in this mode: the flat candidate list is
            // walked and the first success wins, so `scopes` is never
            // dereferenced and no scope contributed anything. Echoing the
            // request here would report scopes in a mode that has none.
            return (self.compose_layers(), Vec::new());
        }

        telemetry::attempt(telemetry::OPERATION_COMPOSE_LAYERS);
        let set = self.candidate_set();
        set.decisions.emit();
        let mut errors = PartitionedErrors::default();
        for err in &set.assembly_errors {
            errors.record(
                &CandidateFailure {
                    operation: telemetry::OPERATION_COMPOSE_LAYERS,
                    required: true,
                    source: telemetry::CANDIDATE_SELECTOR,
                    scope: None,
                },
                Arc::clone(err),
            );
        }
        Self::check_required_outside_scopes(&set, scopes, &mut errors);
        let mut layers = Vec::new();
        let mut origins = Vec::new();
        let mut loaded_paths = HashSet::new();
        // A candidate can belong to several requested scopes at once — a
        // project root may be arbitrary, so it can coincide with an automatic
        // base — and each scope's walk attempts it. Layer de-duplication keeps
        // the composition single, but a required failure would otherwise be
        // recorded once per scope. Tracking the required candidates already
        // reported keeps one failure per path while leaving every scope's
        // layer ordering untouched.
        let mut failed_required = HashSet::new();

        for scope in scopes {
            let scope_layers =
                Self::compose_scope(*scope, &set, &mut loaded_paths, &mut failed_required);
            errors.append(scope_layers.errors);
            // A scope is an origin only once a layer of its own survives
            // de-duplication. Recording the request instead would name scopes
            // that contributed nothing whenever a candidate is absent, or
            // whenever every layer it produced was already contributed.
            if !scope_layers.layers.is_empty() {
                origins.push(*scope);
            }
            layers.extend(scope_layers.layers);
        }

        // No scope here: this is the whole composition's terminal event, and a
        // composition covers every requested scope. The per-scope events that
        // `compose_scope` emits carry the scope, which is where it is a fact
        // about one walk rather than about the run.
        telemetry::load_outcome(
            telemetry::OPERATION_COMPOSE_LAYERS,
            if layers.is_empty() {
                telemetry::OUTCOME_NOT_FOUND
            } else {
                telemetry::OUTCOME_SUCCESS
            },
            None,
            None,
        );
        (errors.into_layers_outcome(layers), origins)
    }

    /// Attempt required candidates that no requested scope will reach.
    ///
    /// Explicit paths and the selector carry no automatic scope, so the
    /// per-scope walk never reaches them. A required one must still be checked:
    /// its absence or failure is fatal even though its layers are not part of a
    /// stacked composition. Candidates that belong to a requested scope are
    /// left to that scope's walk, so their errors are not duplicated.
    fn check_required_outside_scopes(
        set: &CandidateSet,
        scopes: &[DiscoveryScope],
        errors: &mut PartitionedErrors,
    ) {
        for candidate in set.candidates.iter().filter(|candidate| {
            candidate.required && !scopes.iter().any(|scope| candidate.in_scope(*scope))
        }) {
            if let Err(error) = Self::chain_layers(&candidate.path, true) {
                errors.record(
                    &CandidateFailure {
                        operation: telemetry::OPERATION_COMPOSE_LAYERS,
                        required: true,
                        source: candidate.source,
                        scope: None,
                    },
                    error,
                );
            }
        }
    }

    /// Resolve one scope, least-preferred candidate first.
    ///
    /// Every applicable candidate is attempted rather than only the first that
    /// loads: that *is* the mode, so a project file can layer over a user file
    /// instead of replacing it. Attempting all of them is also what makes the
    /// diagnostics complete, since a candidate's defect is only discoverable by
    /// opening it.
    ///
    /// The scope's terminal event is emitted once, after the walk, and names the
    /// effective winner: the most-preferred candidate that loaded, which is the
    /// last one applied and so the one whose values survive.
    ///
    /// `failed_required` accumulates the required candidates already reported
    /// by an earlier scope. Attempting a candidate is idempotent, but recording
    /// its failure is not: the same shared path walked by two scopes would
    /// report the same fatal defect twice and make one broken selector look
    /// like two.
    fn compose_scope(
        scope: DiscoveryScope,
        set: &CandidateSet,
        loaded_paths: &mut HashSet<PathBuf>,
        failed_required: &mut HashSet<PathBuf>,
    ) -> ScopeLayers {
        let mut errors = PartitionedErrors::default();
        let mut winner = None;
        let mut layers = Vec::new();
        let mut failures = ScopeFailureSink {
            errors: &mut errors,
            failed_required,
            scope,
        };

        for candidate in Self::scope_candidates(scope, set) {
            match Self::chain_layers(&candidate.path, candidate.required) {
                Ok(Some(chain)) => {
                    layers.extend(Self::unique_layers(chain, loaded_paths));
                    winner = Some(candidate.source);
                }
                Ok(None) => {}
                Err(error) => failures.record(candidate, error),
            }
        }

        if let Some(source) = winner {
            telemetry::load_outcome(
                telemetry::OPERATION_COMPOSE_LAYERS,
                telemetry::OUTCOME_SUCCESS,
                Some(source),
                Some(telemetry::scope_label(scope)),
            );
        }
        ScopeLayers { layers, errors }
    }

    /// The scope's candidates, least-preferred first.
    ///
    /// The reversal happens here, in one named place, so that no call site has
    /// to hold two opposite orderings in mind: everything downstream of this
    /// function merely appends in application order.
    fn scope_candidates(
        scope: DiscoveryScope,
        set: &CandidateSet,
    ) -> impl Iterator<Item = &Candidate> {
        set.candidates
            .iter()
            .rev()
            .filter(move |candidate| candidate.in_scope(scope))
    }

    /// Keeps only the first layer for each canonical path across all scopes.
    ///
    /// # Examples
    ///
    /// When two scope chains contain the same canonical file, the first layer
    /// remains and the later duplicate is omitted; pathless layers are retained.
    fn unique_layers(
        chain: Vec<MergeLayer<'static>>,
        loaded_paths: &mut HashSet<PathBuf>,
    ) -> Vec<MergeLayer<'static>> {
        chain
            .into_iter()
            .filter(|layer| Self::record_first_canonical_path(loaded_paths, layer))
            .collect()
    }

    /// Keep the first-loaded copy of a successfully loaded file.
    ///
    /// The key is the path the layer already carries, which the loader built by
    /// resolving the file once, before reading it. Resolving it a second time
    /// here would report the same path and could only add a way to fail: a
    /// resolution error was previously read as "not a duplicate", so it kept the
    /// layer and emitted nothing. Keying on the stored path removes both the
    /// redundant lookup and that silent fallback.
    ///
    /// It is the *canonical* path the loader stores, not the caller's spelling,
    /// so canonical identity still collapses aliases and symlinks without
    /// changing public layer metadata. "First" is application order — scopes in
    /// `scope_order`, and within a scope the least-preferred candidate — which is
    /// what stops a file reachable from two places contributing two layers and
    /// silently doubling append-strategy vectors.
    fn record_first_canonical_path(
        loaded_paths: &mut HashSet<PathBuf>,
        layer: &MergeLayer<'static>,
    ) -> bool {
        layer
            .path()
            .is_none_or(|path| loaded_paths.insert(path.as_std_path().to_path_buf()))
    }
}

/// Records one scoped walk's failures, sharing the cross-scope required set.
///
/// A candidate can belong to several requested scopes — a project root is
/// arbitrary, so it can coincide with an automatic base — and every scope's
/// walk attempts it. Its *failure* is a property of the path rather than of
/// one walk, so a required failure is recorded only by the first scope that
/// meets it; reporting it again would present one missing file as two.
/// Optional failures stay per-scope, where each scope's diagnostics are its
/// own. Layer de-duplication independently stops a shared candidate from
/// contributing twice, so this changes diagnostics only, never ordering.
struct ScopeFailureSink<'a> {
    /// Required and optional buckets for the scope currently being walked.
    errors: &'a mut PartitionedErrors,
    /// Required candidate paths an earlier scope has already reported.
    failed_required: &'a mut HashSet<PathBuf>,
    /// Scope whose walk met the candidate, used for the failure label.
    scope: DiscoveryScope,
}

impl ScopeFailureSink<'_> {
    /// Records `error`, unless an earlier scope already reported the path.
    fn record(&mut self, candidate: &Candidate, error: Arc<OrthoError>) {
        let required = candidate.required;
        if required && !self.failed_required.insert(candidate.path.clone()) {
            return;
        }
        self.errors.record(
            &CandidateFailure {
                operation: telemetry::OPERATION_COMPOSE_LAYERS,
                required,
                source: candidate.source,
                scope: Some(telemetry::scope_label(self.scope)),
            },
            error,
        );
    }
}
