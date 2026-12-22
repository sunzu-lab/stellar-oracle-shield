import time
from stellar_oracle_shield_simulation_suite.simulator import (
    Simulator,
    Admin,
    Warden,
    Operator,
    DEFAULT_BASE,
    DEFAULT_QUOTE,
    expect_contract_error,
    expect_needs_more_signatures,
)

from stellar_oracle_shield_client.bindings import (
    DiffAction,
    DiffActionKind,
    Error as OracleShieldError,
)

SENTINEL_WASM = bytes.fromhex(
    "0061736d01000000010b0260027e7e017e6000017e0207010176016700000302010105030100100611027f01418080c0000b7f00418080c0000b071803066d656d6f727902000776657273696f6e0001015f03010a50014e02017f017e230041206b2200240020004284808080f00037031820004284808080f00037031020004284808080f000370308200041086aad4220864204844284808080301000200041206a24000b001e11636f6e7472616374656e766d6574617630000000000000001c000000000093010e636f6e74726163746d65746176300000000000000005727376657200000000000006312e39372e3100000000000000000008727373646b7665720000002f32382e302e302334386435303637313266393634303934643134313736653266306230326166636431303534353637000000000000000012727373646b5f737065635f7368616b696e670000000000013200000000530e636f6e74726163746d65746176300000000000000006636c6976657200000000002f33302e302e31236632613762373431373563333435383566336233306131616266343261326434316362636333393000003f0e636f6e747261637473706563763000000000000000000000000776657273696f6e000000000000000001000003ed00000003000000040000000400000004"
)


def run(simulator: Simulator):
    """Check the manager role authorisations"""
    manager = simulator.get_manager()
    user = simulator.get_manager()
    admin = simulator.get_admin()

    # manager can ...
    # ... set parameters
    operator_1 = simulator.get_operator("operator_1")
    manager.add_operator(operator_1)
    manager.set_max_staleness(300)
    manager.set_max_deviation(3)
    manager.set_quorum(1)

    # ... cancel set parameters
    id = manager.schedule_set_max_staleness(400)
    manager.cancel_scheduled_action(id)

    # manager cannot act as admin to ...
    manager_as_admin = Admin.from_account(manager)
    # ... upgrade
    wasm_hash = simulator.upload_contract(SENTINEL_WASM)
    with expect_needs_more_signatures() as error_returned:
        manager_as_admin.schedule_upgrade(wasm_hash)
    assert error_returned.error

    # ... set manager
    with expect_needs_more_signatures() as error_returned:
        diff_action = DiffAction(DiffActionKind.SetManager, set_manager=user.public_key)
        manager_as_admin.schedule_diff_action(diff_action)
    assert error_returned.error

    # ... change timelock
    with expect_needs_more_signatures() as error_returned:
        diff_action = DiffAction(
            DiffActionKind.SetTimeLockDelaySeconds, set_time_lock_delay_seconds=1
        )
        manager_as_admin.schedule_diff_action(diff_action)
    assert error_returned.error

    # ... cancel admin scheduled action
    id = admin.schedule_upgrade(wasm_hash)
    with expect_contract_error() as contract_error_returned:
        manager_as_admin.cancel_scheduled_action(id)
    assert (
        contract_error_returned.error == OracleShieldError.Unauthorized
    ), contract_error_returned.error

    admin.cancel_scheduled_action(id)

    # ... but admin can still cancel manager ones
    id = manager.schedule_set_max_staleness(400)
    admin.cancel_scheduled_action(id)

    # manager cannot act as operator to ...
    # ... set score
    manager_as_operator = Operator("manager_operator", manager.account, manager.client)
    with expect_contract_error() as contract_error_returned:
        manager_as_operator.set_score(DEFAULT_BASE, DEFAULT_QUOTE, 0)
    assert (
        contract_error_returned.error == OracleShieldError.Unauthorized
    ), contract_error_returned.error

    # manager cannot act as warden to ...
    # ... pause
    manager_as_warden = Warden.from_account(manager)
    with expect_needs_more_signatures() as error_returned:
        manager_as_warden.pause()
    assert error_returned.error
