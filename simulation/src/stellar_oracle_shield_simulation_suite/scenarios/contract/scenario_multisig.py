import pytest
from stellar_oracle_shield_simulation_suite.simulator import (
    Simulator,
    Admin,
    DEFAULT_BASE,
    DEFAULT_QUOTE,
    expect_contract_error,
)
from stellar_sdk.contract.exceptions import SendTransactionFailedError


from stellar_sdk import Keypair

from stellar_oracle_shield_client.bindings import (
    Error as OracleShieldError,
    StatusKind as OracleShieldStatusKind,
)


def run(simulator: Simulator):
    """Check scores are dismissed when the operator quorum is not reached."""
    user = simulator.get_user()
    operator_1 = simulator.get_operator("operator_1")
    operator_2 = simulator.get_operator("operator_2")
    operator_3 = simulator.get_operator("operator_3")
    admin = simulator.admin_account

    signer_b = simulator.create_funded_account()
    signer_c = simulator.create_funded_account()

    multisig_admin = simulator.create_multisig_account(
        admin=admin,
        signers=[signer_b, signer_c],
        threshold=2,
    )
    contract_client = simulator.get_contract_client()
    admin = Admin(multisig_admin, contract_client)
    simulator.set_admin(admin)

    admin = simulator.get_admin()

    with pytest.raises(SendTransactionFailedError) as error_returned:
        admin.set_quorum_multisig(2, [signer_b])

    # admin.set_quorum_multisig(2, [admin.public_key, signer_c])
    admin.set_quorum_multisig(2, [signer_b, signer_c])
