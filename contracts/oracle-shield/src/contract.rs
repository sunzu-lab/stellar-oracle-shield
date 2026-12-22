mod events;
mod parameters_v1;

use {
    crate::score::{AggregatedScore, Score, TimestampedScore},
    events::*,
    soroban_sdk::{
        Address, BytesN, ContractExecutable, Env, Map, Vec, contract, contractimpl, contractmeta,
        contracttype, panic_with_error,
    },
    stellar_oracle_shield_client::{
        Action, ContractStatus, DiffAction, Error, GovernanceParameters,
        GovernanceParametersConstraints, Parameters, Status, TimeLockedAction,
    },
};

contractmeta!(key = "name", val = env!("CARGO_PKG_NAME"));
contractmeta!(key = "version", val = env!("CARGO_PKG_VERSION"));
contractmeta!(key = "description", val = env!("CARGO_PKG_DESCRIPTION"));
contractmeta!(key = "license", val = env!("CARGO_PKG_LICENSE"));

/// contract data storage key
#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
enum DataKey {
    /// administrator
    Admin,
    /// authorized operators
    /// legacy -- now part of Parameters since version 2 --
    Operators,
    /// contract parameter set version 1
    /// legacy, deprecated by ParametersV2
    Parameters,
    /// contract parameter set version 2
    ParametersV2,
    /// contract governance parameters
    GovernanceParameters,
    /// contract governance parameters constraints (immutable)
    GovernanceParametersConstraints,
    /// scheduled action
    ScheduledAction,
    /// contract status
    ContractStatus,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub struct Pair(Address, Address);

/// latest report by an operator for an ordered pair
#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub struct OperatorScoreKey(Pair, Address);

const VERSION: (u32, u32, u32) = (
    parse_version(env!("CARGO_PKG_VERSION_MAJOR")),
    parse_version(env!("CARGO_PKG_VERSION_MINOR")),
    parse_version(env!("CARGO_PKG_VERSION_PATCH")),
);

/// oracle shield main contract
#[contract]
pub struct Contract;

#[contractimpl]
impl Contract {
    // SECURITY AUDIT NOTE
    //
    // Soroban native constructor (CAP-0058, Protocol 22+).
    // `__constructor` is a reserved lifecycle function invoked exclusively
    // by the Soroban host during contract creation.
    //
    // It CANNOT be invoked directly after deployment, even though it is
    // declared `pub` inside `#[contractimpl]`.
    //
    // Reinitialization attacks through `__constructor` are prevented
    // by the Soroban runtime. No explicit initialization guard is needed.
    //
    // Reference: https://github.com/stellar/stellar-protocol/blob/master/core/cap-0058.md
    /// initialize contract
    /// - set administator address, `admin`
    /// - optionally set initial parameters -- `max_staleness`, `max_deviation`, `quorum`, `operators` --
    /// - optionally set initial governance parameters -- `timelock_delay_seconds` --
    /// - optionally set immutable governance parameters constraints -- `min_timelock_delay_seconds`, `max_timelock_delay_seconds`
    pub fn __constructor(
        env: Env,
        admin: Address,
        parameters: Option<Parameters>,
        governance_parameters: Option<GovernanceParameters>,
        governance_constraints: Option<GovernanceParametersConstraints>,
    ) -> Result<(), Error> {
        admin.require_auth();
        Self::set_admin(&env, admin);

        let default_parameters = Parameters::default_with_env(&env);
        let parameters = parameters.unwrap_or(default_parameters);
        parameters.is_valid()?;
        Self::set_parameters(&env, parameters);

        let governance_parameters_constraints = governance_constraints.unwrap_or_default();
        governance_parameters_constraints.is_valid(&env)?;
        Self::set_governance_parameters_constraints(
            &env,
            governance_parameters_constraints.clone(),
        );

        let governance_parameters = governance_parameters.unwrap_or_default();
        governance_parameters.is_valid(&env, &governance_parameters_constraints)?;
        Self::set_governance_parameters(&env, governance_parameters);

        Self::set_contract_status(&env, ContractStatus::Active);
        Ok(())
    }
}

impl Contract {
    fn version() -> (u32, u32, u32) {
        VERSION
    }

    fn set_parameters(env: &Env, parameters: Parameters) {
        env.storage()
            .instance()
            .set(&DataKey::ParametersV2, &parameters);

        ParametersChange { parameters }.publish(env);
    }

    fn get_parameters(env: &Env) -> Parameters {
        env.storage()
            .instance()
            .get(&DataKey::ParametersV2)
            .unwrap_or_else(|| Self::initialize_parameters(env))
    }

