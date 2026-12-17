use {
    crate::{governance_parameters::GovernanceParameters, parameters::Parameters},
    soroban_sdk::{Address, BytesN, Map, contracttype},
};

/// oracle shield schedulable action type
/// at most one pending action allowed by type
#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActionType {
    SetParameters,
    SetGovernanceParameters,
    Upgrade,
    AdminTransfer,
}

/// oracle shield schedulable actions
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Action {
    /// modify parameters
    ///
    /// restricted to admin
    SetParameters(Parameters),
    /// modify governance parameters
    ///
    /// restricted to admin
    SetGovernanceParameters(GovernanceParameters),
    /// upgrade contract wasm
    ///
    /// restricted to admin
    Upgrade(BytesN<32>),
    /// hand over administration privileges
    /// current administrator will keep administration privileges
    /// until new_admin has accepted them (execute)
    ///
    /// restricted to admin
    AdminTransfer(Address),
}

impl Action {
    pub fn get_type(&self) -> ActionType {
        match self {
            Self::SetParameters(_) => ActionType::SetParameters,
            Self::SetGovernanceParameters(_) => ActionType::SetGovernanceParameters,
            Self::Upgrade(_) => ActionType::Upgrade,
            Self::AdminTransfer(_) => ActionType::AdminTransfer,
        }
    }
}

/// oracle shield scheduled actions
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TimeLockedAction {
    pub action: Action,
    pub valid_after: u64,
    pub valid_until: u64,
}

/// oracle shield schedulable diff actions
/// those diff action will be converted into complete Action by the contract
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DiffAction {
    /// parameters - set max staleness
    ///
    /// restricted to admin
    SetMaxStaleness(u64),
    /// parameters - set max deviation
    ///
    /// restricted to admin
    SetMaxDeviation(u32),
    /// parameters - set quorum
    ///
    /// restricted to admin
    SetQuorum(u32),
    /// parameters - add operator
    ///
    /// restricted to admin
    AddOperator(Address),
    /// parameters - remove operator
    ///
    /// restricted to admin
    RemoveOperator(Address),
    /// parameters - set operators
    ///
    /// restricted to admin
    SetOperators(Map<Address, ()>),
    /// governance parameters - set timelock delay in seconds
    ///
    /// restricted to admin
    SetTimeLockDelaySeconds(u64),
    /// governance parameters - set execution_window_seconds
    ///
    /// restricted to admin
    SetExecutionWindowSeconds(u64),
}
