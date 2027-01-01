Feature: Select a level for one policy rule
  Scenario: Promote a redundant exception
    Given a warn package with one redundant exception set to deny
    When the configuration check runs
    Then the report contains one denial and the process succeeds

  Scenario: Enforce the reported denial
    Given a warn package with one redundant exception set to deny
    When the configuration check runs with mode deny
    Then the report is written before exit 1

  Scenario: A typo cannot disable enforcement
    Given an off package with an unknown rule identifier
    When the configuration check runs
    Then metadata parsing fails without a report

  Scenario: Keep a sibling finding
    Given an interactive delete command without a bypass
    When only the destructive bypass rule is off in deny mode
    Then the prompt bypass denial remains
