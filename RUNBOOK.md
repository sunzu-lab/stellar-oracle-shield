# Stellar Oracle Shield runbook

Deployment sets the initial administrator, Shield parameters, governance policy, and immutable bounds on the timelock delay. After deployment, parameters changes, governance changes, WASM upgrades and administration transfer  use the `Action` / `DiffAction` timelocked API. Only one action may be pending at a time. Scheduling and cancellation require the current administrator's authorization. Execution is public except for administration transfers, which must be accepted by the incoming administrator.

The effective warden (the current admin if no warden is configured) can pause the Shield immediately. Resuming requires an administrator-authorized, timelocked `Activate` action. A separate single-signature warden enables emergency intervention without collecting multisig admin signatures.

The Oracle Shield Admin Dashboard provides a web interface for governance. This runbook describes the equivalent manual operations and the off-chain jobs required to maintain and monitor a deployment.

## Roles and responsibilities

| Role | Shortname | On-chain authority | Operational responsibilities |
| --- | --- | --- | --- |
| Current administrator (single signature or multisig) | admin | Schedule any supported action, cancel the pending action | Approve the exact change and its target network, review parameter/upgrade risks, coordinate signing, resolve competing proposals, approve recovery and rotate keys. |
| Admin signers (multisig) | | Collectively authorize the admin account's actions according to its thresholds. | Independently review the network, transaction envelope, action payload and action ID before signing; protect keys and coordinate sequence numbers. |
| Warden (single signature) | warden | Immediately pause the contract; no governance authority from this role alone. | Maintain an available and protected emergency key, stop during incidents, notify the admin and monitor until recovery. |
| Incoming administrator | | Authorize execution of the pending `AdminTransfer`. | Verify the proposed transfer and action ID, demonstrate control of the new account and ensure the new admin is funded and operational. |
| Scoring operator | operator | Publish scores for monitored pairs when registered and the contract is active. | Publish accurate, fresh reports; monitor own submissions, balances and publication lag; investigate failed or missing reports. |
| Executor | | Read state; execute eligible non-transfer actions; | Check the confirmed pending action and ID, execute approved actions in their window. |
| Maintenance Fee Payer | | submit network TTL extensions or restores. | Keep the instance and WASM live, fund maintenance and confirm results. |
| Off-chain monitor / incident responder | | No privileged contract authorization required for reads or ingestion. | Track proposal windows, TTL, governance and scoring events, RPC availability and pair health; alert responsible owners and coordinate incident response. |
| Protocol consumer / integrator | | Read scores and statuses without admin or operator privileges. | Enforce the consuming protocol's risk policy; fail closed or restrict sensitive operations if health is unavailable or unsafe. |

## Before you start

- Set `NETWORK` to the Stellar CLI network name and `WASM` to the approved WASM file path. Record the expected WASM hash, contract ID and contract version.
- Set `FEE_PAYER` to a funded single-signature CLI identity for WASM uploads, reads, public execution and TTL maintenance. In single-signature mode it can be the admin identity, but a separate maintenance identity is preferable.
- For single-signature administration, set `ADMIN_IDENTITY` to the signing CLI identity. For multisig, set `ADMIN` to the admin account's public address. Keep the admin account funded above its minimum balance for transactions it sources, including deployment, scheduling and cancellation.
- If using a dedicated single-signature warden, set `WARDEN_IDENTITY` to its signing CLI identity and `WARDEN` to its public address. Keep the account funded for emergency transactions.
- For each monitored pair, record the base and quote Stellar Asset Contract (SAC) addresses, registered operators, publication cadence, and downstream incident contacts.
- Check the target network's RPC health, storage TTL limits and available contract interface. Test the chosen CLI and SDK versions on testnet before using them on production deployments.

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

Start with `unsigned.xdr` from the applicable build command in the deployment or action sections below. Set `AUTH_SOURCE` to the public address used as the transaction source. Each signer uses their own signing CLI identity and the same network passphrase.

1. **Builder assembles the proposal.** Simulate the unsigned envelope to add Soroban resource data and authorization entries.
2. **Signer 1 reviews and signs.** Decode the assembled envelope and verify the source account, sequence, fees, operation, target or deployment details, and all arguments. The account whose authorization is required is also the operation source, so expect a Soroban authorization entry that uses source-account credentials. Investigate any separate address authorization entry before signing. Share the network, transaction hash, intended change, and partially signed XDR through the team's signing channel.
3. **Signer 2 independently reviews and signs.** Compare the decoded transaction and its network-specific hash with the approved proposal. Append the second distinct signature to the partially signed XDR. Keep the transaction body identical.
4. **Submit the fully signed envelope.** Confirm the transaction reached `SUCCESS`.

