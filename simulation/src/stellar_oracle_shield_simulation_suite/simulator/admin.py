from __future__ import annotations

from stellar_sdk import Address, Keypair, MuxedAccount, xdr
from stellar_sdk.contract.exceptions import TransactionFailedError
from stellar_oracle_shield_client.bindings import (
    Client as OracleShieldClient,
    Action,
    ActionKind,
    DiffAction,
    DiffActionKind,
    GovernanceParameters,
    Parameters,
)

from .client import ClientAccount
from .operator import Operator

from typing import Optional

import time


class Admin(ClientAccount):
    """simulate actions done by Admin role"""

    def schedule_action(
        self, action: Action, signers: Optional[list[Keypair]] = None
    ) -> int:
        transaction = self.client.schedule_action(
            action,
            self.public_key,
            self.account,
        )

        id = self.sign_and_submit(transaction, signers)

        if isinstance(id, xdr.SCVal):
            raise TypeError("Raw value returned")

        return id

    def schedule_diff_action(
        self, diff_action: DiffAction, signers: Optional[list[Keypair]] = None
    ) -> int:
        transaction = self.client.schedule_diff_action(
            diff_action,
            self.public_key,
            self.account,
        )

        id = self.sign_and_submit(transaction, signers)

        if isinstance(id, xdr.SCVal):
            raise TypeError("Raw value returned")

        return id

    def sign_and_submit(self, transaction, signers: Optional[list[Keypair]] = None):
        """Sign a prepared transaction with the configured signers."""

        if signers is None:
            transaction.sign()
        else:
            for signer in signers:
                transaction.built_transaction.sign(signer)

        return transaction.submit()

        if isinstance(id, xdr.SCVal):
            raise TypeError("Raw value returned")

        return id

    def execute_scheduled_action(
        self, id: int, signers: Optional[list[Keypair]] = None
    ):
        transaction = self.client.execute_scheduled_action(
            id,
            self.public_key,
            self.account,
        )
        self.sign_and_submit(transaction, signers)

    def cancel_scheduled_action(self, id: int, signers: Optional[list[Keypair]] = None):
        transaction = self.client.cancel_scheduled_action(
            self.public_key,
            id,
            self.public_key,
            self.account,
        )
        self.sign_and_submit(transaction, signers)

    def transfer_admin(self, other_admin: Admin) -> int:
        """hand over administration privileges
        current administrator will kill administration privileges
        until new_admin has accepted them"""
        new_admin: Address | str = other_admin.public_key
        action = Action(ActionKind.AdminTransfer, admin_transfer=new_admin)
        return self.schedule_action(action)

    def schedule_set_governance_params(
        self, governance_parameters: GovernanceParameters
    ) -> int:
        action = Action(
            ActionKind.SetGovernanceParameters,
            set_governance_parameters=governance_parameters,
        )
        return self.schedule_action(action)

    def contract_status(self):
        return self.client.contract_status(
            self.public_key,
            self.account,
        ).result()

    def pause(self):
        self.client.pause(
            self.public_key,
            self.account,
        ).sign_and_submit()

    def schedule_activation(self, signers: Optional[list[Keypair]] = None) -> int:
        action = Action(
            ActionKind.Activate,
        )
        return self.schedule_action(action, signers)

    def schedule_upgrade(
        self,
        new_wasm_hash: bytes,
    ) -> int:
        action = Action(ActionKind.Upgrade, upgrade=new_wasm_hash)
        return self.schedule_action(action)

    def activate_timelock(self) -> float:
        governance_params = self.client.get_governance_params(self.public_key).result()

        if isinstance(governance_params, xdr.SCVal):
            raise TypeError("Raw value returned")

        governance_params.timelock_delay_seconds = 5

        id = self.schedule_set_governance_params(governance_params)
        self.execute_scheduled_action(id)

        return governance_params.timelock_delay_seconds

    def deactivate_timelock(self):
        governance_params = self.client.get_governance_params(self.public_key).result()

        if isinstance(governance_params, xdr.SCVal):
            raise TypeError("Raw value returned")

        timelock_delay_seconds = governance_params.timelock_delay_seconds
        governance_params.timelock_delay_seconds = 0

        id = self.schedule_set_governance_params(governance_params)
        time.sleep(timelock_delay_seconds)
        self.execute_scheduled_action(id)

    @property
    def public_key(self) -> str:
        """operator public key"""
        return self.account.public_key