    fn initialize_parameters(env: &Env) -> Parameters {
        // post upgrade migration from a contract without parameters v2
        // initialize parameters v2 from parameters (v1) and operators
        let storage = env.storage().instance();

        let v1: parameters_v1::Parameters = storage.get(&DataKey::Parameters).unwrap_or_default();

        let default_operators = || Map::new(env);
        let operators: Map<Address, ()> = storage
            .get(&DataKey::Operators)
            .unwrap_or_else(default_operators);

        let parameters = Parameters {
            max_staleness: v1.max_staleness,
            max_deviation: v1.max_deviation,
            quorum: v1.quorum,
            operators,
        };

        Self::set_parameters(env, parameters.clone());
        // cleanup
        storage.remove(&DataKey::Parameters);
        storage.remove(&DataKey::Operators);

        parameters
    }

    fn storage_schedule_action(env: &Env, action: Action) -> Result<TimeLockedAction, Error> {
        let key = &DataKey::ScheduledAction;
        let storage = env.storage().temporary();
        if storage.has(key) {
            return Err(Error::ScheduledOperationInProgress);
        }

        let governance_parameters = Self::get_governance_params(env);
        let now = env.ledger().timestamp();
        let valid_after = now + governance_parameters.timelock_delay_seconds;
        let valid_until = valid_after + governance_parameters.execution_window_seconds;
        // relativly simple id but should cover the purpose: ensure an execute or a cancel call targets the intended action
        let id = env.ledger().sequence();
        let timelocked_action = TimeLockedAction {
            action,
            valid_after,
            valid_until,
            id,
        };

        storage.set(key, &timelocked_action);
        let ttl_extension = governance_parameters.required_ttl();
        storage.extend_ttl(key, ttl_extension, ttl_extension);
        Ok(timelocked_action)
    }

    fn storage_unschedule_if_valid(env: &Env, id: u32) -> Result<Action, Error> {
        let key = &DataKey::ScheduledAction;
        let storage = env.storage().temporary();
        let time_locked_action: TimeLockedAction = storage.get(key).ok_or(Error::Expired)?;

        if id != time_locked_action.id {
            return Err(Error::ScheduledOperationMismatch);
        }

        if env.ledger().timestamp() < time_locked_action.valid_after {
            return Err(Error::TimeLocked);
        }

        if env.ledger().timestamp() > time_locked_action.valid_until {
            return Err(Error::Expired);
        }

        storage.remove(key);
        Ok(time_locked_action.action)
    }

    fn storage_unschedule(env: &Env, id: u32) -> Result<Action, Error> {
        let key = &DataKey::ScheduledAction;
        let storage = env.storage().temporary();
        let time_locked_action: TimeLockedAction = storage.get(&key).ok_or(Error::Expired)?;

        if id != time_locked_action.id {
            return Err(Error::ScheduledOperationMismatch);
        }

        storage.remove(key);
        Ok(time_locked_action.action)
    }

    fn schedule_action(env: Env, action: Action) -> Result<u32, Error> {
        // validation
        match &action {
            Action::SetParameters(parameters) => {
                parameters.is_valid()?;
            }
            Action::SetGovernanceParameters(governance_parameters) => {
                let governance_parameters_constraints =
                    Self::get_governance_parameters_constraints(&env);
                governance_parameters.is_valid(&env, &governance_parameters_constraints)?;
            }
            Action::Upgrade(_) => {} // no trivial way to check a wasm with this hash is deployed
            Action::AdminTransfer(_) => {}
            Action::Activate => {}
        }

        let time_locked_action = Self::storage_schedule_action(&env, action)?;
        let id = time_locked_action.id;
        let event = ActionScheduled { time_locked_action };
        event.publish(&env);

        Ok(id)
    }