```bash
# Builder: use the unsigned.xdr created for the approved operation below.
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

Use the full contract ID for subsequent writes. Confirm the deployed WASM hash, the version, the active parameters, the governance policy.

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
shield_read get_scheduled_action
shield_read contract_status
```

Confirm the status is `Active` and the governance parameters contain the intended warden. Check the deployment transaction and constructor events for the intended admin address. With default parameters, register the operators through governance before their first publication. Record the contract ID and approved WASM hash in the deployment inventory and register both with the TTL and event-monitoring jobs.

## Schedule, execute, or cancel a change

| Change | `Action` variant | `DiffAction` alternatives |
| --- | --- | --- |
| Shield parameters | `SetParameters(Parameters)` | `SetMaxStaleness`, `SetMaxDeviation`, `SetQuorum`, `AddOperator`, `RemoveOperator`, `SetOperators` |
| Governance policy | `SetGovernanceParameters(GovernanceParameters)` | `SetTimeLockDelaySeconds`, `SetExecutionWindowSeconds`, `SetWarden`, `RemoveWarden` |
| WASM upgrade | `Upgrade(BytesN<32>)` | — |
| Admin transfer | `AdminTransfer(Address)` | — |
| Resume service | `Activate` | — |

All actions share the same lifecycle:

- `schedule_action(action)` or `schedule_diff_action(diff_action)` returns a `u32` action ID.
- `get_scheduled_action()` returns the pending `TimeLockedAction` (action, ID, `valid_after`, `valid_until`), or no value.
- `execute_scheduled_action(id)` executes the matching action when eligible.
- `cancel_scheduled_action(id)` cancels the matching action with current admin authorization.

### Command helpers

Define these helpers once for the target contract, in addition to `shield_read` above. The multisig builder uses the admin address, not a local private key.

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

### Standard action workflow

1. **Review.** Query the active parameters, governance policy and `get_scheduled_action`. Only one action may be scheduled at a time: resolve any existing action before scheduling a new one. Use the complete parameter set to modify several related fields atomically. A `DiffAction` is converted to a complete action and validated against the active configuration at scheduling time.
2. **Schedule.** Submit using the current admin's signing mode. For multisig, follow the [multisig signing procedure](#sign-and-submit-a-multisig-transaction). Wait for `SUCCESS`.
3. **Record and inspect.** Read `get_scheduled_action` after confirmation. Check the full action and record its ID, timestamps, contract ID, network, transaction hash and approvers. The ID is the scheduling ledger sequence; take it from confirmed state or the successful transaction/event, not the preflight simulation. It is not a globally unique identifier and assumes the administrative submission workflow schedules at most one proposal for a given contract per ledger. Use the same admin account as transaction source for scheduling and cancellation; avoid concurrent governance submissions through separate relayers or channel accounts. Always compare the full action too.
4. **Wait and monitor.** Execution is permitted only while the network ledger timestamp is within `[valid_after, valid_until]`, inclusive, and the temporary entry is still live. The timing uses the governance policy in force at scheduling, even when the action itself changes that policy. Plan to execute soon after unlock.
5. **Execute or cancel.** Immediately before submitting, compare the current pending action, ID and timestamps with the approved record. Do not blindly substitute a new ID after a mismatch. Anyone can execute an eligible action except `AdminTransfer`, which requires the incoming admin's authorization. Only the current admin may cancel, including before unlock or after the window closes if the entry still exists. Once unlocked, execution can race cancellation.
6. **Verify.** Confirm success; inspect the action-specific event and active state (or installed WASM hash). Verify the pending action is empty or investigate any replacement. For operational changes, verify representative pairs using fresh operator reports. Archive the result in the change record.

### Send a parameter change in either mode

The example changes the maximum report age to 900 seconds.

```bash
shield_read get_parameters
shield_read get_scheduled_action

# Single signature
shield_admin_send schedule_diff_action --diff-action '{"SetMaxStaleness":900}'

# Or multisig
AUTH_SOURCE=$ADMIN
shield_admin_build schedule_diff_action --diff-action '{"SetMaxStaleness":900}' > unsigned.xdr
```

