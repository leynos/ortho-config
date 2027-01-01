Feature: Declared exit-code taxonomy coverage

  Scenario: A fully mapped taxonomy has no finding
    Given a command declaring exit classes "success, usage" and exit codes "0=success, 2=usage"
    When the exit-code coverage rule is checked in "deny" mode
    Then the exit-code report has no findings

  Scenario: A declared class without a code is reported in warn mode
    Given a command declaring exit classes "success, usage" and exit codes "0=success"
    When the exit-code coverage rule is checked in "warn" mode
    Then exactly one exit-code "exit_code_missing" finding has severity "warn"

  Scenario: Only a zero mapping leaves the other classes uncovered
    Given a command declaring exit classes "success, usage, tool_failure" and exit codes "0=success"
    When the exit-code coverage rule is checked in "deny" mode
    Then the uncovered exit-code classes are "usage, tool_failure"

  Scenario: A legacy declaration without any mapping reports every class
    Given a command declaring exit classes "legacy_success, legacy_failure" and no exit codes
    When the exit-code coverage rule is checked in "deny" mode
    Then the uncovered exit-code classes are "legacy_success, legacy_failure"

  Scenario: Aliases cover one class without hiding another
    Given a command declaring exit classes "success, io_failure" and exit codes "0=success, 5=io_failure, 6=io_failure"
    When the exit-code coverage rule is checked in "deny" mode
    Then the exit-code report has no findings

  Scenario: A same-name sibling does not cover the other occurrence
    Given a command named "shared" declaring exit classes "tool_failure" and exit codes "5=tool_failure"
    And a sibling command named "shared" declaring exit classes "tool_failure" and no exit codes
    When the exit-code coverage rule is checked in "deny" mode
    Then exactly one exit-code "exit_code_missing" finding has severity "deny"

  Scenario: A mixed role is invalid
    Given a command declaring exit classes "success, usage" and exit codes "0=usage, 2=usage"
    When the exit-code coverage rule is checked in "deny" mode
    Then exactly one exit-code "exit_code_invalid" finding has severity "deny"

  Scenario: A dangling target is invalid
    Given a command declaring exit classes "success" and exit codes "0=success, 5=ghost"
    When the exit-code coverage rule is checked in "deny" mode
    Then exactly one exit-code "exit_code_invalid" finding has severity "deny"

  Scenario: A duplicate class name is invalid
    Given a command declaring duplicate exit class "usage"
    When the exit-code coverage rule is checked in "deny" mode
    Then exactly one exit-code "exit_code_invalid" finding has severity "deny"

  Scenario: An invalid class name is invalid
    Given a command declaring an invalid exit class name
    When the exit-code coverage rule is checked in "deny" mode
    Then exactly one exit-code "exit_code_invalid" finding has severity "deny"

  Scenario: A blank meaning is invalid
    Given a command declaring a blank exit class meaning
    When the exit-code coverage rule is checked in "deny" mode
    Then exactly one exit-code "exit_code_invalid" finding has severity "deny"

  Scenario: Off mode reports nothing
    Given a command declaring exit classes "uncovered" and no exit codes
    When the exit-code coverage rule is checked in "off" mode
    Then the exit-code report has no findings

  Scenario: A command with no output declaration reports nothing
    Given a command with no output declaration for exit-code checking
    When the exit-code coverage rule is checked in "deny" mode
    Then the exit-code report has no findings