    fn schedule_diff_action(env: Env, diff_action: DiffAction) -> Result<u32, Error> {
        // convert diff actions to complete actions
        let action = match diff_action {
            DiffAction::SetMaxStaleness(max_staleness) => {
                let mut parameters = Self::get_parameters(&env);
                parameters.max_staleness = max_staleness;
                Action::SetParameters(parameters)
            }
            DiffAction::SetMaxDeviation(max_deviation) => {
                let mut parameters = Self::get_parameters(&env);
                parameters.max_deviation = max_deviation;
                Action::SetParameters(parameters)
            }
            DiffAction::SetQuorum(quorum) => {
                let mut parameters = Self::get_parameters(&env);
                parameters.quorum = quorum;
                Action::SetParameters(parameters)
            }
            DiffAction::AddOperator(operator) => {
                let mut parameters = Self::get_parameters(&env);
                parameters.operators.set(operator, ());
                Action::SetParameters(parameters)
            }
            DiffAction::RemoveOperator(operator) => {
                let mut parameters = Self::get_parameters(&env);
                parameters.operators.remove(operator);
                Action::SetParameters(parameters)
            }
            DiffAction::SetOperators(operators) => {
                let mut parameters = Self::get_parameters(&env);
                parameters.operators = operators;
                Action::SetParameters(parameters)
            }
            DiffAction::SetTimeLockDelaySeconds(timelock_delay_seconds) => {
                let mut governance_parameters = Self::get_governance_params(&env);
                governance_parameters.timelock_delay_seconds = timelock_delay_seconds;
                Action::SetGovernanceParameters(governance_parameters)
            }
            DiffAction::SetExecutionWindowSeconds(execution_window_seconds) => {
                let mut governance_parameters = Self::get_governance_params(&env);
                governance_parameters.execution_window_seconds = execution_window_seconds;
                Action::SetGovernanceParameters(governance_parameters)
            }
            DiffAction::SetManager(manager) => {
                let mut governance_parameters = Self::get_governance_params(&env);
                governance_parameters.manager = Some(manager);
                Action::SetGovernanceParameters(governance_parameters)
            }
            DiffAction::RemoveManager => {
                let mut governance_parameters = Self::get_governance_params(&env);
                governance_parameters.manager = None;
                Action::SetGovernanceParameters(governance_parameters)
            }
            DiffAction::SetWarden(warden) => {
                let mut governance_parameters = Self::get_governance_params(&env);
                governance_parameters.warden = Some(warden);
                Action::SetGovernanceParameters(governance_parameters)
            }
            DiffAction::RemoveWarden => {
                let mut governance_parameters = Self::get_governance_params(&env);
                governance_parameters.warden = None;
                Action::SetGovernanceParameters(governance_parameters)
            }
        };

        Self::schedule_action(env, action)
    }

    fn execute_scheduled_action(env: Env, id: u32) -> Result<(), Error> {
        let action: Action = Self::storage_unschedule_if_valid(&env, id)?;
        match action {
            Action::SetParameters(parameters) => {
                Self::set_parameters(&env, parameters);
            }
            Action::SetGovernanceParameters(governance_parameters) => {
                Self::set_governance_parameters(&env, governance_parameters);
            }
            Action::Upgrade(wasm_hash) => {
                Self::upgrade(&env, wasm_hash)?;
            }
            Action::AdminTransfer(admin) => {
                Self::transfer_admin(&env, admin)?;
            }
            Action::Activate => {
                Self::set_contract_status(&env, ContractStatus::Active);
            }
        }

        Ok(())
    }

    fn cancel_scheduled_action(env: Env, id: u32) -> Result<(), Error> {
        let action: Action = Self::storage_unschedule(&env, id)?;
        let event = ActionCancelled { action };
        event.publish(&env);

        Ok(())
    }

    fn get_scheduled_action(env: &Env) -> Option<TimeLockedAction> {
        let storage = env.storage().temporary();
        storage.get(&DataKey::ScheduledAction)
    }

    fn set_admin(env: &Env, admin: Address) {
        env.storage().instance().set(&DataKey::Admin, &admin);

        let event = AdminTransfered { admin };
        event.publish(env);
    }

