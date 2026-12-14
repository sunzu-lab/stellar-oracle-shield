import black
from stellar_contract_bindings.python import generate_binding
from stellar_contract_bindings.utils import get_specs_by_wasm_file

from stellar_sdk import xdr

from pathlib import Path
from copy import deepcopy
from types import SimpleNamespace

import yaml

from pydantic import BaseModel, ConfigDict

DEFAULT_CONFIG_PATH = "config.yaml"
DEFAULT_OUTPUT_DIR = Path("src/stellar_oracle_shield_client/bindings.py")


class ContractConfig(BaseModel):
    model_config = ConfigDict(
        from_attributes=False,
    )

    """wasm of the contract to test"""
    wasm_path: Path


class Config(BaseModel):
    model_config = ConfigDict(
        from_attributes=False,
    )

    """contract configuration"""
    contract: ContractConfig


def generate_bindings():
    path = Path(DEFAULT_CONFIG_PATH).resolve()
    with path.open(encoding="utf-8") as file:
        data = yaml.safe_load(file)
        config = Config.model_validate(data.get("simulator") or {})

    specs = get_specs_by_wasm_file(str(config.contract.wasm_path))

    # workaround stellar_contract_bindings 0.6.0 not supporting protocol 30 and its breaking changes on event:
    # add a backward compatibility layer
    # to be removed once stellar_contract_bindings natively supports protocol 30
    specs = deepcopy(list(specs))

    for spec in specs:
        if spec.kind != xdr.SCSpecEntryKind.SC_SPEC_ENTRY_EVENT_V0:
            continue

        event = spec.event_v0

        if isinstance(event.name, bytes):
            event.name = SimpleNamespace(sc_symbol=event.name)
    # ----

    generated = generate_binding(specs, client_type="both")
    formatted = black.format_str(generated, mode=black.Mode())

    DEFAULT_OUTPUT_DIR.parent.mkdir(parents=True, exist_ok=True)
    DEFAULT_OUTPUT_DIR.write_text(formatted, encoding="utf-8")

    print(f"bindings generated at {DEFAULT_OUTPUT_DIR}")
