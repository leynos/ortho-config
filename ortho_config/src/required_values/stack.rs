//! Recursion stack guarding required-schema composition.
//!
//! A collector walks a type's schema while this stack records the active type
//! names, so re-entering a type already on its own ancestor chain is rejected
//! as a cycle. The scoped entry restores the caller's chain on success, error
//! and panic unwinding, sharing immutable chain nodes between nested scopes so
//! restoration never retains a copy of the whole chain at each depth.

use std::fmt;
use std::sync::Arc;

use super::schema::{MAX_REQUIRED_SCHEMA_DEPTH, RequiredSchemaError};

/// One active type name and the ancestor it continues.
///
/// Nodes are immutable and shared: a scope snapshot is a cheap reference to
/// the innermost node, and every prefix keeps sharing the same ancestors, so
/// nested scopes never retain a copy of the whole chain.
#[derive(Debug)]
struct ChainNode {
    /// The type name this node records.
    name: &'static str,
    /// The enclosing type name, when the chain is not at its root.
    parent: Option<Arc<Self>>,
}

/// Guards schema composition against recursive types.
///
/// The stack keys on `std::any::type_name`, so it is independent of instanti-
/// ation details that cannot appear in a name. A type may legitimately appear
/// twice in a tree at different depths; only an occurrence inside its own
/// ancestor chain is a cycle.
#[derive(Clone, Default)]
pub struct RequiredSchemaStack {
    /// Innermost active type; every ancestor is shared through `parent`.
    head: Option<Arc<ChainNode>>,
    /// Type names from the root to the innermost type being composed, kept as
    /// a contiguous view for [`Self::chain`].
    chain: Vec<&'static str>,
}

impl fmt::Debug for RequiredSchemaStack {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RequiredSchemaStack")
            .field("chain", &self.chain)
            .finish_non_exhaustive()
    }
}

impl RequiredSchemaStack {
    /// Build an empty stack.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            head: None,
            chain: Vec::new(),
        }
    }

    /// Compose `T` and restore the entire prior chain on return or unwind.
    ///
    /// # Parameters
    ///
    /// - `compose`: composes `T`'s children, receiving the stack with `T`
    ///   active so each child can be entered through the same scoped entry.
    ///
    /// # Returns
    ///
    /// The value `compose` produced on success, or the first
    /// [`RequiredSchemaError`] from entry or from `compose`.
    ///
    /// # Errors
    ///
    /// Returns a cycle or depth error without running `compose` when `T`
    /// cannot be entered. Otherwise propagates any error from `compose`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use ortho_config::{RequiredSchemaError, RequiredSchemaStack};
    /// let mut stack = RequiredSchemaStack::new();
    /// let depth = stack.enter_scoped::<String, _>(|s| Ok(s.chain().len()))?;
    /// assert_eq!(depth, 1, "the root is active during composition");
    /// assert!(stack.chain().is_empty(), "the root was released");
    /// # Ok::<(), RequiredSchemaError>(())
    /// ```
    pub fn enter_scoped<T: ?Sized, R>(
        &mut self,
        compose: impl FnOnce(&mut Self) -> Result<R, RequiredSchemaError>,
    ) -> Result<R, RequiredSchemaError> {
        // A handwritten child can still call leave or replace the stack.
        // Restoring only its old length would lose displaced ancestors, so
        // the guard holds the shared node it entered under.
        let previous = self.head.clone();
        self.enter::<T>()?;
        let entered = self.head.clone();
        let mut active = scopeguard::guard(self, move |stack| {
            stack.restore(previous, entered.as_deref());
        });
        compose(&mut active)
    }

    /// Record that `T` is now being composed.
    ///
    /// # Errors
    ///
    /// Returns [`RequiredSchemaError::CyclicSchema`] when `T` is already an
    /// ancestor, because composing it again cannot terminate. Otherwise
    /// returns [`RequiredSchemaError::DepthExceeded`] when the root and its
    /// active descendants already occupy all
    /// [`MAX_REQUIRED_SCHEMA_DEPTH`] slots.
    pub fn enter<T: ?Sized>(&mut self) -> Result<(), RequiredSchemaError> {
        let name = std::any::type_name::<T>();
        if self.chain.contains(&name) {
            let mut chain = self.chain.clone();
            chain.push(name);
            return Err(RequiredSchemaError::CyclicSchema { chain });
        }
        if self.chain.len() >= MAX_REQUIRED_SCHEMA_DEPTH {
            let mut chain = self.chain.clone();
            chain.push(name);
            return Err(RequiredSchemaError::DepthExceeded {
                limit: MAX_REQUIRED_SCHEMA_DEPTH,
                chain,
            });
        }
        self.head = Some(Arc::new(ChainNode {
            name,
            parent: self.head.take(),
        }));
        self.chain.push(name);
        Ok(())
    }

    /// Record that composition of the innermost type has finished.
    pub fn leave<T: ?Sized>(&mut self) {
        let name = std::any::type_name::<T>();
        if self.chain.last() == Some(&name) {
            self.chain.pop();
            self.head = self.head.as_ref().and_then(|node| node.parent.clone());
        }
    }

    /// Return the type names currently being composed.
    #[must_use]
    pub fn chain(&self) -> &[&'static str] {
        &self.chain
    }

    /// Restore the chain to `previous`, the head the scope entered under.
    ///
    /// When the child only composed through the scoped entries, the innermost
    /// node is still `entered`, so one pop suffices. A handwritten child may
    /// instead pop ancestors or replace the stack; then the contiguous view is
    /// rebuilt by walking the shared node chain.
    fn restore(&mut self, previous: Option<Arc<ChainNode>>, entered: Option<&ChainNode>) {
        let unchanged = match (self.head.as_deref(), entered) {
            (Some(current), Some(expected)) => std::ptr::eq(current, expected),
            _ => false,
        };
        if unchanged {
            self.chain.pop();
        } else {
            self.chain.clear();
            let mut cursor = previous.as_deref();
            while let Some(node) = cursor {
                self.chain.push(node.name);
                cursor = node.parent.as_deref();
            }
            self.chain.reverse();
        }
        self.head = previous;
    }
}
