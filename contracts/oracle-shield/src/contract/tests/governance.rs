use super::*;

#[test]
fn test_add_operator() {
    let env = Env::default();
    env.mock_all_auths();

    let operator_address = Address::generate(&env);
    let (client, contract_id, _, _) = build_contract_client(&env);
    let base = usdc_circle_address(&env);
    let quote = xlm_address(&env);

    let ret = client.try_set_score(&operator_address, &base, &quote, &12_u32);
    assert_eq!(ret, Err(Ok(Error::Unauthorized)));

    let action = DiffAction::AddOperator(operator_address.clone());
    let id = client.schedule_diff_action(&action);
    assert_eq!(
        env.auths(),
        [contract_auth_for(
            &env,
            client.get_governance_params().manager.unwrap(),
            contract_id.clone(),
            "schedule_diff_action",
            (action,)
        )]
    );

    client._wait_timelock();
    client.execute_scheduled_action(&id);

    let ret = client.try_set_score(&operator_address, &base, &quote, &13_u32);
    assert_eq!(ret, Ok(Ok(())));
}

#[test]
fn test_remove_operator() {
    let env = Env::default();
    env.mock_all_auths();

    let (client, contract_id, operator_address, _) = build_contract_client(&env);
    let base = usdc_circle_address(&env);
    let quote = xlm_address(&env);

    let second_operator_address = Address::generate(&env);

    let id = client.schedule_diff_action(&DiffAction::AddOperator(second_operator_address.clone()));
    client._wait_timelock();
    client.execute_scheduled_action(&id);

    let ret = client.try_set_score(&operator_address, &base, &quote, &13_u32);
    assert_eq!(ret, Ok(Ok(())));

    let action = DiffAction::RemoveOperator(operator_address.clone());
    let id = client.schedule_diff_action(&action);
    assert_eq!(
        env.auths(),
        [contract_auth_for(
            &env,
            client.get_governance_params().manager.unwrap(),
            contract_id.clone(),
            "schedule_diff_action",
            (action,)
        )]
    );
    client._wait_timelock();
    client.execute_scheduled_action(&id);

    // operator_address is not removed
    let ret = client.try_set_score(&operator_address, &base, &quote, &12_u32);
    assert_eq!(ret, Err(Ok(Error::Unauthorized)));

    // number of operators gets below quorum
    let ret = client.try_schedule_diff_action(&DiffAction::RemoveOperator(second_operator_address));
    assert_eq!(ret, Err(Ok(Error::InvalidParam)));
}

#[test]
fn test_set_operators() {
    let env = Env::default();
    env.mock_all_auths();

    let operator2_address = Address::generate(&env);
    let operator3_address = Address::generate(&env);
    let (client, contract_id, operator1_address, _) = build_contract_client(&env);
    let base = usdc_circle_address(&env);
    let quote = xlm_address(&env);

    let id = client.schedule_diff_action(&DiffAction::AddOperator(operator1_address.clone()));
    client._wait_timelock();
    client.execute_scheduled_action(&id);

    let ret = client.try_set_score(&operator1_address, &base, &quote, &12_u32);
    assert_eq!(ret, Ok(Ok(())));
    let ret = client.try_set_score(&operator2_address, &base, &quote, &13_u32);
    assert_eq!(ret, Err(Ok(Error::Unauthorized)));
    let ret = client.try_set_score(&operator3_address, &base, &quote, &13_u32);
    assert_eq!(ret, Err(Ok(Error::Unauthorized)));

    let operators = Map::from_array(
        &env,
        [
            (operator2_address.clone(), ()),
            (operator2_address.clone(), ()),
            (operator3_address.clone(), ()),
        ],
    );
    let action = DiffAction::SetOperators(operators);
    let id = client.schedule_diff_action(&action);
    assert_eq!(
        env.auths(),
        [contract_auth_for(
            &env,
            client.get_governance_params().manager.unwrap(),
            contract_id.clone(),
            "schedule_diff_action",
            (action,)
        )]
    );
    client._wait_timelock();
    client.execute_scheduled_action(&id);

    let ret = client.try_set_score(&operator1_address, &base, &quote, &12_u32);
    assert_eq!(ret, Err(Ok(Error::Unauthorized)));
    let ret = client.try_set_score(&operator2_address, &base, &quote, &13_u32);
    assert_eq!(ret, Ok(Ok(())));
    let ret = client.try_set_score(&operator3_address, &base, &quote, &13_u32);
    assert_eq!(ret, Ok(Ok(())));
}

