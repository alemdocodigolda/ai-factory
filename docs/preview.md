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

## Send reviewed skills to one worker

Inspect [the built-in catalogue](skills.md) with `factory skills list`. Pick portable instructions for an active role in the current stage. Both `preview` and `select` accept repeated `--skill role=id` options before the separator. The `--defaults` option applies only to model choices.

Engineering and review receive Ponytail full and UB Mode. QA receives UB Mode when drafting an independent test and when checking a tested diff. Direct and supervised stages use these defaults even without project settings. An English preview labels them `reason=role default`. An explicit choice takes its requested position and shows `reason=explicit selection`. Without saved preferences, each role receives any missing defaults after its explicit choices. Check the selection again after upgrading because the effective instructions change its digest.

```sh
routes=codex@OpenAI,claude@Anthropic
factory preview run --lang en --baseline full --max-calls 2 \
  --allow "$routes" --limit "$routes" --defaults \
  --skill engineer=ponytail --skill engineer=ub-mode \
  --skill reviewer=pstack/blast-radius -- \
  --project . --preset default --accept case.mjs --file src/a.mjs "Count names"
```

The engineer receives Ponytail full followed by UB Mode. The reviewer receives the impact review instructions followed by Ponytail full and UB Mode. For planning use `--skill architect=pstack/architect`. For QA use `--skill qa=pstack/tdd`. Each stage needs its own review and approval.

Check the role, worker, destination, call ceiling and reason in the preview. Match the ID and Factory adaptation version with the catalogue. Check the SHA-256 of the effective text and, for shared instructions, the original digest described below. `bytes` counts the instruction and any embedded reference. `skill_bytes` counts the full UTF-8 block, including defaults, headings, scope reminders and separators. It must fit 2,048 bytes per worker. Project notes keep their separate 300-byte limit. For example, selecting `--skill engineer=pstack/poteto-mode` with the two current defaults fills exactly 2,048 bytes. Adding a fourth distinct skill to this worker would exceed the limit.

For built-in skills, the first occurrence determines order within each role. Repeating a built-in ID for that role sends one copy. Only one built-in version exists per ID. Unknown or conflicting variants such as `ponytail@lite`, unavailable workflows, inactive roles and mismatched roles produce `invalid_skill`. An oversized block produces `skill_limit`. Neither case yields an approval digest. No text is truncated.

