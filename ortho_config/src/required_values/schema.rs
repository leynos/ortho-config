//! Requirement schema declared by a configuration type.
//!
//! A schema is a tree of key nodes. Each node records whether its absence is an
//! error, the aliases its loader accepts, and, for nested objects, the
//! requirements of its children. The schema is pure data: it never reads the
//! environment, the process arguments, or any configuration file.

use std::fmt;

#[cfg(test)]
#[path = "schema_tests.rs"]
mod tests;

/// Whether an absent node is an error, and which layer tolerates it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activation {
    /// The active loader requires the value, so its absence must be reported.
    Required,
    /// Some layer supplies the value whichever loader reads this node, so
    /// absence is never an error: an `Option` type, a Serde default, or a
    /// default at the container level.
    Optional,
    /// Only the declaring type's own loader supplies the value, by
    /// materializing the field's declared default. The node is absent-tolerant
    /// when that loader is the active one and required in every other reading,
    /// so [`SchemaChildren::compose`] demotes it to [`Self::Required`].
    DefaultBacked,
}

impl Activation {
    /// Report whether an absent node must be reported at this level.
    ///
    /// A `DefaultBacked` node is tolerated here: the type that declared it
    /// materializes its default. Composition is what turns it into a
    /// requirement.
    #[must_use]
    pub(crate) const fn is_required(self) -> bool {
        matches!(self, Self::Required)
    }
}

/// The children of a requirement node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SchemaChildren {
    /// A leaf requirement that holds a scalar, collection, or map value.
    Leaf,
    /// A nested object requirement with its own declared children.
    Nested(Vec<SchemaField>),
}

impl SchemaChildren {
    /// Compose a child type's requirements, or report it as an opaque leaf.
    ///
    /// This is what generated code calls for a field marked
    /// `#[ortho_config(nested)]`. The child decides whether its keys describe
    /// one object through [`RequiredConfigSchema::declares_nested_object`]; a
    /// type that answers `false` composes nothing, so its field stays a leaf
    /// under the parent's own key.
    ///
    /// A child's declared defaults are never materialized here: the defaults
    /// struct belongs to the child's own loader, which a parent does not run.
    /// Composition therefore requires every child node that was optional only
    /// because of a declared default, so the parent reports a key no active
    /// layer can supply instead of promising it.
    ///
    /// # Errors
    ///
    /// Returns [`RequiredSchemaError::CyclicSchema`] when the child's own
    /// composition chain reaches the child again, or
    /// [`RequiredSchemaError::DepthExceeded`] for excessive nesting.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use ortho_config::{RequiredConfigSchema, RequiredSchemaStack, SchemaChildren};
    ///
    /// #[derive(RequiredConfigSchema)]
    /// struct Database {
    ///     host: String,
    /// }
    ///
    /// let mut stack = RequiredSchemaStack::new();
    /// let children = SchemaChildren::compose::<Database>(&mut stack).expect("compose Database");
    /// assert!(matches!(children, SchemaChildren::Nested(_)));
    /// ```
    pub fn compose<T>(stack: &mut RequiredSchemaStack) -> Result<Self, RequiredSchemaError>
    where
        T: RequiredConfigSchema + ?Sized,
    {
        if !T::declares_nested_object() {
            return Ok(Self::Leaf);
        }
        let children = T::collect_required_schema(stack)?;
        Ok(Self::Nested(
            children
                .into_iter()
                .map(SchemaField::require_default_backed)
                .collect(),
        ))
    }
}

/// One declared configuration requirement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemaField {
    /// The canonical key this loader reads, after Serde renaming.
    pub key: String,
    /// Alternative keys the loader accepts for the same value.
    pub aliases: Vec<String>,
    /// Whether absence of this node is an error.
    pub activation: Activation,
    /// The node's children, or [`SchemaChildren::Leaf`].
    pub children: SchemaChildren,
}