    fn get_admin(env: &Env) -> Result<Address, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::MissingAdmin)
    }

    fn get_manager(env: &Env) -> Result<Address, Error> {
        Self::get_governance_params(env)
            .manager
            .map_or_else(|| Self::get_admin(env), Ok)
    }

    fn get_warden(env: &Env) -> Result<Address, Error> {
        Self::get_governance_params(env)
            .warden
            .map_or_else(|| Self::get_admin(env), Ok)
    }

    fn get_operators(env: &Env) -> Map<Address, ()> {
        Self::get_parameters(env).operators
    }

    fn set_contract_status(env: &Env, contract_status: ContractStatus) {
        env.storage()
            .instance()
            .set(&DataKey::ContractStatus, &contract_status);
        ContractStatusChanged { contract_status }.publish(env);
    }

    fn get_contract_status(env: &Env) -> ContractStatus {
        env.storage()
            .instance()
            .get(&DataKey::ContractStatus)
            .unwrap_or(ContractStatus::Active)
    }

    fn require_contract_active(env: &Env) {
        if Self::get_contract_status(env) == ContractStatus::Paused {
            panic_with_error!(env, Error::ContractPaused);
        }
    }

    fn pause(env: Env) -> Result<(), Error> {
        if let Some(TimeLockedAction {
            action: Action::Activate,
            id,
            ..
        }) = Self::get_scheduled_action(&env)
        {
            let _ = Self::storage_unschedule(&env, id);
        }
        Self::set_contract_status(&env, ContractStatus::Paused);
        Ok(())
    }

    fn require_operator_auth(env: &Env, operator: &Address) {
        let parameters = Self::get_parameters(env);
        if !parameters.operators.contains_key(operator.clone()) {
            panic_with_error!(env, Error::Unauthorized);
        }
        operator.require_auth();
    }

    fn set_governance_parameters(env: &Env, parameters: GovernanceParameters) {
        env.storage()
            .instance()
            .set(&DataKey::GovernanceParameters, &parameters);

        GovernanceParamsChange { parameters }.publish(env);
    }

    fn get_governance_params(env: &Env) -> GovernanceParameters {
        env.storage()
            .instance()
            .get(&DataKey::GovernanceParameters)
            .unwrap_or_else(|| Self::initialize_governance_parameters(env))
    }

    fn initialize_governance_parameters(env: &Env) -> GovernanceParameters {
        // post upgrade migration from contract without governance parameters
        // initialize governance parameters to defaults
        let governance_parameters = GovernanceParameters::default();
        Self::set_governance_parameters(env, governance_parameters.clone());
        governance_parameters
    }

    fn set_governance_parameters_constraints(
        env: &Env,
        constraints: GovernanceParametersConstraints,
    ) {
        env.storage()
            .instance()
            .set(&DataKey::GovernanceParametersConstraints, &constraints);
    }

    fn get_governance_parameters_constraints(env: &Env) -> GovernanceParametersConstraints {
        env.storage()
            .instance()
            .get(&DataKey::GovernanceParametersConstraints)
            .unwrap_or_else(|| Self::initialize_governance_parameters_constraints(env))
    }

    fn initialize_governance_parameters_constraints(env: &Env) -> GovernanceParametersConstraints {
        // post upgrade migration from contract without governance parameters
        // initialize governance parameters constraints to defaults
        let governance_parameters_constraints = GovernanceParametersConstraints::default();
        Self::set_governance_parameters_constraints(env, governance_parameters_constraints.clone());
        governance_parameters_constraints
    }

    fn set_scores(
        env: Env,
        operator: Address,
        scores: Vec<(Address, Address, u32)>,
    ) -> Result<(), Error> {
        for (base, quote, score) in scores {
            Self::set_score(&env, operator.clone(), base, quote, score)?;
        }
        Ok(())
    }

    fn set_score(
        env: &Env,
        operator: Address,
        base: Address,
        quote: Address,
        score: u32,
    ) -> Result<(), Error> {
        let pair = Pair(base, quote);
        let old_score = Self::get_inner_score(env, &pair);
        let ope_score = TimestampedScore::new(score, env.ledger().timestamp())?;
        let key = OperatorScoreKey(pair.clone(), operator);
        env.storage().temporary().set(&key, &ope_score);
        let new_score = Self::get_inner_score(env, &pair);

        if let Ok(score) = new_score {
            let (score_changed, status_changed) = if let Ok(os) = old_score {
                (
                    os.score.score != score.score.score,
                    os.status() != score.status(),
                )
            } else {
                (true, true)
            };

            if score_changed {
                ScoreChange {
                    base: pair.0.clone(),
                    quote: pair.1.clone(),
                    score: score.score.score,
                }
                .publish(env);
            }

            if status_changed {
                StatusChange {
                    base: pair.0.clone(),
                    quote: pair.1.clone(),
                    status: score.status(),
                }
                .publish(env);
            }
        }
        Ok(())
    }

    fn get_inner_score(env: &Env, pair: &Pair) -> Result<AggregatedScore, Error> {
        let parameters = Self::get_parameters(env);
        let now = env.ledger().timestamp();
        let mut values: Vec<u32> = Vec::new(env);
        let mut oldest_ts = now;
        let mut found_report = false;
        let operators = Self::get_operators(env);
        let num_operators = operators.len();

        for (operator, _) in operators.iter() {
            let key = OperatorScoreKey(pair.clone(), operator);
            if let Some(ts_score) = env.storage().temporary().get::<_, TimestampedScore>(&key) {
                found_report = true;
                let Some(age) = now.checked_sub(ts_score.ts) else {
                    continue;
                };
                if age > parameters.max_staleness {
                    continue;
                }
                oldest_ts = oldest_ts.min(ts_score.ts);
                let score = ts_score.score.score;
                let index = values.binary_search(score).unwrap_or_else(|i| i);
                values.insert(index, score);
            }
        }

        if values.is_empty() {
            return Err(if found_report {
                Error::StaleInput
            } else {
                Error::PairNotCovered
            });
        }

        let count = values.len();
        let middle = count / 2;
        let median = if count.is_multiple_of(2) {
            (values.get_unchecked(middle - 1) + values.get_unchecked(middle)) / 2
        } else {
            values.get_unchecked(middle)
        };
        let mut consensus = 0_u32;
        for value in values.iter() {
            if value.abs_diff(median) <= parameters.max_deviation {
                consensus += 1;
            }
        }

        if consensus < parameters.quorum {
            return Err(Error::QuorumNotReached);
        }
        let aggregated_score = AggregatedScore {
            score: Score::new(median)?,
            oldest_ts,
            ts: now,
            consensus,
            num_operators,
        };
        Ok(aggregated_score)
    }

    fn get_score(env: Env, base: Address, quote: Address) -> Result<u32, Error> {
        let score = Self::get_inner_score(&env, &Pair(base, quote))?;
        Ok(score.score.score)
    }

    fn get_status(env: Env, base: Address, quote: Address) -> Result<Status, Error> {
        let score = Self::get_inner_score(&env, &Pair(base, quote))?;
        Ok(score.score.into())
    }

    fn upgrade(env: &Env, wasm_hash: BytesN<32>) -> Result<(), Error> {
        let executable = ContractExecutable::Wasm(wasm_hash.clone());
        env.deployer().update_current_contract(executable);

        let event = Upgraded { wasm_hash };
        event.publish(env);

        Ok(())
    }

    fn transfer_admin(env: &Env, admin: Address) -> Result<(), Error> {
        Self::set_admin(env, admin);

        Ok(())
    }
}

