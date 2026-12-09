//! Binds the `ortho_config` behavioural feature files to the step registry.

use super::steps::cargo_steps::{CargoContext, cargo_context};
use super::steps::locale_resolver_steps::{LocaleResolverContext, resolver_context};
use super::steps::missing_required_recovery_steps::{RecoveryContext, recovery_context};
use super::steps::missing_required_steps::{MissingRequiredContext, missing_required_context};
use crate::rstest_bdd_support::scenario_state::{
    CliDefaultContext, CollectionContext, ComposerContext, DocsContext, ErrorContext,
    ExtendsContext, FlattenContext, LocalizerContext, MergeErrorContext, NestedDocsContext,
    ProfilesContext, RulesContext, SubcommandContext, binary_name, cli_default_context,
    collection_context, composer_context, context, docs_context, error_context, extends_context,
    flatten_context, merge_error_context, nested_docs_context, profiles_context, rules_context,
    subcommand_context,
};
use rstest_bdd_macros::scenarios;

scenarios!(
    "tests/features/cargo_entry_point.feature",
    fixtures = [cargo_context: CargoContext]
);
scenarios!(
    "tests/features/cli_default_as_absent.feature",
    fixtures = [cli_default_context: CliDefaultContext]
);
scenarios!(
    "tests/features/cli_precedence.feature",
    fixtures = [rules_context: RulesContext]
);
scenarios!(
    "tests/features/collection_merge.feature",
    fixtures = [collection_context: CollectionContext]
);
scenarios!(
    "tests/features/config_path.feature",
    fixtures = [rules_context: RulesContext]
);
scenarios!(
    "tests/features/csv_env.feature",
    fixtures = [rules_context: RulesContext]
);
scenarios!(
    "tests/features/docs_ir.feature",
    fixtures = [docs_context: DocsContext]
);
scenarios!(
    "tests/features/docs_ir_nested.feature",
    fixtures = [nested_docs_context: NestedDocsContext]
);
scenarios!(
    "tests/features/error_aggregation.feature",
    fixtures = [error_context: ErrorContext]
);
scenarios!(
    "tests/features/extends.feature",
    fixtures = [extends_context: ExtendsContext]
);
scenarios!(
    "tests/features/flatten.feature",
    fixtures = [flatten_context: FlattenContext]
);
scenarios!(
    "tests/features/ignore_patterns.feature",
    fixtures = [rules_context: RulesContext]
);
scenarios!(
    "tests/features/subcommand.feature",
    fixtures = [subcommand_context: SubcommandContext]
);
scenarios!(
    "tests/features/localizer.feature",
    fixtures = [context: LocalizerContext]
);
scenarios!(
    "tests/features/locale_resolver.feature",
    fixtures = [resolver_context: LocaleResolverContext]
);
scenarios!(
    "tests/features/merge_composer.feature",
    fixtures = [
        composer_context: ComposerContext,
        rules_context: RulesContext,
        binary_name: &'static str
    ]
);
scenarios!(
    "tests/features/merge_error_routing.feature",
    fixtures = [merge_error_context: MergeErrorContext]
);
scenarios!(
    "tests/features/profiles.feature",
    fixtures = [profiles_context: ProfilesContext]
);
scenarios!(
    "tests/features/missing_required_values.feature",
    fixtures = [
        missing_required_context: MissingRequiredContext,
        recovery_context: RecoveryContext
    ]
);