#[test]
fn test_parameters_change_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (client, contract_id, _, _) = build_contract_client(&env);
    let initial_parameters = client.get_parameters();

    let id = client.schedule_diff_action(&DiffAction::SetMaxStaleness(300));
    client._wait_timelock();
    client.execute_scheduled_action(&id);
    let event = env.events().all().filter_by_contract(&contract_id);
    let parameters = Parameters {
        max_staleness: 300,
        ..initial_parameters
    };
    let parameters_change = ParametersChange { parameters };
    let expected = [parameters_change.to_xdr(&env, &contract_id)];
    assert_eq!(event.events(), &expected);
}

#[test]
fn test_admin_transfer() {
    let env = Env::default();
    env.mock_all_auths();

    let (client, contract_id, _, admin_address) = build_contract_client(&env);
    let governance_parameters = client.get_governance_params();

    let new_admin_address = Address::generate(&env);
    let action = Action::AdminTransfer(new_admin_address.clone());
    let valid_after = env.ledger().timestamp() + governance_parameters.timelock_delay_seconds;
    let valid_until = valid_after + governance_parameters.execution_window_seconds;

    let id = client.schedule_action(&action);
    assert_eq!(
        env.auths(),
        [contract_auth_for(
            &env,
            admin_address.clone(),
            contract_id.clone(),
            "schedule_action",
            (action.clone(),)
        )]
    );
    let events = env.events().all();
    let time_locked_action = TimeLockedAction {
        action: action.clone(),
        valid_after,
        valid_until,
        id,
    };
    let action_scheduled_event = ActionScheduled { time_locked_action };
    let expected = [action_scheduled_event.to_xdr(&env, &contract_id)];
    assert_eq!(events, expected);

    client.cancel_scheduled_action(&admin_address, &id);
    assert_eq!(
        env.auths(),
        [contract_auth_for(
            &env,
            admin_address.clone(), // the point - current admin is still admin during timelock but not new_admin
            contract_id.clone(),
            "cancel_scheduled_action",
            (admin_address.clone(), id,)
        )]
    );

    let id = client.schedule_action(&action);
    client._wait_timelock();
    client.execute_scheduled_action(&id);
    assert_eq!(
        env.auths(),
        [contract_auth_for(
            &env,
            new_admin_address.clone(),
            contract_id.clone(),
            "execute_scheduled_action",
            (id,)
        )]
    );
    let events = env.events().all();
    let new_admin = new_admin_address.clone();
    let admin_transfered_event = AdminTransfered { admin: new_admin };
    let expected = [admin_transfered_event.to_xdr(&env, &contract_id)];
    assert_eq!(events, expected);

    let action = DiffAction::SetTimeLockDelaySeconds(5);
    client.schedule_diff_action(&action);
    assert_eq!(
        env.auths(),
        [contract_auth_for(
            &env,
            new_admin_address.clone(), // the point
            contract_id.clone(),
            "schedule_diff_action",
            (action,)
        )]
    );
}

#[test]
fn test_admin_transfer_cancellation() {
    let env = Env::default();
    env.mock_all_auths();

    let (client, contract_id, _, admin_address) = build_contract_client(&env);

    let new_admin_address = Address::generate(&env);
    let action = Action::AdminTransfer(new_admin_address.clone());
    let id = client.schedule_action(&action);

    client.cancel_scheduled_action(&admin_address, &id);
    let events = env.events().all();
    let action_cancelled_event = ActionCancelled { action };
    let expected = [action_cancelled_event.to_xdr(&env, &contract_id)];
    assert_eq!(events, expected);

    // too late
    let ret = client.try_execute_scheduled_action(&id);
    assert_eq!(ret, Err(Ok(Error::Expired)));
}

