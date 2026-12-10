import pytest
from stellar_oracle_shield_simulation_suite.simulator import (
    Simulator,
    Admin,
    expect_needs_more_signatures,
)
from stellar_sdk.contract.exceptions import SendTransactionFailedError

from stellar_sdk import Keypair

from stellar_oracle_shield_client.bindings import (
    Error as OracleShieldError,
)


def run(simulator: Simulator):
    """Check if contract is working with a multisig admin account."""
    user = simulator.get_user()
    _ = simulator.get_operator("operator_2")

    signer_b = simulator.create_funded_account()
    signer_c = simulator.create_funded_account()

    simulator.add_signer_to_admin(
        signers=[signer_b, signer_c],
        threshold=2,
    )

    admin = simulator.get_admin()

    with pytest.raises(SendTransactionFailedError) as error_returned:
        admin.schedule_set_quorum(1, [signer_b])

    signer_hacked = simulator.create_funded_account()
    with pytest.raises(SendTransactionFailedError) as error_returned:
        admin.schedule_set_quorum(1, [signer_b, signer_hacked])

    id = admin.schedule_set_quorum(1, [signer_b, signer_c])
    admin.execute_scheduled_action(id, [signer_b, signer_c])
