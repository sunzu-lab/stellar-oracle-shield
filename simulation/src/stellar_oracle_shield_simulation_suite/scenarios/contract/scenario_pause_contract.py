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
    admin = simulator.admin_account

    admin = simulator.get_admin()

    operator.set_score(DEFAULT_BASE, DEFAULT_QUOTE, 0)
    score = user.get_score(DEFAULT_BASE, DEFAULT_QUOTE)
    assert score == 0, score

    contract_status = admin.contract_status()
    assert contract_status.kind == ContractStatusKind.Active

    admin.stop_contract()
    contract_status = admin.contract_status()
    assert contract_status.kind == ContractStatusKind.Paused

    with expect_contract_error() as contract_error_returned:
        operator.set_score(DEFAULT_BASE, DEFAULT_QUOTE, 10)

    assert contract_error_returned

    with expect_contract_error() as contract_error_returned:
        score = user.get_score(DEFAULT_BASE, DEFAULT_QUOTE)

    assert contract_error_returned

    timelock_delay_seconds = admin.activate_timelock()

    admin.schedule_activation()

    time.sleep(timelock_delay_seconds)
    admin.execute_activation()
    contract_status = admin.contract_status()
    assert contract_status.kind == ContractStatusKind.Active

    operator.set_score(DEFAULT_BASE, DEFAULT_QUOTE, 10)
    score = user.get_score(DEFAULT_BASE, DEFAULT_QUOTE)
    assert score == 10, score

    warden = simulator.create_funded_account()
    admin.schedule_set_governance_params(
        GovernanceParameters(
            **{
                "timelock_delay_seconds": 0,
                "execution_window_seconds": 3600,
                "warden": warden.public_key,
            }
        )
    )
    time.sleep(timelock_delay_seconds)
    admin.execute_set_governance_params()

    with expect_needs_more_signatures() as error_returned:
        admin.stop_contract()
    assert error_returned.error

    warden_client = Admin(warden, simulator.get_contract_client())
    warden_client.stop_contract()

    contract_status = admin.contract_status()
    assert contract_status.kind == ContractStatusKind.Paused

    admin.schedule_activation()
    admin.execute_activation()
    assert admin.contract_status().kind == ContractStatusKind.Active