For multisig, sign and submit the envelope as described above. Once confirmed, run:

```bash
shield_read get_scheduled_action
# Set ACTION_ID to the numeric id returned by the confirmed pending action.
# Wait until valid_after, then execute before valid_until.
shield_execute execute_scheduled_action --id "$ACTION_ID"
shield_read get_parameters
shield_read get_scheduled_action
```

To cancel instead of executing, use the same confirmed ID:

```bash
# Single signature
shield_admin_send cancel_scheduled_action --id "$ACTION_ID"

# Or multisig
AUTH_SOURCE=$ADMIN
shield_admin_build cancel_scheduled_action --id "$ACTION_ID" > unsigned.xdr
```

Confirm cancellation and check the pending getter again. If the operation is no longer pending, investigate whether it executed, was cancelled or expired rather than retrying with an unrelated ID.

### Shield parameters and operators

Pass the following call and argument to the appropriate admin helper, then follow the common action workflow.

| To change | Schedule call and argument |
| --- | --- |
| Several settings together | `schedule_action --action "{\"SetParameters\":$(cat parameters.json)}"` |
| Maximum report age in seconds | `schedule_diff_action --diff-action '{"SetMaxStaleness":900}'` |
| Maximum distance from the median in score points | `schedule_diff_action --diff-action '{"SetMaxDeviation":5}'` |
| Minimum number of agreeing fresh reports | `schedule_diff_action --diff-action '{"SetQuorum":2}'` |
| Add an operator | `schedule_diff_action --diff-action "{\"AddOperator\":\"$OPERATOR\"}"` |
| Remove an operator | `schedule_diff_action --diff-action "{\"RemoveOperator\":\"$OPERATOR\"}"` |
| Replace all operators | `schedule_diff_action --diff-action "{\"SetOperators\":$(cat operators.json)}"` |

Use the same address-to-`"void"` JSON map for `operators.json` as for the `operators` field. Quorum cannot exceed the number of registered operators. Before raising quorum or removing an operator, check that enough eligible operators can publish fresh, agreeing scores for each monitored pair. Registering an operator and raising quorum together is valid, but the operator can publish only once registration takes effect. Review the risk of losing consensus during the transition.

### Governance policy

Read `get_governance_params` and `get_governance_constraints` before proposing a change. A full `SetGovernanceParameters` action replaces the complete set; retain the existing warden unless intentionally changing or removing it.

```bash
# Example using both timing fields and the admin fallback for warden (null).
GOVERNANCE_PARAMS='{"timelock_delay_seconds":86400,"execution_window_seconds":172800,"warden":null}'

# Single signature
shield_admin_send schedule_action --action "{\"SetGovernanceParameters\":$GOVERNANCE_PARAMS}"

# Or multisig
AUTH_SOURCE=$ADMIN
shield_admin_build schedule_action --action "{\"SetGovernanceParameters\":$GOVERNANCE_PARAMS}" > unsigned.xdr
```

To change only one timing field, use `schedule_diff_action --diff-action '{"SetTimeLockDelaySeconds":86400}'` or `schedule_diff_action --diff-action '{"SetExecutionWindowSeconds":172800}'`. These preserve the other active governance settings.

The default delay and execution window are each 172,800 seconds (two days). The default immutable delay bounds are one and seven days. The execution window must be at least 3,600 seconds, and the estimated TTL for delay plus window must fit the network's allowed storage lifetime. Follow the normal scheduling and execution procedure, then verify the active settings. A timing change does not change the execution window of the action that carries it.

### Upgrade the WASM

1. Check the existing WASM hash, version, active configuration and pending action. Build and test the approved release. Rehearse the upgrade and migration on testnet with representative existing state.
2. Upload the new WASM with the funded fee payer and compare the returned hash with the approved artifact. Set `NEW_WASM_HASH` to that 32-byte hexadecimal hash.

   ```bash
   stellar contract info hash --wasm "$WASM"
   stellar contract upload --network "$NETWORK" --source-account "$FEE_PAYER" --wasm "$WASM"
   ```

3. Check that the uploaded WASM will remain live through the execution window; register its hash with TTL monitoring. Submit using the applicable admin helper:

   ```bash
   shield_admin_send schedule_action --action "{\"Upgrade\":\"$NEW_WASM_HASH\"}"
   # Or use shield_admin_build with the same arguments and multisig signing.
   ```

