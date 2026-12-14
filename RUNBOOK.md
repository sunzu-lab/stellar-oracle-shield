# Stellar Oracle Shield runbook

Deployment sets the initial administrator, Shield parameters, governance policy, and bounds on the timelock delay. After deployment, the administrator can schedule changes to Shield parameters or governance policy, WASM upgrades, and transfers of administration. If active, the timelock sets when each scheduled change can be executed. When the admin account uses multisig, its signature threshold applies to scheduling and cancellation. The incoming admin authorizes acceptance of a transfer.

Oracle Shield Admin Dashboard provides a user-friendly web interface for governance. Below is a detailed guide for the manual way.

The contract can also be paused immediately by the effective warden (the current admin if no warden is configured). Resuming requires an admin-authorized, timelocked activation. A separate single-signature warden allows emergency intervention without collecting multisig admin signatures.

## Before you start

- Set `NETWORK` to the Stellar CLI network name and `WASM` to the approved WASM file path.
- Set `FEE_PAYER` to a funded single-signature CLI identity for WASM uploads, reads, and public execution calls. In single-signature mode it can be the admin identity.
- For single-signature administration, set `ADMIN_IDENTITY` to the signing CLI identity. For multisig, set `ADMIN` to the admin account's public address. Keep the admin account funded above its minimum balance to cover fees for transactions it sources, including deployment, scheduling, and cancellation.

- If using a dedicated single-signature warden, set `WARDEN_IDENTITY` to its signing CLI identity and `WARDEN` to its public address. Keep the account funded for emergency transactions.

## Multisig

Use independent signers and thresholds > 1 on the admin account to require multiple approvals for admin-authorized actions.

### Prepare a 2-of-3 admin account

Set `MASTER_ACCOUNT` to the CLI identity that holds the fresh admin account's bootstrap signing key. Fund the account for three additional signer entries and transaction fees. Set `SIGNER_1_PUBLIC`, `SIGNER_2_PUBLIC`, and `SIGNER_3_PUBLIC` to three distinct public keys, each different from the bootstrap key. Add them with weight 1 before setting the thresholds.

```bash
for signer in "$SIGNER_1_PUBLIC" "$SIGNER_2_PUBLIC" "$SIGNER_3_PUBLIC"; do
  stellar tx new set-options --network "$NETWORK" \
    --source-account "$MASTER_ACCOUNT" --signer "$signer" --signer-weight 1 || break
done
```

Confirm all three signer entries and their weights on-chain. Verify that each signer controls the corresponding private key before disabling the bootstrap key. The next transaction sets all three thresholds to 2 and the bootstrap key's weight to 0.

```bash
stellar tx new set-options --network "$NETWORK" \
  --source-account "$MASTER_ACCOUNT" --master-weight 0 \
  --low-threshold 2 --med-threshold 2 --high-threshold 2
```

### Sign and submit a multisig transaction

Start with `unsigned.xdr` from the applicable build command below. Set `AUTH_SOURCE` to the public address used as the transaction source. Each signer uses their own signing CLI identity and the same network passphrase.

1. **Builder assembles the proposal.** Simulate the unsigned envelope to add Soroban resource data and authorization entries.
2. **Signer 1 reviews and signs.** Decode the assembled envelope and verify the source account, sequence, fees, operation, target or deployment details, and all arguments. The account whose authorization is required is also the operation source, so expect a Soroban authorization entry that uses source-account credentials. Investigate any separate address authorization entry before signing. Share the network, transaction hash, intended change, and partially signed XDR through the team's signing channel.
3. **Signer 2 independently reviews and signs.** Compare the decoded transaction and its network-specific hash with the approved proposal. Append the second distinct signature to the partially signed XDR. Keep the transaction body identical.
4. **Submit the fully signed envelope.** Confirm the transaction reached `SUCCESS`.

```bash
# Builder
stellar contract invoke --network "$NETWORK" --source-account "$AUTH_SOURCE" \
  --id "$CONTRACT_ID" --build-only -- "$CONTRACT_CALL" > unsigned.xdr
# or
stellar contract deploy --network "$NETWORK" --source-account "$AUTH_SOURCE" \
  --wasm "$WASM" --build-only -- --admin "$AUTH_SOURCE" > unsigned.xdr
stellar tx simulate --network "$NETWORK" --source-account "$AUTH_SOURCE" \
  unsigned.xdr > assembled.xdr

# Signer 1
stellar xdr decode --type TransactionEnvelope assembled.xdr
stellar tx hash --network "$NETWORK" assembled.xdr
stellar tx sign --network "$NETWORK" --sign-with-key "$SIGNER_1_IDENTITY" \
  assembled.xdr > partial.xdr

# Signer 2
stellar xdr decode --type TransactionEnvelope partial.xdr
stellar tx hash --network "$NETWORK" partial.xdr
stellar tx sign --network "$NETWORK" --sign-with-key "$SIGNER_2_IDENTITY" \
  partial.xdr > signed.xdr

# Submitter
stellar tx send --network "$NETWORK" signed.xdr
```

