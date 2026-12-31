//! YAML provider support backed by `serde-saphyr`.

use camino::Utf8PathBuf;
use figment::{
    Metadata, Profile, Provider,
    error::Kind,
    value::{Dict, Value as FigmentValue},
};

use super::helpers::open_parent_dir_and_name;

/// Deferred source selected by a YAML provider when it is queried.
#[derive(Debug, Clone)]
enum YamlInput {
    /// Read the YAML document from the configured path when the provider runs.
    File,
    /// Use owned YAML text supplied at construction time.
    Inline(String),
}

/// Figment provider that reads YAML using `serde-saphyr`.
#[derive(Debug, Clone)]
pub struct SaphyrYaml {
    /// Path used for provider identity and file-backed reads.
    path: Utf8PathBuf,
    /// Selects deferred file I/O or the stored inline document.
    input: YamlInput,
    /// Optional Figment profile receiving the parsed mapping.
    profile: Option<Profile>,
}

impl SaphyrYaml {
    /// Construct a provider that reads configuration from `path` when queried.
    #[must_use]
    pub fn file<P: Into<Utf8PathBuf>>(path: P) -> Self {
        Self {
            path: path.into(),
            input: YamlInput::File,
            profile: None,
        }
    }

    /// Construct a provider from in-memory YAML, primarily used by tests.
    #[must_use]
    pub fn string<P, S>(path: P, contents: S) -> Self
    where
        P: Into<Utf8PathBuf>,
        S: Into<String>,
    {
        Self {
            path: path.into(),
            input: YamlInput::Inline(contents.into()),
            profile: None,
        }
    }

    /// Override the profile this provider emits values into.
    #[must_use]
    pub fn profile<P: Into<Profile>>(mut self, profile: P) -> Self {
        self.profile = Some(profile.into());
        self
    }

    /// Read the provider input into a `String`.
    fn read_contents(&self) -> std::io::Result<String> {
        match &self.input {
            YamlInput::File => {
                let (dir, file_name) = open_parent_dir_and_name(&self.path)?;
                super::io::read_config_text(dir.open(file_name)?)
            }
            YamlInput::Inline(contents) => Ok(contents.clone()),
        }
    }

    /// Parse YAML contents into a Figment `Value` using strict boolean semantics.
    fn parse_value(contents: &str) -> Result<FigmentValue, serde_saphyr::Error> {
        serde_saphyr::from_str_with_options(
            contents,
            serde_saphyr::options! {
                strict_booleans: true,
                with_snippet: false,
                // Untyped `.nan` and `.inf` stay strings, as they did before
                // the parser upgrade; the newer default rejects them.
                non_finite_float_policy: serde_saphyr::NonFiniteFloatPolicy::AsString,
                budget: serde_saphyr::budget! {
                    max_documents: 1,
                    max_depth: 32,
                    flow_nesting_limit: 64,
                    max_nodes: 16_384,
                    max_events: 32_768,
                    max_total_scalar_bytes: 2 * 1024 * 1024,
                    max_anchors: 64,
                    max_aliases: 256,
                    max_recorded_anchor_events: 4096,
                    max_recorded_anchor_bytes: 256 * 1024,
                    // Off: it refuses documents the alias ceilings admit, and
                    // those ceilings already bound expansion absolutely.
                    enforce_alias_anchor_ratio: false,
                },
                alias_limits: serde_saphyr::alias_limits! {
                    max_total_replayed_events: 8192,
                    max_replay_stack_depth: 16,
                    max_alias_expansions_per_anchor: 32,
                },
            },
        )
    }
}

impl Provider for SaphyrYaml {
    fn metadata(&self) -> Metadata {
        Metadata::from("Saphyr YAML", self.path.as_std_path())
    }

    fn data(&self) -> Result<std::collections::BTreeMap<Profile, Dict>, figment::Error> {
        let contents = self
            .read_contents()
            .map_err(|err| figment::Error::from(format!("failed to read {}: {err}", self.path)))?;
        let value = Self::parse_value(&contents).map_err(|err| {
            figment::Error::from(Kind::Message(format!(
                "failed to parse {}: {err}",
                self.path
            )))
        })?;
        let actual = value.to_actual();
        let dict = value
            .into_dict()
            .ok_or_else(|| figment::Error::from(Kind::InvalidType(actual, "map".into())))?;
        let profile = self.profile.clone().unwrap_or(Profile::Default);
        Ok(profile.collect(dict))
    }
}
