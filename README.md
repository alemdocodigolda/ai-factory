# AI Factory

Local-first software engineering platform. The macOS CLI checks machine readiness and coordinates a team of two to seven engineering roles on a scoped request. It tests a proposal in separate copies and leaves the original source untouched. AI Factory itself and a small JavaScript project use the same workflow.

## Build and run

Use an existing Rust toolchain supporting edition 2024. The project uses only the standard library.

```sh
cargo build --offline
./target/debug/factory doctor
./target/debug/factory doctor --lang en
```

Portuguese is the default. Use `--lang pt` or `--lang en`. Add `--github` to opt in to an online GitHub authentication check with the installed GitHub CLI. A failed check may indicate unavailable network access. Local Git identity checks only report configuration status.

Use a trusted PATH for Git, GitHub CLI and Node. The doctor never installs or replaces commands. Before choosing a global command, check `command -v factory`. If another program owns the name, leave it intact and use a local alias in the build directory (only when the destination does not exist).

```sh
ln -s factory target/debug/ai-factory
./target/debug/ai-factory doctor
```

## Reading a report

- System readings come from macOS. A denied or unrecognized reading appears as unknown. Compare disk space with `df -Pk .` for the working directory.
- Node has a startup check on every run. The doctor runs the first executable `node` on PATH with `--version`, a cleared environment and standard input, output and error connected to the null device. It never tries a second installation. An absent executable gives `node: missing`. Exit 0 within two seconds gives `node: operational`. A launch error, unsuccessful exit or timeout gives `node: failed to start`. This checks startup only. It cannot establish project compatibility or verify that the executable is trustworthy.
- An empty PATH entry selects the current directory just like `.`. Node runs directly. A wrapper needs an explicit interpreter line such as `#!/bin/sh`. On timeout the doctor signals the probe's own process group and waits for the direct child. A helper that leaves that group or runs under a restrictive signal policy may outlive the check.
- The other tool entries check for executable files on PATH. Discovery alone cannot establish that a tool works or that a Python module is installed in every environment.
- Ollama discovery separately checks the CLI and the [local model list](https://docs.ollama.com/api/tags) at the default loopback address. A count does not prove a model can perform inference. Custom endpoints are not contacted.
- Exit status 0 means the report completed, even when tools are missing. Invalid arguments return 2. Human-readable messages are not a stable automation protocol.

## Discover an existing project

Before planning a task, point the local binary at the project or package root. Use a stable checkout and a real directory. The working directory is never selected implicitly.

```sh
./target/debug/factory discover --project .
```

The Portuguese report is read-only. It works even when no [team execution profile](docs/teams.md#project-profiles) fits. It does not create `.factory/`, run project scripts, query Git, contact providers or grant permission. Run `doctor` separately to check the machine.

| What to review | How to use the evidence |
|---|---|
| Project instructions | Review `AGENTS.md`, `CLAUDE.md`, `.github/copilot-instructions.md` and `.cursorrules` when present. Check precedence and scope yourself. Multiple sources can agree. |
| Observed practices | Look for manifests, lockfiles, language counts, test conventions, SQL migrations, workflows and ownership files. If two package managers appear, confirm which one the team uses. Nested manifests and instruction files are counted separately. Run discovery again on the intended package. |
| Topics to confirm | A location such as `AGENTS.md:12 · migrações` points to the first mention of a topic. Read that line in context. A mention cannot establish a requirement, a conflict or a working command. |
| Execution profile | Rust needs both Cargo files, Rust sources under `src/` and a `tests/` directory for this hint. Node needs `package.json`, `.mjs` sources under `src/` and a `.test.mjs` file under `tests/`. Neither hint verifies dependencies, build success or test results. |

Discovery only reads text from the four instruction files above, `README.md`, `CONTRIBUTING.md`, `.github/CONTRIBUTING.md`, `SECURITY.md` and `package.json` at the indicated paths. It matches a small vocabulary of Portuguese and English terms and quoted package or script names. It does not parse commands or interpret policy. Text must be UTF-8, at most 64 KiB, and in a regular file with one hard link. Check any `Leitura incompleta` entry manually. The report uses fixed labels, counts and line numbers. It omits arbitrary filenames, file contents and absolute paths.

The walk skips symbolic links, hidden directories except the root `.github/`, and common dependency and output directories including `node_modules/`, `vendor/`, `target/`, `dist/` and `build/`. Exit 0 means the inventory finished, including any reported text gaps. Exit 1 means a directory could not be inspected, the selected root was a link or the walk exceeded 16 directory levels or 50,000 entries. Choose a smaller root and repeat. Exit 2 means invalid arguments.

Use `cargo test --frozen --test discover` to check a mixed project, missing evidence, incompatible layouts, read limits and isolation from local executables.

## Align a team with an existing project

Run `./target/debug/factory align --project .` to review the local inventory and the six decisions for the administrator. The guide makes no changes. Choose the source of instructions, execution profile, package manager, destinations, security review and the specific guidance safe to share with workers. A project outside the supported layouts can record decisions with `profile=review`.

Follow [the local review and approval steps](docs/preview.md#align-a-project) to save a private profile. Choose it explicitly with `--alignment <sha256>` on each supervised preview and selection. Existing workflows keep their current behaviour when the option is absent.

## Follow local tasks

Run the board from a terminal after the debug build above. Open the printed HTML file locally, keep the command running and press Enter to stop and remove the temporary page.

```sh
./target/debug/factory board --project . --watch
```

The board is read-only and defaults to Portuguese. Add `--lang en` before `--watch` for English. Select a card for its next step, test results and attempt history. The focus button limits the view to tasks that need attention. The command waits two seconds between checks. The page refreshes every five seconds while visible and pauses when a card, Factory progress, Project history, a Team role or a list of contributing decisions is open.

Without `--watch`, the command prints a self-contained HTML snapshot. To select a single run, pass its directory name from the CLI output. Replace the illustrative ID below. Keep saved pages private.

```sh
./target/debug/factory board --project . --run factory.Example123 --lang en > target/board.html
```

| Column | Evidence in the selected project's local reports |
|---|---|
| To do | A queued task has no run yet, or a run is starting before the first worker dispatch. |
| In progress | A team member or a single agent has started work. The unfinished report is recent. |
| Needs you | A current plan, test, requirement question or proposal needs a decision, or the latest attempt stopped or needs inspection. Only an eligible issue proposal with no recorded answer offers decision commands. |
| Done / Decided or done | The original code already passed, or the operator approved, declined or requested changes on this attempt. None of these choices confirms a merge. |

A confirmed draft shows a dated [link to the PR](docs/teams.md#check-a-draft-on-the-board) in the task details. The link includes the repository name in saved HTML. A confirmed push alone leaves the PR unconfirmed. The board stays offline until you follow the link.

Select **Visão geral** or **Overview** to [review pending decisions](docs/teams.md#review-pending-decisions). Each row shows the task, stage, version, wait when known and what continuing would do. **View in Production** opens the matching card. The tabs share one snapshot and the same counts. Use the arrow keys to switch tabs and Escape to close the details.

In **Overview**, select 7 or 30 complete UTC days to [compare human-approved tasks](docs/teams.md#compare-human-approved-tasks). Each task counts once on its first recorded approval. Expand **View decisions** to inspect the contributing attempts. The inbox always shows current requests.

Open **Equipa** or **Team** to [inspect activity by role](docs/teams.md#inspect-activity-by-role). Select a role, open a recorded stage in Production and press Escape to return. The 7 or 30 complete UTC days apply to durations and [outcomes by role](docs/teams.md#review-project-outcomes-by-role). Missing observations remain visible. Local records cannot confirm whether a worker is still running. The saved page can contain worker names and adapters.

[First-proposal approval](docs/teams.md#check-first-proposal-approval) shows what share of initial proposals with a human decision were approved. Expand **Daily values and decisions** to see how each human decision affected the result.

Open **Aprendizagem** or **Learning** to [trace recurring feedback](docs/teams.md#trace-recurring-feedback-on-the-board). Compare distinct tasks and attempts across the project history. Expand a group to open the corresponding attempt in Production or the recorded worker in Team. With a [reviewed QA instruction and local pairs](docs/teams.md#follow-up-after-a-reviewed-qa-change), check how often the same problem returned before and after confirmed use. For other roles, [compare operator-confirmed outcomes](docs/teams.md#compare-reviewed-instructions-for-other-roles) and open each recorded stage in Production.

The three counters above the board add up to **Only what needs me**. A stale decision or a proposal that only supports manual review goes under **Check evidence**. Refresh after answering. A later proposal on the same issue needs its own decision. Open the card to check earlier choices and their UTC dates. Execution metrics keep the original run result.

The latest dated attempt represents each repository and issue pair. Undated attempts follow in file modification order for compatibility. Their event date stays unknown. Repository names are case-insensitive. Runs without a valid pair stay separate. An unfinished report becomes uncertain after five minutes without an update. A report can be older than a merge or another human decision. Use the existing approval workflow for any decision.

To show planned work under **Production** before the first attempt, add a private queue in the project root. Only include titles approved for display. They appear in the HTML, including saved snapshots. Keep the queue out of version control. This macOS example creates a new file and refuses to replace an existing one.

```sh
(
  set -eC
  umask 077
  mkdir -p .factory
  {
    printf 'v1\t%s\n' "$(stat -f '%d:%i' .)"
    printf 'team/tool\t42\tCheck totals\n'
    printf 'team/tool\t51\n'
  } > .factory/queue.tsv
)
./target/debug/factory board --project . --lang en --watch
```

The header identifies this directory by device and inode. A copy in another checkout is ignored. Use UTF-8, tabs and a final newline. The board ignores linked, publicly readable or incomplete files and files over 64 KiB. Each row needs a repository and a positive issue number. The optional third field accepts up to 80 letters, digits, spaces and common punctuation. Missing, unsafe or ambiguous titles leave only the number. Remove a row to stop showing its title.

Expect two cards in **To do** on an empty project. Once a matching report appears, its card takes the title and replaces the waiting card. The board never edits the queue or contacts GitHub. Removing all matching reports makes the waiting card visible again. Queued work has no effect on execution metrics or the attention filter. A single-run view shows only the selected attempt and its matching title.

Open a card to see which version the acceptance test checked. A failed baseline test means the original code still needs work. The task can stay in **To do** until an agent starts. Once the proposal has test results, the card shows its acceptance result. Missing or unverified results appear as **No result**.

Open a card and find **Percurso da tarefa** or **Task path** to inspect the recorded plan, QA attempts and runs for that task. A verified plan appears before the first run, even without a queue entry. A current decision places its card under **Needs you**. Expand a stage with Enter or Space to check its input reference, timing and next step. Press Escape to return to the card. The board keeps a skipped step separate from a completed one.

Expand **Histórico do projeto** or **Project history** to compare attempts across tasks. Compare UTC times and sequence numbers, including after a file copy. **Selected test** identifies the QA attempt only when its output uniquely matches the reviewed evidence. An unknown link calls for inspection. See [dated history](docs/teams.md#inspect-dated-history) for a reproducible offline check.

The board reads regular reports, optional decisions, stage traces, dated history and usage records up to 64 KiB each in local run and plan directories. To verify a plan link it also checks the local plan, review and acceptance file under the same limit. Select the actual project directory. Links at the project root, `.factory`, run or report are rejected. The board does not query GitHub, import a remote backlog, display raw prompts or read patches. The board shows [Rust quality results](docs/teams.md#check-a-rust-proposal) for supported team proposals. Missing or unsupported evidence never counts as a pass.

For a team proposal linked to an issue, the review card shows the revision and the local files to compare. [Confirm one decision from the terminal](docs/teams.md#record-a-proposal-decision) to approve, decline or request changes. Viewing stays read-only and a decision cannot start delivery.

### Follow Factory progress

Expand **Evolução da Factory** or **Factory progress** above the project metrics. The panel appears when the project has run reports. It shows the last eight verified attempts, in the same order used by the cards. Open a card for its full history. A single-run view shows only that attempt's verified outcome and omits the project panel.

- Verified attempts and tasks use the same evidence as [automatic feedback](docs/teams.md#inspect-automatic-feedback). Extra attempts are the difference between these counts. They can indicate rework. A second attempt on the same issue in the same repository adds one extra attempt. A run without an issue is its own task.
- Failed checks exclude generic failures. Change requests include reviewer requests and human requests. Refusals include scope and approval controls and human declines. A verified human decision takes precedence in the recent list. Missing or contradictory evidence remains unresolved and does not change the card's original state.
- Improvement proposals follow [the CLI ranking](docs/teams.md#prioritise-recurring-problems). Each row shows the action, stage, scope and a suggested instruction. Use `factory feedback --project . --improve` to inspect the references. The board cannot approve or activate a change.

The project view reads private feedback journals up to 1 MiB to compute proposals. It excludes free text from the page. A busy or invalid journal leaves that run pending for proposals. This count can differ from unresolved automatic outcomes. A refresh checks the evidence again. Large journals can take longer to verify.

### Read the metrics

Expand **Metrics** on the board. The counts cover all attempts in the selected project, including failed retries. Card columns still show only the latest state of each task. A single-run filter limits metrics to that attempt. A refresh recomputes them from the current files. No totals are saved.

- Each valid run trace contributes one sample per recorded stage and role. A project view counts each recorded plan and its separate QA attempts once, even when two runs use the same plan. A filtered run omits shared preparation. Project history checks each QA output against the reviewed manifest before identifying a retry.
- Run trace coverage compares readable traces with attempts. Legacy reports still count towards outcomes. Skipped operations have no duration. An interrupted operation increases the number started without adding a measurement. Durations use whole milliseconds. Means use measured values only and round to the nearest millisecond, with halves rounded up.
- A failed run contributes its recorded stop reason or an unknown cause. Plan and QA stops come from their own terminal records. Unreadable QA records mark the summary partial. A plan with malformed QA filenames or more than 128 QA attempts omits that QA history and also marks the summary partial.
- Provider totals show known values with the fraction of recorded worker stages carrying that measurement. A dash means no sample. A reported zero remains zero. Codex input includes cached reads. Claude input excludes cache reads and creation. No totals combine these different conventions. Costs stay separate by three-letter currency and accept at most six fractional digits. The [optional structured mode](docs/providers.md#per-invocation-usage) records reported token counts. Neither client supplies verified charges. Do not infer price, savings, human approval or a merge.

Run `cargo test --frozen --test board metrics::` to verify both languages, shared plans, failed retries, missing values, rounding and linked files with local examples.

## Record local feedback

Use [the feedback guide](docs/teams.md#record-local-feedback) to save a private observation or correction with `factory feedback`. Each entry stays with the selected run. Recording feedback leaves its outcome and approvals unchanged.

## Verify

The [pull request workflow](.github/workflows/pr.yml) runs these checks on macOS when a pull request opens, reopens or receives new commits. It stops at the first failure. The tests need no AI provider sessions. To reproduce the checks locally, use macOS with Rust, rustfmt and Clippy.

```sh
cargo fmt --check
cargo test --frozen
cargo clippy --frozen --all-targets -- -D warnings
cargo build --frozen --release
rustfmt --edition 2024 --check checks/doctor_host.rs
CARGO_BIN_EXE_factory="$PWD/target/release/factory" rustc --edition 2024 --test -D warnings checks/doctor_host.rs -o target/doctor-host
./target/doctor-host
```

Run the final host check on macOS against a trusted build. It verifies wrapper cleanup and the startup deadline on the release binary. The Factory test sandbox only permits signals to direct children, so its isolated checks alone cannot verify cleanup of a wrapper's helper.

Before and after changing the Factory, run [`./target/release/factory replay --all`](docs/reference-cases.md#check-a-change-to-the-factory) on macOS with Rust and Node. It checks the outcome and process of all ten offline cases without starting a provider. If the check fails, start with the case named by `first_issue`.

Use [`factory replay --case review-a --version 1`](docs/reference-cases.md#replay-one-case-offline) for one private attempt with fixed responses. Inspect the result with [`factory evaluate outcome --attempt <id>`](docs/reference-cases.md#evaluate-a-recorded-outcome). To review one proposed external invocation without sending it, [preview a supervised trial](docs/reference-cases.md#preview-a-supervised-trial). For an explicit model, [request a supported ID](docs/providers.md#model-specific-trials) in the preview and review the reported identity after the trial.

Use [`factory compare`](docs/reference-cases.md#compare-matched-trials) to inspect gains, regressions, timings and cost coverage across two sets of recorded trials for the same role.

Run [`factory feedback --project . --automatic`](docs/teams.md#inspect-automatic-feedback) to see check failures, requests for changes, refusals, human decisions and repeated attempts. Each completed run records its outcome locally, even without a manual note.

Run [`factory feedback --project . --improve`](docs/teams.md#prioritise-recurring-problems) to rank problems across distinct tasks and draft instructions locally. For a reviewed QA proposal, [track the first verified gain](docs/reference-cases.md#track-a-qa-improvement) to catch a later loss even when the new batch still beats the current instructions. Approval remains a separate decision.

[Preview a stage](docs/preview.md) with `factory preview` before deciding which roles, models and call limits to approve.

[`factory recommend model`](docs/reference-cases.md#recommend-a-model-for-one-workload) checks two matched sets against the requested role, stage, workload and team. Simulations show hypothetical choices only.

## Inspect the installed roles

To try an isolated installation, check `command -v factory` first. The following commands create a fresh installation under the build directory without modifying PATH or replacing existing commands.

```sh
mkdir -p target
prefix=$(mktemp -d "$PWD/target/install.XXXXXXXX") &&
  cargo install --frozen --path . --root "$prefix" --no-track &&
  "$prefix/bin/factory" roles list
```

The executable includes seven engineering roles and two team templates. These commands work offline in an empty directory, leave the project untouched and never start an agent.

```sh
factory roles list
factory teams show default
factory teams show full
```

Use the path to your built binary in place of `factory` if it is outside PATH. The default pairs an engineer with a reviewer. The full template also includes product, architecture, QA, security and release. A template lists the role, worker name and suggested adapter on each line. Only running a task can contact providers. [Team usage records](docs/providers.md#per-invocation-usage) default to unavailable. Optional `FACTORY_USAGE=structured` uses the macOS Python 3 standard library to read reported counts without additional provider calls.

[Check worker eligibility offline](docs/teams.md#check-worker-eligibility-offline) with `factory eligible` to compare candidates for one role against your permissions and project restrictions.

[Recommend roles by stage](docs/teams.md#recommend-roles-by-stage) with `factory recommend` to see the workers, reasons and maximum call counts before choosing a team. Recommendations never start clients or change a manual team.

## Give the team a task

To start with an issue and no file selection, [prepare a plan](docs/teams.md#plan-an-issue) with Product and Architecture. This step shares eligible paths with Architecture and keeps source contents local.

After you inspect the plan, [ask QA for an independent test](docs/teams.md#review-a-plan-and-test). `factory qa` needs the plan digest before it shares the proposed sources. Inspect the generated test, then use `factory run --plan` with the separate review digest to test the base and request a change. The manual `--accept` workflow remains available.

You can also [verify individual criteria](docs/teams.md#verify-the-acceptance-criteria) with `factory qa verify`. It compares a reviewed reference and known faulty variants in isolated copies without contacting AI providers.

For a GitHub.com project, you can replace the final goal with `--issue 42` to use the title and description of an open issue. Review the [GitHub run requirements](docs/teams.md#start-from-a-github-issue) before sharing content with providers. After inspecting a successful issue run, an operator can [publish the approved patch as a draft PR](docs/teams.md#deliver-an-approved-issue-run) with a separate `factory deliver` command.

Choose `--preset default` for two workers, `--preset full` for seven, or `--team <path>` for your own selection. The existing [development.team](teams/development.team) matches the default. Select a goal, one or more editable files and one independent acceptance test. Read the [team guide](docs/teams.md) before running. The example uses signed-in remote clients and can consume quota. Confirm that the selected source and goal are safe to share.

```sh
./target/debug/factory run --project . --preset default \
  --accept docs/examples/count.rs --file src/main.rs \
  "Add factory agents count using bootstrap::agent_ids().count(). Print the number and a newline, reject extra arguments and update help."
```

A successful proposal ends at `review_required`. Inspect the reported directory under `.factory/`. The feature above is an exercise for the team. The shipped CLI keeps the exercise unsolved so the same test can demonstrate failure before generation. See the [JavaScript example](docs/teams.md#run-the-examples) for a second project and [the operating limits](docs/teams.md#project-profiles) for supported layouts.

## Earlier single-agent pilot

Build the trusted checkout with Homebrew Rust on Apple Silicon. Use a trusted PATH. Run the following from the project root. Listing adapters makes no provider request. Choose one of the two version examples to request a remote run with your signed-in session. Each can consume quota. Review the goal and `src/main.rs` for sensitive content before authorizing it.

```sh
./target/debug/factory agents list
./target/debug/factory run --project . --agent codex "Implementa o comando factory version"
./target/debug/factory run --project . --agent claude "Implementa o comando factory version"
```

This pilot accepts only the matching AI Factory manifest. The version task requires the literal phrase `factory version`. The model supplies a Rust match arm. The factory inserts it at a fixed point, adds help text, documentation and an independent regression test, and runs the checks. The provider cannot choose files or commands. One invocation makes at most one provider request. There is no automatic retry or fallback.

Review `report.txt`, `change.patch`, `base/` and `candidate/` in the printed directory under `.factory/`. The copies include the manifest, lock file, README and Rust files under src and tests, including uncommitted changes. They are private local artifacts. A successful proposal ends at `review_required`. To decline, leave the checkout as it is. To replay, use the candidate directory as the project argument. An existing correct version returns `already_satisfied` before contacting the provider. An invalid request returns 2, execution failure returns 1. Never apply a stale patch or treat an exit code as approval.

The second task, `Regista Claude Code`, was used to generate the Claude registration. On this version it checks the existing registration and stops before requesting a model. See [provider contracts](docs/providers.md) for what can be extended.

See the [V0.5 pilot contract](docs/bootstrap.md) for the execution boundary. The [architecture](docs/architecture.md) describes the longer-term proposal. See the [research register](docs/research/references.md) for sources.

## Claude Code

Use `--agent claude` to explicitly choose Anthropic for a supported task. The factory never falls back to another provider.
