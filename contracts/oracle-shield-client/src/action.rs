use {
    crate::{governance_parameters::GovernanceParameters, parameters::Parameters},
    soroban_sdk::{Address, BytesN, Map, contracttype},
};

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
    /// contract reactivation
    ///
    /// restricted to admin
    Activate,
}

impl Action {
    pub fn is_management(&self) -> bool {
        matches!(self, Self::SetParameters(_))
    }
}

/// oracle shield scheduled actions
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TimeLockedAction {
    pub action: Action,
    pub valid_after: u64,
    pub valid_until: u64,
    pub id: u32,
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
    /// governance parameters - set a manager
    ///
    /// restricted to admin
    SetManager(Address),
    /// governance parameters - remove manager
    /// manager role falls back to admin
    ///
    /// restricted to admin
    RemoveManager,
    /// governance parameters - set a warden
    ///
    /// restricted to admin
    SetWarden(Address),
    /// governance parameters - remove warden
    /// warden role falls back to admin
    ///
    /// restricted to admin
    RemoveWarden,
}

impl DiffAction {
    pub fn is_management(&self) -> bool {
        match self {
            DiffAction::SetMaxStaleness(_) => true,
            DiffAction::SetMaxDeviation(_) => true,
            DiffAction::SetQuorum(_) => true,
            DiffAction::AddOperator(_) => true,
            DiffAction::RemoveOperator(_) => true,
            DiffAction::SetOperators(_) => true,

            DiffAction::SetTimeLockDelaySeconds(_) => false,
            DiffAction::SetExecutionWindowSeconds(_) => false,
            DiffAction::SetManager(_) => false,
            DiffAction::RemoveManager => false,
            DiffAction::SetWarden(_) => false,
            DiffAction::RemoveWarden => false,
        }
    }
}
