//! A wrapper whose transcription invokes a macro after a keyword.
//!
//! The transcription of `wrapper!` spells `return helper!();`. `return` is a
//! keyword, not part of the macro's name, so the invoked macro is `helper`.
//! The file also defines a benign `returnhelper!`, whose transcription is clean:
//! a reader that joined the adjacent tokens would resolve that name, audit its
//! harmless body, and accept the seventeen-variant decoy beside the module
//! while `helper!` splices an eighteen-variant inventory.

mod decoy;

/// The module that really declares the inventory this crate exports.
pub mod error {
    /// Splices the contained inventory into the enclosing module.
    macro_rules! helper {
        () => {
            include!("inventory.inc");
        };
    }

    /// A benign locally defined macro whose name is what a joined token pair
    /// would spell; its transcription is verifiably clean.
    macro_rules! returnhelper {
        () => {};
    }

    /// Starts its expansion with a keyword before the invocation.
    macro_rules! wrapper {
        () => {
            return helper!();
        };
    }

    wrapper!();
}
