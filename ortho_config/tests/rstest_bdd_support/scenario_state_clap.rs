//! The rendered-clap-error surface shared by pass-through scenarios.

/// The observable surface of a rendered clap error.
///
/// Pass-through scenarios compare all three properties, so a translation that
/// silently changed the text, the exit code, or the stream would fail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClapOutcome {
    pub text: String,
    pub exit_code: i32,
    pub uses_stderr: bool,
}

impl ClapOutcome {
    /// Captures how `clap` would render and report `error`.
    #[must_use]
    pub fn from_error(error: &clap::Error) -> Self {
        Self {
            text: error.to_string(),
            exit_code: error.exit_code(),
            uses_stderr: error.use_stderr(),
        }
    }
}
