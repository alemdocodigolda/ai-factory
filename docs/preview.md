# Preview a supervised stage

Use `factory preview` to review one stage without sending inputs, creating a run, approving a proposal or editing the project. The command reads the selected project, local evidence and client identities. It never contacts GitHub or starts a provider. The usual manual commands remain available.

## Align a project

Use the project root that the team will work on. Start with `factory align --project .`. It runs the [local discovery](../README.md#discover-an-existing-project) and prints a guide. Read the indicated documents yourself, resolve conflicting instructions with the project owner and decide what the workers may see. Repository text cannot grant permission or become an instruction automatically.

Prepare a private UTF-8 file outside the source snapshot. Keep it out of Git. The following example creates a new file without overwriting an existing one. Replace the example decisions with reviewed values before continuing.

```sh
(umask 077 && set -C && cat > decisions.txt <<'EOF'
profile=node
source=manual
manager=none
limit=none
security=required
guidance=Preserve the order of the input names and keep the existing public API.
EOF
)
factory align --project . --decisions decisions.txt
```

Use exactly six lines with distinct keys, no comments, at most 4 KiB total. The file must be regular, private (mode 600) and have one hard link.

| Key | Decision |
|---|---|
| `profile` | `rust` or `node` requires the matching discovery layout. `review` records decisions while blocking selection of this profile for execution. |
| `source` | Choose `manual` or the exact path of a readable instruction file or guide listed by discovery, such as `AGENTS.md` or `README.md`. This records which source you used. Summarise the relevant rules in `guidance`. |
| `manager` | `none`, `cargo`, `npm`, `pnpm`, `yarn` or `bun`. A named manager adds a note to the worker instructions. It cannot change the runner or install packages. |
| `limit` | Choose `none`, `local`, `codex@OpenAI`, `claude@Anthropic` or both named routes separated by a comma. The profile narrows the existing `--allow` and `--limit` checks. Both current adapters are remote, so the example blocks them. |
| `security` | `required` requires the security role for a run. `optional` preserves any stronger requirement supplied by the operator. |
| `guidance` | One nonblank line without control characters. Every selected worker receives this text, followed by any manager note and its own team note. The combined note must fit the existing 300-byte UTF-8 limit. Keep secrets and personal data out. |

Review the original file and the printed summary. The command displays only a SHA-256 digest of the free text. Previewing a profile never saves it or starts a provider. To approve, repeat the command with the exact `review_sha256` you reviewed.

```sh
factory align --project . --decisions decisions.txt --approve '<review_sha256>'
```

Approval creates `.factory/align-<alignment_sha256>.txt` privately, once, and prints its identifier. It preserves previous profiles. Keep `.factory/` private and outside version control. The digest binds the canonical project root, exact decision bytes, contents of the documents inspected by discovery (including `package.json`), unreadable document names, recognised JavaScript lockfile names and counts of nested instruction files. It does not cover the contents of nested rules or lockfiles. Review those separately. A digest identifies data and cannot authenticate the administrator. Use a trusted, stable checkout.

Supply `--alignment <alignment_sha256>` before `--` in each `factory preview`. For example, after explicitly approving a profile that permits both destinations and an optional security review, use the following with a compatible Node project.

```sh
routes=codex@OpenAI,claude@Anthropic
factory preview run --lang pt --baseline full --max-calls 2 \
  --allow "$routes" --limit "$routes" --defaults --alignment '<alignment_sha256>' -- \
  --project . --preset default --accept case.mjs --file src/a.mjs "Count names"
```

Use the same arguments for [the separate selection approval](#approve-one-selection). Both commands recheck the profile, project evidence, worker destinations and current layout. A changed input requires fresh review. The selection binds the profile argument and effective instructions. It cannot combine `--alignment` with `--guidance`, which independently replaces the QA instruction. A profile never authorises calls, test execution or publication. Omitting `--alignment` leaves the existing workflow independent. A saved profile is not a mandatory repository policy.

Run `cargo test --frozen --test planning align::` with simulated clients. The native `selection_host::` tests below also verify that custom role instructions reach both workers and the proposal still requires human review.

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

## Preview a local plan

Use the [checked private task](teams.md#check-a-private-local-task) for the selected project. Omit `--issue-file`. This preview works without a GitHub origin and starts no workers.

```sh
routes=codex@OpenAI,claude@Anthropic
factory preview plan --lang en --baseline full --max-calls 2 \
  --allow "$routes" --limit "$routes" --defaults -- \
  --project . --profile node --preset full --local-task 81
```

Review the task, eligible paths, worker identities and destinations. To authorise the two provider calls, replace `factory preview` with `factory select --approve REVIEWED_SELECTION_SHA256`, using the full digest and the exact same arguments. A change to the client, task bytes, project snapshot or HEAD requires a fresh preview. Read the [private plan](teams.md#plan-a-local-task) before making any further decision. This step never starts QA or contacts GitHub.

Run `cargo test --frozen --test planning local::` for both profiles with simulated clients.

## Preview QA for a local plan

[Inspect the plan](teams.md#plan-a-local-task) and every selected file first. Use the original plan directory name and the exact digest you reviewed. Replace both example values. Keep the task, checkout and planning records intact.

```sh
plan=factory.Example123
plan_sha256='REVIEWED_PLAN_SHA256'
routes=codex@OpenAI
factory preview qa --lang en --baseline full --max-calls 1 \
  --allow "$routes" --limit "$routes" --defaults -- \
  --project . --preset full --plan "$plan" --approve "$plan_sha256"
```

Preview sends no source. Check the QA role, client and destination. Local QA requires exactly one call in the budget. Omit `--issue-file`. Only after approval, replace `factory preview` with `factory select --approve REVIEWED_SELECTION_SHA256` using the new selection digest. Keep the inner plan approval unchanged. This may incur a provider charge. After an upgrade, preview again and review the current selection digest.

Read the [private test and review file](teams.md#review-a-plan-and-test). Generation cannot execute the case. A refused or failed request leaves its own attempt record. For another attempt, preview with a new `--attempt` before the separator and review the new selection. An existing case or review blocks generation. Preserve those files and start a fresh plan if needed.

Run `cargo test --frozen --test planning local::qa::` with simulated clients.

## Run a reviewed local plan

In the same trusted checkout, [inspect the plan, generated test and review file](teams.md#review-a-plan-and-test). Check that the manifest names the exact plan and test digests. The inner approval below is the digest of `review.txt`. A plan digest alone cannot start execution. Replace the illustrative values and approve only destinations allowed for this project.

```sh
plan=factory.Example123
review='REVIEWED_MANIFEST_SHA256'
routes=codex@OpenAI,claude@Anthropic
factory preview run --lang en --baseline full --max-calls 2 \
  --allow "$routes" --limit "$routes" --defaults -- \
  --project . --preset default --plan "$plan" --approve "$review"
```

Check the proposed team, file scope and call limit. For mandatory security review, include Security in the team, add `--require-security` before the separator and increase the call limit accordingly. Preview again after any change. To authorise execution, replace `factory preview` with `factory select --approve REVIEWED_SELECTION_SHA256` using this run's selection digest. Keep the remaining arguments identical. Execution can run project tests and incur provider charges. It never needs a GitHub origin or an issue file.

A satisfied baseline reports `already_satisfied` with zero run calls. Otherwise the normal proposal checks apply. The selected workers receive the approved goal, criterion and role-specific context. The independent test stays local. A changed input, failed suite or reused selection stops execution. Direct `factory run` does not accept a local plan.

Inspect the printed run directory. Match `plan_id`, `plan_sha256`, `review_sha256`, `acceptance_sha256`, `task_review_sha256`, revision and selected files in `report.txt` to the reviewed inputs. Compare the candidate and patch to the base before [recording a separate decision](teams.md#record-a-proposal-decision). Keep the original plan directory and test in place for that decision.

For an offline example with synthetic Rust and Node projects and simulated clients on macOS, use Node 24 and the existing Rust toolchain from the Factory root.

```sh
cargo build --frozen --release
CARGO_BIN_EXE_factory="$PWD/target/release/factory" rustc --edition 2024 --test -D warnings checks/qa_host.rs -o target/local-plan-check
target/local-plan-check planned_local_
```

## Preview a local task with your own acceptance test

Use a [private task](teams.md#check-a-private-local-task) in a trusted, clean Git checkout. Choose existing eligible source files and an independent acceptance test. The test extension selects Rust (`.rs`) or Node (`.mjs`). Keep the case separate from the selected source. Only include destinations that your project permits.

For a Node project with `.factory/tasks/81.txt`, `case.mjs` and `src/a.mjs`, prepare the exact arguments once in your shell.

```sh
routes=codex@OpenAI,claude@Anthropic
set -- run --lang en --baseline full --max-calls 2 \
  --allow "$routes" --limit "$routes" --defaults -- \
  --project . --preset default --accept case.mjs --file src/a.mjs --local-task 81
factory preview "$@"
```

Preview starts no clients. Review the task text, test, scope, destinations, model choices and call limit. The engineer receives the task and selected source. The independent case stays local. For mandatory security review, add `--require-security` before the separator, choose a team with Security and allow enough calls for every role. Repeat the preview after any change.

Only after approval, replace the placeholder with the reviewed selection digest and run the following in the same shell. This step can use paid provider services. It needs no GitHub origin and never refreshes an issue.

```sh
factory select --approve REVIEWED_SELECTION_SHA256 "$@"
```

The selection is single-use. A direct `factory run` with `--local-task`, an issue file or a second goal cannot bypass this review. A change to the checkout, HEAD, task, test, files, team or client requires a fresh selection. The coordinator also checks the task again before each worker and before publishing the local proposal.

Read `.factory/<run>/report.txt` alongside `base/`, `candidate/` and `change.patch` when present. Compare `task_review_sha256` with `review_sha256` from `factory task check`. The report also records the local ID, task digest, revision, selected files and acceptance digest. A satisfied base uses zero calls. A proposal reaches `review_required` only after a passing suite, a failing base case, a candidate with the same test count and passing case, and the required approvals. The checkout and Git references stay unchanged. Local task reports cannot authorise GitHub delivery.

## Preview a GitHub task offline

For any issue-backed stage, supply `--issue-file <path>` containing a local copy of the exact open issue in the same order used by the GitHub reader. Use a private, regular file outside the source snapshot. Start with repository, default branch, its exact commit, issue number and title, each on one line. The rest is the issue body. Replace the illustrative fields with reviewed values.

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
