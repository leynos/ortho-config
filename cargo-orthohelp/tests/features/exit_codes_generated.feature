Feature: Exit-code coverage over generated agent context

  Scenario: The nested fixture leaves exactly its grant-access class uncovered
    When I run cargo-orthohelp with format agent-context for the nested fixture
    And the generated context is checked by the exit-code coverage rule in "deny" mode
    Then the generated exit-code report reports exactly the missing classes "partial_grant"

  Scenario: The generated context yields the same findings in warn mode
    When I run cargo-orthohelp with format agent-context for the nested fixture
    And the generated context is checked by the exit-code coverage rule in "warn" mode
    Then every generated exit-code finding has severity "warn"

  Scenario: Off mode suppresses the generated context findings
    When I run cargo-orthohelp with format agent-context for the nested fixture
    And the generated context is checked by the exit-code coverage rule in "off" mode
    Then the generated exit-code report has no findings
