Feature: Human-facing global option glossary lint

  Scenario: Warn mode reports near misses with their canonical usage
    Given the command "demo" declares the boolean option "no-emoji"
    And the command "demo" declares the boolean option "accessible"
    And the command "demo" declares the option "colour-policy" without values
    When the global option rules check the command surface in "warn" mode
    Then every finding has severity "warn"
    And the replacements are "--emoji auto|always|never", "--accessibility auto|on|off", and "--color auto|always|never"

  Scenario: Deny mode fails a boolean progress option on any command
    Given the command "demo build" declares the boolean option "progress"
    When the global option rules check the command surface in "deny" mode
    Then the report has one "deny" finding "global_option_value" replaced by "--progress auto|always|never"

  Scenario: Structured-output advice keeps domain values
    Given the command "demo report" declares the option "output-format" with values "json,yaml"
    When the global option rules check the command surface in "deny" mode
    Then the report has one "deny" finding "global_option_near_miss" replaced by "--json"
    And the finding says other values may remain

  Scenario: A project may omit every glossary concept
    Given the command "demo" declares the option "target" without values
    When the global option rules check the command surface in "deny" mode
    Then the global option report has no findings

  Scenario: Canonical options pass
    Given the command "demo" declares the option "color" with values "Auto,Always,Never"
    And the command "demo" declares the option "width" without values
    And the command "demo" declares the boolean option "quiet"
    When the global option rules check the command surface in "deny" mode
    Then the global option report has no findings

  Scenario: Domain options on subcommands are left alone
    Given the command "demo paint" declares the option "colour" with values "red,green"
    And the command "demo print" declares the boolean option "color"
    And the command "demo plot" declares the boolean option "colour"
    And the command "demo search" declares the boolean option "text"
    And the command "demo export" declares the option "columns" without values
    And the command "demo convert" declares the option "output-format" with values "png,webp"
    When the global option rules check the command surface in "deny" mode
    Then the global option report has no findings

  Scenario: A scoped exception covers only its command
    Given the command "demo build" declares the boolean option "no-emoji"
    And the command "demo render" declares the boolean option "no-emoji"
    And the agent context declares a "flag" exception for "no-emoji" scoped to "demo build"
    When the global option rules check the command surface in "deny" mode
    Then the report has one finding, for "demo render"

  Scenario: Off mode reports nothing
    Given the command "demo" declares the boolean option "no-emoji"
    When the global option rules check the command surface in "off" mode
    Then the global option report has no findings