For a [reviewed project skill](skills.md#review-a-project-skill), supply `--skill engineer=project/APPROVAL_SHA256` with the receipt from `skills inspect --approve`. Match its displayed name and text digest to the local inspection. Repeating a project name for one role at the same level is invalid. Across levels, refer to the same receipt.

[Approve the selection](#approve-one-selection) with the exact preview arguments, including any repeated flags. The digest covers the effective text, references, order and recipient. A change requires fresh review. Skills grant no tools, file access or publication rights. Reply formats and separate plan, test and delivery decisions still apply.

### Review skill preferences

Use `factory skills preferences` to review a list of role decisions offline. Only the exact profile IDs you supply to a supervised stage take effect. Existing team files, direct commands and other projects remain independent.

To omit Ponytail for engineering and add impact review for the reviewer in one project, inspect these decisions first.

```sh
factory skills preferences --project . \
  --without-skill engineer=ponytail --skill reviewer=pstack/blast-radius
```

Check each ID, role, enabled state and scope. Repeat that command with `--approve REVIEW_SHA256` using the displayed `review_sha256`. Keep the resulting `preferences_sha256` as `PROJECT_ID`. Approval saves a private mode-600 record in `.factory/preferences-<id>.txt`. It binds the project root, catalogue and ordered options. Keep the directory private and outside Git. Each record is limited to 4,096 bytes and holds IDs and options, never the skill bodies.

To restore Ponytail for one team, review and approve a second profile. Use `--preset default` or `--team existing.team` immediately after the project.

```sh
factory skills preferences --project . --preset default --skill engineer=ponytail
```

Use its `preferences_sha256` as `TEAM_ID`. This profile binds the complete team text, including identities, adapters and notes. Identical text has the same digest. Changing even an inactive role requires another review. To include a local skill at either level, supply `--skill role=project/APPROVAL_SHA256` from [the local review](skills.md#review-a-project-skill). A changed source, withdrawn receipt, stale profile, conflicting choice or disallowed destination stops selection.

For one task, preview the two profiles and a temporary exception before approving the selection. Replace the ID placeholders first.

```sh
routes=codex@OpenAI,claude@Anthropic
factory preview run --lang en --baseline full --max-calls 2 \
  --allow "$routes" --limit "$routes" --defaults \
  --preferences PROJECT_ID --preferences TEAM_ID --without-skill engineer=ponytail -- \
  --project . --preset default --accept case.mjs --file src/a.mjs "Count names"
```

Look for `disabled_skill=ponytail role=engineer source=task`. Dropping that task option restores the team's choice. Dropping the team profile leaves the project's decision. Omitting both profiles and the task option restores the built-in set. Nothing reads a profile from the issue, project instructions or user account.

- Apply at most one profile per level. For each active role and ID, the first applicable level wins in this order — task, team role, project, then ordinary defaults and automatic pstack guidance. Preview reports `source=task`, `role`, `project`, `default` or `automatic`. The order of the two `--preferences` flags does not affect precedence. Within one level, keep the requested order.
- Use `--skill` to add or re-enable and `--without-skill` to suppress an instruction. Within a level, opposite choices are invalid. Repeated built-in IDs count once. Use one receipt per project skill name and role. A profile can cover several stages. A task option must target an active role and lasts for that selection only.
- Changing instructions cannot disable security review, acceptance tests or quality checks. Destination limits, the 300-byte team note and the separate 2,048-byte skill limit still apply. `--alignment` and `--guidance` remain mutually exclusive. Approval of a profile grants no calls.

Run `cargo test --frozen --test planning skills::preferences::` for the offline fixtures.

### Automatic pstack guidance

The CLI reads only the first line of the approved goal. For a GitHub issue this is the title. It does not use a model, inspect source code or read agent replies to choose a practice. Matching ignores case and punctuation between words. Use the phrases below or the full pstack ID. An exact label such as `Análise de impacto: valores não nulos` separates the request from its details.

| Request in English or Portuguese | Practice | Automatic recipients |
|---|---|---|
| Architecture, arquitetura, design | `pstack/architect` | Architecture in planning |
| Regression test, teste de regressão, testable bug, bug testável, testable regression, regressão testável, TDD | `pstack/tdd` | QA when writing a case, then Engineering and any QA worker in a run |
| Intermittent failure, falha intermitente, intermittent regression, regressão intermitente | `pstack/poteto-mode` | Engineering in a run |
| Impact review, análise de impacto, revisão de impacto, impact analysis, blast radius | `pstack/blast-radius` | Review in a run |

An ordinary edit adds no pstack practice. Conflicting signals and questions show `pstack=ambiguous`. Common uncertainty or negation words also suppress automatic selection unless the request starts with an exact label and a colon. An unrecognised pstack ID shows `pstack=unsupported`. This is a fixed vocabulary. Check the preview and use an explicit portable choice when needed. Explicit choices and reviewed preferences come first, followed by any remaining role defaults and then the task practice, once per ID. Missing optional roles stay absent. An excessive combination stops at the existing byte limit.

For example, with the routes above and the same Node fixture, run

```sh
factory preview run --lang pt --baseline full --max-calls 2 \
  --allow "$routes" --limit "$routes" --defaults -- \
  --project . --preset default --accept case.mjs --file src/a.mjs "Falha intermitente: contar nomes"
```

Look for `skill=pstack/poteto-mode`, `role=engineer`, `reason=falha intermitente` and the original two-call limit. Neither the command nor the practice gives a worker tools, access to other files or permission to delegate.

UB Mode covers the failing test, minimum correction and missing evidence. With both UB Mode and `pstack/tdd` active, Factory keeps both IDs and sends the complementary assertion and nearby cases once. Engineering also gets the concrete input instruction already in the QA role. The preview shows `shared_with=ub-mode`, `catalogue_sha256` for the full TDD entry and `sha256` for the exact text sent to that role. The selection binds the effective block. If UB Mode is disabled, the worker receives the complete TDD instructions.

### Workflow suggestions

Multi-worker requests report `status=advice_only`, the missing capabilities, an example number of extra calls and `extra_calls_started=0`. These examples show possible arrangements. The price is unknown and the approved call limit remains unchanged. Only the ordinary stage can run. Its result says nothing about completion of a suggested workflow.

| Request or workflow name | Missing beyond coordination | Example extra calls |
|---|---|---|
| Independent review, revisão independente, interrogate | Independent workers | 2 reviewers |
| Compare alternatives, comparar alternativas, arena | Isolated candidates | 2 proposals and 1 judge |
| Parallel tasks, tarefas paralelas, swarm | Isolated workers | 2 workers and 1 synthesis |
| Lessons learned, lições aprendidas, reflect | Approved evidence | 3 reviewers |

Run `cargo test --frozen --bin factory --test planning -- skills pstack` for the synthetic fixtures. The native checks below cover direct and approved worker inputs. Neither provider is contacted.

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

Run `cargo test --frozen --test planning selection::` for the CLI fixtures. On macOS, with Node 24 on PATH, run the isolated Rust and Node checks using only fake workers. The default skills case covers both profiles, both presets and a custom team with swapped adapters. It checks direct and supervised runs, the exact catalogue text and the final human review step.

```sh
cargo build --frozen --release
CARGO_BIN_EXE_factory="$PWD/target/release/factory" rustc --edition 2024 --test -D warnings checks/qa_host.rs -o target/qa-host
./target/qa-host selection_host::
```
