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


class Manager(ClientAccount):
    """simulate actions done by Manager role"""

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

    def add_operator(self, ope: Operator | Keypair):
        """add authorized operator"""
        operator: Address | str = ope.public_key
        diff_action = DiffAction(DiffActionKind.AddOperator, add_operator=operator)
        id = self.schedule_diff_action(diff_action)
        self.execute_scheduled_action(id)

    def remove_operator(self, ope: Operator):
        """remove authorized operator"""
        operator: Address | str = ope.public_key
        diff_action = DiffAction(
            DiffActionKind.RemoveOperator, remove_operator=operator
        )
        id = self.schedule_diff_action(diff_action)
        self.execute_scheduled_action(id)

    def schedule_set_max_staleness(
        self, max_staleness: int, signers: Optional[list[Keypair]] = None
    ) -> int:
        """schedule set max staleness for all pairs score
        `max_staleness` - seconds"""
        diff_action = DiffAction(
            DiffActionKind.SetMaxStaleness, set_max_staleness=max_staleness
        )
        return self.schedule_diff_action(diff_action, signers)

    def set_max_staleness(self, max_staleness: int):
        """set max staleness for all pairs score
        `max_staleness` - seconds"""
        id = self.schedule_set_max_staleness(max_staleness)
        self.execute_scheduled_action(id)

    def schedule_set_max_deviation(self, max_deviation: int) -> int:
        """schedule set maximum deviation from the median for a fresh score to be considered agreeing"""
        diff_action = DiffAction(
            DiffActionKind.SetMaxDeviation, set_max_deviation=max_deviation
        )
        return self.schedule_diff_action(diff_action)

    def set_max_deviation(self, max_deviation: int):
        """set maximum deviation from the median for a fresh score to be considered agreeing"""
        id = self.schedule_set_max_deviation(max_deviation)
        self.execute_scheduled_action(id)

    def schedule_set_quorum(self, quorum: int) -> int:
        """shedule minimum number of fresh scores agreeing with the median score. Defaults to one.
        Zero disables the quorum constraint but still requires a fresh score.
        can add more signers to the transaction
        """
        diff_action = DiffAction(DiffActionKind.SetQuorum, set_quorum=quorum)
        return self.schedule_diff_action(diff_action)

    def set_quorum(self, quorum: int):
        """set minimum number of fresh scores agreeing with the median score. Defaults to one.
        Zero disables the quorum constraint but still requires a fresh score."""
        id = self.schedule_set_quorum(quorum)
        self.execute_scheduled_action(id)

    @property
    def public_key(self) -> str:
        """operator public key"""
        return self.account.public_key