4. Inspect `get_scheduled_action` and record the confirmed ID and timestamps. After unlock, execute `shield_execute execute_scheduled_action --id "$ACTION_ID"`.
5. The contract ID stays the same. Verify the installed WASM hash, version, governance settings, status and representative pair reads. Update off-chain SDKs and event decoders for the new specification. Ensure TTL maintenance now tracks the installed WASM hash.

For a single-signature admin, the repository's `./schedule_upgrade "$NETWORK" "$ADMIN_IDENTITY"` helper uploads the repository build output and schedules the `Upgrade` action; execute the confirmed action ID separately.

### Transfer admin to a different account

Set `NEW_ADMIN` to the incoming account's public address. Use the current admin's signing mode to submit:

```bash
shield_admin_send schedule_action --action "{\"AdminTransfer\":\"$NEW_ADMIN\"}"
# Or use shield_admin_build and the current admin's multisig signing procedure.
```

Verify the confirmed action and its ID, and wait until it is executable. The current administrator retains authority until the incoming administrator successfully accepts.

```bash
# Single-signature incoming admin
stellar contract invoke --network "$NETWORK" --source-account "$NEW_ADMIN_IDENTITY" \
  --id "$CONTRACT_ID" --send=yes -- execute_scheduled_action --id "$ACTION_ID"

# Multisig incoming admin: build with the incoming account, not the current admin.
AUTH_SOURCE=$NEW_ADMIN
stellar contract invoke --network "$NETWORK" --source-account "$AUTH_SOURCE" \
  --id "$CONTRACT_ID" --build-only -- execute_scheduled_action --id "$ACTION_ID" > unsigned.xdr
```

For multisig, follow the signing procedure using the incoming account's signers. Confirm `AdminTransfered`, check the pending action, and update the operations inventory and signing responsibilities only after success. Transfer does not change an explicitly configured warden; when the warden is unset, the new administrator becomes the effective warden.

## Pause and resume the contract

### Configure or rotate the warden

The warden is an optional address in `GovernanceParameters`, not a separate administrator. When set, only that address may authorize `pause`; the administrator is not an alternative unless it is the configured address. When unset, the current admin authorizes the stop, using its normal signing threshold. The warden role alone cannot schedule or cancel actions or change governance settings.

At deployment, include the warden in the constructor governance JSON. For an existing instance, schedule the full governance parameters, preserving the current timing settings. The example uses default timing values; replace them with the current values.

```bash
WARDEN=$(stellar keys public-key "$WARDEN_IDENTITY")
GOVERNANCE_PARAMS='{"timelock_delay_seconds":172800,"execution_window_seconds":172800,"warden":"'"$WARDEN"'"}'

# Constructor argument (append after -- on the deployment command):
# --governance_parameters "$GOVERNANCE_PARAMS"

# Existing instance: single-signature admin
shield_admin_send schedule_action --action "{\"SetGovernanceParameters\":$GOVERNANCE_PARAMS}"

# Or multisig
AUTH_SOURCE=$ADMIN
shield_admin_build schedule_action --action "{\"SetGovernanceParameters\":$GOVERNANCE_PARAMS}" > unsigned.xdr
```

Follow the common governance procedure using the confirmed action ID. Verify `get_governance_params`. To remove the dedicated warden, set `"warden":null` in the complete parameter set. The previous effective warden retains its authority until the change executes.

Keep the dedicated key protected but available to the emergency responder. A compromised warden can disrupt service by pausing it repeatedly, and replacing it is subject to governance delay. Rehearse emergency signing on testnet.

### Emergency pause

Confirm the target network, contract ID and effective warden. If immediate intervention is necessary, do not delay the stop for nonessential investigation.

```bash
shield_read get_governance_params
shield_read contract_status

# Dedicated single-signature warden
stellar contract invoke --network "$NETWORK" --source-account "$WARDEN_IDENTITY" \
  --id "$CONTRACT_ID" --send=yes -- pause

# No dedicated warden: single-signature admin (alternative)
shield_admin_send pause

# No dedicated warden: multisig admin (alternative)
AUTH_SOURCE=$ADMIN
shield_admin_build pause > unsigned.xdr
```

For multisig, sign and submit using the normal procedure. If the dedicated warden is multisig, use its address as the source and its own signers.

