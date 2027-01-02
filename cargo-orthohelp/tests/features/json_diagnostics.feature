Feature: Observed failure exit diagnostics

  Scenario: A matching failure record is clean in warn mode
    Given a command declaring the complete exit-code taxonomy for diagnostics
    And the observed process status is 5
    And a valid failure record for class "tool_failure" and code 5
    When the exit diagnostic rule is checked in "warn" mode
    Then the exit diagnostic report has no findings

  Scenario: A matching failure record is clean in deny mode
    Given a command declaring the complete exit-code taxonomy for diagnostics
    And the observed process status is 5
    And a valid failure record for class "tool_failure" and code 5
    When the exit diagnostic rule is checked in "deny" mode
    Then the exit diagnostic report has no findings

  Scenario: A wrong class with the right code is a mismatch
    Given a command declaring the complete exit-code taxonomy for diagnostics
    And the observed process status is 5
    And a valid failure record for class "usage" and code 5
    When the exit diagnostic rule is checked in "deny" mode
    Then exactly one exit-diagnostic "json_diagnostic_mismatch" finding has severity "deny"

  Scenario: A wrong code with the right class is a mismatch
    Given a command declaring the complete exit-code taxonomy for diagnostics
    And the observed process status is 5
    And a valid failure record for class "tool_failure" and code 2
    When the exit diagnostic rule is checked in "deny" mode
    Then exactly one exit-diagnostic "json_diagnostic_mismatch" finding has severity "deny"

  Scenario: A valid pair for another status is a mismatch
    Given a command declaring the complete exit-code taxonomy for diagnostics
    And the observed process status is 5
    And a valid failure record for class "usage" and code 2
    When the exit diagnostic rule is checked in "warn" mode
    Then exactly one exit-diagnostic "json_diagnostic_mismatch" finding has severity "warn"

  Scenario: A second alias with the same class but another status is a mismatch
    Given a command declaring the complete exit-code taxonomy for diagnostics
    And the observed process status is 5
    And a valid failure record for class "tool_failure" and code 6
    When the exit diagnostic rule is checked in "deny" mode
    Then exactly one exit-diagnostic "json_diagnostic_mismatch" finding has severity "deny"

  Scenario: An unmapped status is a mismatch
    Given a command declaring the complete exit-code taxonomy for diagnostics
    And the observed process status is 9
    And a valid failure record for class "usage" and code 9
    When the exit diagnostic rule is checked in "deny" mode
    Then exactly one exit-diagnostic "json_diagnostic_mismatch" finding has severity "deny"

  Scenario: A bad second record after a good first reports only index 2
    Given a command declaring the complete exit-code taxonomy for diagnostics
    And the observed process status is 5
    And a valid failure record for class "tool_failure" and code 5
    And a valid failure record for class "usage" and code 5
    When the exit diagnostic rule is checked in "deny" mode
    Then exactly one exit-diagnostic "json_diagnostic_mismatch" finding has severity "deny"
    And the exit diagnostic finding names record index 2

  Scenario: Every malformed record shape is invalid
    Given a command declaring the complete exit-code taxonomy for diagnostics
    And the observed process status is 5
    And a malformed failure record of kind "absent_class"
    And a malformed failure record of kind "absent_code"
    And a malformed failure record of kind "duplicate_class"
    And a malformed failure record of kind "duplicate_code"
    And a malformed failure record of kind "null_class"
    And a malformed failure record of kind "null_code"
    And a malformed failure record of kind "array"
    And a malformed failure record of kind "null"
    And a malformed failure record of kind "trailing_json"
    And a malformed failure record of kind "invalid_utf8"
    And a malformed failure record of kind "invalid_utf8_ignored_message"
    And a malformed failure record of kind "numeric_string_code"
    And a malformed failure record of kind "float_code"
    And a malformed failure record of kind "negative_code"
    And a malformed failure record of kind "oversized_code"
    When the exit diagnostic rule is checked in "deny" mode
    Then the exit diagnostic report has 15 "json_diagnostic_invalid" findings

  Scenario: A missing process status is uncheckable
    Given a command declaring the complete exit-code taxonomy for diagnostics
    And the observed process status is missing
    And a valid failure record for class "tool_failure" and code 5
    When the exit diagnostic rule is checked in "deny" mode
    Then exactly one exit-diagnostic "json_diagnostic_uncheckable" finding has severity "deny"

  Scenario: A zero process status is uncheckable
    Given a command declaring the complete exit-code taxonomy for diagnostics
    And the observed process status is 0
    And a valid failure record for class "tool_failure" and code 5
    When the exit diagnostic rule is checked in "deny" mode
    Then exactly one exit-diagnostic "json_diagnostic_uncheckable" finding has severity "deny"

  Scenario: An out-of-range process status is uncheckable
    Given a command declaring the complete exit-code taxonomy for diagnostics
    And the observed process status is 261
    And a valid failure record for class "tool_failure" and code 5
    When the exit diagnostic rule is checked in "deny" mode
    Then exactly one exit-diagnostic "json_diagnostic_uncheckable" finding has severity "deny"

  Scenario: Zero records are uncheckable
    Given a command declaring the complete exit-code taxonomy for diagnostics
    And the observed process status is 5
    And no failure records are supplied
    When the exit diagnostic rule is checked in "deny" mode
    Then exactly one exit-diagnostic "json_diagnostic_uncheckable" finding has severity "deny"

  Scenario: A command without a taxonomy is uncheckable
    Given a command with no exit-code taxonomy for diagnostics
    And the observed process status is 5
    And a valid failure record for class "tool_failure" and code 5
    When the exit diagnostic rule is checked in "deny" mode
    Then exactly one exit-diagnostic "json_diagnostic_uncheckable" finding has severity "deny"

  Scenario: Off mode skips malformed input
    Given a command declaring the complete exit-code taxonomy for diagnostics
    And the observed process status is missing
    And a malformed failure record of kind "invalid_utf8"
    When the exit diagnostic rule is checked in "off" mode
    Then the exit diagnostic report has no findings

  Scenario: A secret sentinel never reaches serialized findings
    Given a command declaring the complete exit-code taxonomy for diagnostics
    And the observed process status is 5
    And a failure record carrying the secret sentinel
    When the exit diagnostic rule is checked in "deny" mode
    Then the serialized exit diagnostic report does not contain the secret sentinel

  Scenario: A localized message leaves the verdict unchanged
    Given a command declaring the complete exit-code taxonomy for diagnostics
    And the observed process status is 5
    And a valid failure record for class "usage" and code 5 with a localized message
    When the exit diagnostic rule is checked in "deny" mode
    Then exactly one exit-diagnostic "json_diagnostic_mismatch" finding has severity "deny"
