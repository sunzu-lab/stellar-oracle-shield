from stellar_oracle_shield_simulation_suite.simulator import (
    Simulator,
    expect_needs_more_signatures,
    expect_contract_error,
)

from stellar_oracle_shield_client.bindings import (
    Error as OracleShieldError,
)

import time


def run(simulator: Simulator):
    """Test admin priviledge handover procedure"""
    admin = simulator.get_admin()
    new_admin = simulator.new_admin()

    timelock_delay_seconds = admin.activate_timelock()

    id = admin.schedule_activation()
    admin.cancel_scheduled_action(id)
    with expect_needs_more_signatures() as error_returned:
        new_admin.schedule_activation()
    assert error_returned.error

    id = admin.transfer_admin(new_admin)
    # no change during timelock period
    # new admin not yet admin
    # admin still admin
    with expect_contract_error() as contract_error_returned:
        new_admin.cancel_scheduled_action(id)
    assert (
        contract_error_returned.error == OracleShieldError.Unauthorized
    ), contract_error_returned.error
    admin.cancel_scheduled_action(id)

    id = admin.transfer_admin(new_admin)
    with expect_contract_error() as contract_error_returned:
        new_admin.execute_scheduled_action(id)
    assert (
        contract_error_returned.error == OracleShieldError.TimeLocked
    ), contract_error_returned.error

    time.sleep(timelock_delay_seconds)

    with expect_contract_error() as contract_error_returned:
        new_admin.execute_scheduled_action(id)
    assert contract_error_returned.error == None, error_returned.error

    # switched
    id = new_admin.schedule_activation()
    new_admin.cancel_scheduled_action(id)
    with expect_needs_more_signatures() as error_returned:
        admin.schedule_activation()
    assert error_returned.error
