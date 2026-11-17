use super::*;

#[test]
fn test_required_ttl() {
    let mut governance_parameters = GovernanceParameters::default();

    assert_eq!(governance_parameters.required_ttl(), 172800);

    governance_parameters.timelock_delay_seconds = 5;
    governance_parameters.execution_window_seconds = 5;
    assert_eq!(governance_parameters.required_ttl(), 5);
}