const fn parse_version(s: &str) -> u32 {
    match u32::from_str_radix(s, 10) {
        Ok(v) => v,
        Err(_) => panic!("invalid version number"),
    }
}

#[contractimpl]
impl stellar_oracle_shield_client::Governance for Contract {
    /// schedule an action on the contract.
    /// The action can be applied after current timelock delay and before the execution window end
    /// fails if an action is already scheduled. It has to be cancelled first.
    /// returns an identifier to be used to execute or cancel
    ///
    /// restricted to admin for operational actions and manager for management actions
    fn schedule_action(env: Env, action: Action) -> Result<u32, Error> {
        let responsible = if action.is_management() {
            Contract::get_manager(&env)?
        } else {
            Contract::get_admin(&env)?
        };
        responsible.require_auth();
        Contract::schedule_action(env, action)
    }

    /// schedule a differential action on the contract.
    /// The action can be applied after current timelock delay and before the execution window end
    /// fails if an action is already scheduled. It has to be cancelled first.
    /// returns an identifier to be used to execute or cancel
    ///
    /// restricted to admin for operational actions and manager for management actions
    fn schedule_diff_action(env: Env, diff_action: DiffAction) -> Result<u32, Error> {
        let responsible = if diff_action.is_management() {
            Contract::get_manager(&env)?
        } else {
            Contract::get_admin(&env)?
        };
        responsible.require_auth();
        Contract::schedule_diff_action(env, diff_action)
    }

    /// execute the scheduled action
    /// fails if timelock delay is not yet elapsed, no action scheduled, scheduled action expired or id mismatch
    ///
    /// restricted to new admin for AdminTransfer action.
    /// Otherwise, unrestricted
    fn execute_scheduled_action(env: Env, id: u32) -> Result<(), Error> {
        // important - for admin transfer, the execution must be triggered by new administrator
        // to ensure the address is valid
        let pending_action = Contract::get_scheduled_action(&env).ok_or(Error::Expired)?;
        if let Action::AdminTransfer(scheduled_admin) = pending_action.action {
            scheduled_admin.require_auth();
        } // else no auth required, pending parameter has already been authorized

        Contract::execute_scheduled_action(env, id)
    }

