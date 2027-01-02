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

## Limit an installation to one project

Run this once after installing, from the root of the project's own clone.

```sh
factory setup --project .
```

It stores the full path of the folder and the GitHub repository of its `origin` in `~/.config/factory/setup.txt`, readable only by you. From then on:

- Commands that take `--project` as a direct argument use that folder when you leave it out. `preview`, `select` and `compare` still need it written.
- Any other `--project` is refused before the command starts.
- A GitHub issue or delivery is refused if the clone's `origin` is no longer that repository. A project without an `origin` stays local.

`factory setup` shows the current choice and `factory setup --project <dir> --replace` changes it. An unreadable setup stops every command that could use it. Without a setup, each command accepts the folder you give it, as before.

The setup limits what Factory works on. Test and plan paths that you pass on the command line can still be outside the project. The [provider sandbox](providers.md#provider-contract) separately keeps Codex and Claude Code out of your folders. To use another setup in one shell, set `FACTORY_CONFIG_DIR`. Factory's own tests use projects of their own, so on a machine with a setup run them with `FACTORY_CONFIG_DIR=/nonexistent cargo test --frozen`.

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
| `divide` | `architect` | `map` |
| `divide` | `qa` | `source` |
| `qa` | `qa` | `source` |
| `run` | `product` | `goal` |
| `run` | `architect`, `engineer` | `source` |
| `run` | `qa`, `security`, `reviewer`, `release` | `diff` |

These scopes describe the payload of a possible later call. All include the goal, role instructions, worker guidance and any criterion sent with the goal. `paths` adds eligible names, `map` adds those names with sizes and public function names, `source` adds selected file contents and `diff` adds the tested patch with context lines.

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
| Software Engineer, required | Selected sources, approved new paths and, on a retry, the previous refusal | Scoped line edits and new files |
| QA Engineer | Tested diff | Proposed regression scenario with an input and expected output |
| Security Engineer | Tested diff | Assessment of permissions, input validation and data exposure |
| Code Reviewer, required | Tested diff | Exact `APPROVE`, or `REQUEST_CHANGES` with an optional one-line reason |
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

### Create new files

Add `--create src/<path>` after the first `--file` for each file the engineer may create. The path must be new, sit under `src/` and use the project's language extension. A name that differs from an existing path only in letter case is refused. A Rust module also needs an editable file that declares it.

```sh
./target/release/factory run --project . --preset default --retry \
  --accept case.rs --file src/lib.rs --create src/limit.rs "Reject starts later than 2000 ms."
```

The engineer may leave an approved file out, but any other new path stops the run. New files cannot contain tests or test conditions. Reports for issues and local tasks list each approved path as `create=`, and delivery accepts only those paths. A plan written by the architect still selects existing files only.

### Retry one refused reply

`--retry` goes immediately after the team, or after `--require-security`, and allows one correction. Without it every run stops at the first failure. The correction is a new attempt with its own directory. Its report names the first one in `retry_of`. The base checks run again and every worker is called again, so the call ceiling is twice the size of the team.

| First failure | What the engineer receives |
|---|---|
| The reply cannot be applied | The reason, such as a missing or repeated quote |
| The project does not compile | Up to 20 compiler errors, one line each, without the source around them |
| A project test fails | The names of the failed tests |
| The acceptance test fails | A notice that the goal is not met. The test and its output stay local |
| The reviewer requests changes | The reviewer's reason, one plain line |

The engineer also receives its previous reply when it has at most 32 KiB. Compiler errors and test names can mention names and paths outside the selected files, and a reviewer's reason passes to the engineer's provider. Leave `--retry` out if that is not acceptable.

A path outside the scope, a refusal from another role, an unavailable client, a timeout or a failing base is never retried. The reason stays in the private `failure.txt` of the failed attempt, with or without `--retry`. `factory preview` and `factory select` do not accept `--retry`, so a local task run through a selection keeps one attempt.

### Chain the parts of a larger change

Use `factory chain` when a change does not fit in one 32 KiB run. You write the plan and its tests. Each part runs as a normal supervised attempt on a private copy that already contains the earlier parts. Keep the plan and tests outside `src/` and `tests/`, for example in `.factory/tasks/`.

```text
goal=Export the attempt history
test=whole.mjs
CA-01=The history is readable from code
CA-02=The export has one line per attempt

PART 01
goal=Read the history
covers=CA-01
edit=src/catalog.mjs
create=src/history.mjs
test=history.mjs
contract=readHistory(dir) returns one object per attempt, oldest first.

PART 02
goal=Export the history as CSV
covers=CA-02
after=01
edit=src/export.mjs
read=src/history.mjs
test=export.mjs
contract=exportHistory(dir) returns one line per attempt, with a header.
```

| Field | Rule |
|---|---|
| `goal`, `test`, `CA-01`, `CA-02`… | Start the plan. Every criterion needs at least one part |
| `PART 01`, `PART 02`… | One to eight parts, in the order they run |
| `covers`, `after` | Criteria of the part, and the earlier parts it depends on. Separate several with commas |
| `edit`, `create`, `read` | One path per line. A part edits at least one file. All its existing code fits in 32 KiB |
| `test` | One standalone acceptance case, relative to the plan. It must compile and fail on the current project |
| `contract` | One line that later parts can rely on |

First review the parts, workers, destinations and call ceiling. This step calls no worker and writes nothing.

```sh
factory chain --project . --preset default --plan .factory/tasks/export.plan
```

Then approve that exact plan with the digest it printed. The digest covers the plan, every test, the team, the worker instructions, the project path and its files.

```sh
factory chain --project . --preset default --plan .factory/tasks/export.plan \
  --approve '<review-sha256>'
```

The engineer and reviewer must come from different providers. Workers receive the overall goal, the goal and criteria of the current part, the contracts named in `after` and the listed files. Notes and replies from earlier parts, tests and unlisted files are not sent.

A part is accepted after its own test, the project suite, the tests of all earlier parts and the review pass. Each part has one correction, under the same rules as [`--retry`](#retry-one-refused-reply). After the last part, the whole test runs against the assembled change and the reviewer sees the complete diff, limited to 64 KiB. The result is an ordinary run in `.factory/` with `change.patch`, and your project stays as it was.

If the chain stops, run the same approved command again. It checks the saved copies and continues at the first unfinished part. An interrupted call counts as spent. A part that used both attempts, a refused final review, or any change to the project, plan, tests or team needs a new plan or a new approval.

The attempts of each part stay under `.factory/chain-<review-sha256>/`, so the board and automatic feedback cover only the final run. `factory deliver` does not accept a chain yet. Inspect the patch and apply it yourself.

To see where a chain stands, use the digest you approved:

```sh
factory chain --project . --status <review-sha256>
```

It calls no worker and writes nothing. Each started part shows `state=done` or `state=pending` and the calls it has spent. `total_calls` also counts the final review.

### Let an agent divide the change

`factory chain --divide` prepares the same plan and tests from a [private local task](#check-a-private-local-task). Its goal and numbered criteria go into the plan word for word. The team needs an `architect` and a `qa` worker, as in the `full` preset.

First review what would be sent. This step calls no worker and writes nothing.

```sh
factory chain --project . --preset full --divide export --profile node
```

It prints the project map, the two workers with their destinations, the call ceiling and a digest. The map has one line per editable file, with its path, its size and the names of its public functions. Approve it with the same command and the printed digest. The digest covers the task, the map, the team, the instructions, HEAD and the project files.

```sh
factory chain --project . --preset full --divide export --profile node \
  --approve '<review-sha256>'
```

1. The architect receives the goal, the criteria and the map, and proposes one to eight parts.
2. The coordinator applies every rule of the table above. A criterion without a part, a dependency on a later part, an unknown path or a part over 32 KiB stops the division before QA is called.
3. QA receives one part at a time, with the source it edits or reads, and writes its test. The last call covers the whole change and receives every edited source. When those exceed 32 KiB together, it receives the map instead. It also receives the tests of the parts, up to 32 KiB. Rust requests include the binary names from `Cargo.toml`.
4. Each test runs on the current project in the check sandbox. It must compile and fail. The first unusable test stops the division.

A worker that refuses is asked for a one-line reason, and the command prints it.

The division uses one call for the architect, one per part and one for the whole test, so at most 10. Nothing is repeated on its own, and approving the same digest again starts a new division with new calls. The task title and the project tests stay local.

The result is `chain.plan` and its tests in a private folder under `.factory/`. Read them all. A weak test accepts weak code. Then review and approve the plan with `factory chain --plan`, using the printed path. The team that runs it can be a different one, such as the `default` preset. If the division stops, the proposed plan and any finished tests stay in that folder. You can correct or complete them by hand.

## Check a private local task

Use the root of a trusted [Rust or Node project](#project-profiles) with Git on PATH, a first commit and a clean checkout. No remote is required. Keep `/.factory/` out of version control. The check never creates a repository, starts a worker, runs the task text or contacts a remote, even with an origin configured.

From the project root, choose an unused ID and create a private file. Replace `node` with `rust` for the Rust profile.

```sh
(
  set -eC
  umask 077
  mkdir -p .factory/tasks
  cat > .factory/tasks/81.txt <<'TASK'
title=Count distinct names
goal=Trim the names before counting them.
CA-01=Alice and Alice with trailing spaces count once.
CA-02=Alice and alice count twice.
TASK
  factory task check --project . --profile node --local-task 81
)
```

The filename supplies the stable ID. Use 1 to 64 lowercase ASCII letters, digits, hyphens or underscores, starting with a letter or digit. Keep the untracked file readable only by its owner (mode `600`). Use at most 2,000 UTF-8 bytes including field names and line endings. Include one nonempty title, one goal and at least one criterion numbered consecutively from `CA-01`. Use one line per field in the order shown. Task text cannot grant permissions or select commands.

Review the file locally. Exit 0 prints `local_task=local:81` (distinct from GitHub issue 81), the profile, HEAD as `revision`, and SHA-256 digests of the canonical checkout path, the project snapshot and the exact task bytes. The final `review_sha256` covers those fields. Repeating the check gives the same evidence. Moving to a second checkout, editing a criterion or changing HEAD changes the review digest while preserving the ID. The report omits task text and paths. It grants no approval and cannot start a run.

Exit 2 means invalid arguments, including mixed task selectors. Exit 1 stops the check. Use a clean, complete checkout without linked task files or folders, hidden Git index flags (`assume-unchanged` or `skip-worktree`), submodules or local Git clean/process filters. If you have work to preserve, use another checkout. Extra files under `src/` or `tests/` block it even when ignored. The same [eligible source limits](#plan-an-issue) apply. If HEAD moves during the check, repeat it.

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

## Plan a local task

[Check the task](#check-a-private-local-task) first. Review the goal, worker instructions and eligible source names before sharing them with providers. Use [preview and select](preview.md#preview-a-local-plan) for a separate approval. To start both workers directly, run the following command only when authorised to make up to two potentially billable calls.

```sh
factory plan --project . --profile node --preset full --local-task 81
```

Product receives the `goal` field and proposes one observable criterion. Architecture receives that goal, the proposed criterion and the eligible paths for the selected profile. Each worker also receives its own instructions. The task title, numbered conditions, Git metadata, tests and source contents stay local. Review the proposed criterion against the conditions in the task yourself.

Planning rechecks the task and checkout before Architecture and again before saving. A change, refusal, missing role or ineligible path stops planning. Use either `--local-task` or `--issue` with its own identifier. A missing local file never triggers an issue lookup.

Read the private `plan.txt` at the printed path. It must start with the complete output of `factory task check` for the same ID and profile. The next line is `plan_id=` followed by the name of the original plan directory. This is part of the reviewed digest. Generate a fresh local plan if this field is missing. Check the criterion and each selected existing path. Compare `shasum -a 256` of the file with the printed `plan_sha256`. Keep `plan.txt` and `stages-v1.tsv` in the original plan directory under `.factory/`. [Preview a separate QA request](preview.md#preview-qa-for-a-local-plan) to prepare a test.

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

Use the directory name printed by `plan` and the SHA-256 you recorded after reading `plan.txt`. Replace the illustrative values. Confirm the QA worker, any project guidance, the current local task or live issue and the exact files you are allowed to share. The following direct command can start one billable worker. Use [preview and select](preview.md#preview-qa-for-a-local-plan) for a separate choice of client and destination. Team selection is explicit at each step and is outside the plan digest.

```sh
plan=factory.Example123
./target/release/factory qa --project . --preset full \
  --plan "$plan" --approve 'PLAN_SHA256'
```

Only the QA worker runs here. A valid `--team <path>` with a QA role can replace the full preset. The command checks the exact plan digest, revision, profile snapshot and selected paths. For an issue plan it reloads the GitHub issue. For a local plan it requires the original project, task version and completed planning stages in the original directory. A local plan never triggers a GitHub lookup. Changing the task, moving the plan or editing sources requires a new plan and review.

QA receives the goal, approved criterion, selected source contents and its own instructions. Unselected sources, tests, local task title, numbered conditions and Git metadata stay local. The command rechecks inputs after the response. It saves one private source file (up to 32 KiB) and `review.txt` alongside the plan. It never runs the generated code. The adapter must return `ACCEPTANCE` on its first line followed by plain source. Treat this as untrusted code even when generation succeeds.

Read the whole test. Check for side effects, hidden dependencies and misleading assertions. Require one runnable case that fails for the intended reason on the base. For Node, substitute `acceptance.test.mjs` for `acceptance.rs` below.

```sh
cat ".factory/$plan/acceptance.rs"
cat ".factory/$plan/review.txt"
shasum -a 256 ".factory/$plan/plan.txt" ".factory/$plan/acceptance.rs"
shasum -a 256 ".factory/$plan/review.txt"
```

Match both file digests to the two entries in `review.txt`. Record the review file's digest separately and compare it with the printed `review_sha256`. For a local task, [preview a separate run selection](preview.md#run-a-reviewed-local-plan). The direct command below only accepts GitHub plans.

For a GitHub issue, only after approving **both** the plan and the test, run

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

Open a Human review card for a [supervised local task](preview.md#preview-a-local-task-with-your-own-acceptance-test) or a GitHub issue. For one specific attempt, use `factory board --project . --run factory.Example123 --lang en` with its real run ID. The card gives the recorded Git revision and SHA-256 digests of the candidate and patch. The reviewer’s recommendation comes from an agent. The decision belongs to the operator.

1. In a trusted local project, open `.factory/<run>/report.txt` as plain text with execution disabled. Check the revision, selected files and tests. For an issue, check the repository, issue number and target branch. For a local task, match the ID and 12-character task digest on the card to the full proof from `factory task check`. Compare its `review_sha256` with `task_review_sha256` in the report. Verify the original independent test against `acceptance_sha256`.
2. Read `change.patch` as text, compare `base/` and `candidate/` in a trusted viewer and check the patch digest with `shasum -a 256 .factory/<run>/change.patch`. Do not execute files to inspect them. The board does not inspect the patch or project snapshots. The confirmation checks both.
3. Expand **Approve**, **Decline** or **Request changes**. Inspect the displayed command and run exactly one from that project’s root with your trusted Factory executable. The following illustrates its form.

```sh
factory decide --project . --run factory.Example123 --gate review \
  --choice changes --confirm 'CHOICE_SHA256'
```

The confirmation binds the selected action, gate, run ID, local directory identity and report bytes. A copied directory requires a fresh review. The command checks the local base, tested snapshots, selected files, review gates and exact patch using the delivery checks. It creates a private `decision.txt` once with only the run ID, gate, action and digest. A second answer is refused. Reopen or refresh the board to see the local decision. Treat an invalid record as a stop and start a fresh run.

For a local task, keep the original private `selection-<digest>.tsv` receipt, stages, usage record and report together in the project. Confirmation checks the receipt for this attempt against the report, including the recorded test digest. For a manual case, the original test remains with the operator. For a planned run, confirmation reopens the original plan, review and generated test and checks their digests, task version and file scope. It also checks the current project, task, HEAD and working files. Changed or ambiguous evidence blocks confirmation. Local approval creates no branch or commit and cannot authorise GitHub delivery.

Viewing and confirming cost no provider calls, share no data and execute no project tests. The command relies on the operator's trusted local session. A digest alone cannot authenticate a person or protect against someone able to rewrite or remove local evidence. Protect `.factory/` and saved board pages.

Refresh the same run in Portuguese and English. **Decisões pendentes** and **Pending decisions** should drop from one to zero. The card now shows the choice and disappears when you select **Only what needs me**. Attempt history shows when the proposal was ready and when the operator answered. A new report records `proposal_ready_utc_ms`. A separate private `decision-time.tsv` binds the optional date to the choice, report and run directory. Missing or invalid dates appear as unavailable. Neither date grants permission. Never edit a report to add a date as this would invalidate its decision.

You can record a local decision on a verified proposal even if quality checks are unavailable. A human approval cannot replace the required Rust quality checks. Declining or requesting changes blocks delivery of this run. Start a new run for a revised proposal. The original report keeps `state=review_required`. For a GitHub issue, delivery still requires the separate reviewed report digest and explicit commit, push and draft PR flags below. That command checks the live issue and revision again and can send code and metadata to GitHub. An existing CLI-only workflow without a recorded decision keeps its original approvals. No local decision confirms publication or merge.

## Save a local proposal on a new branch

The command below creates one local branch and one commit. It never switches branches, pushes, calls GitHub, starts workers, reruns tests or integrates the change. A configured origin is ignored. Use a trusted project with a clean index and working tree. Verify the repository's own Git name and email with `git config --local --get user.name` and `git config --local --get user.email`. Local delivery ignores global and system Git settings, disables hooks and refuses an unknown identity.

### Walk through a project without an origin

1. In a Node project with a first commit, [create and check task 81](#check-a-private-local-task). Prepare an independent `case.mjs` for the expected behaviour in `src/a.mjs`. Keep both the test and `.factory/` private.
2. [Preview the local run and approve the selection](preview.md#preview-a-local-task-with-your-own-acceptance-test) only after reviewing scope, recipients and costs. The selection can call providers. Preview and delivery make no provider calls.
3. For a proposal in `review_required`, [review its files and record the approval](#record-a-proposal-decision) with the exact `factory decide` command from the board. A worker recommendation alone cannot authorise this step. Retain the original receipt, evidence and decision. Rust also needs [passing quality evidence](#check-a-rust-proposal).
4. Inspect the report and its digest. Replace the example run ID. Keep the approved digest separately.

```sh
run=factory.Example123
cat ".factory/$run/report.txt"
shasum -a 256 ".factory/$run/report.txt"
```

Only after separately authorising both a new local branch and a commit, supply that exact report digest.

```sh
factory deliver --project . --run "$run" --approve 'REPORT_SHA256' --local-branch --commit
```

Success prints `branch=feat/local-<first 12 report digest characters>` and `commit=<commit ID>`. This prefix comes from the approved **report**, distinct from the task prefix on the card. Git uses a private index from the reviewed revision. The commit only changes the reviewed existing source files. The current branch, user index and working files stay in place. Local reports cannot authorise the GitHub delivery command.

### Inspect or recover a local delivery

Keep `.factory/<run>/delivery.txt`. Its exclusive creation reserves the run before the commit. It records the branch and then the commit ID when available. A receipt alone cannot establish that Git created the branch. Even concurrent attempts and retries after branch removal cannot reuse the reservation. After interruption, let any running command finish and inspect the evidence before taking another action.

```sh
cat ".factory/$run/delivery.txt"
branch='feat/local-REPLACE_WITH_12_CHARACTERS'
git log -1 --format='%H %P %s' "refs/heads/$branch"
git diff --no-ext-diff --no-textconv "refs/heads/$branch^" "refs/heads/$branch"
```

Compare the tip with the recorded commit, its single parent with `revision` in the report, and the diff with `change.patch` and `candidate/`. If all match, keep that branch for review. If the branch is absent but a commit ID is recorded, inspect it with `git show --no-ext-diff --no-textconv <commit-id>` before local recovery. An unreferenced commit may eventually be pruned by Git. If the receipt is incomplete or a branch differs, keep both untouched and ask the project owner to reconcile the evidence. Never remove the reservation to retry. New work requires a separately approved run. Publishing and integrating the branch are separate decisions.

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

### Recover after an interrupted delivery

Git and GitHub operations are separate. Check the named branch and PR on GitHub after any timeout. Each external command has a 45-second limit. A new push can trigger the target repository's automation. The default branch or issue may change after the final check, so review the base again on GitHub.

| Last confirmed step | Recovery |
|---|---|
| Local validation only | Inspect the error, credentials and evidence. A changed input needs a new review. |
| Branch reserved | A failed push can leave a branch at the base. Compare its tip to the reported commit before deciding how to proceed. |
| Commit pushed | Check for an existing PR. If absent, verify the diff and open a draft from the existing branch with separate authorization. |

An existing branch stops a new delivery before a second push. There is no automatic retry, overwrite or remote cleanup.

## Project profiles

The acceptance test extension selects an existing profile. Use trusted, dependency-free projects with UTF-8 files, real `src/` and `tests/` directories and the following layouts. Files outside the snapshot are unavailable during checks. Cargo also reads `.cargo/config.toml` from the project and every folder above it, so a Rust project with one of those files is refused before any call.

| Test extension | Local snapshot | Isolated checks |
|---|---|---|
| `.rs` | `Cargo.toml`, `Cargo.lock`, all Rust files under `src/` and `tests/` | Homebrew Cargo build and test with `--frozen`. The separate case runs as the `factory_acceptance` integration test. Use a self-contained Cargo package with its own workspace when nested. |
| `.mjs` | `package.json`, all `.mjs` files under `src/` and `tests/` | Node on the trusted PATH, tested with 24.22.3. The built-in test runner uses TAP output and the `tests/**/*.test.mjs` pattern. The separate case runs as `tests/factory_acceptance.test.mjs`. |

Reserve the acceptance filename in each profile. The runner inserts the case only into a disposable test copy. It requires a nonempty existing suite, no failures or skipped cases and the same pass count on both versions. It checks exactly one acceptance test separately. File-only TAP subtests are rejected, so avoid naming an actual test like a test file path. Tests can pass for the wrong reason. Review their assertions and the change together.

The input goal can contain 1 to 2,000 UTF-8 bytes after trimming. Select existing files under `src/` only, up to 32 KiB of content in total. Use ASCII letters, digits, dot, underscore and hyphen in each path component. Hidden components, duplicate paths and links in captured sources are refused. A Rust source can end with `#[cfg(test)]` modules in standard rustfmt layout. The workers receive only the code above them and are told that tests are omitted. The coordinator adds the original modules back unchanged, and only the shared code counts towards the size limit. A source with `#[test]` or `#[cfg(test)]` anywhere else, or with code after its test modules, is refused. So is a Rust reply with new conditions that detect a test build, such as `cfg!(test)`. This text guard cannot recognize every inline test or prove semantic preservation.

The engineer returns only the lines that change. Each edit names one selected file, quotes the current lines and gives the new ones. For example, this reply changes a limit and leaves the rest of the file as it was.

```text
EDIT src/a.mjs
export const starts = ms => ms <= 3000;
WITH
export const starts = ms => ms <= 2000;
END EDIT
```

The quoted text must match whole lines, including indentation, and appear exactly once in the original file. The coordinator refuses a missing or repeated quote, overlapping edits, an edit without changes and any text outside the edits. It never guesses a position. An empty part after `WITH` removes the quoted lines. A quoted or new line that contains only `WITH` or `END EDIT` cannot be expressed and stops the run. Complete `FILE` blocks remain valid only in the [case sheet](#verify-the-acceptance-criteria).

The response is limited to 64 KiB. Only a nonempty change within the selected set can reach validation. The model cannot select commands, change the test file or edit the original checkout. Build and test processes run under the macOS sandbox with a cleared environment, read-only snapshot, temporary build area and no network permission. The existing Rust test suite has a 300-second limit. The Rust build, the acceptance test and each Node check have a 90-second limit. Each provider invocation has a 180-second limit. This profile depends on the macOS sandbox and installed toolchain. It is intended for trusted projects. It does not provide a VM, a resource quota or protection against a malicious local user.

## Check a Rust proposal

After the existing suite and independent case pass on a changed Rust team proposal, the coordinator automatically checks its quality before review. The candidate stage includes this analysis time. No extra worker is dispatched. A base that already satisfies the case has no candidate to measure. The earlier single-agent pilot has no delivery path. The Node test profile remains available and reports `quality=unsupported` because these analyzers are configured for Rust only.

The local tools must already be present on the trusted Mac. This profile uses Homebrew Cargo and Python 3.12 in `/opt/homebrew/bin`, matching LLVM tools under `/opt/homebrew/opt/llvm/bin`, and the Crapper, Dryer and Mutator Python packages under `~/tools/<tool>/src/<tool>`. The existing Crapper virtual environment supplies `tree_sitter` and `tree_sitter_language_pack` in `.venv/lib/python3.12/site-packages`. The latter needs its existing v1.28.0 manifest and Rust grammar under `~/Library/Caches/tree-sitter-language-pack/`. The coordinator copies these inputs into a private directory. It never runs installation wrappers or looks for tools in the checkout.

1. The coordinator builds the candidate and reviewed acceptance test together with Rust coverage instrumentation. A fresh `cargo test --frozen` must reproduce the existing count plus one. Only this build's artifacts and LLVM profiles feed the analysis.
2. Crapper scores functions intersecting the changed lines. The report records their count, lowest measured coverage percentage and highest CRAP score. Dryer compares forms, including small functions, with the other Rust sources under `src/`. Only pairs touching changed lines and scoring at least 0.8 count.
3. Mutator identifies changed sites and generates replacements for covered sites. The coordinator runs the same frozen suite and acceptance test in a separate read-only copy per replacement, one at a time. Only an observed failing test kills a mutation. A compile error or timeout invalidates the measurement. Build, coverage test and analysis each have a 900-second limit. All mutation tests together have a 900-second budget.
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
| `local_task`, `task_version` | A verified local reference such as `local:81` and the first 12 characters of its task digest. The revision is the recorded Git commit. |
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
| `local_task`, `task_version` | Local attempts include the stable ID and the 12-character prefix shown on the board. The opaque `task` key also includes the recorded project identity. |
| `human` | The latest verified local decision for this exact report and run directory, one of `approve`, `changes` or `decline`. A missing decision stays `missing`, even when a worker approved. |

Two attempts on the same repository and issue yield `attempts=2 tasks=1 extra_attempts=1`. The two rows share an opaque task key. An extra attempt can indicate rework. It says nothing about the cause. The same issue number in another repository is a separate task. Manual attempts without a linked task or issue count separately.

Two attempts at local task 81 and one at task 82 in the same project give `attempts=3 tasks=2 extra_attempts=1`. Reusing ID 81 after editing its criteria keeps both attempts on one card. Open **Attempt history** to compare versions, or use `factory board --project . --run <id>` to inspect one attempt. A decision stays attached to its original attempt and exact report. The same number in another project or on GitHub stays separate. Incomplete, invalid or mixed local identities have separate cards and remain unresolved in automatic totals.

The command can reconstruct outcomes from older reports with sufficient evidence. For teams it checks the recorded sequence of stages against the report. An incomplete run, a contradictory label, missing team stages or a stale decision leaves the run out of the totals and prints `unresolved run=…`. A complete summary exits 0. An incomplete summary or an unreadable project history exits 1. Invalid arguments exit 2.

Use [recurring feedback](#compare-recurring-observations) for manual notes and repeated technical stops. A new pilot report can establish a failed check without a team trace. Notes without a verifiable worker stay unresolved. Reading the summary never triggers a retry, an approval or a change to instructions.

## Compare recurring observations

Use the real project directory to compare its local attempts. A single observation is enough to appear. With nothing to show, the command says that there is no recurring feedback yet. A failed attempt without a note whose stage record is missing or contradicts its report appears as `unresolved run=…`. The summary is read-only and needs no signed-in client.

```sh
./target/debug/factory feedback --project . --recurring
```

Each group reports distinct attempts and tasks. The board and feedback use the same pairs of recorded project and local task ID, or case-insensitive repository and issue number. Unlinked manual runs count separately. Two runs on issue 17 and one on issue 22 give three attempts and two tasks in the same group. The result is recomputed from local evidence. It ignores identical retries and removes superseded observations. Different groups can include the same attempt, so do not sum their counts as a project total.

| Group | Meaning |
|---|---|
| `problem` | A recorded stage and a specific criterion, or a confirmed terminal stop. Groups keep profiles, stages, categories, criteria and stop codes separate. |
| `challenge` | A specific human objection to a satisfied base or an expected scope, approval or review refusal. Routine controls alone do not count as problems. |
| `positive` | A useful result with enough context. It cannot consume a failure reference. |
| `unresolved` | Missing, inconsistent or ambiguous evidence. A damaged journal can leave only an unresolved run ID. |

For feedback, set `role` to the worker you saw in the trace and `criterion` to the applicable CA number. The same role alone says nothing about the cause. The comparison also requires the exact same expected and observed text, checked privately by digest. Different wording may produce separate groups with similar labels. No similarity search or attribution is performed.

To identify a worker stop, write the exact saved code, for example `observed=timeout`, and its matching `role` in the private note. The failed report must agree with the final failed stage and the terminal `stop` row. Exactly one matching objection combines both references into one event. Ambiguous objections stay unresolved and the confirmed stop still counts once. No part of a free-text description is interpreted as a stop.

The lines under a group identify each run, opaque task key, report digest, feedback ID and stop code where known. Use [the history command](#trace-one-observation) for a feedback ID or `factory explain` for a stop. The summary omits raw notes, private comparison digests, repository names, paths, prompts, code and replies. It creates no evidence files and grants no approval or publication permission.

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

Run `factory board --project .` and expand **Histórico do projeto**. Use `--lang en` for **Project history**. Read top to bottom by start sequence. A shared plan and its QA attempts appear once, even across several runs. Each stage shows its start, end if recorded, and the original monotonic duration. A stop includes the recorded reason when available. A skipped stage and a stage still running or interrupted have no invented completion time. The ordinary card keeps the execution result. A single-run filter reads only that run and omits the project table.

On narrow screens each attempt appears as a vertical card with its origin and stages. The same labels and icons appear in the wider table. A green check means completed, a red cross means stopped, a grey dash means skipped and amber dots mean interrupted or still in progress.

For example, suppose a plan is followed by a QA timeout, a second QA attempt that writes a review, and two runs. Both runs can name that second QA attempt. The board verifies the report against the plan, selected paths, review and acceptance file. It requires the same task and parent, a matching plan output and exactly one matching QA output completed between plan and run. If that chain is missing, ambiguous or stale, **Selected test** stays **Unknown**. A later retry cannot establish an earlier choice.

New team traces have a separate private `history-<attempt>.tsv` beside their stage file. A QA file lives with its plan. Each tab-separated header records `v1`, the SHA-256 digest of the canonical project path, the SHA-256 digest of the task key, phase, attempt ID and plan ID or `-`. The task key is `local:<id>` for a local task, the lowercase repository slug plus `#` and issue number for GitHub, or the individual run ID for unlinked work. Older direct local attempts retain dates recorded against their own run ID when the project and local identity are valid. No historical file is rewritten. Each event records a project sequence, UTC milliseconds since the Unix epoch, an operation and a reference.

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

After an interrupted team command, inspect its short PT and EN explanation. To read a saved run use `factory explain --project . --run <id>`. It reads only the selected local report. This read-only command exits 0 for a readable report, 1 for an unreadable one and 2 for invalid arguments. It cannot retry work or approve anything. When the stop stage is `base`, a second line says that the original project failed before any change and that no agent was called.

| Code | Evidence |
|---|---|
| provider_unavailable | Client executable missing or inaccessible, or a Claude call that failed because its sign-in expired or its usage limit was reached |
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
factory feedback --project . --follow-up .factory/revision.tsv --pairs pairs.tsv
```

Each line contains four selection SHA-256 values separated by one tab, in this order.

1. The QA selection using the original instruction.
2. The execution selection using that approved QA test.
3. The QA selection after the operator selected the proposed instruction.
4. The execution selection using that approved QA test.

Use private regular files, for example mode 0600. Pair only the same work, code, tests, checked environment and execution team. The operator supplies the order. The reader does not infer a chronology from file timestamps. The QA worker and verified model must match. The instruction must be the one reviewed for this project and task. A later withdrawal cannot erase a previously proven use. A suggestion, simulation, missing receipt or attempted change after withdrawal cannot establish exposure. Reusing an attempt in another pair cannot increase the count.

A repeat requires active QA feedback with the original criterion, category, expected and observed behavior. To record a clean check after actually inspecting it, use the normal feedback command with `category=useful_result`, `role=qa`, the same criterion and the original expected behavior in both `expected` and `observed`. The execution checks must support that observation. Unsupported Node quality remains labelled separately. Missing or conflicting findings never mean a clean result.

Read `eligible`, `affected`, `missing`, and `observed` for each instruction digest. The denominator counts checked attempts only. Data gaps and empty or incompatible comparisons leave the report inconclusive with exit 1. Complete observations return 0. Review any `recurrence=human_review` against the original feedback ID, case version, approval, selections, later feedback and the per-pair quality, duration and known costs. A lower observed rate does not establish a cause or grant approval. No automatic rollback, retry or issue update occurs.

Run `cargo test --frozen --bin factory --test feedback follow_up` for the controlled examples. The test-only sample yields 2 of 4 and 1 of 4 on repeated reads. The operator command rejects simulation plans.
