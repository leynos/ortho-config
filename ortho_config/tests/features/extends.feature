Feature: Configuration inheritance
  Scenario: load config from base file
    Given a configuration file extending a base file
    When the extended configuration is loaded
    Then the effective rules are "base","child"

  Scenario: cyclic inheritance error
    Given a configuration file with cyclic inheritance
    When the cyclic configuration is loaded
    Then an error occurs

  Scenario: missing base file error
    Given a configuration file extending a missing base file
    When the configuration with missing base is loaded
    Then an error occurs

  Scenario: non-string extends value error
    Given a configuration file with a non-string extends value
    When the non-string extends configuration is loaded
    Then an error occurs

  Scenario: multi-level inheritance
    Given a configuration file extending a parent file that extends a grandparent file
    When the multi-level configuration is loaded
    Then the inherited rules are "grandparent","parent","child"

  Scenario: replacement strategy on annotated fields
    Given a configuration file extending a base file with replace strategy on rules
    When the replace-strategy configuration is loaded
    Then the effective rules are "child"

  Scenario: chain at the depth limit loads
    Given a configuration file extending a chain at the depth limit
    When the depth-limited configuration is loaded
    Then the inherited rule count is 64
    And the first inherited rule is "link-0"
    And the last inherited rule is "link-63"

  Scenario: chain beyond the depth limit is rejected
    Given a configuration file extending a chain beyond the depth limit
    When the over-deep configuration is loaded
    Then a depth-limit error occurs

  Scenario: a long acyclic chain loads in order
    Given a configuration file extending a long acyclic chain
    When the long-chain configuration is loaded
    Then the inherited rule count is 32
    And the first inherited rule is "link-0"
    And the last inherited rule is "link-31"

  Scenario: cycle near the depth limit is still detected
    Given a configuration file with a cycle near the depth limit
    When the near-limit cycle configuration is loaded
    Then a cyclic extends error occurs
