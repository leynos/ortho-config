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
