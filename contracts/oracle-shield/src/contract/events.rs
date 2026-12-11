use {
    soroban_sdk::{Address, BytesN, contractevent},
    stellar_oracle_shield_client::{
        Action, ContractStatus, GovernanceParameters, Parameters, Status, TimeLockedAction,
    },
};

#[contractevent(data_format = "single-value")]
pub struct ScoreChange {
    #[topic]
    pub base: Address,
    #[topic]
    pub quote: Address,
    pub score: u32,
}

#[contractevent(data_format = "single-value")]
pub struct StatusChange {
    #[topic]
    pub base: Address,
    #[topic]
    pub quote: Address,
    pub status: Status,
}

#[contractevent(data_format = "single-value")]
pub struct ActionScheduled {
    pub time_locked_action: TimeLockedAction,
}

#[contractevent(data_format = "single-value")]
pub struct ActionCancelled {
    pub action: Action,
}

#[contractevent(data_format = "single-value")]
pub struct ParametersChange {
    pub parameters: Parameters,
}

#[contractevent(data_format = "single-value")]
pub struct GovernanceParamsChange {
    pub parameters: GovernanceParameters,
}

#[contractevent(data_format = "single-value")]
pub struct Upgraded {
    pub wasm_hash: BytesN<32>,
}

#[contractevent(data_format = "single-value")]
pub struct AdminTransfered {
    pub admin: Address,
}

#[contractevent(data_format = "single-value")]
pub struct ContractStatusChanged {
    pub contract_status: ContractStatus,
}

#[contractevent(data_format = "single-value")]
pub struct ActivationContractCancelled {}

#[contractevent(data_format = "single-value")]
pub struct ActivationContractInitiated {}