Coordinate the source account's next sequence number while collecting signatures. If the sequence is consumed, or any signed field needs to change, rebuild and collect fresh signatures. 

## Create a contract instance

The constructor authorizes `admin` during deployment. Optional constructor arguments take effect immediately, so review them before signing.

| Constructor flag | Default if omitted | What to supply |
| --- | --- | --- |
| `--admin` | Required | Single-signature or multisig Stellar account address. |
| `--parameters` | No operators, `max_staleness: 3600`, `max_deviation: 5`, `quorum: 0` | JSON with all four fields. Use `"operators": {}` for an empty set, or map each operator address to `"void"`. |
| `--governance_parameters` | `timelock_delay_seconds: 172800`, `execution_window_seconds: 172800`, `warden: null` | JSON with both timing fields in seconds and `warden` (address or `null`). |
| `--governance_constraints` | `min_timelock_delay_seconds: 86400`, `max_timelock_delay_seconds: 604800` | JSON with both bounds, in seconds. The deployed interface has no setter for these constraints. |

For example, to start with one operator and quorum 1, replace `G_REPLACE_WITH_OPERATOR_ADDRESS` in `parameters.json` with the operator's full public address.

```json
{
  "max_staleness": 900,
  "max_deviation": 5,
  "operators": {
    "G_REPLACE_WITH_OPERATOR_ADDRESS": "void"
  },
  "quorum": 1
}
```

To override the defaults, append the relevant flags **after** `--` on either deployment command. For example, append `--parameters "$(cat parameters.json)"` to use the file above. A governance example is `--governance_parameters '{"timelock_delay_seconds":86400,"execution_window_seconds":172800,"warden":null}'`.
See the [README](README.md) for details on how each parameter affects the contract.

### Single signature

```bash
ADMIN=$(stellar keys public-key "$ADMIN_IDENTITY")
CONTRACT_ID=$(stellar contract deploy --network "$NETWORK" \
  --source-account "$ADMIN_IDENTITY" --wasm "$WASM" -- --admin "$ADMIN")
```

The CLI uploads the WASM and deploys the instance. For a default deployment on `testnet`, `mainnet`, or `futurenet`, the repository helper `./deploy "$NETWORK" "$ADMIN_IDENTITY"` uses the repository's build output and saves the local contract alias.

### Multisig

Upload the approved WASM using `FEE_PAYER` and confirm the returned hash matches the approved artifact. Build the deployment using the multisig admin account as the source. Keep the local WASM available so the CLI can parse the constructor arguments.

```bash
stellar contract upload --network "$NETWORK" --source-account "$FEE_PAYER" --wasm "$WASM"

AUTH_SOURCE=$ADMIN
stellar contract deploy --network "$NETWORK" --source-account "$AUTH_SOURCE" \
  --wasm "$WASM" --build-only \
  -- --admin "$ADMIN" > unsigned.xdr
```