impl SchemaField {
    /// Build one requirement node.
    ///
    /// A leaf passes [`SchemaChildren::Leaf`]; an object passes
    /// [`SchemaChildren::Nested`] with its declared children.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use ortho_config::{Activation, SchemaChildren, SchemaField};
    ///
    /// let leaf = SchemaField::new("port", Vec::new(), Activation::Required, SchemaChildren::Leaf);
    /// assert_eq!(leaf.key, "port");
    /// ```
    #[must_use]
    pub fn new(
        key: impl Into<String>,
        aliases: Vec<String>,
        activation: Activation,
        children: SchemaChildren,
    ) -> Self {
        Self {
            key: key.into(),
            aliases,
            activation,
            children,
        }
    }

    /// Mark this node and every descendant optional.
    ///
    /// A flattened `Option<Child>` is all-or-nothing to Serde: if any part of
    /// the child fails to deserialize, the whole child resolves to `None`
    /// instead of raising a missing-value error. Demoting only the child's
    /// immediate fields would still report a missing leaf inside a nested
    /// object, so the whole composed subtree is demoted.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use ortho_config::{Activation, SchemaChildren, SchemaField};
    ///
    /// let child = SchemaField::new("host", Vec::new(), Activation::Required, SchemaChildren::Leaf);
    /// let parent = SchemaField::new(
    ///     "database",
    ///     Vec::new(),
    ///     Activation::Required,
    ///     SchemaChildren::Nested(vec![child]),
    /// );
    /// let demoted = parent.optional_subtree();
    /// assert_eq!(demoted.activation, Activation::Optional);
    /// assert!(matches!(demoted.children, SchemaChildren::Nested(_)));
    /// ```
    #[must_use]
    pub fn optional_subtree(mut self) -> Self {
        self.activation = Activation::Optional;
        if let SchemaChildren::Nested(children) = self.children {
            self.children = SchemaChildren::Nested(
                children
                    .into_iter()
                    .map(Self::optional_subtree)
                    .collect::<Vec<_>>(),
            );
        }
        self
    }

    /// Require a node whose absence only its declaring type's loader tolerates.
    ///
    /// A declared default is materialized by the defaults struct of the type
    /// that declares it, and a composing parent never builds that struct. The
    /// default is therefore not a supply layer for the reading the parent
    /// performs, so the node returns to [`Activation::Required`].
    ///
    /// One call handles one composition level. A nested type applies the same
    /// rule to its own fields while it collects them, so a composed subtree
    /// arrives fully required without a second walk; an optional flatten
    /// demotes the result afterwards with [`Self::optional_subtree`].
    ///
    /// The selected-subcommand check applies it to the root as well: those
    /// loaders build their figment from file, environment, and command-line
    /// layers, and never run the declaring type's generated defaults struct.
    #[must_use]
    pub(crate) fn require_default_backed(mut self) -> Self {
        if self.activation == Activation::DefaultBacked {
            self.activation = Activation::Required;
        }
        self
    }
}

/// Root-level facts needed to describe truthful supply routes.
///
/// These are collected once per configuration type. Per-field command-line
/// hints exist only for fields whose canonical key still matches the identifier
/// the generated parser uses, so a hint is never offered for a key the parser
/// cannot spell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RouteHints {
    /// Environment-variable prefix already normalized to end in `_`.
    pub prefix: Option<String>,
    /// Long flags the generated parser accepts for top-level fields.
    pub cli_flags: Vec<CliFlagHint>,
}

/// The command-line spelling of one top-level requirement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliFlagHint {
    /// Canonical key the flag populates.
    pub key: String,
    /// The long flag, including its leading dashes.
    pub flag: String,
    /// Whether the flag expects a value.
    pub takes_value: bool,
}

/// A type that can describe its own required configuration values.
///
/// The generated implementation only records declared fields; it does not
/// infer requirements from runtime data. This keeps enumeration deterministic
/// and independent of any particular configuration file.
pub trait RequiredConfigSchema {
    /// Collect this type's requirements in declaration order.
    ///
    /// Use [`RequiredSchemaStack::enter_scoped`] to guard recursive composition
    /// and restore the caller's ancestors on every exit.
    ///
    /// # Errors
    ///
    /// Returns [`RequiredSchemaError::CyclicSchema`] when the type reappears in
    /// its own composition chain, or [`RequiredSchemaError::DepthExceeded`]
    /// when composition exceeds [`MAX_REQUIRED_SCHEMA_DEPTH`].
    fn collect_required_schema(
        stack: &mut RequiredSchemaStack,
    ) -> Result<Vec<SchemaField>, RequiredSchemaError>;

