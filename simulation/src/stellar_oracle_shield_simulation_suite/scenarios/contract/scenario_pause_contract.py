import time
from stellar_oracle_shield_simulation_suite.simulator import (
    Simulator,
    Admin,
    DEFAULT_BASE,
    DEFAULT_QUOTE,
    expect_contract_error,
    expect_needs_more_signatures,
)

from stellar_oracle_shield_client.bindings import (
    ContractStatusKind,
    GovernanceParameters,
)


def run(simulator: Simulator):
    """Check if the contract can be paused and stop set_score/get_score"""
    operator = simulator.get_operator("main_operator")
    user = simulator.get_user()
    admin = simulator.get_admin()
    warden = simulator.get_warden()

    operator.set_score(DEFAULT_BASE, DEFAULT_QUOTE, 0)
    score = user.get_score(DEFAULT_BASE, DEFAULT_QUOTE)
    assert score == 0, score

    contract_status = warden.contract_status()
    assert contract_status.kind == ContractStatusKind.Active

    warden.pause()
    contract_status = warden.contract_status()
    assert contract_status.kind == ContractStatusKind.Paused

    with expect_contract_error() as contract_error_returned:
        operator.set_score(DEFAULT_BASE, DEFAULT_QUOTE, 10)

    assert contract_error_returned

    with expect_contract_error() as contract_error_returned:
        score = user.get_score(DEFAULT_BASE, DEFAULT_QUOTE)

    assert contract_error_returned

    # reactivate
    id = admin.schedule_activation()
    admin.execute_scheduled_action(id)
    contract_status = warden.contract_status()
    assert contract_status.kind == ContractStatusKind.Active

    operator.set_score(DEFAULT_BASE, DEFAULT_QUOTE, 10)
    score = user.get_score(DEFAULT_BASE, DEFAULT_QUOTE)
    assert score == 10, score

    # reset warden -> fallback to admin
    id = admin.schedule_set_governance_params(
        GovernanceParameters(
            timelock_delay_seconds=0,
            execution_window_seconds=3600,
            manager=None,
            warden=None,
        )
    )
    admin.execute_scheduled_action(id)

    with expect_needs_more_signatures() as error_returned:
        warden.pause()
    assert error_returned.error

    admin.pause()

    contract_status = admin.contract_status()
    assert contract_status.kind == ContractStatusKind.Paused

    id = admin.schedule_activation()
    admin.execute_scheduled_action(id)
    assert admin.contract_status().kind == ContractStatusKind.Active