#[test]
fn test_timelock() {
    let env = Env::default();
    env.mock_all_auths();

    let parameters = Parameters {
        max_staleness: 1,
        ..Parameters::default_with_env(&env)
    };
    let governance_parameters = GovernanceParameters {
        timelock_delay_seconds: 6,
        execution_window_seconds: 7200,
        ..GovernanceParameters::default()
    };
    let new_admin_address = Address::generate(&env);
    let wasm_hash = BytesN::from_array(&env, &[0; 32]);

    let actions = &[
        Action::SetParameters(parameters),
        Action::SetGovernanceParameters(governance_parameters),
        Action::AdminTransfer(new_admin_address),
        Action::Upgrade(wasm_hash),
    ];

    for action in actions {
        let (client, _, _, admin_address) = build_contract_client(&env);

        let id = client.schedule_action(&action);

        // second schedule fails - ScheduledOperationInProgress
        let ret = client.try_schedule_action(&action);
        assert_eq!(ret, Err(Ok(Error::ScheduledOperationInProgress)));

        // cancellation
        client.cancel_scheduled_action(&admin_address, &id);

        // execution fails - Expired
        let ret = client.try_execute_scheduled_action(&id);
        assert_eq!(ret, Err(Ok(Error::Expired)));

        env.ledger().with_mut(|l| {
            l.sequence_number += 1;
        });

        let governance_parameters = client.get_governance_params();
        let valid_after = env.ledger().timestamp() + governance_parameters.timelock_delay_seconds;
        let valid_until = valid_after + governance_parameters.execution_window_seconds;
        let old_id = id;
        let id = client.schedule_action(&action);

        env.ledger().set_timestamp(valid_after - 1);

        // action mismatch
        let ret = client.try_execute_scheduled_action(&old_id);
        assert_eq!(ret, Err(Ok(Error::ScheduledOperationMismatch)));

        // too soon
        let ret = client.try_execute_scheduled_action(&id);
        assert_eq!(ret, Err(Ok(Error::TimeLocked)));

        env.ledger().set_timestamp(valid_until + 1);

        // too late (valid_until)
        let ret = client.try_execute_scheduled_action(&id);
        assert_eq!(ret, Err(Ok(Error::Expired)));

        client.cancel_scheduled_action(&admin_address, &id);
        client.schedule_action(&action);

        env.ledger().set_timestamp(valid_until - 1);
        env.ledger().with_mut(|l| {
            l.sequence_number += 1000 * 86400;
        });

        // too late (ttl)
        let ret = client.try_execute_scheduled_action(&id);
        assert_eq!(ret, Err(Ok(Error::Expired)));

        let governance_parameters = client.get_governance_params();
        let valid_after = env.ledger().timestamp() + governance_parameters.timelock_delay_seconds;
        let id = client.schedule_action(&action);

        // right on time (lower bound)
        env.ledger().set_timestamp(valid_after);

        let ret = client.try_execute_scheduled_action(&id);
        if let Action::Upgrade(_) = &*action {
            // cannot technically upgrade but not Timelock nor Expired
            assert_eq!(ret, Err(Err(soroban_sdk::InvokeError::Abort)));
            client.cancel_scheduled_action(&admin_address, &id);
        } else {
            assert_eq!(ret, Ok(Ok(())));
        }

        // take into account potential governance parameter changes
        let governance_parameters = client.get_governance_params();
        let valid_after = env.ledger().timestamp() + governance_parameters.timelock_delay_seconds;
        let valid_until = valid_after + governance_parameters.execution_window_seconds;
        let id = client.schedule_action(&action);

        // just in time (upper bound)
        env.ledger().set_timestamp(valid_until);

        let ret = client.try_execute_scheduled_action(&id);
        if let Action::Upgrade(_) = &*action {
            // cannot technically upgrade but not Timelock nor Expired
            assert_eq!(ret, Err(Err(soroban_sdk::InvokeError::Abort)));
            client.cancel_scheduled_action(&admin_address, &id);
        } else {
            assert_eq!(ret, Ok(Ok(())));
        }
    }
}

