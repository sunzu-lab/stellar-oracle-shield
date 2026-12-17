use {
    crate::{
        action::{Action, ActionType, DiffAction, TimeLockedAction},
        error::Error,
        governance_parameters::GovernanceParameters,
        governance_parameters_constraints::GovernanceParametersConstraints,
        parameters::Parameters,
        status::Status,
    },
    soroban_sdk::{Address, Env, Vec, contractclient},
};

/// oracle shield governance contract trait
/// scope: admin
#[contractclient(name = "GovernanceClient")]
pub trait Governance {
    /// schedule an action on the contract. The action can be applied after current timelock delay
    /// fails if an action of same type is already pending. Is has to be cancelled first.
    ///
    /// restricted to admin
    fn schedule_action(env: Env, action: Action) -> Result<(), Error>;

    /// schedule a diff action on the contract. The action can be applied after current timelock delay
    /// fails if an action of same type is already pending. Is has to be cancelled first.
    ///
    /// restricted to admin
    fn schedule_diff_action(env: Env, diff_action: DiffAction) -> Result<(), Error>;

    /// execute a scheduled action of `action_type`
    /// fails if timelock delay is not yet elapsed, no action scheduled or scheduled action expired
    ///
    /// restricted to new admin for AdminTransfer action.
    /// Otherwise, unrestricted
    fn execute_scheduled_action(env: Env, action_type: ActionType) -> Result<(), Error>;

    /// cancel a scheduled action of `action_type`
    /// fails if no action scheduled
    ///
    /// restricted to admin
    fn cancel_scheduled_action(env: Env, action_type: ActionType) -> Result<(), Error>;

    /// scheduled action if any
    fn get_scheduled_action(env: Env, action_type: ActionType) -> Option<TimeLockedAction>;

    /// contract parameter set (active)
    fn get_parameters(env: Env) -> Parameters;

    /// contract governance parameter set (active)
    fn get_governance_params(env: Env) -> GovernanceParameters;

    /// contract governance parameter constraints (contract immutable)
    fn get_governance_constraints(env: Env) -> GovernanceParametersConstraints;
}

/// oracle shield scorer contract trait
/// scope: scorer operator
#[contractclient(name = "ScoringClient")]
pub trait Scoring {
    /// set score of a pair in legacy single operator mode
    /// `operator` - operator generating the score
    /// `base` - SAC address of an asset
    /// `quote` - SAC address of an asset
    /// `score` - [0-100] scoring. 0 the more unsafe, 100 the healthier
    ///
    /// restricted to operator
    fn set_score(
        env: Env,
        operator: Address,
        base: Address,
        quote: Address,
        score: u32,
    ) -> Result<(), Error>;

    /// scores for multiple pairs
    /// `operator` - operator generating scores
    /// `scores` - vector of scores with the struct (base, quote, score)
    /// base - SAC address of an asset
    /// quote - SAC address of an asset
    /// score - [0-100] scoring. 0 the more unsafe, 100 the healthier
    ///
    ///
    /// restricted to operator
    fn set_scores(
        env: Env,
        operator: Address,
        scores: Vec<(Address, Address, u32)>,
    ) -> Result<(), Error>;

    /// set score of a pair
    /// `operator` - operator generating the score
    /// `base` - SAC address of an asset
    /// `quote` - SAC address of an asset
    /// `score` - [0-100] scoring. 0 the more unsafe, 100 the healthier
    ///
    /// restricted to operator
    #[deprecated = "use set_score instead"]
    fn set_score_from(
        env: Env,
        operator: Address,
        base: Address,
        quote: Address,
        score: u32,
    ) -> Result<(), Error>;
}

/// oracle shield user contract trait
/// scope: client contract
#[contractclient(name = "ContractClient")]
pub trait Contract {
    /// get score of a pair
    /// `base` - SAC address of an asset
    /// `quote` - SAC address of an asset
    ///
    /// return the score
    /// fails if
    /// - pair is not covered
    /// - input for pair is stale (unreliable score)
    fn get_score(env: Env, base: Address, quote: Address) -> Result<u32, Error>;

    /// get health status of a pair
    /// `base` - SAC address of an asset
    /// `quote` - SAC address of an asset
    ///
    /// return the score
    /// fails if
    /// - pair is not covered
    /// - input for pair is stale (unreliable score)
    fn get_status(env: Env, base: Address, quote: Address) -> Result<Status, Error>;

    /// retrieve version of the contract
    ///
    /// returns the version (major, minor, patch)
    fn version() -> (u32, u32, u32);
}
