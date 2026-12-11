use soroban_sdk::contracttype;

/// contract operational status
#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContractStatus {
    /// Contract works normally.
    Active,
    /// Contract has been paused.
    Paused,
}