#[test]
fn test_upgrade_0_2_0_to_0_3_0() {
    let env = Env::default();
    env.mock_all_auths();

    let (client, _, operator_address, _) = build_contract_client(&env);

    // simulate post migration situation
    let body = || {
        let storage = env.storage().instance();
        storage.remove(&DataKey::ParametersV2);
        storage.remove(&DataKey::GovernanceParameters);
        storage.remove(&DataKey::GovernanceParametersConstraints);

        let parameters_v1 = parameters_v1::Parameters {
            max_staleness: 7,
            max_deviation: 8,
            quorum: 9,
        };

        storage.set(&DataKey::Parameters, &parameters_v1);

        let operators: Map<Address, ()> = Map::from_array(&env, [(operator_address.clone(), ())]);
        storage.set(&DataKey::Operators, &operators);
    };
    env.as_contract(&client.address, body);

    // trigger upgrade
    let parameters = client.get_parameters();
    let governance_parameters = client.get_governance_params();
    let governance_parameters_constraints = client.get_governance_constraints();

    let expected_parameters = Parameters {
        max_staleness: 7,
        max_deviation: 8,
        quorum: 9,
        operators: Map::from_array(&env, [(operator_address.clone(), ())]),
    };
    let expected_governance_parameters = GovernanceParameters::default();
    let expected_governance_parameters_constraints = GovernanceParametersConstraints::default();

    assert_eq!(parameters, expected_parameters);
    assert_eq!(governance_parameters, expected_governance_parameters);
    assert_eq!(
        governance_parameters_constraints,
        expected_governance_parameters_constraints
    );

    // check storage
    let body = || {
        let storage = env.storage().instance();
        (
            storage.get::<_, parameters_v1::Parameters>(&DataKey::Parameters),
            storage.get::<_, Map<Address, ()>>(&DataKey::Operators),
            storage.get::<_, Parameters>(&DataKey::ParametersV2),
            storage.get::<_, GovernanceParameters>(&DataKey::GovernanceParameters),
            storage.get::<_, GovernanceParametersConstraints>(
                &DataKey::GovernanceParametersConstraints,
            ),
        )
    };
    let (
        storage_parameters_v1,
        storage_operators,
        storage_parameters,
        storage_governance_parameters,
        storage_governance_parameters_constraints,
    ) = env.as_contract(&client.address, body);

    assert_eq!(storage_parameters_v1, None);
    assert_eq!(storage_operators, None);
    assert_eq!(storage_parameters, Some(expected_parameters));
    assert_eq!(
        storage_governance_parameters,
        Some(expected_governance_parameters)
    );
    assert_eq!(
        storage_governance_parameters_constraints,
        Some(expected_governance_parameters_constraints)
    );
}

#[test]
fn test_schedule_governance_parameters() {
    let env = Env::default();
    env.mock_all_auths();

    let (client, contract_id, _, admin_address) = build_contract_client(&env);

    let current_governance_parameters = client.get_governance_params();
    let governance_parameters_constraints = client.get_governance_constraints();

    let new_governance_parameters = GovernanceParameters {
        timelock_delay_seconds: governance_parameters_constraints.min_timelock_delay_seconds - 1,
        execution_window_seconds: 86_400,
        manager: None,
        warden: None,
    };

    let ret = client.try_schedule_action(&Action::SetGovernanceParameters(
        new_governance_parameters.clone(),
    ));
    assert_eq!(ret, Err(Ok(Error::InvalidParam)));

    let new_governance_parameters = GovernanceParameters {
        timelock_delay_seconds: governance_parameters_constraints.max_timelock_delay_seconds + 1,
        execution_window_seconds: 86_400,
        manager: None,
        warden: None,
    };

    let ret = client.try_schedule_action(&Action::SetGovernanceParameters(
        new_governance_parameters.clone(),
    ));
    assert_eq!(ret, Err(Ok(Error::InvalidParam)));

    let new_governance_parameters = GovernanceParameters {
        timelock_delay_seconds: governance_parameters_constraints.min_timelock_delay_seconds,
        execution_window_seconds: 86_400,
        manager: Some(admin_address.clone()),
        warden: Some(admin_address.clone()),
    };

    let action = Action::SetGovernanceParameters(new_governance_parameters.clone());
    let id = client.schedule_action(&action);
    assert_eq!(
        env.auths(),
        [contract_auth_for(
            &env,
            admin_address.clone(),
            contract_id.clone(),
            "schedule_action",
            (action,)
        )]
    );

    let ret = client.try_execute_scheduled_action(&id);
    assert_eq!(ret, Err(Ok(Error::TimeLocked)));

    let t0 = env.ledger().timestamp();
    let t1 = t0 + new_governance_parameters.timelock_delay_seconds;
    let t2 = t0 + current_governance_parameters.timelock_delay_seconds;

    env.ledger().set_timestamp(t1);

    // still locked after new timelock delay
    let ret = client.try_execute_scheduled_action(&id);
    assert_eq!(ret, Err(Ok(Error::TimeLocked)));

    env.ledger().set_timestamp(t2);

    // ok after current timelock delay
    let ret = client.try_execute_scheduled_action(&id);
    assert_eq!(ret, Ok(Ok(())));

    let events = env.events().all();
    let governance_param_changed_event = GovernanceParamsChange {
        parameters: new_governance_parameters.clone(),
    };
    let expected = [governance_param_changed_event.to_xdr(&env, &contract_id)];
    assert_eq!(events, expected);

    assert_eq!(client.get_governance_params(), new_governance_parameters);
}

