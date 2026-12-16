# Supervised engineering teams

## V0.7 baseline contract

The old pilot recognizes two phrases and one manifest. The new path must take an arbitrary small feature request, an operator-selected team, explicit editable source files and a local acceptance test. One workflow must return evidence for both this repository and an unrelated project. The deliverable is a proposed change for human review.

| Criterion | Work and observable check |
|---|---|
| CA-01 | Configure one named engineer and one named reviewer from registered adapters. Swap bindings in a test. Reject missing, duplicate or unknown assignments before dispatch. Preserve the existing CLI pilot. |
| CA-02 | Accept a free-form goal with explicit existing source files. Test unauthorized paths, symlinks, invalid proposals and private input markers. Only selected sources and the goal may reach the engineer. Review only the goal and proposed change. |
| CA-03 | Reuse the local macOS sandbox to run the existing suite and a separate operator-owned acceptance test. Require a real failing case before generation, then passing checks. Stop on empty or partial results, drift, provider errors or rejection. Replay a satisfied request with zero provider calls. |
| CA-04 | Demonstrate a new behavior on the Rust CLI and a separate JavaScript project with the same workflow. Inspect both patches, reports and unchanged originals. Keep application and publication of proposals under human control. |
| CA-05 | Check formatting, tests, lint, release build, coverage, complexity, duplication and mutations. Inspect the staged changes and verify the remote branch commit. |

Scope includes CLI routing, role configuration, scoped proposals, isolated checks, reports, tests and operator instructions. Use the existing Codex and Claude Code clients with their session defaults. The initial team uses Codex for engineering and Claude Code for review. Each run allows at most one call per role. No new dependencies, arbitrary shell commands, automatic retries, self-specific rules, governance edits or automatic integration. Support is limited to trusted, dependency-free projects with the layouts below. Remote sessions may consume quota. All provider output needs human review.

## V0.8 · Choose a team

The executable contains [the catalogue](../src/bootstrap/roles.rs). No initialization step, generated project files or account access is needed to inspect it. Use `factory roles list` for the practices and `factory teams show default` or `factory teams show full` for the exact bindings. The list is also the required order in a team file.

Choose one selector after `--project <dir>`. The CLI never searches for a team file or silently picks a provider.

| Selector | Workers and maximum calls per run |
|---|---|
| `--preset default` | One Codex engineer and one Claude Code reviewer. Equivalent to [development.team](../teams/development.team). |
| `--preset full` | All seven in order. Up to four Codex and three Claude Code calls. |
| `--team <path>` | The chosen file defines two to seven workers. One call at most for each worker. |

Inspect the template before sending data. To customize a project, copy the output of `factory teams show full` into a new text file, remove optional lines and change the worker names or adapter IDs. The following example keeps one extra security check.

```text
engineer dev-01 codex
security sec-01 claude | Check that errors never reveal customer identifiers.
reviewer review-01 claude
```

Each row gives a role ID, a unique worker name using ASCII letters, digits or hyphens, and a registered adapter ID. The optional ` | ` delimiter introduces a nonblank single line of project guidance of at most 300 UTF-8 bytes with no control characters. Keep the template order and omit blank lines. Duplicate roles or identities, missing mandatory roles, unsupported adapters and invalid ordering fail before dispatch. Roles can share an adapter in separate calls. See [the adapter contract](providers.md) for client restrictions and how to add a provider.

### Check worker eligibility offline

Use `factory eligible` to check one stage, role and data scope before selecting a team. For example, an operator may have permission to send selected sources to both providers while a project permits OpenAI only.

```sh
factory eligible run engineer source \
  --allow codex@OpenAI,claude@Anthropic --limit codex@OpenAI --preset default
```

With a Codex executable on a trusted PATH the result is `engineer-01 codex@OpenAI elegível`. Replace `--limit codex@OpenAI` with `--limit local` to see a refusal. Both adapters use remote services.

The operator supplies both mandatory lists for this exact query, in the order shown. Use `--allow` for the destinations you are authorised to use and `--limit` for those permitted by the reviewed project policy. Only their intersection counts. Each list accepts `codex@OpenAI`, `claude@Anthropic`, both separated by a comma, `local` alone for local processing or `none` to withhold permission. Use `none` if unsure. A destination identifies a registered client and its declared provider. The CLI cannot verify network endpoints, account access, model identity, quota or readiness. If a specific endpoint is required, withhold permission.

| Stage | Role | Data scope |
|---|---|---|
| `plan` | `product` | `goal` |
| `plan` | `architect` | `paths` |
| `qa` | `qa` | `source` |
| `run` | `product` | `goal` |
| `run` | `architect`, `engineer` | `source` |
| `run` | `qa`, `security`, `reviewer`, `release` | `diff` |

These scopes describe the payload of a possible later call. All include the goal, role instructions, worker guidance and any criterion sent with the goal. `paths` adds eligible names, `source` adds selected file contents and `diff` adds the tested patch with context lines.

Supply one or more `--preset` or `--team` selectors to compare workers across valid teams. Identical assignments for the requested role appear once. Conflicting adapters or guidance for the same name block the query. Use `--worker <name>` to require one identity. Any `--model <id>` blocks eligibility until model identity can be verified. No substitution occurs.

Results appear by worker name with the first reason for exclusion. The checks cover destination support, exact worker, model, local processing, operator and project limits, then executable discovery. Exit 0 means at least one match, 1 means no match or an invalid team, and 2 means invalid arguments or an unsupported scope.

The query reads only selected team files and checks executable presence. It never starts clients, reads an issue, sends data or saves an approval. Team guidance, repository instructions and worker replies cannot grant permissions. Manual commands keep their existing selectors and approval steps. Review permissions again before running them.

### Recommend roles by stage

