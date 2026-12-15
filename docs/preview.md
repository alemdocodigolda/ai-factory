# Preview a supervised stage

Use `factory preview` to review one stage without sending inputs, creating a run, approving a proposal or editing the project. The command reads the selected project, local evidence and client identities. It never contacts GitHub or starts a provider. The usual manual commands remain available.

## Choose a stage and its limits

Start with the exact arguments for `plan`, `qa` or the team form of `run` after the separator. Put selection constraints before the separator, including `--require-security` for a protected run. Choose `--lang pt` or `--lang en`. Both examples assume the operator and the project allow these two destinations. Set each permission list independently. See [eligibility and scope](teams.md#check-worker-eligibility-offline).

```sh
routes=codex@OpenAI,claude@Anthropic
factory preview run --lang pt --baseline full --max-calls 2 \
  --allow "$routes" --limit "$routes" --defaults -- \
  --project . --preset default --accept case.mjs --file src/a.mjs "Count names"
```

- The explicit baseline is a preset, `full` or `default`, that must supply the stage. A planned run shows 2 planning + 1 QA + 7 run calls for a full baseline and 2 + 1 + 2 with the default execution team. The limit applies only to the current stage. A manual run compares 7 with 2. A limit of 1 blocks a two-worker stage. No worker is removed to meet a budget. A satisfied base may need zero calls.
- Each line identifies the role, worker, adapter, destination, input type, model and reason. All active roles receive the goal and their instructions. Architecture also receives the criterion and eligible paths during planning. QA generation and implementation use selected source. Review stages receive the proposed changes. The preview omits raw inputs and replies. When explicitly selecting [approved QA guidance](reference-cases.md#approve-optional-qa-guidance), it shows both the old and new instruction for review. See [role assignments](teams.md#recommend-roles-by-stage).
- `--defaults` explicitly allows the normal client choice for any remaining role. Its exact model is unknown. To pin one, set `FACTORY_USAGE=structured` and use e.g. `--model reviewer=claude-sonnet-4-6` for an eligible Claude reviewer. Unknown, unsupported, duplicate and inactive choices cannot be approved. Omitting both a model choice and permission to use a default leaves the role unresolved.
- To use [matched evidence](reference-cases.md#recommend-a-model-for-one-workload), add `--recommend reviewer agents-count --left a.tsv --right b.tsv --prefer duration` for a corresponding Rust workload. The operator specifies which workload matches the task. Use `--prefer cost` only with comparable reported prices. Historical measurements are descriptive. A simulation, incomplete evidence or an unresolved choice never falls back to a default for that role.
- A call ceiling is a count of allowed client invocations. It implies no actual savings, provider request count or price. A required financial cap such as `--max-cost 1` always blocks this workflow because the clients cannot enforce it.

## Preview a GitHub task offline

For planning or any issue-backed stage, supply `--issue-file <path>` containing a local copy of the exact open issue in the same order used by the GitHub reader. Use a private, regular file outside the source snapshot. Start with repository, default branch, its exact commit, issue number and title, each on one line. The rest is the issue body. Replace the illustrative fields with reviewed values.

```text
owner/project
main
<full git revision>
13
Count names
Return the number of distinct names.
```

```sh
factory preview plan --lang en --baseline full --max-calls 2 \
  --allow "$routes" --limit "$routes" --defaults --issue-file issue.txt -- \
  --project . --profile node --preset full --issue 13
factory preview qa --lang en --baseline full --max-calls 1 \
  --allow "$routes" --limit "$routes" --defaults --issue-file issue.txt -- \
  --project . --preset full --plan "$plan" --approve "$plan_sha256"
factory preview run --lang en --baseline full --max-calls 2 \
  --allow "$routes" --limit "$routes" --defaults --issue-file issue.txt -- \
  --project . --preset default --plan "$plan" --approve "$review_sha256"
```

Use the plan and test identifiers only after the existing independent reviews. The local issue must match the checkout's GitHub origin and HEAD. A preview cannot establish that the remote issue is still open. In a manual project outside Git, the content snapshot serves as the revision.

## Read the result

Exit 0 prints `status=preview` and a `selection_sha256` for review. The context digest binds the project, stage, revision, profile, goal, selected inputs, required protection and available plan or test evidence. The selection also includes the options, assignments, effective instructions, client identities, model choices and recommendation evidence. An optional `--attempt <id>` of 1–64 ASCII letters, digits or hyphens distinguishes a deliberate new attempt. Changing it requires reviewing the new digest. An incomplete preview returns a nonzero exit and no selection digest. A digest alone grants no permission.

Run `cargo test --frozen --test planning preview::` and `cargo test --frozen --test replay preview_keeps_simulated_model_evidence` to exercise local fixtures.

## Approve one selection

After reviewing the goal, files, guidance, destinations, call limit and model choices, repeat the exact preview arguments with `factory select --approve`. This can start billable clients. For the first example, replace the placeholder with the complete `selection_sha256` from that preview.

```sh
factory select --approve 'REVIEWED_SELECTION_SHA256' run --lang pt --baseline full --max-calls 2 \
  --allow "$routes" --limit "$routes" --defaults -- \
  --project . --preset default --accept case.mjs --file src/a.mjs "Count names"
```

Preview and approve each stage separately. Keep the existing approval after `--` for [the plan and the test](teams.md#review-a-plan-and-test). The outer `--approve` authorizes only this selection. Neither approval publishes a change.

The coordinator rebuilds the selection locally and uses that same snapshot. A change to the project, inputs, workers, guidance, destinations or limits requires a fresh review. For issues it checks the current issue with GitHub after consuming consent and before contacting workers. Before each call it checks the next role, remaining limit and client identity. A refusal, failed call or unverified required model stops the stage without retries or replacements. A satisfied baseline uses zero worker calls.

Keep the private `.factory/selection-<sha256>.tsv` receipt in place. Exclusive creation consumes the approval even on failure, interruption or zero calls. For another attempt, change `--attempt`, preview and review again. The local guard relies on a trusted directory and retained receipts. A digest identifies data and cannot authenticate the operator or the signed-in provider account.

The receipt separates approved assignments from dispatch attempts, records client and model status, and links stage, usage and plan, review or report files by digest when available. It stores hashes of guidance, check sources and environment metadata, including runtime identity for runs. `-` means unavailable. An incomplete receipt cannot prove a successful stage.

Run `cargo test --frozen --test planning selection::` for the CLI fixtures. On macOS, with Node on PATH, run the isolated Rust and Node checks using only fake workers.

```sh
cargo build --frozen --release
CARGO_BIN_EXE_factory="$PWD/target/release/factory" rustc --edition 2024 --test -D warnings checks/qa_host.rs -o target/qa-host
./target/qa-host selection_host::
```