    /// Report whether this type's recorded fields are one nested object's keys.
    ///
    /// A normal struct answers `true`: the value stored under a parent field's
    /// key is an object carrying exactly the keys this schema names. A
    /// `#[serde(transparent)]` container answers `false`, because it reads and
    /// writes its single inner value, so the keys this schema would name sit
    /// one level below the key the parent owns. A parent therefore reports such
    /// a field as an opaque leaf under its own key rather than inventing
    /// children no loader reads.
    #[must_use]
    fn declares_nested_object() -> bool {
        true
    }

    /// Describe the routes this type's loader really accepts.
    #[must_use]
    fn required_route_hints() -> RouteHints {
        RouteHints::default()
    }
}

/// Maximum active types in a requirement schema, counting the root as one.
pub const MAX_REQUIRED_SCHEMA_DEPTH: usize = 64;

/// Failure to compose a requirement schema.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RequiredSchemaError {
    /// A distinct type would exceed the active depth limit.
    DepthExceeded {
        /// Inclusive maximum number of active types.
        limit: usize,
        /// Ancestors in composition order followed by the refused type.
        chain: Vec<&'static str>,
    },
    /// A type reappeared inside its own composition chain.
    CyclicSchema {
        /// Type names in composition order, ending with the repeated type.
        chain: Vec<&'static str>,
    },
}

impl fmt::Display for RequiredSchemaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DepthExceeded { limit, chain } => write!(
                formatter,
                "required-value schema exceeds depth {limit}: {}",
                chain.join(" -> ")
            ),
            Self::CyclicSchema { chain } => {
                write!(
                    formatter,
                    "recursive required-value schema: {}",
                    chain.join(" -> ")
                )
            }
        }
    }
}

impl std::error::Error for RequiredSchemaError {}

/// Tracks up to [`MAX_REQUIRED_SCHEMA_DEPTH`] active type names.
/// Only an active ancestor is a cycle. Siblings may share a type.
#[derive(Clone, Debug, Default)]
pub struct RequiredSchemaStack {
    /// Type names from the root to the innermost type being composed.
    chain: Vec<&'static str>,
}

impl RequiredSchemaStack {
    /// Build an empty stack.
    #[must_use]
    pub const fn new() -> Self {
        Self { chain: Vec::new() }
    }

    /// Compose `T` and restore the entire prior chain on return or unwind.
    ///
    /// # Errors
    ///
    /// A cycle or depth error prevents `compose` from running.
    /// Otherwise propagates any error from `compose`.
    ///
    /// # Examples
    ///
    /// ```
    /// use ortho_config::{RequiredSchemaError, RequiredSchemaStack};
    ///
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
        // Restoring only its old length would lose displaced ancestors.
        let previous = self.chain.clone();
        self.enter::<T>()?;
        let mut active = scopeguard::guard(self, move |stack| stack.chain = previous);
        compose(&mut active)
    }

    /// Record that `T` is now being composed.
    ///
    /// # Errors
    ///
    /// Returns [`RequiredSchemaError::CyclicSchema`] when `T` is already an
    /// ancestor. Otherwise returns [`RequiredSchemaError::DepthExceeded`]
    /// when the root and its active descendants already occupy all slots.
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
        self.chain.push(name);
        Ok(())
    }

    /// Record that composition of the innermost type has finished.
    pub fn leave<T: ?Sized>(&mut self) {
        let name = std::any::type_name::<T>();
        if self.chain.last() == Some(&name) {
            self.chain.pop();
        }
    }

    /// Return the type names currently being composed.
    #[must_use]
    pub fn chain(&self) -> &[&'static str] {
        &self.chain
    }
}
