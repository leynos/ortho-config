Feature: Off-policy vocabulary lint

  Scenario: Warn mode reports off-policy spellings with their replacements
    Given a command surface with leaf commands "widgets info" and "widgets ls"
    And the command "widgets export" declaring "--format" with values "json,yaml"
    And the command "widgets export" declaring flag "--skip-confirmations"
    When the vocabulary rules check the command surface in "warn" mode
    Then every finding has severity "warn"
    And the replacements are "get", "list", "--json", and "--force"

  Scenario: Deny mode fails every off-policy spelling
    Given a command surface with leaf commands "widgets info" and "widgets ls"
    When the vocabulary rules check the command surface in "deny" mode
    Then every finding has severity "deny"
    And the report summary counts 2 deny findings

  Scenario: A scoped exception covers only its command
    Given a command surface with leaf commands "widgets info" and "gadgets info"
    And the agent context declares a "verb" exception for "info" scoped to "widgets info"
    When the vocabulary rules check the command surface in "deny" mode
    Then the report has a "deny" finding "noncanonical_verb" for "gadgets info" replaced by "get"
    And the report has no finding for "widgets info"

  Scenario: Off mode reports nothing
    Given a command surface with leaf commands "widgets info" and "widgets ls"
    When the vocabulary rules check the command surface in "off" mode
    Then the report has no findings

  Scenario: Text output, domain values, and output paths are left to the project
    Given the command "widgets export" declaring "--format" with values "text,compact,rich"
    And the command "widgets export" declaring option "--output" without values
    When the vocabulary rules check the command surface in "deny" mode
    Then the report has no findings