Once confirmed, verify `shield_read contract_status` returns `Paused`. Record the transaction hash and contract status event; notify operators, the administrator and downstream consumers. While paused, scoring reads and publications fail with `ContractPaused`. Governance functions and the contract status getter remain available. Existing reports continue to age; do not treat a paused Shield as returning a valid score.

### Resume after an incident

1. Resolve the incident and review active parameters, effective warden, operator readiness and pending governance changes. Coordinate with downstream consumers before resuming.
2. Make sure the shared pending action slot is clear. Schedule the unit action `Activate` using the current admin's signing mode. The warden role alone cannot authorize recovery.

```bash
# Single signature
shield_admin_send schedule_action --action '"Activate"'

# Or multisig
AUTH_SOURCE=$ADMIN
shield_admin_build schedule_action --action '"Activate"' > unsigned.xdr
```

3. For multisig, sign and submit the envelope. Read `get_scheduled_action`, verify the activation and record the confirmed ID and its execution window.
4. After unlock, any funded account may execute the activation. No further admin or warden signature is required.

```bash
shield_execute execute_scheduled_action --id "$ACTION_ID"
shield_read contract_status
shield_read get_scheduled_action
```

5. Confirm `Active` and the contract status event. Have operators publish fresh reports and verify representative pairs meet freshness and quorum requirements before declaring service restored. Activation alone does not refresh reports.

### Cancel a pending activation

If recovery is not ready, the administrator can cancel the matching `Activate` action ID through the standard cancellation workflow.

```bash
# Single signature
shield_admin_send cancel_scheduled_action --id "$ACTION_ID"

# Or multisig
AUTH_SOURCE=$ADMIN
shield_admin_build cancel_scheduled_action --id "$ACTION_ID" > unsigned.xdr
```

Confirm cancellation and recheck the pending action and contract status. Cancellation does not itself pause the Shield: if activation has already executed and the incident is ongoing, the effective warden must stop the contract again.

## Score publication and health checks

Each registered operator publishes independently. Set `OPERATOR_IDENTITY` to the signing identity, `OPERATOR` to its public address, and `BASE` and `QUOTE` to the monitored SAC addresses.

```bash
stellar contract invoke --network "$NETWORK" --source-account "$OPERATOR_IDENTITY" \
  --id "$CONTRACT_ID" --send=yes -- set_score \
  --operator "$OPERATOR" --base "$BASE" --quote "$QUOTE" --score 82

shield_read get_score --base "$BASE" --quote "$QUOTE"
shield_read get_status --base "$BASE" --quote "$QUOTE"
```

Operators should publish well before `max_staleness` is reached, allowing for transaction retries and ledger delays. Use `set_scores` to batch reports where appropriate. A successful publication does not guarantee that the aggregate is available or that quorum has been reached. Consumers must check current health independently.

## TTL management

Stellar storage lifetimes are measured in **ledgers**, not seconds. Maintain a separate off-chain TTL keeper for each deployed Shield. The keeper can use the funded maintenance identity; extending TTL does not require the administrator's authorization.

| Ledger entry | Storage / lifetime | Maintenance policy |
| --- | --- | --- |
| Contract instance (admin, parameters, governance settings and status) | Instance storage; archived when TTL expires | Monitor and extend proactively. Restore if archived; never redeploy merely to recover archived state. |
| Installed WASM code | Separate code entry keyed by WASM hash; archived when TTL expires | Monitor and extend separately from the instance; refresh the installed hash after upgrades. |
| Uploaded WASM for a pending upgrade | Separate code entry | Ensure it remains available until the upgrade executes; check both the old and new hashes during the timelock. |
| Scheduled action | Temporary storage; deleted when its TTL expires | The contract extends its TTL when scheduling. Do not routinely extend it off-chain. Monitor its actual lifetime and execute within the timestamp window. If lost to TTL expiry, schedule a fresh authorized action. |
| Operator score records | Temporary storage; deleted when TTL expires | Operators maintain freshness by publishing reports. Never extend stale records as a substitute for publication. |

