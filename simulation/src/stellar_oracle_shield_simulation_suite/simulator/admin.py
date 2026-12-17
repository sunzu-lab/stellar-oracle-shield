from __future__ import annotations

from stellar_sdk import Address, Keypair, MuxedAccount, xdr
from stellar_oracle_shield_client.bindings import (
    Client as OracleShieldClient,
    Action,
    ActionKind,
    ActionType,
    ActionTypeKind,
    DiffAction,
    DiffActionKind,
    GovernanceParameters,
    Parameters,
)

from .client import ClientAccount
from .operator import Operator

import time


class Admin(ClientAccount):
    """simulate actions done by Admin role"""

    def schedule_action(self, action: Action):
        self.client.schedule_action(
            action,
            self.public_key,
            self.account,
        ).sign_and_submit()

    def schedule_diff_action(self, diff_action: DiffAction):
        self.client.schedule_diff_action(
            diff_action,
            self.public_key,
            self.account,
        ).sign_and_submit()

    def execute_scheduled_action(self, action_type: ActionType):
        self.client.execute_scheduled_action(
            action_type,
            self.public_key,
            self.account,
        ).sign_and_submit()

    def cancel_scheduled_action(self, action_type: ActionType):
        self.client.cancel_scheduled_action(
            action_type,
            self.public_key,
            self.account,
        ).sign_and_submit()

    def add_operator(self, ope: Operator | Keypair):
        """add authorized operator"""
        operator: Address | str = ope.public_key
        diff_action = DiffAction(DiffActionKind.AddOperator, add_operator=operator)
        self.schedule_diff_action(diff_action)
        self.execute_scheduled_action(ActionType(ActionTypeKind.SetParameters))

    def remove_operator(self, ope: Operator):
        """remove authorized operator"""
        operator: Address | str = ope.public_key
        diff_action = DiffAction(
            DiffActionKind.RemoveOperator, remove_operator=operator
        )
        self.schedule_diff_action(diff_action)
        self.execute_scheduled_action(ActionType(ActionTypeKind.SetParameters))

    def schedule_set_max_staleness(self, max_staleness: int):
        """schedule set max staleness for all pairs score
        `max_staleness` - seconds"""
        diff_action = DiffAction(
            DiffActionKind.SetMaxStaleness, set_max_staleness=max_staleness
        )
        self.schedule_diff_action(diff_action)

    def set_max_staleness(self, max_staleness: int):
        """set max staleness for all pairs score
        `max_staleness` - seconds"""
        self.schedule_set_max_staleness(max_staleness)
        self.execute_scheduled_action(ActionType(ActionTypeKind.SetParameters))

    def schedule_set_max_deviation(self, max_deviation: int):
        """schedule set maximum deviation from the median for a fresh score to be considered agreeing"""
        diff_action = DiffAction(
            DiffActionKind.SetMaxDeviation, set_max_deviation=max_deviation
        )
        self.schedule_diff_action(diff_action)

    def set_max_deviation(self, max_deviation: int):
        """set maximum deviation from the median for a fresh score to be considered agreeing"""
        self.schedule_set_max_deviation(max_deviation)
        self.execute_scheduled_action(ActionType(ActionTypeKind.SetParameters))

    def schedule_set_quorum(self, quorum: int):
        """shedule minimum number of fresh scores agreeing with the median score. Defaults to one.
        Zero disables the quorum constraint but still requires a fresh score."""
        diff_action = DiffAction(DiffActionKind.SetQuorum, set_quorum=quorum)
        self.schedule_diff_action(diff_action)

    def set_quorum(self, quorum: int):
        """set minimum number of fresh scores agreeing with the median score. Defaults to one.
        Zero disables the quorum constraint but still requires a fresh score."""
        self.schedule_set_quorum(quorum)
        self.execute_scheduled_action(ActionType(ActionTypeKind.SetParameters))

    def cancel_set_parameters(self):
        self.cancel_scheduled_action(ActionType(ActionTypeKind.SetParameters))

    def transfer_admin(self, other_admin: Admin):
        """hand over administration privileges
        current administrator will kill administration privileges
        until new_admin has accepted them"""
        new_admin: Address | str = other_admin.public_key
        action = Action(ActionKind.AdminTransfer, admin_transfer=new_admin)
        self.schedule_action(action)

    def accept_admin(self):
        """accept administration privileges"""
        self.execute_scheduled_action(ActionType(ActionTypeKind.AdminTransfer))

    def schedule_set_governance_params(
        self, governance_parameters: GovernanceParameters
    ):
        action = Action(
            ActionKind.SetGovernanceParameters,
            set_governance_parameters=governance_parameters,
        )
        self.schedule_action(action)

    def execute_set_governance_params(self):
        self.execute_scheduled_action(
            ActionType(ActionTypeKind.SetGovernanceParameters)
        )

    def schedule_upgrade(
        self,
        new_wasm_hash: bytes,
    ):
        action = Action(ActionKind.Upgrade, upgrade=new_wasm_hash)
        self.schedule_action(action)

    def execute_upgrade(
        self,
    ):
        self.execute_scheduled_action(ActionType(ActionTypeKind.Upgrade))

    def activate_timelock(self) -> float:
        governance_params = self.client.get_governance_params(self.public_key).result()

        if isinstance(governance_params, xdr.SCVal):
            raise TypeError("Raw value returned")

        governance_params.timelock_delay_seconds = 5

        self.schedule_set_governance_params(governance_params)
        self.execute_set_governance_params()

        return governance_params.timelock_delay_seconds

    def deactivate_timelock(self):
        governance_params = self.client.get_governance_params(self.public_key).result()

        if isinstance(governance_params, xdr.SCVal):
            raise TypeError("Raw value returned")

        timelock_delay_seconds = governance_params.timelock_delay_seconds
        governance_params.timelock_delay_seconds = 0

        self.schedule_set_governance_params(governance_params)
        time.sleep(timelock_delay_seconds)
        self.execute_set_governance_params()

    @property
    def public_key(self) -> str:
        """operator public key"""
        return self.account.public_key