Use `factory recommend` before choosing a team. It runs locally, checks the same [destinations and data scopes](#check-worker-eligibility-offline) as `eligible`, and explains every assignment and omission. Supply the two lists for **all** data scopes in the requested workflow. If a scope has tighter restrictions, use the common allowed subset or check roles separately. The command never reads a task, runs a client, changes a team or approves work.

```sh
routes=codex@OpenAI,claude@Anthropic
factory recommend planned --allow "$routes" --limit "$routes"
factory recommend manual --allow "$routes" --limit "$routes" \
  --require-security --require qa --independent-review
```

With both executables on a trusted PATH and no team selected, the first example uses the full catalogue for the two preparation stages and recommends the default execution pair.

| Stage | Team entries | Active roles | Maximum calls |
|---|---|---|---|
| `plan` | 7 | Product, Architecture | 2 |
| `qa` | 7 | QA generating the independent test from selected source | 1 |
| `run` | 2 | Engineer, Reviewer | 2 |

`manual` assumes an existing acceptance test and skips the first two stages. The second example includes Engineer, QA reviewing the tested diff, Security and Reviewer, in that order. Its maximum is four calls. Execution still stops before the first call when the base satisfies the acceptance test. A lower call ceiling alone cannot predict cost or quality.

- Use repeated `--require <role>` options for extra **execution** work. Each requested role appears once in catalogue order. Explicitly requesting Product, Architecture or QA for execution can repeat work after preparation.
- Use `--require-security` to require Security before the final review. `--require security` has the same recommendation effect. Carry `--require-security` into the actual protected [run](#require-security-review-for-one-run) and select a team containing Security.
- All workers in one team must have distinct names. With `--independent-review`, Engineer and Reviewer must also use different declared providers. This checks registry labels and cannot verify human independence or account ownership.
- Optionally supply **one** `--team <path>` or `--preset default|full` to fix the team across the requested stages. Every listed worker remains active in execution. For example, an explicit `--preset full` gives 2 + 1 + 7 calls for `planned`. An explicit `--preset default` lacks the preparation roles and blocks `planned`. No missing worker is borrowed from another team.

Each successful stage lists the proposed team size in `entries`, the roles used in `active` and the call ceiling in `max_calls`. An `include` line gives a worker, destination, scope and reason. `omit` identifies work belonging to another stage or an optional role that was not requested. `blocked` gives the missing requirement. Exit 0 means the recommendation is complete, 1 means the workflow is blocked, and 2 means invalid arguments.

Review the whole result before manually choosing a preset or preparing a team file with the exact listed assignments. No recommendation is saved or applied. The existing approvals for scope, acceptance test, human review and delivery still apply.

To check the call counts with simulated workers and real Rust checks on macOS, build the release binary, then run

```sh
CARGO_BIN_EXE_factory="$PWD/target/release/factory" rustc --edition 2024 --test -D warnings checks/recommend_host.rs -o target/recommend-host
./target/recommend-host host_
```

### Execution and data boundaries

Use trusted executables on PATH and review the team file. The clients run in fresh temporary directories using the restricted arguments and the operator's signed-in sessions. Remote calls may consume quota. Each role receives its built-in practice, its own project guidance and the goal. The coordinator adds the context below. Keep sensitive data out of goals, guidance and selected files, including uncommitted changes. The CLI does not classify sensitive data.

| Role in execution order | Additional input | Expected result |
|---|---|---|
| Product Engineer | None | Observable acceptance criterion or a stop for unclear scope |
| Software Architect | Selected sources | Compatible design suggestion or a stop for missing context |
| Software Engineer, required | Selected sources | Scoped file replacements |
| QA Engineer | Tested diff | Proposed regression scenario with an input and expected output |
| Security Engineer | Tested diff | Assessment of permissions, input validation and data exposure |
| Code Reviewer, required | Tested diff | Exact `APPROVE` or stop |
| Release Engineer | Tested diff | Release note with impact and rollback for human review |

During `factory run`, the existing suite must pass before any provider call. If the independent acceptance test already passes, the run stops with zero calls. Otherwise the selected roles run in order. The factory checks the engineer's proposal against the authorized files and reruns the suite and acceptance case before sharing a diff. The diff includes unchanged context lines. The test stays local during execution. QA suggests a scenario for a human to assess. It cannot change or replace the acceptance test.

Optional workers must return `APPROVE` followed by one line of actionable text of at most 1,000 UTF-8 bytes without control characters. An unavailable worker, rejection or invalid response stops execution without a review patch. Successful optional notes are untrusted local text in `<role>.txt` within the private run directory. The factory neither executes these notes nor forwards them to other services. A later refusal can leave earlier notes for diagnosis. Decisions appear separately from assignments in `report.txt`. A release note never triggers a commit, push or release. Role guidance influences model behavior. Code independently enforces the file boundaries, test gates and human handoff.

## Require security review for one run

Add `--require-security` immediately after the team selection and before `--accept` or `--plan`. For example, with the three-role team above saved as `security.team`, use the following command only after reviewing the goal, files, test and provider permissions.

```sh
./target/release/factory run --project . --team security.team --require-security \
  --accept docs/examples/count.rs --file src/main.rs \
  "Add factory agents count with no extra arguments to print the registered adapter count and update help."
```

The option requires an existing Security worker. It never adds one. The default pair stops before tests or worker calls with exit 1, `security_status=missing_worker` and a failed private report. A valid team still skips all run calls when the base already passes. Planning and QA generation remain separate and may already have consumed quota.

A protected proposal goes to Security after the candidate passes and before final review. For startup probes the review covers process lifetime, environment and output privacy. An unavailable worker, refusal or malformed answer stops the run before the reviewer. On success check `security_required=true`, `security_decision=approved`, matching `security_patch_sha256` and `patch_sha256`, and the final reviewer decision. Delivery checks the same evidence against the approved report and actual patch. Any change requires a fresh review. Human approval and publication remain separate.

Omitting the flag preserves the existing team workflow, including any optional Security worker already configured.

## Run the examples

Build with `cargo build --frozen --release` from the repository root. Check `./target/release/factory agents list` first. The examples below can each invoke both services. The same CLI runs against either project. The positions of the flags are significant. Team and test paths are relative to the caller's working directory. Each `--file` is relative to the project root.

```sh
./target/release/factory run --project . --preset default \
  --accept docs/examples/count.rs --file src/main.rs \
  "Add factory agents count with no extra arguments to print the number of registered adapters (bootstrap::agent_ids().count()) followed by a newline and return success. Document factory agents count in the usage string. Leave invalid forms rejected and all other behavior unchanged."

./target/release/factory run --project docs/examples/catalog --team teams/development.team \
  --accept docs/examples/count.test.mjs --file src/catalog.mjs \
  "Export countNames(items) alongside names. Return the number of distinct case-sensitive names after trimming whitespace and ignoring empty names. Items have string names. Preserve input and existing behavior."
```

For a new request, supply one standalone acceptance case in the same format as [the Rust example](examples/count.rs) or [the JavaScript example](examples/count.test.mjs). Write it so it can compile and run against the baseline. A missing Rust symbol at compile time is an invalid baseline. A failing assertion about CLI output is a usable failure. Review the failing assertion yourself to ensure it captures the intended behavior. To authorize several editable files, repeat `--file` before the goal.

## Start from a GitHub issue

Use the project root of a trusted clone with Git and an authenticated GitHub CLI (`gh`) on PATH. The origin must be a single `https://github.com/OWNER/REPO.git` or `git@github.com:OWNER/REPO.git` URL. The checkout must match the default branch tip, with no tracked changes or extra files under `src/` and `tests/`. Use a clean clone if you have local work to preserve.

Review the issue, discussion, dependencies, selected files and team first. The CLI reads the current title and description, so an edit between your inspection and the run can reach providers. Use this mode only for content you trust and are authorized to share. For a manually redacted goal use the existing text mode. The issue cannot select files, tests, commands or permissions.

For example, if issue 42 asks for the agent count command described above, use

```sh
./target/release/factory run --project . --preset default \
  --accept docs/examples/count.rs --file src/main.rs --issue 42
```

The positive issue number replaces the final goal. The CLI uses GitHub GraphQL to read one open issue and the default branch in the same request. The title and description together have the same 2,000-byte limit as a text goal. Comments and labels stay outside the prompt. A missing issue, pull request, closed issue, inaccessible repository or revision mismatch stops the run before provider dispatch.

The normal team checks and review still apply. The private report adds the repository, issue number, default branch, Git revision, goal SHA-256 and selected paths. Inspect the patch and report before taking any action. Running an issue never publishes changes or modifies the issue.

## Plan an issue

Use the [GitHub run requirements](#start-from-a-github-issue) above. Pick `--profile rust` or `--profile node` to identify the project layout. Review the issue and the names of files under `src/` for sensitive information before starting. The following example assumes issue 42 exists in your own repository.

```sh
./target/release/factory plan --project . --profile rust --preset full --issue 42
```

Only Product and Architecture run. Each can make one provider request. Use `--team <path>` instead of `--preset full` to change adapters. Include both roles in a valid project team. The two-worker default lacks the planning roles.

1. Product receives the issue goal and proposes a single observable acceptance criterion. It can stop for ambiguous requirements.
2. Architecture receives the goal, the criterion and names eligible under the existing source rules. It selects a subset. Each worker also receives its own guidance. The CLI keeps file contents and tests local at this stage.
3. The coordinator rejects unknown paths, duplicate entries and sets exceeding 32 KiB of source. The list of eligible names also has a 32 KiB limit. It rechecks the issue and source snapshot before writing a private `plan.txt` under `.factory/`.

Inspect the printed plan path and compare `shasum -a 256` of that file to the printed `plan_sha256`. Check the criterion, repository, revision and every proposed path. Treat model text as untrusted. A digest identifies the plan and does not authenticate a person. If the selection is wrong, stop or run planning again. Planning never runs the proposed code, starts implementation or writes to GitHub. Manual team runs remain available.

## Review a plan and test

Use the directory name printed by `plan` and the SHA-256 you recorded after reading `plan.txt`. Replace the illustrative values. Confirm the QA worker, any project guidance, the live issue and the exact files you are allowed to share. Team selection is explicit at each step and is outside the plan digest.

```sh
plan=factory.Example123
./target/release/factory qa --project . --preset full \
  --plan "$plan" --approve 'PLAN_SHA256'
```

Only the QA worker runs here. A valid `--team <path>` with a QA role can replace the full preset. The command checks the plan digest, repository, revision, current issue, profile snapshot and allowed paths before sending the goal, criterion and selected source contents to QA. It rechecks inputs after the response. It saves one private source file (up to 32 KiB) and `review.txt` alongside the plan. It never runs the generated code. The adapter must return `ACCEPTANCE` on its first line followed by plain source. Treat this as untrusted code even when generation succeeds.

Read the whole test. Check for side effects, hidden dependencies and misleading assertions. Require one runnable case that fails for the intended reason on the base. For Node, substitute `acceptance.test.mjs` for `acceptance.rs` below.

```sh
cat ".factory/$plan/acceptance.rs"
cat ".factory/$plan/review.txt"
shasum -a 256 ".factory/$plan/plan.txt" ".factory/$plan/acceptance.rs"
shasum -a 256 ".factory/$plan/review.txt"
```

Match both file digests to the two entries in `review.txt`. Record the review file's digest separately and compare it with the printed `review_sha256`. Only after approving **both** the plan and the test, run

```sh
./target/release/factory run --project . --preset default \
  --plan "$plan" --approve 'REVIEW_SHA256'
```

The command verifies the review and both files, checks live inputs again and passes the verified test bytes to the [isolated checks](#project-profiles). It adds the criterion to the issue goal. The engineer never receives the test. The default team makes at most two calls here. Using `full` runs the entire selected team again, including a separate QA review of the diff. The new run's `report.txt` includes the plan and review digests as well as the test digest. Inspect it before deciding on a [separate delivery](#deliver-an-approved-issue-run).

If anything changes, an artifact is incomplete or a test is unsuitable, stop and start a fresh plan. The CLI refuses to overwrite an existing case or review. Digests detect changes to the reviewed bytes. They do not prove identity or prevent reuse on identical inputs. Keep the plan directory private and retain it with the run. There is no automatic retry or publication.

## Verify the acceptance criteria

After reviewing the plan and the independent test, use `factory qa verify` to check which known defects that test detects. This optional step reads the current GitHub issue with `gh` and verifies the reviewed digests. It makes no AI calls. It runs only the approved acceptance test in disposable copies. An existing suite failure cannot demonstrate that the independent test caught a defect.

Use one line per criterion in the issue, for example `- CA-01 · Reject late startup` under `## Acceptance`. The two-digit identifiers come from the issue bound to the reviewed plan by its goal digest. The Product summary can cover several criteria. Older plans and the manual `run --accept` flow remain usable. A goal without numbered criteria cannot earn a verified result.

Prepare a private UTF-8 case sheet with LF line endings. On the first line put the SHA-256 of the approved `review.txt`. For each criterion, give the concrete input, the one-based line of the assertion in the reviewed test, the expected observable result and the faulty replacement. Use complete `FILE` blocks for paths already selected by the plan. Omit a case if the test lacks the required assertion. Keep all private values out of the issue.

For example, suppose `src/a.mjs` exports `starts(ms)` with a 2,000 ms limit. The approved test's fourth line asserts that `starts(2500)` returns false. The following variant incorrectly accepts that input. Replace the illustrative digest before reviewing the sheet.

```text
review_sha256=REVIEW_SHA256
CASE CA-01
input=successful startup after 2500 ms
assertion=4
expected=failed startup
FILE src/a.mjs
export const starts = ms => ms <= 3000;
END FILE
```

By default the reference is the plan's base. If the correct implementation differs, insert its approved `FILE` blocks before the first `CASE`. Every variant starts from that reference. Inspect all replacements, confirm that only the intended behaviour differs, then record the sheet digest separately. Approval covers all code in the sheet. Use only trusted inputs.

```sh
sheet=".factory/$plan/cases.txt"
shasum -a 256 "$sheet"
./target/release/factory qa verify --project . --plan "$plan" \
  --approve 'REVIEW_SHA256' --case "$sheet" --approve-case 'CASE_SHA256'
```

Match the summary digests and criterion IDs to the private sheet. The command leaves the existing reports and approvals intact. Exit 0 requires every criterion to be verified. Incomplete evidence or a refusal returns 1. Invalid arguments return 2.

| Result | Evidence |
|---|---|
| `verified` | Reference passes and the variant fails at the reviewed assertion. |
| `insufficient` | Both versions pass. |
| `inconclusive` | Reference failure, build error, timeout, unexpected failure location or unrecognised diagnostics. |
| `unverified` | Missing mapping or unrecognised criterion. Unexpected IDs are summarised as `unknown`. |

Use standard Rust assertions and Node's strict assertions with a stack trace. A diagnostic location cannot prove that the declared input and expected outcome are meaningful. Check the assertion and both versions yourself. Each isolated probe has the existing 90-second limit.

To reproduce the two-second boundary on macOS, build the release binary and put a working Node 24 on PATH. The host test uses simulated GitHub and AI clients with real Rust and Node checks. It models elapsed time as a fixed input to avoid scheduling noise.

```sh
CARGO_BIN_EXE_factory="$PWD/target/release/factory" rustc --edition 2024 --test -D warnings checks/qa_host.rs -o target/qa-host
./target/qa-host host_qa_deadline_in_rust_and_node
```

## Record a proposal decision

Open a Human review card for a team proposal from a GitHub issue. For one specific attempt, use `factory board --project . --run factory.Example123 --lang en` with its real run ID. The card gives the recorded Git revision and SHA-256 digests of the candidate and patch. The reviewer’s recommendation comes from an agent. The decision belongs to the operator.

1. In a trusted local project, open `.factory/<run>/report.txt` as plain text with execution disabled. Check the repository, issue, target branch, revision, selected files and tests. Verify the independent test against its recorded digest.
2. Read `change.patch` as text, compare `base/` and `candidate/` in a trusted viewer and check the patch digest with `shasum -a 256 .factory/<run>/change.patch`. Do not execute files to inspect them. The board does not inspect the patch or project snapshots. The confirmation checks both.
3. Expand **Approve**, **Decline** or **Request changes**. Inspect the displayed command and run exactly one from that project’s root with your trusted Factory executable. The following illustrates its form.

```sh
factory decide --project . --run factory.Example123 --gate review \
  --choice changes --confirm 'CHOICE_SHA256'
```

The confirmation binds the selected action, gate, run ID, local directory identity and report bytes. A copied directory requires a fresh review. The command checks the local base, tested snapshots, selected files, review gates and exact patch using the delivery checks. It creates a private `decision.txt` once with only the run ID, gate, action and digest. A second answer is refused. Reopen or refresh the board to see the local decision. Treat an invalid record as a stop and start a fresh run.

Viewing and confirming cost no provider calls, share no data and execute no project tests. The command relies on the operator's trusted local session. A digest alone cannot authenticate a person or protect against someone able to rewrite or remove local evidence. Protect `.factory/` and saved board pages.

Refresh the same run in Portuguese and English. **Decisões pendentes** and **Pending decisions** should drop from one to zero. The card now shows the choice and disappears when you select **Only what needs me**. Attempt history shows when the proposal was ready and when the operator answered. A new report records `proposal_ready_utc_ms`. A separate private `decision-time.tsv` binds the optional date to the choice, report and run directory. Missing or invalid dates appear as unavailable. Neither date grants permission. Never edit a report to add a date as this would invalidate its decision.

You can record a local decision on a verified proposal even if quality checks are unavailable. A human approval cannot replace the required Rust quality checks. Declining or requesting changes blocks delivery of this run. Start a new run for a revised proposal. The original report keeps `state=review_required`. Delivery still requires the separate reviewed report digest and explicit commit, push and draft PR flags below. That command checks the live issue and revision again and can send code and metadata to GitHub. An existing CLI-only workflow without a recorded decision keeps its original approvals. No local decision confirms publication or merge.

## Deliver an approved issue run

Only an issue run ending in `review_required` is eligible. A role's approval does not grant Git or GitHub permissions. Keep `.factory/` private. Use a trusted local machine, repository, Git configuration, hooks and executables. The checks detect drift in reviewed data. A local user who can forge artifacts and supply a new approval can bypass that trust boundary.

1. Read the current issue and verify the destination, base commit and selected paths. Inspect the report, both source copies, the patch and the independent test. Verify the SHA-256 values for the test and patch against the report. Check that the Git identity is suitable for the repository's visibility. A public branch exposes the commit identity and source.
2. Record the SHA-256 of the **reviewed report**. It binds the issue, revision, selected paths, test and patch digests and the recorded decisions. Keep that value separate from the run directory. Reinspect any change before approving a new hash.
3. Only when authorized for all three actions, supply that exact hash, the run directory name and all three permission flags. Replace the illustrative values below. The commands run from the project root.

```sh
run=factory.Example123
cat ".factory/$run/report.txt"
cat ".factory/$run/change.patch"
shasum -a 256 docs/examples/count.rs ".factory/$run/change.patch"
shasum -a 256 ".factory/$run/report.txt"

# After inspection, paste the approved report hash in place of the placeholder.
./target/release/factory deliver --project . --run "$run" \
  --approve 'REPORT_SHA256' --commit --push --draft-pr
```

Delivery rechecks the report, current snapshots, allowed paths and patch, then reads the live issue and default branch again. The fetch and push destinations must identify the same GitHub.com repository. A closed or edited issue, changed revision or failed check stops publication. The command uses recorded results and calls no AI provider. It does not rerun tests. Use a new run if the test or project requirements changed.

Git builds a commit using a temporary index and verifies the proposed file contents. GitHub must allow branch creation, pushing and opening PRs in the same repository. The CLI reserves `feat/<issue>-factory-<first 12 report hash characters>` at the verified revision, pushes the commit there and opens a draft against the default branch. The current branch, index and source stay in place. The PR references the issue and gives test counts. Inspect it, add a suitable regression test when needed and review CI before integration. The independent acceptance file, private notes and report stay local. The CLI never merges or closes an issue.

### Check a draft on the board

Open the task on the Production board. Approval alone never confirms delivery. After a successful push the CLI writes a private, exclusive `delivery.tsv` in the run directory. It records the draft only after receiving the exact HTTPS GitHub.com pull request URL for the reviewed repository and a positive canonical PR number. The date is when the CLI received confirmation. The board reconstructs the link from the validated repository and number. Following the link opens GitHub in a new tab. Saved HTML now includes the repository name for confirmed drafts.

Keep the receipt with the attempt until the attempt is removed. Its first row binds the push to the checkout, directory, run and reviewed report, including issue, base revision and patch digest. The second row binds the PR number and UTC date to that evidence. The board never refreshes this information from GitHub. Missing or foreign evidence leaves delivery unknown. A truncated draft row leaves only a confirmed push. A recorded draft is historical evidence of creation. Check the PR itself for its current state and integration.

### Recover after an interrupted delivery

Git and GitHub operations are separate. Check the named branch and PR on GitHub after any timeout. Each external command has a 45-second limit. A new push can trigger the target repository's automation. The default branch or issue may change after the final check, so review the base again on GitHub.

| Last confirmed step | Recovery |
|---|---|
| Local validation only | Inspect the error, credentials and evidence. A changed input needs a new review. |
| Branch reserved | A failed push can leave a branch at the base. Compare its tip to the reported commit before deciding how to proceed. |
| Commit pushed | Check for an existing PR. If absent, verify the diff and open a draft from the existing branch with separate authorization. |

If local recording fails after a push, inspect the existing branch on GitHub. If recording fails after draft creation, look for a PR from that branch before taking action. An existing branch stops a new delivery before a second push. There is no automatic retry, overwrite or remote cleanup.

## Project profiles

The acceptance test extension selects an existing profile. Use trusted, dependency-free projects with UTF-8 files, real `src/` and `tests/` directories and the following layouts. Files outside the snapshot are unavailable during checks.

| Test extension | Local snapshot | Isolated checks |
|---|---|---|
| `.rs` | `Cargo.toml`, `Cargo.lock`, all Rust files under `src/` and `tests/` | Homebrew Cargo build and test with `--frozen`. The separate case runs as the `factory_acceptance` integration test. Use a self-contained Cargo package with its own workspace when nested. |
| `.mjs` | `package.json`, all `.mjs` files under `src/` and `tests/` | Node on the trusted PATH, tested with 24.22.3. The built-in test runner uses TAP output and the `tests/**/*.test.mjs` pattern. The separate case runs as `tests/factory_acceptance.test.mjs`. |

Reserve the acceptance filename in each profile. The runner inserts the case only into a disposable test copy. It requires a nonempty existing suite, no failures or skipped cases and the same pass count on both versions. It checks exactly one acceptance test separately. File-only TAP subtests are rejected, so avoid naming an actual test like a test file path. Tests can pass for the wrong reason. Review their assertions and the change together.

The input goal can contain 1 to 2,000 UTF-8 bytes after trimming. Select existing files under `src/` only, up to 32 KiB of content in total. Use ASCII letters, digits, dot, underscore and hyphen in each path component. Hidden components, duplicate paths and links in captured sources are refused. Keep tests separate. A simple guard rejects editable sources containing the literal Rust markers `#[test]` or `#[cfg(test)]`. It cannot recognize every inline test or prove semantic preservation.

The engineer returns complete replacement files bounded by `FILE src/path` and `END FILE` lines. The response is limited to 64 KiB. Only a nonempty change within the selected set can reach validation. The model cannot select commands, change the test file or edit the original checkout. Build and test processes run under the macOS sandbox with a cleared environment, read-only snapshot, temporary build area and no network permission. Each check process has a 90-second limit. Each provider invocation has a 180-second limit. This profile depends on the macOS sandbox and installed toolchain. It is intended for trusted projects. It does not provide a VM, a resource quota or protection against a malicious local user.

## Check a Rust proposal

After the existing suite and independent case pass on a changed Rust team proposal, the coordinator automatically checks its quality before review. The candidate stage includes this analysis time. No extra worker is dispatched. A base that already satisfies the case has no candidate to measure. The earlier single-agent pilot has no delivery path. The Node test profile remains available and reports `quality=unsupported` because these analyzers are configured for Rust only.

The local tools must already be present on the trusted Mac. This profile uses Homebrew Cargo and Python 3.12 in `/opt/homebrew/bin`, matching LLVM tools under `/opt/homebrew/opt/llvm/bin`, and the Crapper, Dryer and Mutator Python packages under `~/tools/<tool>/src/<tool>`. The existing Crapper virtual environment supplies `tree_sitter` and `tree_sitter_language_pack` in `.venv/lib/python3.12/site-packages`. The latter needs its existing v1.28.0 manifest and Rust grammar under `~/Library/Caches/tree-sitter-language-pack/`. The coordinator copies these inputs into a private directory. It never runs installation wrappers or looks for tools in the checkout.

1. The coordinator builds the candidate and reviewed acceptance test together with Rust coverage instrumentation. A fresh `cargo test --frozen` must reproduce the existing count plus one. Only this build's artifacts and LLVM profiles feed the analysis.
2. Crapper scores functions intersecting the changed lines. The report records their count, lowest measured coverage percentage and highest CRAP score. Dryer compares forms, including small functions, with the other Rust sources under `src/`. Only pairs touching changed lines and scoring at least 0.8 count.
3. Mutator identifies changed sites and generates replacements for covered sites. The coordinator runs the same frozen suite and acceptance test in a separate read-only copy per replacement, one at a time. Only an observed failing test kills a mutation. A compile error or timeout invalidates the measurement. Build, coverage test and analysis each have a 90-second limit. All mutation tests together have a 90-second budget.
4. The private report records the executed, killed, surviving and uncovered counts and binds the measurements to the base, candidate and acceptance SHA-256 values. The [local board](../README.md#follow-local-tasks) shows validated numeric summaries. Neither raw diagnostics nor source text enter the quality fields.

| Quality result | Meaning for Rust delivery |
|---|---|
| `passed` | At least one measured function, positive coverage, maximum CRAP strictly below 10, zero candidate pairs and at least one executed mutation. Every mutation was killed and none was uncovered. |
| `failed` | Maximum CRAP at least 10. |
| `review` | Duplication, surviving mutations or uncovered sites need investigation. |
| `unavailable` | Missing or incompatible tools, incomplete evidence, empty measurements, zero coverage or execution error. |

A human can still inspect a patch when checks remain unresolved. `review_required` alone does not permit delivery. Rust delivery revalidates the counts, thresholds and digests before Git or GitHub publication. Old reports without the required evidence remain readable but cannot authorize a Rust delivery. Correct the problem and run a fresh proposal. Review the inputs and any provider costs before repeating the run.

To verify the installed tools with simulated workers and real Rust checks, build the release binary first, then run

```sh
CARGO_BIN_EXE_factory="$PWD/target/release/factory" rustc --edition 2024 --test -D warnings checks/quality_host.rs -o target/quality-host
./target/quality-host
```

## Decide on a result

A malformed invocation exits with 2. A failed preflight or run exits with 1. Once a run starts, inspect `report.txt` under the printed private directory. The report stores worker identities, profile, SHA-256 digests, attempted roles, test counts, acceptance results and elapsed time. It omits the goal and raw responses. The copies and diff can contain sensitive code. Keep `.factory/` out of version control in each project.

| State | Meaning and action |
|---|---|
| `already_satisfied` | The suite and acceptance case passed on the base. No provider was called. |
| `failed` | Inspect the last completed stage. A provider failure, invalid response, failed check, detected source drift or reviewer response other than `APPROVE` stops the run. There is no fallback. |
| `review_required` | The reviewer approved a tested proposal. Check `base/`, `candidate/`, `change.patch` and the report. Human acceptance is pending. |

Both successful states exit with 0. To replay a proposal, use its `candidate/` directory as `--project` while keeping the same team, acceptance test, file names and goal. Re-running on the unchanged original can consume quota again. To decline, leave the original alone. Before a separately authorized integration, verify the patch digest and current source, review the proposal and decide where to retain the regression test. The acceptance file remains outside the proposed patch.

## Record local feedback

After inspecting the report of a failed, already satisfied or reviewable run, record one observation. Use the actual project root and run ID. Put the input directly in that run's private directory, use a fresh filename and keep secrets, personal details, prompts, source and logs out of the note. Factory stores the text you explicitly supply without redaction.

```sh
run=factory.Example123
dir=".factory/$run"
shasum -a 256 "$dir/report.txt"
(umask 077 && set -C && : > "$dir/note.txt")
```

Edit the new `note.txt` locally. Keep observations out of the command line and shell history. Use UTF-8, at most 4 KiB total, with one `key=value` per line. Unknown or repeated fields are refused.

```text
category=missed_requirement
criterion=CA-01
role=qa
expected=Reject empty input
observed=Empty input was accepted
```

| Field | Allowed value |
|---|---|
| `category` | `missed_requirement`, `unnecessary_step` or `useful_result` |
| `expected` and `observed` | Required, nonblank, up to 1000 bytes each with no control characters |
| `criterion` | Optional `CA-` followed by two to six digits |
| `role` | Optional installed role ID from `factory roles list` |
| `supersedes` | Optional previous feedback ID from this same project, run and report |

Replace `<report-sha256>` with the 64 lowercase hexadecimal digits you verified.

```sh
./target/debug/factory feedback --project . --run "$run" \
  --report '<report-sha256>' --input "$dir/note.txt"
```

Success prints only `feedback_id=<sha256>`. Retrying the same fields in any order returns that ID once more without adding a row. For a correction, write a new complete note with `supersedes=<previous-id>`. The new row marks that entry as superseded and preserves its original text. Further corrections must point to the latest ID in that chain.

Each entry in `feedback.tsv` records the digest of the canonical project path, the run ID, the report digest and `status=pending_review`. A moved project, changed report or input outside that run cannot reuse the journal. Keep the directory private and outside version control. The journal is local, unencrypted, owner-only (0600) and limited to 1 MiB. The operator chooses when to remove input files and the journal. Removing the journal also removes its correction history and deduplication records.

Recording feedback imports no other notes or raw evidence, sends nothing to workers or GitHub, and grants no permission. The report, patch, approval digests and run outcome remain unchanged.

To keep a lesson, [review one observation against the offline catalogue](reference-cases.md#review-an-observation). Use the exact feedback ID to confirm a matching revision, decline the observation or inspect a separate synthetic Node QA draft.

## Observed V0.7 runs

Codex proposed changes and Claude Code approved both diffs. The CLI case preserved 48 tests. The generated command printed `2` and rejected an extra argument with exit code 2. The catalog case preserved one test and counted two distinct nonempty names after trimming. Both acceptance cases failed before generation and passed on the proposed versions. Replaying the candidates with neither provider on PATH returned `already_satisfied`. Neither proposal was applied. Future remote output may vary.

## Observed V0.8 runs

The V0.7 factory generated the catalogue and team command routing in `src/main.rs`. Its independent CLI test failed on the base, passed on the candidate and became a regression test after inspection. The installed V0.8 binary listed all roles and both templates in an empty directory without providers on PATH.

A separate V0.8 exercise selected product and engineering through Codex, then security and review through Claude Code. The proposed `agents count` command preserved the 57 existing tests and satisfied the independent case. Replaying the candidate offline returned `already_satisfied`. This exercise stays outside the shipped changes. The JavaScript example also passed with simulated providers using the two-role and seven-role presets. The full seven-role configuration has only been exercised with simulated providers.

## Trace one observation

Select the actual project, run ID, report digest and current feedback ID. Replace the three placeholders with the values you inspected when recording feedback.

```sh
./target/debug/factory feedback --project . --run '<run-id>' \
  --report '<report-sha256>' --history '<feedback-id>'
```

The command prints a read-only summary. A different project, changed report, superseded note, missing journal or mismatched feedback digest fails the lookup. It never searches by timestamp or falls back to another run on the same issue.

| Output | How to interpret it |
|---|---|
| `issue`, `repository_sha256`, `revision` | The recorded issue number, SHA-256 of the lowercase repository slug and recorded commit. Manual runs can lack these fields. |
| `scope_sha256`, `candidate_sha256`, `patch_sha256` | A digest of the selected paths in sorted order, joined by one NUL byte, and the proposal and patch references from the report. The selected scope can include unchanged files. The lookup never opens the patch or project sources. |
| `plan=verified`, `plan_id` | The run stage header identifies a plan whose plan, review and test digests match the report. Identity fields and selected paths must agree. Two runs may share this plan. The manifest does not identify a QA generation attempt, so the lookup associates no QA retry by time. |
| `phase`, `attempt`, `stage`, `outcome`, `elapsed_ms` | A validated plan or run stage. Skipped and interrupted stages have no duration. A measured zero is distinct from missing evidence. Read the separate base and candidate test counts and acceptance flags for check results. |
| `worker_review` and `human_decision` | Separate recommendations and local decisions. A valid decision belongs to this run directory and exact report. No displayed digest or decision grants execution or delivery rights, and the history never infers a merge. |

`missing` indicates absent or unavailable evidence. `stale` marks an optional link that failed validation, including a copied decision, mismatched plan or unsafe file. Untrusted free text, note contents, credentials, raw paths and confirmation tokens stay out of the summary. The reader accepts only bounded local files, up to 64 KiB each or 1 MiB for the feedback journal. It does not write evidence, contact GitHub or call a provider.

## Inspect automatic feedback

Each completed team or single-agent run writes one `automatic_feedback` line just before the final `state` in its private `report.txt`. This includes runs from approved plans. Preparing a plan, generating a QA test or running a reference case creates no task outcome here.

```sh
./target/release/factory feedback --project . --automatic
```

The command reads local evidence without calling a provider, changing reports or adding manual notes. It lists each verified attempt once, ordered by run ID. It omits goals, replies, notes, repository names and file paths.

| Field | How to read it |
|---|---|
| `signal=already_satisfied` or `review_required` | The base already met the request or the candidate awaits human review. |
| `signal=checks_failed` | The base or candidate failed verification. Inspect the stage and reproduce the check. A passing base suite with an unmet acceptance criterion normally starts work. |
| `signal=changes_requested` or `refused` | The reviewer requested changes or a scope or approval check stopped the run. These controls alone never open an improvement proposal. |
| `signal=failed` | Another failure. Inspect `stage` and `reason` if known. A dash means no typed stop is available. |
| `human` | The latest verified local decision for this exact report and run directory, one of `approve`, `changes` or `decline`. A missing decision stays `missing`, even when a worker approved. |

Two attempts on the same repository and issue yield `attempts=2 tasks=1 extra_attempts=1`. The two rows share an opaque task key. An extra attempt can indicate rework. It says nothing about the cause. The same issue number in another repository is a separate task. Runs without an issue each count as one task.

The command can reconstruct outcomes from older reports with sufficient evidence. For teams it checks the recorded sequence of stages against the report. An incomplete run, a contradictory label, missing team stages or a stale decision leaves the run out of the totals and prints `unresolved run=…`. A complete summary exits 0. An incomplete summary or an unreadable project history exits 1. Invalid arguments exit 2.

Use [recurring feedback](#compare-recurring-observations) for manual notes and repeated technical stops. A new pilot report can establish a failed check without a team trace. Notes without a verifiable worker stay unresolved. Reading the summary never triggers a retry, an approval or a change to instructions.

## Compare recurring observations

Use the real project directory to compare its local attempts. A single observation is enough to appear. The summary is read-only and needs no signed-in client.

```sh
./target/debug/factory feedback --project . --recurring
```

Each group reports distinct attempts and tasks. A task is the same case-insensitive repository and issue number used by the board. A manual run without that pair counts as its own task. Two runs on issue 17 and one on issue 22 give three attempts and two tasks in the same group. The result is recomputed from local evidence. It ignores identical retries and removes superseded observations. Different groups can include the same attempt, so do not sum their counts as a project total.

| Group | Meaning |
|---|---|
| `problem` | A recorded stage and a specific criterion, or a confirmed terminal stop. Groups keep profiles, stages, categories, criteria and stop codes separate. |
| `challenge` | A specific human objection to a satisfied base or an expected scope, approval or review refusal. Routine controls alone do not count as problems. |
| `positive` | A useful result with enough context. It cannot consume a failure reference. |
| `unresolved` | Missing, inconsistent or ambiguous evidence. A damaged journal can leave only an unresolved run ID. |

For feedback, set `role` to the worker you saw in the trace and `criterion` to the applicable CA number. The same role alone says nothing about the cause. The comparison also requires the exact same expected and observed text, checked privately by digest. Different wording may produce separate groups with similar labels. No similarity search or attribution is performed.

To identify a worker stop, write the exact saved code, for example `observed=timeout`, and its matching `role` in the private note. The failed report must agree with the final failed stage and the terminal `stop` row. Exactly one matching objection combines both references into one event. Ambiguous objections stay unresolved and the confirmed stop still counts once. No part of a free-text description is interpreted as a stop.

The lines under a group identify each run, opaque task key, report digest, feedback ID and stop code where known. Use [the history command](#trace-one-observation) for a feedback ID or `factory explain` for a stop. The summary omits raw notes, private comparison digests, repository names, paths, prompts, code and replies. It creates no evidence files and grants no approval or publication permission.

## Trace recurring feedback on the board

Open **Learning** on the project board and compare it with `factory feedback --project . --recurring`. Both use the current observations and verified stops across the full local history. The 7 and 30 day selectors do not date manual observations. A board restricted by `--run` omits this project view.

Expand a group to see the issue number when known and the local attempts. Each attempt counts once in that group. A repeated note has no effect. Refresh after a correction to see only the active entry. An observation can appear here even if it does not meet the stricter conditions for an improvement proposal. A confirmed stop with one matching note keeps the category and appears once.

- **Production** opens the stage of that attempt. If the timeline cannot verify the stage, the link opens the attempt and shows a warning. A missing stage never borrows a role from another attempt.
- **Team** opens the recorded worker for that stage, when verified. Press Escape at the destination to return to the same group. The board pauses automatic refresh while a group is open in Learning.

The gap count includes attempts without a verified observation, including runs with no journal or confirmed stop. An unavailable or altered journal does not erase other attempts. Local history cannot identify evidence removed in full. An unresolved note stays separate from verified problems.

The tab shows validated labels, issue numbers and local attempt references. It omits free text, feedback IDs, report digests and private comparison keys. Keep the saved page private. Reading it makes no provider calls, modifies no evidence and grants no approval.

Run `cargo test --frozen --test feedback -- learning` for task counts, corrections, gaps and links to the recorded attempt and role.

## Prioritise recurring problems

Run this read-only check after collecting feedback or correcting an observation.

```sh
./target/release/factory feedback --project . --improve
```

The Factory uses the [same task identity and grouping rules](#compare-recurring-observations). It lists problems affecting at least two distinct tasks, ordered by task count, then by attempt count, both descending. Equal counts keep the stable group order. A retry alone cannot open a proposal. A note with identical expected and observed behaviour cannot establish a defect. A separately confirmed stop still counts. Positive observations and objections to expected refusals do not become proposals.

- `improve=ready` lists candidates. `improve=none` means no group met the threshold. Both exit 0.
- `improve=incomplete` exits 1. Check the listed unresolved runs, including failed attempts with missing or inconsistent stage records. Known candidates remain visible. Missing or unreadable project history also exits 1.
- Each entry includes a priority, counts, evidence references, one proposed instruction and its SHA-256. The text comes from fixed templates using the category, stage, stop code and validated criterion. It never includes the original note. Different problems can suggest the same instruction. Keep the report and feedback references to distinguish them.

For `action=manual_review`, investigate the stop or role before changing the workflow. For `action=qa_guidance`, review the linked feedback and [qualify a target and an independent reserve](reference-cases.md#compare-a-change-to-qa-guidance). Copy the approved draft into the plan's `proposed=` line. The [tracked comparison](reference-cases.md#track-a-qa-improvement) prints the same `proposed_sha256` for unchanged text. Editing the instruction requires new trials. The suggestion creates no plan, trial, approval or scheduled job.

## Inspect stage timings

Inspect the private directory of a team plan or run. Each has a separate `stages-v1.tsv` file. Each QA generation attempt that starts a worker creates its own `qa-<attempt>.tsv` beside the plan. These local files have mode 0600. A failed planning attempt can now leave a directory with stage evidence but no approved plan. There is no change to the single-agent pilot.

The first row contains four tab-separated fields, the literal v1, the phase (plan, qa or run), the local attempt ID and the originating plan ID or a dash for manual runs. Use the exact IDs rather than timestamps to match retries. The reviewed plan and test digests in existing files remain authoritative.

- A begin row records the stage (base, candidate or worker), role and adapter. Checks use a dash for each worker field. Only role and adapter IDs from the built-in catalogues are written.
- The next end row holds ok or failed and elapsed whole milliseconds from a monotonic clock. The elapsed time includes the operation and validation of its result. A successful base check with unmet acceptance is expected progress. A rejected proposal or invalid worker decision fails its stage.
- A zero means the measured interval was below one millisecond. When the base already satisfies acceptance, skip rows identify workers and candidate checks with no duration. An interrupted begin has no matching end and remains incomplete. An absent stage has no measured time.
- Each operation has its own timer. Human approval waits, argument validation and time between commands are excluded. Recording failures stop the operation. Only stages actually entered have a begin row.

The workflow bounds the number of rows by the fixed role list and two check stages. There are no free-text fields, sources, prompts or raw replies. Treat older runs without this file and malformed records as missing evidence. Timings are never read as approval, delivery instructions or test results. Deleting these private metrics does not change the report or plan digests.

## Inspect dated history

Open a task card and scroll to **Task path** (**Percurso da tarefa**). A verified plan appears as **Preparation** before any run and shares the card with a matching queue entry. Review the scope, then inspect each QA attempt. When a reviewed test has been uniquely matched to a run, the card marks it as used. A plan or QA attempt adds no run to the project totals.

Use Tab and Enter to inspect a stage. Its heading shows the role or check, result, duration and worker when recorded. The input reference names the parent plan for QA and for a verified planned run. Other runs show their own ID. An incomplete stage gives no proof of success. A missing required security worker can stop work before any stage is recorded. In that case the attempt history carries the reason. No board action dispatches a worker or approves a plan.

Run `factory board --project .` and expand **Histórico do projeto**. Use `--lang en` for **Project history**. Read top to bottom by start sequence. A shared plan and its QA attempts appear once, even across several runs. Each stage shows its start, end if recorded, and the original monotonic duration. A stop includes the recorded reason when available. A skipped stage and a stage still running or interrupted have no invented completion time. The ordinary card keeps the execution result. A single-run filter reads only that run and omits the project table.

On narrow screens each attempt appears as a vertical card with its origin and stages. The same labels and icons appear in the wider table. A green check means completed, a red cross means stopped, a grey dash means skipped and amber dots mean interrupted or still in progress.

For example, suppose a plan is followed by a QA timeout, a second QA attempt that writes a review, and two runs. Both runs can name that second QA attempt. The board verifies the report against the plan, selected paths, review and acceptance file. It requires the same task and parent, a matching plan output and exactly one matching QA output completed between plan and run. If that chain is missing, ambiguous or stale, **Selected test** stays **Unknown**. A later retry cannot establish an earlier choice.

New team traces have a separate private `history-<attempt>.tsv` beside their stage file. A QA file lives with its plan. Each tab-separated header records `v1`, the SHA-256 digest of the canonical project path, the SHA-256 digest of the task key, phase, attempt ID and plan ID or `-`. The task key is the lowercase repository slug plus `#` and issue number, or the individual run ID for unlinked work. Each event records a project sequence, UTC milliseconds since the Unix epoch, an operation and a reference.

| Operation | Reference |
|---|---|
| `start` | `-` |
| `begin`, `end` | The role or check in the matching stage trace |
| `skip` | `workers` or `candidate` |
| `output` | SHA-256 of the saved plan or QA review, after the corresponding stages succeed |

The sequence resolves equal or reversed wall clocks. Keep the private `.factory/history-sequence-v1` counter with the project. Its lock protects the next number. The counter and new files are created with mode 0600. A busy or invalid counter or a failed history write can leave a gap. It never grants approval, retries or changes worker dispatch. The board rejects linked, oversized, truncated, conflicting or foreign evidence. It does not repair files or backfill legacy dates. Copying files within the same project preserves valid dates. Moving to a different project path invalidates the binding. The preflight before team tracing, single-agent pilot and reference trials do not create this history.

To reproduce the fixed-clock, changed timestamp, invalid evidence and simulated QA retry checks offline, run `cargo test --frozen --test board --test planning history`. The planning fixture uses simulated clients and deliberately stops at the baseline check. Neither the board nor these tests call a paid provider.

## Inspect provider usage

Each team attempt has a private `usage-<attempt>.tsv` file (mode 0600) next to its stage timings. Its first row matches the timing header exactly. Match the phase, attempt and plan before joining each row to the worker stage with the same role and adapter. Each role runs at most once per attempt. A QA retry has a new attempt ID.

The remaining rows use this tab-separated order.

```text
worker  role  adapter  provider  model_id  input_tokens  output_tokens  cache_read_tokens  cache_creation_tokens  cost  currency
```

- A dash means unavailable. Zero means an explicit count of zero tokens. Both [configured clients](providers.md#per-invocation-usage) default to text, so all seven measurement fields are dashes unless you select `FACTORY_USAGE=structured`. Only a single unambiguous Claude model name can appear. Neither client supplies a verified monetary charge. The provider name comes from the registry.
- The factory records one row when an adapter returns, including errors. A row is evidence of an attempted dispatch, never proof of a billable request. A skipped worker, failed preflight or interrupted call can leave no row. A run satisfied by the base has just the header.
- Missing, duplicated or invalid counts are unavailable. A Codex cache count greater than the reported input is invalid. Claude cache reads and creations stay separate from uncached input. Do not combine counts across attempts or treat missing data as zero.
- As with stage timings, writing errors stop the operation. Usage records contain no free text or raw payloads and have no authority over approvals or delivery.

## Compare two selected attempts

Choose two distinct `selection_sha256` values printed by `factory select` in the same project. Pick the actual reference explicitly. The baseline preset in the preview only describes a ceiling.

```sh
factory compare --project . --baseline <baseline-selection-sha256> --candidate <candidate-selection-sha256>
```

This local command reads one pair of private `.factory/selection-<sha256>.tsv` records. It verifies the attempt IDs, assignments, dispatches and linked stage, usage and output digests. Both records must identify the same stage, task, project revision, inputs, scope, tests, required controls, profile, check implementation and environment. The command displays changed roles with their adapters and requested models. A dash denotes an unspecified model or an absent role. A changed worker, executable identity or guidance can also change the assignment. Names, instructions, replies and source paths stay private.

- Exit 1 means `comparison=inconclusive` with the affected side, a duplicate attempt or incompatible evidence. A missing baseline, interruption before the final record, unknown environment or stale file cannot establish savings. No retries or other records are added to the pair. Use the separate `compare --role` or `compare --guidance` commands for trials.
- Exit 0 means the pair matched. Read `verdict` before drawing conclusions. Exit 2 indicates incorrect arguments.
- `ceiling` counts assigned roles. `limit` is the operator's cap. `calls` counts recorded dispatch attempts including errors. A blocked worker or a satisfied base contributes no dispatch. `elapsed_ms` sums measured steps, including failed steps. Each difference is baseline minus candidate, so a negative value means an increase.
- Each currency shows its own amount and number of priced calls over dispatches. A percentage requires every call on both sides to have a price in the same single currency and a positive baseline amount. The current clients supply no verified charge. A lower amount or ceiling alone says nothing about quality or actual call reduction.

For example, three priced calls totalling 0.300003 USD in 110 ms and two totalling 0.200002 USD in 90 ms yield one fewer call, 20 ms less time and 33.33% lower observed cost. Two attempts stopped on their first call have zero call reduction even with different ceilings.

A failed candidate after a completed attempt, a failed quality check after a pass or a new human refusal takes precedence as `regression`. For the same measured Rust proposal and function count, lower minimum coverage or higher maximum CRAP also veto an improvement. Different measured scopes, unresolved checks, stale decisions and absent numerical quality evidence are inconclusive. This includes planning, QA, satisfied bases and Node runs without supported quality metrics.

For two reviewable proposals with passing checks and comparable quality, `observed_reduction` means at least one measured cost, time or call count fell. Inspect all differences for increases elsewhere. Otherwise the verdict is `no_reduction`. A pending human decision stays pending. The command cannot accept a proposal, attribute a cause, change defaults, run a test, contact a provider or publish anything.

## Explain a stop

After an interrupted team command, inspect its short PT and EN explanation. To read a saved run use `factory explain --project . --run <id>`. It reads only the selected local report. This read-only command exits 0 for a readable report, 1 for an unreadable one and 2 for invalid arguments. It cannot retry work or approve anything.

| Code | Evidence |
|---|---|
| provider_unavailable | Client executable missing or inaccessible during dispatch |
| timeout | A timed operation exceeded its limit |
| invalid_response | Malformed proposal, test or decision |
| scope_refused | The requested selection or proposed file was outside the allowed scope |
| approval_refused | A required approval did not match or a specialist explicitly requested changes |
| checks_failed | The base or candidate checks did not complete successfully |
| review_refused | The final reviewer explicitly returned REQUEST_CHANGES |
| unknown | No reliable cause is available |

The stage and code are written to stop_stage and stop_reason before the failed run state. The separate stage evidence carries a stop row after a failed end row. Before a stage starts, a refusal such as an unmatched approval is reported in the CLI without creating an approval or a synthetic worker call. No raw error, goal, path, source, reply or diagnostic is copied to the reason.

A failed acceptance assertion on an otherwise healthy base leads to implementation. It is not a stop. A completed run retains review_required or already_satisfied. A legacy failed report with no cause, an unfinished stage or an unrecognised label cannot identify a worker by inference. The explanation is diagnostic only and never grants authority.

## Follow up after a reviewed QA change

Use the original [revision plan](reference-cases.md) and a private file of matched selections. Keep the approval journal and the linked QA and execution directories. The report is local and read-only.

```sh
factory feedback --project . --follow-up .factory/revision.tsv --pairs .factory/pairs.tsv
```

Each line contains four selection SHA-256 values separated by one tab, in this order.

1. The QA selection using the original instruction.
2. The execution selection using that approved QA test.
3. The QA selection after the operator selected the proposed instruction.
4. The execution selection using that approved QA test.

Use private regular files, for example mode 0600. Pair only the same work, code, tests, checked environment and execution team. The operator supplies the order. The reader does not infer a chronology from file timestamps. The QA worker and verified model must match. The instruction must be the one reviewed for this project and task. A later withdrawal cannot erase a previously proven use. A suggestion, simulation, missing receipt or attempted change after withdrawal cannot establish exposure. Reusing an attempt in another pair cannot increase the count.

A repeat requires active QA feedback with the original criterion, category, expected and observed behavior. To record a clean check after actually inspecting it, use the normal feedback command with `category=useful_result`, `role=qa`, the same criterion and the original expected behavior in both `expected` and `observed`. The execution checks must support that observation. Unsupported Node quality remains labelled separately. Missing or conflicting findings never mean a clean result.

Read `eligible`, `affected`, `missing`, and `observed` for each instruction digest. The denominator counts checked attempts only. Data gaps and empty or incompatible comparisons leave the report inconclusive with exit 1. Complete observations return 0. Review any `recurrence=human_review` against the original feedback ID, case version, approval, selections, later feedback and the per-pair quality, duration and known costs. A lower observed rate does not establish a cause or grant approval. No automatic rollback, retry or issue update occurs.

### Inspect the same pairs in Learning

Keep the reviewed plan at `.factory/revision.tsv` and the approved selection list at `.factory/pairs.tsv` under the project root. Protect both files and keep them out of source control. Run the command above and `factory board --project . --lang en` from the same directory containing the qualification records in `target/replays`. Open **Learning** and find **QA guidance follow-up**. The project board hides this panel if both files are absent or you select `--run`. Busy journals, an invalid revision or missing evidence can make a reading inconclusive. Retry after any active writer finishes.

Match the first 12 characters of each instruction digest with the command output. The panel identifies the reviewed case and version, QA criterion and category. It hides the instruction text, feedback and approval details. Treat saved HTML as private because it still contains attempt references. The pairs define the comparison, independently of the 7 and 30 day filters. Only confirmed project use counts. Controlled trials never enter either total.

Read affected over checked on each side. For complete pairs, 2/4 then 1/4 means one fewer observed recurrence and one remaining case to review. A missing clean check makes the revised figure 1/3 and hides the difference. An excluded pair also prevents a conclusion. Expand a pair to compare execution quality and combined QA and execution time. A cost total requires every call on that side in the same currency. The attempt button opens Production. A separate QA button requires a matching recorded stage. Escape returns to the pair.

Run `cargo test --frozen --bin factory --test feedback follow_up` for the controlled examples. The test-only sample yields 2 of 4 and 1 of 4 on repeated reads. The operator command rejects simulation plans.

### Compare reviewed instructions for other roles

Open **Learning → Recurrences by role** on the project board. For each case, compare two instruction versions that you reviewed locally. You confirm actual use and the result of the same evaluation for each attempt. Factory checks the attempt records, dates and conditions. It cannot verify your judgement. This read-only comparison neither activates guidance nor changes approvals. Automated QA follow-up remains separate.

Use a private regular file at `.factory/role-pairs.tsv` under the project root. Keep it and saved HTML out of source control. On macOS, create the header once without replacing an existing file.

```sh
(
  set -eC
  umask 077
  project=$(stat -f '%d:%i' .)
  printf 'v1\t%s\n' "$project" > .factory/role-pairs.tsv
)
```

Keep the file at most 64 KiB with a final newline. The header binds it to this project directory. Add one reviewed pair per line using single tabs between the 15 fields. Never include instructions, replies, paths or incident text.

| Fields | Values in order |
|---|---|
| 1–5 | `reviewed`, role ID, SHA-256 reference of the reviewed case, criterion such as `CA-01`, `missed_requirement` or `unnecessary_step` |
| 6–10 | Original selection SHA-256, instruction SHA-256, use confirmation time, result confirmation time, result |
| 11–15 | Revised selection SHA-256, instruction SHA-256, use confirmation time, result confirmation time, result |

In a plan, compare `product` or `architect`. For execution, use any recorded role except `qa`. Read `selection_sha256` and the last field of the role's `assignment` line in each private `.factory/selection-<digest>.tsv`. Use full digests. Both role stages must have completed successfully in order. Match the same task inputs, criterion, checks, environment and worker. The other assignments must stay the same. A planning architect must have received the same proposed criterion. Review, Security and Release must have seen the same patch, with matching security evidence when required.

Record each confirmation in UTC milliseconds since the Unix epoch. Confirm use at or after the recorded stage end. Confirm the result at or after that confirmation. Future times are invalid. Use `repeat` for a recurrence and `clean` for a verified absence. When the result is still unknown, enter `-` and `unknown` in the last two fields of that side. Replace those two fields after checking it and reload the board. Missing proof of use, incompatible conditions or reuse of an attempt for that role makes the role unavailable until corrected.

The board groups the selected pairs by role, case, criterion, category and version pair across the full history. It shows the first 12 characters of each case and version digest. Expand **View stages in Production** to check the task, role and attempt. Press Escape to return. The 7 and 30 day filters do not change this comparison. Selecting `--run` hides project comparisons.

For example, Product with 3 recurrences in 8 checked attempts on each side has an unchanged rate. Review with 2/6 before and 0/3 after, with three more outcomes pending, is partial. An unchecked side has no rate. A role without observations is unavailable. Run `cargo test --frozen --bin factory --test board role_pairs` to check these examples with synthetic records.

## Review pending decisions

Run `factory board --project . --lang en` and open **Overview**. In Portuguese, choose **Visão geral**. Use Left or Right to switch tabs and Home or End to jump to the first or last one. Tab to **View in Production** and press Enter to inspect that task. Escape closes the dialog and returns focus to its card. The attention filter survives tab changes. With `--run`, only the selected run is available.

One task has at most one current request. The inbox and Production use the same local evidence. The board keeps stopped work and invalid records out of the pending count. A timestamp gives the time since the recorded output, question or proposal. An unknown or future date leaves the wait unknown. A local snapshot cannot verify the latest state of a GitHub issue.

| Decision | Version to inspect | What continuing means |
|---|---|---|
| Review plan scope | Plan ID and SHA-256 of `plan.txt` | Check scope and selected paths. Starting QA in the CLI shares selected code with a worker to generate a test. |
| Review generated test | QA attempt and SHA-256 of `review.txt` | Check the generated test as text. Starting a run executes checks and can share code with workers. |
| Clarify requirement | Exact plan ID and digest, with approved question text | Resolve the question with the team before reviewing scope. The board cannot record an answer or start planning. |
| Review proposal | Latest eligible run and SHA-256 of `change.patch` | Use the existing local `factory decide` flow after review. Sending code or opening a draft requires separate authorisation. |

A verified later plan replaces earlier requests. Starting QA retires the scope request even if QA then fails. Only one matching test output can be pending. Later runs and recorded decisions retire older requests. A new eligible proposal needs its own decision. An invalid decision or inconsistent delivery receipt requires inspection. Reading a page, switching tabs and filtering do not contact providers, run project checks, grant approval or publish anything.

### Record a question approved for display

Use a private `.factory/questions.tsv` file for a current plan before QA. The text appears in saved HTML. Only include a question reviewed for that audience. Keep the file and snapshots out of version control. The board never turns an error message into a question.

This macOS example creates a new file without replacing an existing one. Substitute the current repository, issue number and plan ID. Check the digest against the reviewed plan first.

```sh
(
  set -eC
  umask 077
  plan=factory.PlanRun003
  digest=$(shasum -a 256 ".factory/$plan/plan.txt" | cut -d ' ' -f 1)
  {
    printf 'v1\t%s\n' "$(stat -f '%d:%i' .)"
    printf 'team/tool\t23\t%s\t%s\t-\tDoes the export include inactive customers?\n' "$plan" "$digest"
  } > .factory/questions.tsv
)
```

The header uses the same device and inode as the [local queue](../README.md#follow-local-tasks). Each UTF-8 row contains repository, issue number, plan ID, plan SHA-256, UTC milliseconds or `-`, and the approved question. Separate fields with tabs and end the file with a newline. The queue's 80-character title rules apply. Local files over 64 KiB, links, foreign headers and public files are ignored. Duplicate matching requests cannot select a question. Remove the row after clarification and review the plan separately. A question grants no permission to share code.

Run `cargo test --frozen --test board --test delivery` to check both languages, current and superseded requests, decisions and damaged records with synthetic projects.

## Compare human-approved tasks

Open **Overview** on the [project board](../README.md#follow-local-tasks) and choose 7 or 30 complete days in UTC. The current period ends at midnight today. The previous period has the same length and ends where the current one starts. The chart labels both date ranges and each daily count. Change is the current total minus the previous total. Changing the period leaves pending decisions alone. A single-run board omits project results.

For example, on 1 April 2024 the seven-day period covers 25–31 March. The previous one covers 18–24 March. Two first approvals in the current period and one in the previous period give a change of +1. A second approval for the same task on 31 March adds nothing. An approval on 1 April enters the chart on 2 April.

**View decisions** opens the contributing list for either period. Choose a run to see its recorded approval in Production, even when a newer attempt has failed. This clears the attention filter so the card stays visible. Press Escape to return to the card. The selected period survives tab changes and automatic refresh.

The board groups local runs by case-insensitive repository and issue number within the selected project. It uses the earliest verified human approval time across the entire task history. A recommendation, a pending or declined proposal, a request for changes, an already satisfied task and a reference trial add no approvals. Approval by itself proves neither publication nor integration.

Coverage counts usable local decision histories over all histories with a recorded decision or evidence to inspect. A missing date, a stale receipt, an incomplete proposal or dates in the wrong order can hide the first approval. The board excludes that history and withholds the change. Without usable decisions the figure is unavailable. A verified refusal alone yields zero. File modification times never supply dates. The board cannot detect a history removed in full or recover decisions from GitHub.

Run `cargo test --frozen --bin factory --test board -- approvals periods` for offline examples of UTC boundaries, repeated approvals, incomplete evidence and refresh.

## Inspect activity by role

Open **Team** on the [project board](../README.md#follow-local-tasks). The full template lists seven possible roles. Each card separates the template name and adapter from the most recent dated observation. A two-person team leaves other roles visible with unknown availability. A single-run board omits Team.

Expand a role to see all observed stages, newest start sequence first. Two tasks using the same role have separate entries. A recorded end shows completion or a stop. A pending local decision marks the task as waiting for human review. An unfinished stage leaves activity unknown, however recent its start. The board never polls workers or infers availability from a dispatch.

The board uses the adapter in the stage trace. It displays the worker name when the report records a matching dispatch, assignment and provider. For planning and test generation, it checks the exact trace against a unique private selection record and its usage and output evidence. Missing, invalid or ambiguous names appear as unknown. Keep saved HTML private and use technical worker names without personal data.

Select **View in Production** to open the corresponding task and stage. Press Escape or close the dialog to return to the same role. A stage without a verified task link has no button. In watch mode an open role in Team pauses automatic refresh.

Choose 7 or 30 complete UTC days. Both Team and Overview keep that choice. The duration table and the outcomes in Team change together. The table groups dated stage starts by role and phase, separating QA generation from QA review. A shared plan contributes once. Coverage shows measured durations over started stages. Skipped stages are excluded. An unfinished stage adds no duration. A measured zero appears as **0 ms** and a missing median as **—**. Production keeps its detailed means.

Run `cargo test --frozen --test board -- team` for offline examples. Four durations of 1, 3, 5 and 11 seconds and an unfinished stage give a median of 4 seconds with 4/5 coverage.

### Review project outcomes by role

Expand a role in **Team**. Results are shared project outcomes. They cannot establish an individual's contribution. Both the duration table and the outcomes use the same seven or thirty complete UTC days. The stage list keeps its full history.

| Role | Eligible unit and positive outcome | Source and date |
|---|---|---|
| Product | One requirement accepted without clarification | Reviewed case, first recorded stage start |
| Architecture | One validated plan accepted unchanged | Reviewed case, first recorded stage start |
| Engineering | One task approved on its first decision | Same first proposal, exclusions and decision dates as Overview |
| QA | One known defect detected by QA | Reviewed case, first recorded stage start |
| Security | One reviewed alert confirmed | Reviewed case, first recorded stage start |
| Review | One known defect caught before approval | Reviewed case, first recorded stage start |
| Release | One separately authorised delivery with a confirmed draft | Local receipt at confirmation or reviewed failure at the recorded time |

For facts absent from the reports, review the evidence locally before adding a row to the private project file `.factory/outcomes.tsv`. Keep it out of Git. Use a single regular file with mode 0600, UTF-8, at most 64 KiB, literal tabs between fields and a final newline. The header has two fields, `v1` and the project's device and inode joined with a colon, obtained with `stat -f '%d:%i' .` on macOS.

* A case has six fields, `reviewed`, role ID (`product`, `architect`, `qa`, `security` or `reviewer`), a stable 64-character lowercase SHA-256 case reference, attempt ID, SHA-256 of the exact `history-<attempt>.tsv` file and `yes`, `no` or `unknown`. Use the same case reference across retries and a different one for each separate defect, requirement, plan or alert. Find generated QA history under its plan. Use `shasum -a 256` on the file. The role needs a dated successful stage. That stage alone never proves a positive outcome.
* For a separately authorised delivery confirmed to have ended without a draft, record five fields, `delivery`, attempt ID, SHA-256 of its `report.txt`, UTC time in Unix milliseconds and `no-draft`. Never enter an unattempted recommendation. A verified draft receipt takes precedence. A push alone leaves a gap.

The file is a local human attestation. Its completeness depends on the reviewer. Report unknown outcomes explicitly. Missing samples show a dash. Conflicting results for a case withhold the rate. Invalid rows withhold rates that rely on the register. A partial count is evidence of observations only. An absent, unreadable or foreign register supplies no observations. Engineering still uses the original decisions. The HTML includes counts and links to confirmed PRs. Keep it private.

Run `cargo test --frozen --test board -- role_outcomes` for the offline examples, including 18 detections in 20 known defects, retries, incomplete observations and a draft confirmed in one of two authorised deliveries.

## Check first-proposal approval

Open **Overview** and use the same [complete UTC days](#compare-human-approved-tasks) as the approval count. The first-proposal rate is the number of initial proposals approved by a person divided by the number of initial proposals with a verified human decision. Each proposal belongs to the day of that decision. Expand **Daily values and decisions** in either period to inspect the daily fractions and open the exact decisions in Production.

For each project, repository and issue, the board checks the recorded sequence of attempts before filtering by date. A failed check before a proposal is ready cannot become the first proposal. A change of scope on the same issue keeps the original first proposal. A later approval can count as a [human-approved task](#compare-human-approved-tasks) even if the first proposal needed changes. It never replaces that first result, even when the first decision falls outside the selected period.

For example, three initial approvals, one request for changes and one refusal give 3/5 (60%). A later approval following the request leaves that fraction unchanged. With 2/5 (40%) in the previous period, the change is +20 percentage points. The board calculates the difference before rounding to one decimal place.

Project exclusions cover tasks without a proposal, first proposals without a human decision and histories that need verification. The counters cover the whole project because excluded records can lack dates. An agent recommendation cannot count as a human decision. Missing order or conflicting evidence excludes the affected history and suppresses the change. A period without decisions has no rate. A verified refusal alone gives 0/1 (0%). The live inbox stays independent of the dates.

Run `cargo test --frozen --test board -- first_proposal approvals:: inbox::` for offline checks with synthetic data.
