from .config import Config
from .simulator import Simulator
from .helpers import derive_contract_id

from stellar_sdk import Keypair

import hashlib


def deterministic_keypair(name: str) -> Keypair:
    seed = hashlib.sha256(f"local-tests:{name}".encode()).digest()
    return Keypair.from_raw_ed25519_seed(seed)


class DeterministicSimulator(Simulator):
    """A simulator with deterministic contract_id"""

    def __init__(self, config: Config):
        super().__init__(config)

        # ensure disclosed private key account won't be used outside standalone network
        if config.node.network_passphrase != "Standalone Network ; February 2017":
            raise ValueError("Refusing to run outside Standalone Network")

        # fixed deployer and fixed salt will lead to deterministic contract address
        self.admin_account = super().create_funded_account(
            keypair=deterministic_keypair("deployer")
        )
        self.manager_account = super().create_funded_account(
            keypair=deterministic_keypair("manager")
        )
        self.warden_account = super().create_funded_account(
            keypair=deterministic_keypair("warden")
        )
        self.deployment_salt = bytes.fromhex("01" * 32)

        target_contract_id = derive_contract_id(
            self.admin_account.public_key,
            self.deployment_salt,
            self.config.node.network_passphrase,
        )
        print(f"deterministic contract_id: {target_contract_id}")
