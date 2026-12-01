Feature: Locale resolution
  Applications choose a boot locale before parsing and a merged locale after
  configuration has been loaded.

  Scenario: A configured locale applies only after the merge
    Given the primary locale is en-GB
    And the configured locale is ja
    When the boot locale is resolved with configuration
    Then the resolved locale is en-GB
    When the merged locale is resolved without an override
    Then the resolved locale is ja

  Scenario: An explicit override beats the configured locale
    Given the primary locale is en-GB
    And the configured locale is ja
    When the merged locale is resolved with override fr-CA
    Then the resolved locale is fr-CA

  Scenario: An invalid override is ignored
    Given the primary locale is en-GB
    And the configured locale is ja
    When the merged locale is resolved with override not_a_locale!
    Then the resolved locale is ja

  Scenario: The message category overrides the general language
    Given the locale variable LC_MESSAGES is ja_JP.UTF-8
    And the locale variable LANG is en_GB.UTF-8
    When the boot locale is resolved from the environment
    Then the resolved locale is ja-JP

  Scenario: The portable locale disables localization
    Given the locale variable LC_ALL is C.UTF-8
    And the locale variable LANG is ja_JP.UTF-8
    When the boot locale is resolved from the environment
    Then the resolved locale is en-US

  Scenario: An unusable variable does not hide a usable one
    Given the locale variable LC_ALL is 12345
    And the locale variable LANG is ja_JP.UTF-8
    When the boot locale is resolved from the environment
    Then the resolved locale is ja-JP