#[test]
fn test_pause_resume() {
    let env = Env::default();
    env.mock_all_auths();

    let (client, contract_id, _, _) = build_contract_client(&env);
    let governance_parameters = client.get_governance_params();

    assert_eq!(client.contract_status(), ContractStatus::Active);

    client.schedule_action(&Action::Activate);

    client.pause();
    assert_eq!(
        env.auths(),
        [contract_auth_for(
            &env,
            governance_parameters.warden.unwrap(),
            contract_id.clone(),
            "pause",
            ()
        )]
    );

    assert_eq!(client.contract_status(), ContractStatus::Paused);
    assert_eq!(client.get_scheduled_action(), None);

    let id = client.schedule_action(&Action::Activate);
    client._wait_timelock();
    client.execute_scheduled_action(&id);

    assert_eq!(client.contract_status(), ContractStatus::Active);
}

#[test]
fn test_warden() {
    let env = Env::default();
    env.mock_all_auths();

    let (client, _, _, admin) = build_contract_client(&env);
    let warden = client.get_governance_params().warden.unwrap();

    client.pause();
    assert!(contract_call_authorized_by(&env, &warden));

    let new_warden = Address::generate(&env);
    let id = client.schedule_diff_action(&DiffAction::SetWarden(new_warden.clone()));
    client._wait_timelock();
    client.execute_scheduled_action(&id);

    client.pause();
    assert!(contract_call_authorized_by(&env, &new_warden));

    // remove warden, fallback to admin
    let id = client.schedule_diff_action(&DiffAction::RemoveWarden);
    client._wait_timelock();
    client.execute_scheduled_action(&id);

    client.pause();
    assert!(contract_call_authorized_by(&env, &admin));
}

#[test]
fn test_manager() {
    let env = Env::default();
    env.mock_all_auths();

    let (client, _, _, admin) = build_contract_client(&env);
    let manager = client.get_governance_params().manager.unwrap();

    // manager can ...
    // ... set parameters
    let id = client.schedule_diff_action(&DiffAction::SetMaxStaleness(300));
    assert!(contract_call_authorized_by(&env, &manager));
    // ... cancel set parameters
    client.cancel_scheduled_action(&manager, &id);
    assert!(contract_call_authorized_by(&env, &manager));
    // ... set parameters
    let id = client.schedule_diff_action(&DiffAction::SetMaxStaleness(300));
    assert!(contract_call_authorized_by(&env, &manager));

    // admin still can ...
    // ... cancel set parameters
    client.cancel_scheduled_action(&admin, &id);
    assert!(contract_call_authorized_by(&env, &admin));

    // change manager
    let new_manager = Address::generate(&env);
    let id = client.schedule_diff_action(&DiffAction::SetManager(new_manager.clone()));
    client._wait_timelock();
    client.execute_scheduled_action(&id);

    let id = client.schedule_diff_action(&DiffAction::SetMaxStaleness(300));
    assert!(contract_call_authorized_by(&env, &new_manager));
    client.cancel_scheduled_action(&new_manager, &id);

    // remove manager, fallback to admin
    let id = client.schedule_diff_action(&DiffAction::RemoveManager);
    client._wait_timelock();
    client.execute_scheduled_action(&id);

    let id = client.schedule_diff_action(&DiffAction::SetMaxStaleness(300));
    assert!(contract_call_authorized_by(&env, &admin));
    client.cancel_scheduled_action(&admin, &id);
}