    /// cancel the scheduled action
    /// fails if no action scheduled or id mismatch
    ///
    /// restricted to admin for *any* actions and manager for management actions
    fn cancel_scheduled_action(env: Env, caller: Address, id: u32) -> Result<(), Error> {
        caller.require_auth();
        let pending_action = Contract::get_scheduled_action(&env).ok_or(Error::Expired)?;
        if pending_action.action.is_management() {
            let manager = Contract::get_manager(&env)?;
            let admin = Contract::get_admin(&env)?;

            if caller != manager && caller != admin {
                panic_with_error!(env, Error::Unauthorized);
            }
        } else {
            let admin = Contract::get_admin(&env)?;

            if caller != admin {
                panic_with_error!(env, Error::Unauthorized);
            }
        };
        Contract::cancel_scheduled_action(env, id)
    }

    /// pause the contract
    ///
    /// restricted to warden if set, to admin otherwise
    fn pause(env: Env) -> Result<(), Error> {
        let warden = Contract::get_warden(&env)?;
        warden.require_auth();
        Contract::pause(env)
    }

    /// scheduled action if any
    fn get_scheduled_action(env: Env) -> Option<TimeLockedAction> {
        // public - no auth
        Contract::get_scheduled_action(&env)
    }

    /// contract parameter set (active)
    fn get_parameters(env: Env) -> Parameters {
        // public - no auth
        Contract::get_parameters(&env)
    }

    /// contract governance parameter set (active)
    fn get_governance_params(env: Env) -> GovernanceParameters {
        // public - no auth
        Contract::get_governance_params(&env)
    }

    /// contract governance parameter constraints (contract immutable)
    fn get_governance_constraints(env: Env) -> GovernanceParametersConstraints {
        // public - no auth
        Contract::get_governance_parameters_constraints(&env)
    }
}

#[contractimpl]
impl stellar_oracle_shield_client::Scoring for Contract {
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
    ) -> Result<(), Error> {
        Contract::require_contract_active(&env);
        Contract::require_operator_auth(&env, &operator);
        Contract::set_score(&env, operator, base, quote, score)
    }

    /// scores for multiple pairs
    /// `operator` - operator generating scores
    /// `scores` - vector of scores with the struct (base, quote, score)
    /// base - SAC address of an asset
    /// quote - SAC address of an asset
    /// score - [0-100] scoring. 0 the more unsafe, 100 the healthier
    ///
    /// restricted to operator
    fn set_scores(
        env: Env,
        operator: Address,
        scores: Vec<(Address, Address, u32)>,
    ) -> Result<(), Error> {
        Contract::require_contract_active(&env);
        Contract::require_operator_auth(&env, &operator);
        Contract::set_scores(env, operator, scores)
    }

    /// set score of a pair
    /// `operator` - operator generating the score
    /// `base` - SAC address of an asset
    /// `quote` - SAC address of an asset
    /// `score` - [0-100] scoring. 0 the more unsafe, 100 the healthier
    ///
    /// restricted to operator
    fn set_score_from(
        env: Env,
        operator: Address,
        base: Address,
        quote: Address,
        score: u32,
    ) -> Result<(), Error> {
        Contract::require_contract_active(&env);
        Contract::require_operator_auth(&env, &operator);
        Contract::set_score(&env, operator, base, quote, score)
    }
}

#[contractimpl]
impl stellar_oracle_shield_client::Contract for Contract {
    /// get score of a pair
    /// `base` - SAC address of an asset
    /// `quote` - SAC address of an asset
    ///
    /// return the score
    /// fails if
    /// - pair is not covered
    /// - no fresh operator reports remain
    /// - median status consensus is below quorum
    fn get_score(env: Env, base: Address, quote: Address) -> Result<u32, Error> {
        Contract::require_contract_active(&env);
        Contract::get_score(env, base, quote)
    }

    /// get health status of a pair
    /// `base` - SAC address of an asset
    /// `quote` - SAC address of an asset
    ///
    /// return the score
    /// fails if
    /// - pair is not covered
    /// - no fresh operator reports remain
    /// - median status consensus is below quorum
    fn get_status(env: Env, base: Address, quote: Address) -> Result<Status, Error> {
        Contract::require_contract_active(&env);
        Contract::get_status(env, base, quote)
    }

    /// get the contract status
    ///
    /// return the current contract status
    /// possible values
    ///     ContractStatus::Active
    ///     ContractStatus::Paused
    fn contract_status(env: Env) -> ContractStatus {
        Self::get_contract_status(&env)
    }

    /// retrieve version of the contract
    ///
    /// returns the version (major, minor, patch)
    fn version() -> (u32, u32, u32) {
        Contract::version()
    }
}

mod tests;
