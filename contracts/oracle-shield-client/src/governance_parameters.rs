use {
    crate::{Error, GovernanceParametersConstraints, constants},
    soroban_sdk::{Address, Env, contracttype},
};

const DEFAULT_TIMELOCK_DELAY_SECONDS: u64 = 2 * constants::ONE_DAY_SECONDS;
const DEFAULT_EXECUTION_WINDOW_SECONDS: u64 = 2 * constants::ONE_DAY_SECONDS;
// don't lock yourself out
const MIN_EXECUTION_WINDOW_SECONDS: u64 = constants::ONE_HOUR_SECONDS;
// currently 5 seconds but anticipating a frequency increase soon
const LEDGER_PERIOD_MILLISECONDS: u64 = 2000;

/// oracle shield governance parameters
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GovernanceParameters {
    /// minimum delay in seconds before a scheduled critical change can be executed
    pub timelock_delay_seconds: u64,
    /// time a scheduled operation is valid *after* time lock period
    pub execution_window_seconds: u64,
    /// manager address - default to admin if unset
    pub manager: Option<Address>,
    /// warden address - default to admin if unset
    pub warden: Option<Address>,
}

impl Default for GovernanceParameters {
    fn default() -> Self {
        Self {
            timelock_delay_seconds: DEFAULT_TIMELOCK_DELAY_SECONDS,
            execution_window_seconds: DEFAULT_EXECUTION_WINDOW_SECONDS,
            manager: None,
            warden: None,
        }
    }
}

impl GovernanceParameters {
    /// approximation of storage ttl required to outlive timelock delay + execution window
    pub fn required_ttl(&self) -> u32 {
        (((self.timelock_delay_seconds + self.execution_window_seconds) * 1000)
            / LEDGER_PERIOD_MILLISECONDS)
            .try_into()
            .unwrap_or(u32::MAX)
    }

    pub fn is_valid(
        &self,
        env: &Env,
        governance_parameters_constraints: &GovernanceParametersConstraints,
    ) -> Result<(), Error> {
        if !governance_parameters_constraints
            .timelock_range()
            .contains(&self.timelock_delay_seconds)
        {
            return Err(Error::InvalidParam);
        }

        if self.required_ttl() > env.storage().max_ttl() {
            return Err(Error::InvalidParam);
        }

        if self.execution_window_seconds < MIN_EXECUTION_WINDOW_SECONDS {
            return Err(Error::InvalidParam);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests;