Follow the [multisig signing procedure](#sign-and-submit-a-multisig-transaction). 

### Verify the deployment

Use the full contract ID for subsequent writes. Confirm the deployed WASM hash, the version, the active parameters, and the governance policy.

```bash
stellar contract info hash --network "$NETWORK" --id "$CONTRACT_ID"

shield_read() {
  stellar contract invoke --network "$NETWORK" --source-account "$FEE_PAYER" \
    --id "$CONTRACT_ID" --send=no -- "$@"
}

shield_read version
shield_read get_parameters
shield_read get_governance_params
shield_read get_governance_constraints
shield_read contract_status
```

Confirm the status is `Active` and the governance parameters contain the intended warden. Check the deployment transaction and constructor events for the intended admin address. With default parameters, register the operators through governance before their first publication.


## Schedule, execute, or cancel a change

| Change | Schedule | Read pending | Execute after timelock | Cancel as current admin |
| --- | --- | --- | --- | --- |
| Shield parameters | `schedule_set_parameters` or a helper below | `get_scheduled_parameters` | `execute_set_parameters` | `cancel_set_parameters` |
| Governance policy | `schedule_set_governance_params` | `get_scheduled_governance_params` | `execute_set_governance_params` | `cancel_set_governance_params` |
| WASM upgrade | `schedule_upgrade` | `get_scheduled_upgrade` | `execute_upgrade` | `cancel_upgrade` |
| Admin transfer | `schedule_admin_transfer` | `get_scheduled_admin` | `execute_admin_transfer` (incoming admin) | `cancel_admin_transfer` |

1. **Review.** Read active settings, governance policy, and the relevant pending slot. Each row has one slot. All Shield parameter helpers share the same slot. If several values need to change together, schedule the complete parameter set in one transaction.
2. **Schedule.** Submit with the current admin's authorization.
3. **Wait.** Execute once the network ledger timestamp is at least `valid_after`. The contract sets it using the timelock in force when the schedule transaction landed, including for a change to the timelock itself. Pending entries use temporary storage. Their TTL is set in ledgers using a five-second ledger estimate for the delay plus execution window, so the configured window is approximate. Plan to execute soon after unlock.
4. **Execute or cancel.** Recheck the pending value just before execution. The argument-free execute call applies whatever is in the pending slot. Any funded account can execute the first three rows without admin authorization. For a cancellation, submit the cancel call using the current admin's signing mode as soon as the decision is made. The admin can cancel while the entry exists, including during the timelock. After unlock, execution may win the race.
5. **Verify.** Confirm the transaction succeeded, check the active value or installed WASM hash, and verify the pending slot is empty. For operational changes, check representative pairs using fresh operator reports.

### Send a parameter change in either mode

The example changes maximum report age to 900 seconds. Run the command for your signing mode.

```bash
# Single signature
shield_admin_send schedule_set_max_staleness --max_staleness 900

# Multisig
AUTH_SOURCE=$ADMIN
shield_admin_build schedule_set_max_staleness --max_staleness 900 > unsigned.xdr
```

For multisig, run the [signing procedure](#sign-and-submit-a-multisig-transaction) to submit the schedule. Use the same direct or multisig pattern for the other schedule and cancel calls.

After the timelock, execute and verify the change in either mode.

```bash
shield_read get_scheduled_parameters
# Run after the ledger reaches valid_after.
shield_execute execute_set_parameters
shield_read get_parameters
shield_read get_scheduled_parameters
```

### Command helpers

Define these helpers once for the target contract. The multisig builder uses the admin address rather than identity as the signature is done in next steps by signers. The admin signing key need not be available to the builder.

```bash
shield_admin_send() {
  stellar contract invoke --network "$NETWORK" --source-account "$ADMIN_IDENTITY" \
    --id "$CONTRACT_ID" --send=yes -- "$@"
}

shield_admin_build() {
  stellar contract invoke --network "$NETWORK" --source-account "$ADMIN" \
    --id "$CONTRACT_ID" --build-only -- "$@"
}

shield_execute() {
  stellar contract invoke --network "$NETWORK" --source-account "$FEE_PAYER" \
    --id "$CONTRACT_ID" --send=yes -- "$@"
}
```

### Shield parameters and operators

| To change | Schedule call and argument |
| --- | --- |
| Several settings together | `schedule_set_parameters --parameters "$(cat parameters.json)"` |
| Maximum report age in seconds | `schedule_set_max_staleness --max_staleness 900` |
| Maximum distance from the median in score points | `schedule_set_max_deviation --max_deviation 5` |
| Minimum number of agreeing fresh reports | `schedule_set_quorum --quorum 2` |
| Add an operator | `schedule_add_operator --operator "$OPERATOR"` |
| Remove an operator | `schedule_remove_operator --operator "$OPERATOR"` |
| Replace all operators | `schedule_set_operators --operators "$(cat operators.json)"` |

Use the same address-to-`"void"` JSON map for `operators.json` as for the `operators` field. Quorum cannot exceed the number of registered operators. Before raising quorum or removing an operator, check that enough remaining operators can publish fresh, agreeing scores for each monitored pair. Registering an operator and raising quorum together is valid, but the new operator can only publish after registration takes effect.

### Governance policy

Read `get_governance_params` and `get_governance_constraints` before proposing a change. The call replaces the complete governance parameter set: preserve the existing warden address unless intentionally changing or removing it. The example below explicitly selects the admin fallback (`null`). The example uses values within the default constraints. Run the command for your signing mode.

```bash
GOVERNANCE_PARAMS='{"timelock_delay_seconds":86400,"execution_window_seconds":172800,"warden":null}'

# Single signature
shield_admin_send schedule_set_governance_params --parameters "$GOVERNANCE_PARAMS"

# Multisig
shield_admin_build schedule_set_governance_params --parameters "$GOVERNANCE_PARAMS" > unsigned.xdr
```

For multisig, sign and submit the resulting envelope as in [multisig signing procedure](#sign-and-submit-a-multisig-transaction). The delay must be within the configured inclusive bounds. The execution window must be at least 3,600 seconds, and the ledger TTL estimate for delay plus window must fit the network's storage limit. After the current timelock elapses, run `shield_execute execute_set_governance_params` and verify `get_governance_params`. Existing pending entries retain their original unlock time and TTL.

### Upgrade the WASM

1. Check the current WASM hash, version, active configuration, and other pending slots. Build and test the approved release. Rehearse the upgrade on testnet with representative existing state.
2. Upload the new WASM with the funded fee payer and compare the returned hash with the approved artifact hash. Set `NEW_WASM_HASH` to that 32-byte hex hash.

   ```bash
   stellar contract info hash --wasm "$WASM"
   stellar contract upload --network "$NETWORK" --source-account "$FEE_PAYER" --wasm "$WASM"
   ```

3. Use the applicable admin helper with `schedule_upgrade --new_wasm_hash "$NEW_WASM_HASH"`. Check `get_scheduled_upgrade` and record the unlock time.
4. Run `shield_execute execute_upgrade` after unlock. The contract ID stays the same. Upgrade execution clears pending Shield parameter, governance policy, and admin-transfer operations. Coordinate their disposition before executing.

### Transfer admin to a different account

Use the current admin's signing mode to submit `schedule_admin_transfer --new_admin "$NEW_ADMIN"`. Set `NEW_ADMIN` to the incoming account's public address. Verify `get_scheduled_admin` and the unlock time. After unlock, use the incoming admin as the source for `execute_admin_transfer`.

```bash
# Single-signature incoming admin
stellar contract invoke --network "$NETWORK" --source-account "$NEW_ADMIN_IDENTITY" \
  --id "$CONTRACT_ID" --send=yes -- execute_admin_transfer

# Multisig incoming admin
ADMIN=$NEW_ADMIN
shield_admin_build execute_admin_transfer > unsigned.xdr
```

For multisig, follow the [signing procedure](#sign-and-submit-a-multisig-transaction) with the incoming account's signers. The current admin retains control until successful acceptance. Acceptance clears any pending Shield parameter, governance policy, and upgrade operations. Verify the admin address in the successful acceptance event.

## Pause and resume the contract

### Configure or rotate the warden

The warden is an optional address in `GovernanceParameters`, not a separate administrator. When set, only that address can authorize `stop_contract`; the admin is not an alternative unless it is the configured address. When unset, the current admin authorizes the stop, using its normal signing threshold. The warden role alone cannot schedule or cancel activation or change governance settings.

At deployment, include the warden in the constructor governance JSON. For an existing instance, use the same JSON with `schedule_set_governance_params` and execute it through the normal governance procedure. For example, using the default timing values (replace them with the current values for an existing instance):

```bash
WARDEN=$(stellar keys public-key "$WARDEN_IDENTITY")
GOVERNANCE_PARAMS='{"timelock_delay_seconds":172800,"execution_window_seconds":172800,"warden":"'"$WARDEN"'"}'

# Constructor argument (append after -- on the deployment command):
# --governance_parameters "$GOVERNANCE_PARAMS"

# Existing instance: single-signature admin
shield_admin_send schedule_set_governance_params --parameters "$GOVERNANCE_PARAMS"

# Existing instance: multisig admin (alternative)
AUTH_SOURCE=$ADMIN
shield_admin_build schedule_set_governance_params --parameters "$GOVERNANCE_PARAMS" > unsigned.xdr
```

For multisig, follow the [signing procedure](#sign-and-submit-a-multisig-transaction). After unlock, execute `shield_execute execute_set_governance_params` and verify `shield_read get_governance_params`. To remove the dedicated warden, schedule the full governance parameters with `"warden":null`. The previous effective warden retains its authority until the change executes. If no warden is configured, an admin transfer also changes the effective warden; an explicitly configured warden remains independent of the admin address.

Keep the dedicated key protected but available to the emergency responder. A compromised warden can disrupt service by pausing it repeatedly, and replacing it is subject to governance delay. Rehearse emergency signing on testnet.

### Emergency pause

Confirm the network, contract ID and effective warden. If the incident requires immediate action, do not delay the stop for nonessential investigation.

```bash
shield_read get_governance_params
shield_read contract_status

# Dedicated single-signature warden
stellar contract invoke --network "$NETWORK" --source-account "$WARDEN_IDENTITY" \
  --id "$CONTRACT_ID" --send=yes -- stop_contract

# No dedicated warden: single-signature admin (alternative)
shield_admin_send stop_contract

# No dedicated warden: multisig admin (alternative)
AUTH_SOURCE=$ADMIN
shield_admin_build stop_contract > unsigned.xdr
```

For the multisig case, sign and submit using the normal procedure. If the dedicated warden itself is multisig, build the invocation with its address as `AUTH_SOURCE` and use its own signers instead.

Once confirmed, the stop takes effect without a timelock. Verify:

```bash
shield_read contract_status
```

Expect `Paused`. Record the transaction hash and status-change event, notify operators and downstream consumers, and check for outstanding activation proposals.

While paused, score publication (including batch publication) and the consumer calls `get_score` and `get_status` fail with `ContractPaused` (713). Governance and `contract_status` remain accessible. Pausing does not erase existing reports; they continue to age. Downstream applications should handle the error explicitly rather than treat it as a valid score.

**Important:** `stop_contract` does not cancel a pending activation. An already authorized activation can still execute when eligible, even after another stop. If the incident is ongoing, have the admin cancel any outstanding activation immediately; after unlock, public execution can race cancellation. Monitor the status until the incident is resolved.

### Resume after an incident

1. Resolve the incident and review active parameters, warden configuration, operator readiness and pending governance changes. Coordinate with downstream consumers before resuming.
2. Schedule activation using the current admin's signing mode. The warden role alone cannot authorize this step.

```bash
# Single signature
shield_admin_send schedule_activation

# Multisig (alternative)
AUTH_SOURCE=$ADMIN
shield_admin_build schedule_activation > unsigned.xdr
```

For multisig, follow the [signing procedure](#sign-and-submit-a-multisig-transaction). Record the scheduling transaction, activation initiation event and unlock time based on the ledger timestamp and active timelock at scheduling. There is no public pending-activation getter in this interface; track the proposal through transaction history and events, including cancellation and execution. The normal temporary-storage execution window applies.

3. After unlock, any funded account can execute the authorized activation. No further admin or warden signature is required.

```bash
shield_execute execute_activation
shield_read contract_status
```

4. Confirm `Active` and the status-change event. Have operators publish fresh reports and verify representative pairs meet freshness and quorum requirements before declaring service restored. Activation alone does not refresh reports.

### Cancel a pending activation

If recovery is not ready or a proposal was scheduled in error, cancel it with the current admin before it can execute.

```bash
# Single signature
shield_admin_send cancel_activation

# Multisig (alternative)
AUTH_SOURCE=$ADMIN
shield_admin_build cancel_activation > unsigned.xdr
```

For multisig, sign and submit using the normal procedure. Confirm the cancellation transaction and event, then read `contract_status`. Cancellation does not itself pause the contract; if activation has already executed, use `stop_contract` again if needed.

## Troubleshooting

| Result | Response |
| --- | --- |
| `TimeLocked` (709) | Compare the ledger timestamp with `valid_after` from the scheduling event. Retry after unlock. |
| `Expired` (710) | Check the pending getter and transaction history. If the entry expired and the change is still needed, obtain fresh admin authorization to schedule it again. |
| `ScheduledOperationInProgress` (711) | Inspect the pending slot. Execute the intended change when eligible, or cancel it with the current admin before scheduling a replacement. |
| `InvalidParam` (712) | Check quorum against the operator count, governance bounds, the minimum execution window, and the network's maximum storage TTL. |
| `ContractPaused` (713) | Read `contract_status`. If paused, coordinate with the incident owner and follow the activation procedure; do not retry scoring calls until active. |
| Bad authorization or bad sequence | Check target network, source account, eligible signer weights, transaction signatures, and on-chain sequence. Reassemble and collect fresh signatures if the transaction body changes. |

## References

- [Stellar signatures and multisig](https://developers.stellar.org/docs/learn/fundamentals/transactions/signatures-multisig)
- [Stellar smart contract authorization](https://developers.stellar.org/docs/learn/fundamentals/contract-development/authorization)
- [Upload WASM bytecode](https://developers.stellar.org/docs/tools/cli/cookbook/upload-wasm)
- [Stellar Oracle Shield](README.md)
