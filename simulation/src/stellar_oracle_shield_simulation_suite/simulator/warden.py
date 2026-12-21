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


class Warden(ClientAccount):
    """simulate actions done by Warden role"""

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

    @property
    def public_key(self) -> str:
        """operator public key"""
        return self.account.public_key
