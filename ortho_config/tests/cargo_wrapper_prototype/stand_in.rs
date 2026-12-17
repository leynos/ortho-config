//! `macro_rules!` stand-ins for the candidate wrapper expansions.
//!
//! Decision D1 prototypes the syntax with local macros instead of a proc macro,
//! because the open questions concern the expansion and its fit with real
//! consumers, not whether `syn` can parse two string keys. Each macro takes the
//! key syntax the attribute would take, which also shows that
//! `cargo_subcommand` and `cargo_bin` are sufficient input.
//!
//! `macro_rules!` cannot concatenate identifiers, so callers name the generated
//! types. A proc macro would derive them; the explicit names are a limitation of
//! the stand-in, excluded from G2 rather than counted against a candidate.

/// Emits a wrapper parser type plus its single wrapper variant.
///
/// Candidates A and E expand to the same clap shape; only the declaration site
/// differs, and G1 is what scores that.
macro_rules! parser_wrapper {
    (
        $wrapper:ident, $variant:ident : $options:ty ;
        name = $name:literal, bin = $bin:literal
        $(, root_version = $root_version:expr)?
        $(,)?
    ) => {
        parser_wrapper! {
            @emit $wrapper, $variant : $options ;
            name = $name, bin = $bin
            $(, root_version = $root_version)?
        }
    };
    (
        $wrapper:ident, $variant:ident : $options:ty, retained ;
        name = $name:literal, bin = $bin:literal
        $(, root_version = $root_version:expr)?
        $(,)?
    ) => {
        parser_wrapper! {
            @emit $wrapper, $variant : $options ;
            name = $name, bin = $bin
            $(, root_version = $root_version)?
        }

        impl $wrapper {
            /// Unpack the wrapper, keeping the matches the merge path needs.
            ///
            /// Retaining `clap::ArgMatches` is candidate A's strongest form:
            /// `load_and_merge_with_matches` consumes the inner matches. Only
            /// the `retained` arm emits it, so a shape that does not consume it
            /// stays warning-free without a suppression.
            pub(crate) fn into_parts(
                self,
                matches: &clap::ArgMatches,
            ) -> ($options, &clap::ArgMatches) {
                let Self { command } = self;
                let $variant::Entry(options) = command;
                // `matches` must be the wrapper's own matches, so the inner
                // layer is reached by the variant's command name. A caller that
                // hands over the *inner* matches gets the wrapper's outer layer
                // back, and the reader would see no subcommand at all.
                let inner = match matches.subcommand_matches($name) {
                    Some(inner) => inner,
                    None => matches,
                };
                (options, inner)
            }
        }
    };
    (
        @emit $wrapper:ident, $variant:ident : $options:ty ;
        name = $name:literal, bin = $bin:literal
        $(, root_version = $root_version:expr)?
    ) => {
        // The version is the prototype's literal, not the caller's package
        // version: a macro cannot read `CARGO_PKG_VERSION` at expansion time.
        // `root_version` is variance v2's knob: without it the wrapper's top
        // level reports no version, which diverges from a tool that sets one.
        #[doc = concat!("Prototype wrapper type for `", $name, "`.")]
        #[derive(Debug, clap::Parser)]
        #[command(name = "cargo", bin_name = $bin $(, version = $root_version)?)]
        pub(crate) struct $wrapper {
            /// Cargo's injected subcommand token.
            #[command(subcommand)]
            pub(crate) command: $variant,
        }

        #[doc = concat!("Prototype wrapper variant for `", $name, "`.")]
        #[derive(Debug, clap::Subcommand)]
        pub(crate) enum $variant {
            /// The tool's own command root.
            #[command(name = $name, version = crate::shapes::VERSION)]
            Entry($options),
        }
    };
}

/// Emits candidate B: associated helpers on the existing options type.
///
/// This is the attribute used as a *helper*: no parser type is generated, so the
/// caller keeps writing its own wrapper. The expansion needs
/// `clap::CommandFactory`, which `#[derive(clap::Args)]` alone does not provide
/// — the G1 failure the ADR records.
macro_rules! helper_wrapper {
    ( for $options:ty ; name = $name:literal, bin = $bin:literal ) => {
        impl $options {
            /// Wraps the generated parser in a synthetic `cargo` parent.
            pub(crate) fn cargo_command() -> clap::Command {
                clap::Command::new("cargo")
                    .bin_name("cargo")
                    .subcommand_required(true)
                    .subcommand(
                        <Self as clap::CommandFactory>::command()
                            .name($name)
                            .bin_name(clap::builder::Resettable::Reset)
                            .display_name($bin),
                    )
            }

            /// Recovers the inner matches from a wrapper parse.
            ///
            /// # Errors
            ///
            /// Returns the "lost token" message `cargo-bdd` writes by hand.
            pub(crate) fn cargo_matches<'a>(
                matches: &'a clap::ArgMatches,
            ) -> Result<&'a clap::ArgMatches, String> {
                matches
                    .subcommand_matches($name)
                    .ok_or_else(|| format!("Cargo's external subcommand parser lost `{}`", $name))
            }
        }
    };
}

pub(crate) use helper_wrapper;
pub(crate) use parser_wrapper;
