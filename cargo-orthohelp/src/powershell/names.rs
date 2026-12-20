//! Check the names shared by wrapper declarations, exports and output paths.

use super::{LocalizedDocMetadata, PowerShellConfig, iter_subcommands};
use thiserror::Error;

/// Location of a refused name, without echoing untrusted text.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum InvalidPowerShellName {
    /// Module directory and file stem.
    #[error("invalid PowerShell module name: expected one portable file stem")]
    Module,
    /// Root wrapper function.
    #[error("invalid PowerShell binary name: expected a command identifier")]
    Binary,
    /// Alias position in the export list.
    #[error("invalid PowerShell alias at export_aliases[{0}]")]
    Alias(usize),
    /// Culture directory for one set of help files.
    #[error("invalid PowerShell locale at locales[{0}]")]
    Locale(usize),
    /// Command selected by the wrapper renderer.
    #[error("invalid PowerShell subcommand at locales[{locale}].subcommands[{command}]")]
    Subcommand {
        /// Zero-based document index.
        locale: usize,
        /// Zero-based immediate subcommand index.
        command: usize,
    },
}

/// Accept plain identifiers such as `Get-Item` and `demo.cli`.
fn is_identifier(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
        && !name.ends_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Device names remain reserved with extensions, for example `NUL.txt`.
fn is_device(name: &str) -> bool {
    let stem = name.split_once('.').map_or(name, |(first, _)| first);
    let upper = stem.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || matches!(
            upper.as_bytes(),
            [b'C', b'O', b'M', b'0'..=b'9'] | [b'L', b'P', b'T', b'0'..=b'9']
        )
}

impl PowerShellConfig {
    /// Check all names before generation creates a directory.
    ///
    /// For example, a module called `NUL.txt` returns
    /// [`InvalidPowerShellName::Module`] even on Unix.
    ///
    /// # Errors
    ///
    /// Reports the first invalid input by field or index.
    pub fn validate_names(
        &self,
        locales: &[LocalizedDocMetadata],
    ) -> Result<(), InvalidPowerShellName> {
        let module = self.module_name.as_ref();
        if !is_identifier(module) || is_device(module) {
            return Err(InvalidPowerShellName::Module);
        }
        if !is_identifier(self.bin_name.as_ref()) {
            return Err(InvalidPowerShellName::Binary);
        }
        if let Some(index) = self
            .export_aliases
            .iter()
            .position(|alias| !is_identifier(alias.as_ref()))
        {
            return Err(InvalidPowerShellName::Alias(index));
        }
        locales
            .iter()
            .enumerate()
            .try_for_each(|(locale, doc)| self.validate_locale_names(locale, doc))
    }

    /// Validate one output directory and any split command filenames it owns.
    /// For example, a reserved directory is refused even in combined mode.
    fn validate_locale_names(
        &self,
        locale: usize,
        doc: &LocalizedDocMetadata,
    ) -> Result<(), InvalidPowerShellName> {
        if doc
            .locale
            .parse::<ortho_config::LanguageIdentifier>()
            .is_err()
            || is_device(&doc.locale)
        {
            return Err(InvalidPowerShellName::Locale(locale));
        }
        if self.should_split_subcommands
            && let Some(command) = iter_subcommands(doc).position(|(name, _)| !is_identifier(name))
        {
            return Err(InvalidPowerShellName::Subcommand { locale, command });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    //! Check portable file stems independently of the host OS.

    use super::{is_device, is_identifier};
    use rstest::rstest;

    #[rstest]
    #[case("Demo.Help", true)]
    #[case("app-1_cli", true)]
    #[case("lpt9.txt", false)]
    #[case("CON", false)]
    #[case("aux.", false)]
    #[case("", false)]
    #[case(".", false)]
    #[case("..", false)]
    #[case("name ", false)]
    #[case("C:root", false)]
    #[case("bad\rname", false)]
    #[case("bad{", false)]
    fn portable_module_stems(#[case] name: &str, #[case] allowed: bool) {
        assert_eq!(
            is_identifier(name) && !is_device(name),
            allowed,
            "unexpected stem policy for {name:?}"
        );
    }
}