The Shield does not automatically maintain the instance or WASM TTL on ordinary calls. A temporary entry that has expired cannot be restored; instance and code entries can be restored from archival storage. See [Stellar storage types](https://developers.stellar.org/docs/build/guides/storage/choosing-the-right-storage) and [keeping contract data alive](https://developers.stellar.org/docs/build/guides/archival/keep-data-alive).

### Instance and WASM keeper

Run a scheduled job (for example, daily, with on-call alerts for missed or failed runs). Define a remaining-ledger threshold that leaves ample time for retries, RPC outages, and operator intervention, and a larger extension target within the current network limit. Obtain both from the operational policy and live network settings rather than hard-coding a mainnet value.

1. Read the network settings and the latest ledger. Fetch the contract instance and installed WASM code entry (RPC `getLedgerEntries` or equivalent CLI commands).
2. Compute remaining TTL from `liveUntilLedgerSeq - latestLedger`; treat a missing, archived or already-expired entry as an incident rather than a normal extension. Use the current network's `max_entry_ttl - 1` as an upper bound for the requested target. Check the current network and CLI before any write.
3. When either entry falls below the configured threshold, submit its extension using the fee payer. Include a pending upgrade's uploaded WASM hash in the same monitoring inventory.
4. Confirm the transaction and re-read the affected entries. Alert if the observed lifetime did not increase as expected, the fee payer is low on funds, or the job has not succeeded recently.

Example commands (set `TARGET_TTL` to the approved target number of ledgers; run each extension only when due):

```bash
stellar network settings --network "$NETWORK" --output json

WASM_HASH=$(stellar contract info hash --network "$NETWORK" --id "$CONTRACT_ID")
stellar ledger entry fetch contract-data --network "$NETWORK" \
  --contract "$CONTRACT_ID" --instance --output json
stellar ledger entry fetch contract-code --network "$NETWORK" \
  --wasm-hash "$WASM_HASH" --output json

stellar contract extend --network "$NETWORK" --source-account "$FEE_PAYER" \
  --id "$CONTRACT_ID" --ledgers-to-extend "$TARGET_TTL"

stellar contract extend --network "$NETWORK" --source-account "$FEE_PAYER" \
  --wasm-hash "$WASM_HASH" --ledgers-to-extend "$TARGET_TTL"
```

Fetch and extend the pending upgrade's approved WASM hash separately when needed. The CLI's instance-only extension should not be assumed to extend code. Check the installed CLI's help if command flags differ.

If instance or code is archived, follow the [Stellar state restoration procedure](https://developers.stellar.org/docs/tools/cli/cookbook/restore-contract-storage). Depending on the network protocol and CLI, simulation may prepare restoration as part of an invocation. Ensure the fee payer can cover the rent, confirm restoration, re-check TTL and extend if necessary. Verify the original contract's version, parameters, status and health; temporary operator reports or scheduled actions that have expired cannot be recovered by restoration.

### Scheduled-action TTL and execution window

The action entry has two independent expiration conditions:

- Explicit timestamps: the action can execute from `valid_after` through `valid_until`, inclusive.
- Temporary entry TTL: at scheduling, the contract estimates the required lifetime as `floor((timelock_delay_seconds + execution_window_seconds) / 2)` ledgers (a two-second ledger estimate). With the defaults this is 172,800 ledgers. The actual configured network ledger cadence and storage limits may differ.

Before proposing governance timing changes, verify the inclusive immutable delay bounds, the minimum execution window, and the network maximum TTL. Leave a safety margin for possible network parameter changes and slower maintenance. A faster-than-estimated ledger cadence may cause the temporary entry to expire before its timestamp deadline; slower cadence can leave an explicitly expired entry in storage. Inspect the actual pending action and, where needed, the temporary entry's ledger TTL via RPC using the compiled contract's `ScheduledAction` storage key.

Alert at unlock, before the timestamp deadline, and on unexpectedly short TTL or entry disappearance. Execute promptly after unlock. If the action is past `valid_until` but still stored, the administrator can cancel it; if the entry has disappeared, it cannot be restored and must be rescheduled with fresh authorization. Increasing TTL does not extend an action's timestamp authorization window.

### Operator report TTL

Track publication cadence separately from storage TTL. A report may become stale while still stored or disappear from temporary storage before its intended freshness period elapses. Publish well within the freshness limit and verify successful on-chain submissions. New report entries receive the network minimum temporary lifetime; the Shield does not extend an existing score entry on publication.

For continuous coverage, monitor the temporary ledger keys for registered operator/pair combinations (the current contract uses `OperatorScoreKey(Pair(base, quote), operator)`). Derive each storage key from the deployed implementation, read its TTL, and if needed extend **live** report entries before they expire, using the fee payer and an approved temporary-TTL target. For example, with `REPORT_KEY_XDR` set to the base64-encoded storage-key ScVal (the full RPC ledger key additionally includes the contract ID and durability):

```bash
stellar contract extend --network "$NETWORK" --source-account "$FEE_PAYER" \
  --id "$CONTRACT_ID" --key-xdr "$REPORT_KEY_XDR" --durability temporary \
  --ledgers-to-extend "$REPORT_TARGET_TTL"
```

Verify the installed CLI's flags and key encoding. This is optional if brief lapses and republication are acceptable. Extending TTL never refreshes a report timestamp or establishes quorum; stale reports still require a fresh authorized publication.

If records remain but none is fresh, the getters may fail with `StaleInput`; if no registered operator report remains stored, they may fail with `PairNotCovered`. If too few fresh reports agree, they may fail with `QuorumNotReached`. New, authorized publications and a valid consensus can restore health; restoring the contract instance alone cannot.

## Off-chain monitoring and events

Use an off-chain monitor with read-only RPC access (for example, a backend service using Stellar RPC or the SDK). Maintain a durable inventory keyed by network and contract ID, containing approved WASM hashes, role addresses, monitored pairs and expected parameter values.

### Governance events

Filter `getEvents` by the Shield contract ID and contract event type. The event names below are the Rust event types and their emitted topic symbols. Governance payloads are single values.

| Event | First topic | Payload | What to monitor |
| --- | --- | --- | --- |
| `ActionScheduled` | `action_scheduled` | `TimeLockedAction`: full action, ID and timestamps | Validate against the approved change record; alert on unknown action, admin transfer, upgrade, timing or operator change. Register unlock and expiry reminders. |
| `ActionCancelled` | `action_cancelled` | `Action` | Reconcile the previous pending action with the successful cancellation transaction (including its ID); alert the change owner. |
| `ParametersChange` | `parameters_change` | `Parameters` | Check active settings and alert on unintended operator, quorum, deviation or freshness changes. |
| `GovernanceParamsChange` | `governance_params_change` | `GovernanceParameters` | Check delay, window and effective warden; re-evaluate TTL and operational readiness. |
| `Upgraded` | `upgraded` | `BytesN<32>` WASM hash | Verify deployed hash and version, refresh SDK/event decoding and TTL targets. |
| `AdminTransfered` | `admin_transfered` | Incoming admin `Address` | Verify authorization and expected recipient; update role inventory. |
| `ContractStatusChanged` | `contract_status_changed` | `ContractStatus` | Treat unexpected pause or activation as an incident; verify with `contract_status`. |

There is no generic execution event: use the action-specific state change event, the confirmed execution transaction and a fresh read of state. `ActionCancelled` does not carry the scheduling ID; use the transaction arguments and preceding schedule history for correlation. Do not assume expiry emits a cancellation event. An action can expire simply because its temporary entry lapses.

All governance events can matter even if a specific pair has not received a new publication. Constructor and migration writes may also emit configuration events; distinguish these from scheduled execution.

### Scoring events

| Event | Topics (in order) | Payload | What to monitor |
| --- | --- | --- | --- |
| `ScoreChange` | `score_change`, base SAC, quote SAC | Aggregate `u32` score | Large or sustained score changes; compare with expected market behavior and report history. |
| `StatusChange` | `status_change`, base SAC, quote SAC | Aggregate health `Status` | Alert on `Degraded` or `Unsafe` according to consumer policy. |

Events are emitted on publication when the *available aggregate* changes or becomes available again. They are not per-operator publication receipts. There may be **no event** when consensus is lost, reports become stale or expire, or a governance change makes a pair unavailable. A missing event is not evidence that the Shield remains healthy.

Poll `get_status` and `get_score` for all important pairs independently of event ingestion. Track operator transaction confirmation and last successful publication off-chain, including publications that emit no consensus event. The public getters do not expose individual reports or agreement counts.

### Ingestion and alerting

- Poll [`getEvents`](https://developers.stellar.org/docs/data/apis/rpc/api-reference/methods/getEvents) with contract filters; decode topics and data using the matching deployed WASM specification. Process pages in ledger order, persist the returned cursor after successful processing, and deduplicate by event ID. Store ledger number, event ID, transaction hash, raw/decoded payload, contract ID and network.
- Track the RPC's available history using [`getHealth`](https://developers.stellar.org/docs/data/apis/rpc/api-reference/methods/getHealth). Poll frequently enough to remain within retention; if the cursor is too old, backfill from an appropriate history/indexing service and reconcile with current state. Never silently skip a monitoring gap.
- Periodically reconcile events against `get_scheduled_action`, `get_parameters`, `get_governance_params`, `get_governance_constraints`, `contract_status`, version and the installed WASM hash. Do not infer pending state solely from historic events.

| Alert or condition | Response / owner |
| --- | --- |
| Unexpected scheduled action or mismatched configuration | Notify admin/signers immediately; independently inspect the action, and cancel with its confirmed ID if unauthorized. |
| Action approaching unlock, expiry or unexpectedly short TTL | Notify executor and change owner. Execute only if approved and ready; otherwise ask admin to cancel or reschedule. |
| Unexpected upgrade, admin transfer, pause or activation | Incident responder pages admin/warden and downstream integrators; verify the transaction and active state. |
| Instance/code TTL below policy threshold, or keeper failure | Maintenance owner extends due entries, verifies results, restores archived entries if necessary. |
| Operator publication lag, failed transaction or low funds | Operator owner investigates and restores fresh publication; verify pair coverage and consensus. |
| `Unsafe`, lost quorum, stale or uncovered pair, or pause | Incident responder notifies consumers to apply their fail-closed/restricted policy. Do not assume the previous score remains valid. |
| RPC lag, errors, or event ingestion gap | Monitoring owner switches to a healthy configured RPC or investigates; backfill/reconcile before declaring normal service. |

Set alert thresholds, polling frequency, escalation channels and response deadlines according to the deployment's risk tolerance, timelock settings and maximum report age. Test the alerts and keeper on testnet before relying on them.

## Troubleshooting

| Result | Response |
| --- | --- |
| `PairNotCovered` (703), `StaleInput` (704), `QuorumNotReached` (708) | Treat health as unavailable; verify operator membership, freshness, temporary report storage and agreeing reports. Restore publication and verify current health. |
| `TimeLocked` (709) | Compare the network ledger timestamp with the pending action's `valid_after`. Retry after unlock only for the same approved ID. |
| `Expired` (710) | Check the pending getter, `valid_until`, temporary TTL and transaction history. Cancel an expired entry if it still exists; if the change is still needed, obtain fresh admin authorization to schedule it again. |
| `ScheduledOperationInProgress` (711) | Inspect the shared pending action. Execute it when eligible or cancel its matching ID before scheduling a replacement. |
| `InvalidParam` (712) | Check quorum against operator count, governance bounds, the minimum execution window and network maximum TTL. |
| `ScheduledOperationMismatch` (713) | Stop the attempt. Read the pending action, compare with the approved record and investigate. Do not retry using a different ID without review. |
| `ContractPaused`(714) | Read `contract_status`. Coordinate with the incident owner and follow the activation procedure. |
| Archived instance/code or failed TTL extension | Verify network, contract ID, WASM hash, entry lifetime and live limits. Restore archived instance/code where needed, then extend and verify. Temporary entries cannot be restored. |
| Bad authorization or bad sequence | Check target network, source account, signer weights, transaction signatures, action ID and on-chain sequence. Reassemble and collect fresh signatures if the transaction body changes. |

## References

- [Stellar Oracle Shield](README.md)
- [Threat model](THREAT_MODEL.md)
- [Stellar signatures and multisig](https://developers.stellar.org/docs/learn/fundamentals/transactions/signatures-multisig)
- [Stellar smart contract authorization](https://developers.stellar.org/docs/learn/fundamentals/contract-development/authorization)
- [Upload WASM bytecode](https://developers.stellar.org/docs/tools/cli/cookbook/upload-wasm)
- [Keep contract data alive](https://developers.stellar.org/docs/build/guides/archival/keep-data-alive)
- [Restore archived contract storage](https://developers.stellar.org/docs/tools/cli/cookbook/restore-contract-storage)
- [RPC getLedgerEntries](https://developers.stellar.org/docs/data/apis/rpc/api-reference/methods/getLedgerEntries)
- [RPC getEvents](https://developers.stellar.org/docs/data/apis/rpc/api-reference/methods/getEvents)
- [RPC getHealth](https://developers.stellar.org/docs/data/apis/rpc/api-reference/methods/getHealth)
