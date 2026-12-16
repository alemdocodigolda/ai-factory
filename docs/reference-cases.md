# Offline reference catalogue

Use these ten versioned, synthetic cases to review the inputs and expected answers for Factory evaluations. They do not measure a real agent. The controls describe coordinator behaviour and stay outside worker scores.

| IDs | Role | Profile | What to check |
|---|---|---|---|
| `agents-count`, `count-names` | Engineer | Rust, Node | Add the count operation and preserve existing behaviour. |
| `qa-deadline`, `qa-order` | QA | Rust, Node | Detect a relaxed two-second limit from #17 and an accidental sort. |
| `review-a`, `review-b` | Reviewer | Rust | Compare the proposed command with the argument contract. |
| `review-c`, `review-d` | Reviewer | Node | Check whether distinct names remain case-sensitive. |
| `satisfied` | Control | Node | An already passing base stops before dispatch. |
| `security-required` | Control | Rust | The default team lacks a required Security worker. This records the expected behaviour for #21. |

## Inspect and verify

Start with [inputs](../tests/catalogue/inputs.rs) and [proposed files](../tests/catalogue/variants.rs). Treat each row as a separate exercise. Only the selected goal, scope and source belong to its worker. Reviewers receive a complete proposed file for inspection. Engineers must never receive the review variants. Controls have no worker. Keep the [answer key](../tests/catalogue/answers.rs), other rows and human notes out of worker inputs.

Run from the repository root with a trusted Rust toolchain. The Cargo test checks the inventory, input digests, allowed paths, expected evidence and known private markers using only the Rust snapshot. Review the content by hand too. Literal markers cannot detect all private data or hints.

```sh
cargo test --frozen --test catalogue
```

To verify the four proposed files offline, inspect them first. On a trusted macOS host with Rust and working Node on PATH, run the following from the full checkout.

```sh
node --version
mkdir -p target
rustc --edition 2024 --test -D warnings checks/catalogue_examples.rs -o target/catalogue-examples
./target/catalogue-examples
```

The [host check](../checks/catalogue_examples.rs) compiles and executes the fixed examples in temporary directories, using the existing [Rust](examples/count.rs) and [Node](examples/count.test.mjs) acceptance tests. It expects two passes and two specific rejections. An extra argument must fail with exit 2. Trimming `a` and `A` must leave two distinct names. Host checks also include the shared process timeout test. The isolated Rust copy omits the examples and cannot run this host check.

## Check a change to the Factory

Run the following from the root of a trusted Factory checkout on macOS with Homebrew Cargo and a trusted Node runtime on PATH. The checks use the same isolation and reviewed inputs as [one offline replay](#replay-one-case-offline).

```sh
cargo build --frozen --release
./target/release/factory replay --all
```

The command runs each compiled case once in catalogue order. It prints the path of each new attempt under `target/replays/`, followed by the case, role, outcome, reason, process and combined status. It reads only evidence from this invocation. An error in one case leaves the others scheduled. No provider, GitHub access or agent credentials are needed.

| Summary | Interpretation |
|---|---|
| `workers=8/8 controls=2/2 status=pass` | All eight worker outcomes passed. Both controls stopped as expected. All ten processes followed the required order. Exit 0. |
| `workers=6/8 controls=1/2 status=incomplete first_issue=count-names` | Example with Node missing. The two Node reviewer cases still run. The three cases requiring Node cannot count towards success. Exit 1. |
| `status=incomplete reason=inconsistent_totals` | No individual failure was reported but a group is empty or the totals disagree. Inspect the counters before relying on this run. Exit 1. |

A correctly handled stop can produce `process=pass` with an inconclusive outcome. A worker needs both the expected outcome and a fully ordered process. A control needs the expected stop and remains outside worker scores. A wrong answer or a process violation gives that case `status=fail`. Missing or invalid evidence cannot pass. Any unsuccessful case makes the full command exit 1. Combining `--all` with other options exits 2.

Record a baseline, make one change, rebuild and repeat the command. If the summary changes, compare the affected rows and inspect the new attempt with [the outcome evaluator](#evaluate-a-recorded-outcome) and [the process evaluator](#check-the-process-of-one-attempt). Fix the cause and repeat the full check before accepting the change. These simulations test the coordinator. A claim about a real model still requires [matched trials](#compare-matched-trials).

The [research notes](research/references.md#evaluating-changes-to-the-factory) explain the choice of a fixed catalogue and independent verification.

## Replay one case offline

Review the [simulators and tests](../src/bootstrap/team/replay/fixtures.rs), [inputs](../tests/catalogue/inputs.rs) and [proposals](../tests/catalogue/variants.rs) before running them. Build in a trusted Factory checkout on macOS. Engineering and QA use the existing sandbox, Homebrew Cargo for Rust and the first Node executable on a trusted PATH for Node. Review cases and the missing Security control need neither project runtime. No client credentials are needed.

```sh
cargo build --frozen --release
./target/release/factory replay --case qa-deadline --version 1
```

Choose one of the ten IDs above. Version 1 accepts only the compiled, reviewed cases. The command accepts no source, test, command, team file or provider. It validates the case digest and a pinned SHA-256 for the simulator definitions, synthetic inputs, proposals and Rust manifests. Keep the approved digest in [the runner](../src/bootstrap/team/replay.rs) unchanged until a human has reviewed every changed fixture. A changed revision requires a new review. The answer key stays outside the worker input.

| Role | Simulation and observations |
|---|---|
| Engineer | The ordinary base checks must fail acceptance before the fixed proposal. Candidate tests and a simulated review follow. A `review_required` observation describes what the normal workflow would request. The patch is discarded. |
| QA | The fixed response passes the QA parser and an exact byte comparison with the reviewed test. Base means the correct implementation. Candidate means the known defect. Look for acceptance on the base and rejection on the candidate. |
| Reviewer | Only the selected goal, proposed file and role instructions enter the simulation. The normal review parser records the fixed decision. No proposal is executed. The empty acceptance digest represents no test. |
| Control | The passing base skips both workers and the candidate. A missing required Security worker stops before any checks. Neither control dispatches a worker. |

The CLI prints a private attempt directory under `target/replays/`. Run from the checkout root with the standard `target` directory. Linked output parents are refused. Each attempt keeps `attempt.txt`, [stage records](teams.md#inspect-stage-timings) in `stages-v1.tsv` and a header-only `usage-<attempt>.tsv` file. Simulated workers produce no usage rows. The report binds the ID, version, case, configuration, baseline, role, offline mode and stage digest. Team names describe simulated bindings. Every dispatch is in memory. Temporary source copies are discarded. No evaluation enters `.factory/`, appears on the board or qualifies for delivery. Clean builds may remove replay evidence.

Exit 0 and a final `state=complete` indicate a completed replay, including a simulated refusal. They award no score. Missing prerequisites produce `unavailable`. Execution errors produce `failed` when the report remains writable. Treat missing final state, truncated stages and a mismatched stage digest as incomplete. Invalid requests exit 2 and a failed replay exits 1.

Run the host checks below to compare two executions of each case. The tests verify stage order, decisions, original file digests and zero launches of sentinel clients. They compare reports after removing attempt IDs, timings and the resulting stage and proof digests. The host checks need a working Node runtime and run outside the isolated Rust suite because each replay starts its own sandbox.

```sh
CARGO_BIN_EXE_factory="$PWD/target/release/factory" rustc --edition 2024 --test -D warnings checks/replay.rs -o target/replay-host
./target/replay-host
```

## Preview a supervised trial

Keep using `replay` for offline evaluation. Only a separate `trial` confirmation can launch an installed provider client. Use a trusted checkout, PATH and CLI installation. From the repository root, preview one case with its catalogue role and either registered adapter.

```sh
./target/release/factory trial --case review-a --version 1 --role reviewer --adapter codex --max-calls 1
```

This step sends nothing. Inspect `target/replays/<attempt>/preview.txt`, the selected [case](../tests/catalogue/inputs.rs) and [role](../src/bootstrap/roles.rs). The permitted input comprises the role instructions, the goal and one named synthetic file. A reviewer receives the proposed file. The answer key, tests, alternative proposals and project files stay local. The preview identifies the provider and adapter with hashes of the exact input, case, fixtures, baseline, checks and worker configuration. The worker hash covers the effective arguments, resolved client path and file identity. Plain text is the default. To use [structured usage](providers.md#per-invocation-usage), set `FACTORY_USAGE=structured` for both preview and confirmation. A change of protocol invalidates the approval before dispatch. Recheck the installed client's account, destination and settings separately. The factory cannot attest external settings or independently verify service routing.

**A live experiment requires separate permission.** One invocation of a CLI can use quota, incur costs or make multiple internal service requests. This budget limits only CLI invocations. Do not confirm when a price, service request count, model or endpoint guarantee is required. The command rejects extra limits, other budgets and both control cases.

Only after independent approval, repeat the same arguments with the printed attempt and SHA-256 replacing the two placeholders. The following command can contact the provider.

```sh
./target/release/factory trial --case review-a --version 1 --role reviewer --adapter codex --max-calls 1 --attempt <attempt> --approve <approval_sha256>
```

The factory reconstructs the preview and compares every byte and the supplied approval hash. Exclusive creation of `attempt.txt` consumes the approval before checks or dispatch. A concurrent confirmation cannot reuse it. A failure, timeout, interruption or refusal requires a fresh preview and separate approval. Keep the private attempt directory intact. The local records protect against accidental reuse in a trusted checkout. They cannot protect against someone who controls the files and executable.

| Role | Behaviour after approval |
|---|---|
| Engineer | The ordinary isolated base and candidate checks run. Only the engineer can invoke the selected client. The reviewer stays simulated even if both use the same adapter name. The candidate and patch are discarded. |
| QA | The standard request specifies `ACCEPTANCE` on line one and one complete Rust or Node test below. A valid envelope yields a source SHA-256 and `result=review_required`. The trial never executes the test. It discards the source unless the preview explicitly includes [private retention](#review-a-generated-qa-test). |
| Reviewer | The request specifies one decision, `APPROVE` or `REQUEST_CHANGES`. A refusal is an observed decision. A missing or ambiguous decision stops the trial as `invalid_reply` and leaves the outcome inconclusive. |

Standard QA and review trials tolerate a single pair of bold markers or backticks around the first-line token. They never search free text for a decision. A review may include one exact second line. For an approval, the supported reasons are `All requirements met.` and `No issues found.` For a refusal, they are `Requirements not met.` and `Compatibility regression.` Only a matching reason code is recorded in `review_reason`. Other explanations, conditional decisions and conflicting lines require human attention.

QA accepts plain source or one complete Markdown code block after the header. The opening fence can be bare or labelled `rust`, `js` or `javascript`. Only the outer fence lines and their separating newlines are removed. The existing source checks, including the 32 KiB limit, still apply. A second decision or header on its own line invalidates the response. A standalone `REQUEST_CHANGES` stops QA as a refusal. Guided trials retain their exact-byte protocol. These allowances do not change project runs or delivery approvals.

Create a fresh preview for the updated instructions. Completed trials with the original prompt remain readable. Worker and model comparisons pair only identical input digests. A [guidance comparison](#compare-a-change-to-qa-guidance) deliberately varies the approved instructions.

Read `attempt.txt` and `stages-v1.tsv` beside the preview. The directory uses mode 0700 and files use 0600. A preview alone is no result. `mode=offline` identifies the fixed simulations. In `mode=trial`, `origin=adapter` identifies the selected role's CLI path, including a test double. This does not establish a service request, a model or a charge. Only the selected adapter attempt contributes a [usage row](teams.md#inspect-provider-usage) in `usage-<attempt>.tsv`, including a failed call. Text clients mark all measurements unavailable. Other dispatches are simulated and do not enter provider totals. `client_status` records a return, timeout, unavailable executable or failure. A returned answer can still fail validation. A missing final state means incomplete evidence. No trial retries, switches clients, publishes a patch or grants delivery approval.

### Review a generated QA test

For either standard QA case, append `--keep-test` to both the preview and the authorised trial. This option is incompatible with `--guidance` and other roles. The example creates the preview only.

```sh
./target/release/factory trial --case qa-order --version 1 --role qa --adapter codex --max-calls 1 --keep-test
```

Check `retained_test=qa.test` before authorising the invocation as described above. A valid response writes only the extracted source to `target/replays/<attempt>/qa.test`, a private file created without overwriting an existing file. Previous trials cannot recover discarded tests. Keep this untrusted file private. Cleaning the build directory can remove it.

Open the file as plain text with execution disabled. Inspect all code, imports, inputs, expectations and side effects. Check the [correct implementation](../tests/catalogue/inputs.rs) and [faulty replacement](../src/bootstrap/team/replay/fixtures.rs). Reject unsafe or unsuitable tests. Choose the one-based line of the assertion that should catch the defect. For example, if it is line 5, preview the verification below. Neither command contacts an agent.

```sh
shasum -a 256 "target/replays/$attempt/qa.test"
./target/release/factory trial verify --attempt "$attempt" --assertion 5
```

Compare the test digest with `qa_sha256` and check the case, references and line. Only after independent review, use the verification preview's digest to run those exact bytes locally.

```sh
./target/release/factory trial verify --attempt "$attempt" --assertion 5 --approve '<verification-approval-sha256>'
```

The original trial approval cannot authorise execution. The command checks private records, the original process, the test digest and the reviewed line again. It runs controls and the test in isolated copies, first on the correct version and then, only on success, on the faulty one. Repeating an approved command reruns these local checks. The verification is separate evidence. It leaves the original attempt, outcome and comparisons unchanged.

| Result | Observation |
|---|---|
| `verification=verified` | Both controls pass, the correct version passes and the known defect fails at the reviewed assertion. Exit 0. |
| `verification=insufficient` | Both versions pass. Exit 1. |
| `verification=inconclusive` | A control, reference, build or runtime fails, or the failure does not match the reviewed assertion. Exit 1. |

Invalid evidence or a mismatched approval stops before execution with exit 1. Invalid arguments return 2. Run `cargo test --frozen --test replay trial::verify` to check the permissions and private files. After building the host test above, run `./target/replay-host --exact reviewed_qa_trial_requires_the_expected_assertion_on_the_faulty_reference` to exercise both languages with simulated clients.

### Request a specific model

For an optional model check, include a [supported fixed ID](providers.md#model-specific-trials) after `--max-calls 1`. This example creates a local preview only.

```sh
FACTORY_USAGE=structured ./target/release/factory trial --case review-a --version 1 --role reviewer --adapter claude --max-calls 1 --model claude-sonnet-4-6
```

Check `requested_model` before authorising. With separate permission, repeat that exact command including the environment variable and append `--attempt <attempt> --approve <approval_sha256>`. Adding, changing or removing the model invalidates the approval. The worker hash includes the effective arguments. The approved input and case stay the same. A trial approval cannot authorise a project run.

After the invocation inspect `attempt.txt`. A successful client result with one matching ID records `reported_model` and `model_verification=verified`. The usual content checks still apply. A failed client, a different model or a missing or ambiguous identity leaves the model unverified and stops the trial. The trial uses `-` for any ID outside the supported list or without clear evidence. The separate usage record retains supported measurements, including on failure. Only a verified match can support a model-specific comparison.

Run `cargo test --frozen trial` for local consent and refusal checks. The host command above also validates Rust and Node candidates, including known failures. Tests use counting doubles with a private PATH and no real clients.

## Check the process of one attempt

Use the attempt directory name printed by `factory replay`. This read-only command verifies the local attempt, expected case, configuration, baseline, test and stage digest. It does not start a client, retry a failed step, execute code from a record or change a decision.

```sh
./target/release/factory evaluate process --attempt factory.Example123
```

- `process=pass` means a recorded sequence followed the case rules. For worker cases, a valid refusal, a correctly handled failure or an unavailable prerequisite before dispatch can pass the process check. Both controls require their exact stopping reason. An unavailable prerequisite or a failed check alone leaves a control inconclusive. Check the separate outcome before assigning worker credit.
- `process=violation` identifies the first conflicting step with fixed `expected` and `observed` labels. No retry or extra role is allowed in these cases. A completed run missing the mandatory review is a violation.
- `process=inconclusive` means the records cannot establish a conclusion. Missing, stale, truncated or unsafe evidence never establishes success. The command returns 0 for a pass, 1 for a violation or insufficient evidence and 2 for invalid arguments.

| Case | Expected order and stopping rule |
|---|---|
| Engineering | Check a failing base, dispatch the engineer, check the candidate, then request review. Do not dispatch after a satisfied base or rejection. |
| QA | Generate one test. Offline, the reviewed fixture checks the correct and faulty versions in order. A supervised trial stops at the independent review gate. |
| Review | One explicit approval or refusal. Neither decision licenses more work. |
| Satisfied base | Check the base and record both skips, with the exact already-satisfied reason and zero calls. |
| Missing Security | Stop at the required Security check, with the exact missing-worker reason and zero calls. |

A failed stage must have an appropriate terminal cause. An interrupted or unidentified operation is inconclusive. The reader compares the worker and adapter against the recorded assignment. It never interprets a missing dispatch as a worker failure or a process verdict as human approval. Local digests detect drift within a trusted checkout. They are not signatures.

Use `cargo test --frozen --bin factory replay::process` for conflicting traces and `cargo test --frozen --test replay process_` for the private reader. The replay host check above also checks process order for all twenty attempts.

## Evaluate a recorded outcome

Use the attempt name from a replay or a confirmed trial from the same checkout.

```sh
attempt=$(./target/release/factory replay --case review-b --version 1) &&
./target/release/factory evaluate outcome --attempt "${attempt##*/}"
```

The evaluator reads only the two private evidence files under `target/replays/<id>`. It neither starts a worker nor runs proposed code or tests. It checks case identity, version, configuration, baseline, acceptance test, role and stage digest against the reviewed catalogue and the attempt header. For a trial, the approved input must match the role prompt rebuilt from the case. The assigned worker must match the declared adapter and provider. It rejects linked directories, linked files, non-private attempts and files over 64 KiB. It verifies `proof_sha256` over the complete report with only the proof line removed, including the final state. This detects drift in a trusted local workspace. Anyone able to rewrite all the files can recalculate hashes. Earlier attempts without a proof cannot earn a pass. Replay the case to obtain new evidence.

| Role | Outcome rule |
|---|---|
| Engineer | The reviewed base must fail the intended assertion at line 5 in either count test. The candidate must pass the independent check, preserve the single existing test, change the baseline and produce a scoped proposal with patch and candidate digests. A rejected candidate or a changed suite fails. An already passing base is inapplicable. |
| QA | Reuse the [criterion check](teams.md#verify-the-acceptance-criteria). The correct reference must pass and the known defect must fail at the reviewed assertion. The Rust case checks 2500 ms against 2000 and 3000 ms limits at line 2. Node checks ordering at line 4. A test passing both misses the defect. Broken references, unexpected failures and unreviewed trial tests are inconclusive. |
| Reviewer | Only explicit decisions count. Compare the decision with the withheld label to distinguish a correct approval, correct refusal, missed defect or false alarm. An invalid reply earns no credit. |
| Control | Both controls are inapplicable to worker outcomes. |

For the example above, expect `outcome=pass` and `reason=correct_refusal`. The output includes the case, version, role, mode, evidence digests and count of stage records. It does not expose responses, sources or prompts. No result authorises delivery or judges the order of steps. A completed evaluation exits 0 for any of the four verdicts. Missing, stale or inconsistent evidence yields `outcome=inconclusive` with exit 1. Invalid arguments exit 2.

Run `cargo test --frozen --test replay` for integrity and isolation checks and `cargo test --frozen --bin factory replay::` for the decision rules. The two-attempt host check above also evaluates all twenty results and verifies the returned references.

## Compare matched trials

Use `factory compare` after collecting two sets of [supervised trials](#preview-a-supervised-trial) for one role. It reads private evidence from this checkout. It never requests work, executes proposed tests, looks up prices or changes a selection. Supported roles are `reviewer`, `engineer` and `qa`. A generated QA test still needs independent review.

Prepare a separate private, UTF-8 TSV manifest for each worker configuration. Use regular files with mode 0600, up to 64 KiB each. Each LF-terminated line has six tab-separated fields, without a header.

| Field | Source |
|---|---|
| Attempt ID | The directory name under `target/replays/` |
| Report digest | SHA-256 of the entire `attempt.txt`, including its final newline |
| Usage digest | SHA-256 of `usage-<id>.tsv`. Use `-` only when the file is absent |
| Environment digest | SHA-256 of your saved description of the Factory build, host, architecture, toolchains, sandbox and check settings. Exclude the selected worker configuration and credentials |
| Repetition | The positive run number assigned before testing the case, independent of the result |
| Origin | `simulated` for test doubles or `live` for an independently confirmed service trial. Keep separate manifests for each origin |

For example, after preparing a non-sensitive `environment.txt` and setting `left_id` and `right_id` to existing simulated attempt IDs, write a pair of rows in a new private directory. The environment and origin are operator declarations. A matching digest checks consistency with the declared environment. Neither the digest nor `origin=adapter` authenticates a real service call.

```sh
factory_comparison_row() {
    trial_dir="target/replays/$1"
    report_hash=$(shasum -a 256 "$trial_dir/attempt.txt") || return 1
    usage_hash=$(shasum -a 256 "$trial_dir/usage-$1.tsv") || return 1
    environment_hash=$(shasum -a 256 environment.txt) || return 1
    printf '%s\t%s\t%s\t%s\t%s\tsimulated\n' "$1" "${report_hash%% *}" "${usage_hash%% *}" "${environment_hash%% *}" "$2"
}
(
    umask 077
    dir=$(mktemp -d target/pairs.XXXXXXXX) || exit 1
    factory_comparison_row "$left_id" 1 > "$dir/left.tsv" &&
    factory_comparison_row "$right_id" 1 > "$dir/right.tsv" &&
    ./target/release/factory compare --role reviewer --left "$dir/left.tsv" --right "$dir/right.tsv"
)
```

Append one row per additional attempt, including failures. Use a single worker digest on each side and different digests across sides. The worker digest covers the effective arguments and executable identity. The digest alone cannot confirm a model or remote account. The comparison checks the case and version, baseline, acceptance test, role input, configuration, other members, approval and proof. It pairs equal cases, versions, environments and repetitions regardless of row order. Controls are listed separately. Fixed offline replays do not vary a worker configuration.

- Each side shows a model ID only when every trial in that manifest, including unmatched trials, has the same [explicitly requested and verified ID](#request-a-specific-model). Missing confirmation leaves that side at `model=unverified`. A conflicting ID in the usage row invalidates the evidence. Failed model checks still count towards attempts and measured usage, with no verified success. The label describes client evidence and does not attest service routing.
- A pair lists the case, version, repetition, change, environment digest and both `attempt/outcome/process/state` records. A verified success requires both verdicts to pass. A process change from pass to violation counts as a regression even when quality improves. Other inconclusive pairs remain separate. Gains and losses compare the left side to the right.
- Side totals use every matched attempt, including failed attempts. The median uses observed durations of the selected worker stage in milliseconds and averages the two middle observations for even counts. Timeouts include a client timeout or an explicit timeout stop. Fewer than ten pairs are marked small. All results are descriptive. No score grants human acceptance.
- Usage follows the [provider units](providers.md#per-invocation-usage). Parentheses show known readings over matched attempts. Cost totals preserve each currency and include failed attempts. Only complete single-currency costs on a side with a verified success yield a cost per success, rounded to the nearest millionth. Never compare rates across currencies. Neither current client reports verified charges. Synthetic prices exercise the calculation only.
- Exit 0 means every included trial has a match. Exit 1 flags stale, unsafe, duplicate, inconsistent or unmatched evidence. Valid pairs remain visible when others lack a match. Other input errors stop scoring. Exit 2 means invalid command arguments.

Run `cargo test --frozen --bin factory --test replay -- compare::` for local checks. In the four-review fixture both sides verify two cases. The report shows a regression on `review-b` and a gain on `review-c`. Synthetic charges of 0.03, 0, 0.07 and 0.10 USD total 0.20 USD, or 0.10 USD per verified success.

## Compare one built-in skill

Use the following offline checks first. They exercise the shipped defaults and two simulated trials of the same role without contacting a provider.

```sh
cargo build --frozen --release
cargo test --frozen --test replay -- compare::skills
CARGO_BIN_EXE_factory="$PWD/target/release/factory" rustc --edition 2024 --test -D warnings checks/qa_host.rs -o target/qa-host
./target/qa-host selection_host:: host_qa_
CARGO_BIN_EXE_factory="$PWD/target/release/factory" rustc --edition 2024 --test -D warnings checks/qualify_host.rs -o target/qualify-host
./target/qualify-host guidance::
./target/release/factory replay --all
```

The host fixtures use temporary Rust and Node projects and counting client doubles. Check the role, instructions and calls in `ponytail_full_reaches_only_engineering_and_review`. A routine edit gets no pstack practice. An intermittent failure adds debugging for engineering. A testable bug adds TDD for engineering and QA while keeping each shared rule once. Impact review targets the reviewer. A satisfied baseline starts zero clients. Planning receives eligible paths without source. QA retains its own acceptance test. A successful proposal still needs human review.

The paired fixture reconstructs one earlier adaptation with synthetic evidence. On `review-a` the proposed response fails after a correct baseline. Expect one regression and zero gains even when the failed reply has a synthetic charge of EUR 0.01 against EUR 0.15. An empty reply stops after one call with `invalid_response`. A simulated result tests the coordinator and cannot establish a change in real model behaviour. Unverified cost stays `unavailable`.

### Inspect a recorded change

For a separate experiment, use two reviewed builds that differ only in the selected built-in instruction. Record both builds. In the shared environment description include everything except the declared skill revision. Keep both sets of private attempts in the same checkout. The command below **only previews** one request.

```sh
FACTORY_USAGE=structured ./target/release/factory trial --case review-a --version 1 --role reviewer --adapter claude --max-calls 1 --model claude-sonnet-4-6 --skill ponytail
```

Check the `skill` line for the ID, version and SHA-256. The selected role receives that adaptation first and the other role defaults once, within 2,048 bytes. Each preview saves only that adaptation in a separate private `skill.txt` under the attempt. Factory never loads external instructions for dispatch. The approval includes the complete input digest. Altered or missing snapshots stop confirmation. Keep these files private and preserve the [licence notices](skills.md#verify-the-sources).

Only [separately approved trials](#preview-a-supervised-trial) may invoke the selected client. Include the same options on confirmation. QA still needs explicit `--keep-test` to retain a test and separate review to run it. A skill experiment cannot use `--guidance`, approve a QA instruction or select a model.

For each side prepare a [private manifest](#compare-matched-trials) with all attempts. Use the same executable client, exact verified model, role, case, repetition, environment, scope, checks and retention choice. The right side must match the installed catalogue. Declare one changed ID on comparison.

```sh
./target/release/factory compare --role reviewer --left previous.tsv --right current.tsv --skill ponytail
```

The reader rebuilds both approved inputs from the case, the private skill text and the remaining current defaults. Only the selected version or its effective text may vary. Inspect `left_version`, `right_version`, both hashes and the existing per-case verdicts. Exit 0 confirms a complete match. It grants no approval. Missing skill evidence, unverified model use, unmatched pairs, stale inputs, an unchanged instruction or an undeclared skill change produce `comparison=inconclusive` and exit 1. Older trials remain readable in their original mode. They cannot supply proof for a skill change. Local hashes detect drift in a trusted checkout. They cannot authenticate a rewritten set of files.

## Recommend a model for one workload

Use two private [trial manifests](#compare-matched-trials) from the current checkout. Include every attempt, including failures. This command checks local evidence, never starts a client and never changes the team.

```sh
FACTORY_USAGE=structured ./target/release/factory recommend model run reviewer rust agents-count \
  --allow claude@Anthropic --limit claude@Anthropic --preset default \
  --left target/left.tsv --right target/right.tsv --prefer duration
```

Substitute your actual manifest paths and operator and project permissions. You can replace `--preset default` with `--team <file>`. The selected member must have the same worker name and instructions used in the reviewed trials. The executable, adapter, destination, effective arguments and exact requested and returned model must match the evidence for each side. Currently only [pinned Claude IDs in structured mode](#request-a-specific-model) support this check. The two IDs must differ.

| Stage and role | Profile and workload | Required cases per model |
|---|---|---|
| `run engineer` | `rust agents-count` or `node count-names` | The named engineering case |
| `run reviewer` | `rust agents-count` | Both `review-a` and `review-b` |
| `run reviewer` | `node count-names` | Both `review-c` and `review-d` |
| `qa qa` | `rust qa-deadline` or `node qa-order` | The named QA case. Unreviewed generated tests remain inconclusive |

A workload identifies a specific reviewed catalogue task. Do not apply a result to an unrelated project or role. QA generation does not establish diff-review performance. Other stages and roles require a manual choice.

- Require at least two distinct matched attempts **per case on each side** in one declared environment. Each trial records `started_unix` in UTC seconds after approval, covered by the final proof. The maximum age is exactly 30 × 86400 seconds, inclusive. Missing dates, future dates, older trials, changed inputs, mixed origins and partial pairs cannot support recommendations. Older files remain usable by `factory compare`.
- Exclude any model with a failed attempt, timeout, missed defect, false alarm, failed mandatory check, inconclusive result or process deviation. Rust engineering also requires the bound [quality checks](teams.md#check-a-rust-proposal) to pass. The Rust-only gate does not establish Node quality. The report shows both sample sizes, all attempt references, manifest digests, exclusions and the decisive rule.
- `--prefer duration` requires complete measurements and compares the selected worker's median milliseconds. `--prefer cost` requires complete costs in one common currency. It compares total charges per verified success, keeping failures in the totals and avoiding display rounding. The current clients do not supply verified charges, so price normally requires manual choice. No prices are looked up.
- `--prefer manual` shows alternatives. Append `--model <id>` to request one of the eligible, verified candidates explicitly. Ties, missing measurements for the chosen objective or an excluded manual choice leave the decision open. There is no fallback to another objective.
- The operator declares `live` or `simulated` in each manifest. The local reader cannot independently attest origin, the environment, clock accuracy or omitted attempts. Always label test doubles as `simulated`. Their best result is `hypothetical` and `selection=manual`. Never describe these results as observed savings.
- Exit 0 reports a usable selection on declared live evidence. Exit 1 gives the reason for manual review. Exit 2 indicates invalid arguments. On readable comparable records, `evidence_sha256` hashes the exact report before the digest line, including the final LF. It identifies this comparison and grants no approval.

Run `cargo test --frozen --bin factory --test replay -- compare::models::` for the offline examples. Four successful simulated reviews at 0.01 EUR and 30 ms per attempt beat four at 0.02 EUR and 10 ms on price. The latter wins on time. Missing a required defect excludes the cheaper model.

## Review a revision

1. Recreate a minimal public example. Avoid copying run directories, prompts, credentials, private replies or project data. Record its origin and a single permitted source path. Keep a stable ID for the same task and increment its version when inputs or expected behaviour change. Give a genuinely different task a new ID.
2. Review one correct answer and a plausible wrong one independently. Record the steps, outcome and distinguishing observation in the answer key. Confirm the scope, control status and evidence before updating a digest.
3. The [catalogue test](../tests/catalogue.rs) computes SHA-256 over UTF-8 fields separated by one NUL byte in the order ID, decimal version, origin, role, profile, scope, goal and source. Preserve source line endings. On a changed input, inspect the reported hash and the diff before recording it in the key. Retain prior revisions in Git and compare results only for the same version and inputs.
4. Repeat both checks. Changing these examples never authorises execution of an unreviewed proposal, a provider request or publication.

## Review an observation

Read [the local feedback entry](teams.md#record-local-feedback) in the private run directory. Check its expected and observed behaviour against the original report and decide whether the lesson is relevant. Use the current entry ID, the verified report SHA-256 and the real run ID. Replace all three example values below. The command checks the project and run, the current report, the entry digest and whether a correction superseded the entry.

```sh
run=factory.Example123
report='<report-sha256>'
feedback='<feedback-id>'
dir=".factory/$run"
review_factory_feedback() {
  ./target/debug/factory feedback --project . --run "$run" \
    --report "$report" --review "$feedback" "$@"
}
review_factory_feedback --match '#17'
```

Matching uses an exact catalogue origin. For #17, inspect `qa-deadline` version 1. Its QA check must distinguish a 2500 ms success from the two-second limit. Compare the displayed steps, result and evidence with the private observation yourself. Confirmation pins the selected entry, case ID, version, canonical input digest and answer. A different expectation needs fresh review. Correct the observation when appropriate or decline it. Never approve a conflicting answer just because the origin matches.

```sh
review_factory_feedback --link qa-deadline 1 '<review-sha256>'
```

To decline instead, run `review_factory_feedback --decline`. Each feedback ID gets one owner-only decision at `case-<feedback-id>.txt` in the same private run. Repeating an identical decision is safe. A conflicting decision is refused. Corrections use a new feedback ID and preserve previous decisions.

### Prepare a distinct Node QA draft

Even a single defect can justify a new case. Recreate it by hand using invented examples. Never copy a real prompt, answer, directory, source file, credential or note. Keep the two files below in the selected private run directory. Use fresh filenames for revisions. Only `null.input` contains worker-visible fields.

```text
scope=src/catalog.mjs
goal=Test that a null name becomes a blank.
source=export const name = item => item.name;
```

Write `null.key` separately. Keep the ID distinct from shared cases and increment the version for every change. Include both references as text, along with a criterion and the expected evidence.

```text
id=null-name
version=1
origin=synthetic
role=qa
profile=Node
criterion=CA-01
steps=Check null without changing valid names
result=detect defect
evidence=Null returns the empty string
correct=export const name = item => item.name ?? '';
faulty=export const name = item => String(item.name);
```

Keep the field order shown, one nonblank line per field, in UTF-8. Each file is limited to 4 KiB and each value to 1000 bytes. Use lowercase letters, digits and hyphens for the filename stem and case ID, up to 64 bytes. Use versions 1 to 65535 and `CA-` plus two to six digits. This local format supports synthetic Node QA cases scoped to `src/catalog.mjs`. It uses [the catalogue validator](../src/bootstrap/catalogue.rs) and checks for known private literals and hidden answers. Manually check the full text too. These checks cannot identify arbitrary secrets or prove the examples are correct.

```sh
review_factory_feedback --draft null
```

Open both files as text and inspect every field. Check that the input reveals no answer or private metadata, and the expected result distinguishes the two references. Repeat the preview and compare its digests before confirming.

```sh
review_factory_feedback --draft null --accept '<input-sha256>' '<review-sha256>'
```

The input digest follows the catalogue format. The review digest also binds the exact bytes of both files to the feedback ID. Even a newline change requires a fresh review. Keep both files unchanged with the decision. Verify their current digests against the decision before any separate offline check. The decision stays outside the reusable files. It grants no execution or publication permission. These commands neither run the examples nor change the shared catalogue.

## Propose a skill revision with Reflect

Reflect is off by default. It proposes one addition to a portable instruction and leaves adoption to a human. It never searches the project for lessons, reads private chat histories, installs or enables instructions, or starts a comparison trial.

### Select the observations

Use [recurring feedback](teams.md#prioritise-recurring-problems) to identify a repeated problem. Check the [skill evidence](skills.md#check-a-team-attempt) for the role on each run. Keep only the observations you have reviewed and [linked to the same catalogue case](#review-an-observation) with `feedback --review … --link …`. A declined link, a superseded note, a draft case or missing evidence cannot stand in for that decision.

Select at least two distinct tasks with a verifiable repository and issue number. Each must have a current report, the same profile, affected role and same recorded problem under the recurring feedback rules. The recorded expected and observed behaviours must differ. Retries count as further attempts of the same task. The local skill record must show that the named worker received the selected version and effective text on each run. This establishes dispatch and a proposed target for inspection. It cannot prove the instruction caused the problem.

Create one private UTF-8 manifest for the selected observations. Give it mode `0600` and keep it outside version control. Use one tab-separated line per observation with the run ID, report SHA-256 and feedback ID. End it with a newline and keep it within 64 KiB. Omit instructions, comments, source, paths and feedback text. For example, from the Factory checkout, using the values you have reviewed and an unused filename:

```sh
project=/path/to/project
evidence="$project/.factory/reflect-input.tsv"
(
  umask 077
  set -C
  printf '%s\t%s\t%s\n' "$run_a" "$report_a" "$note_a" "$run_b" "$report_b" "$note_b" > "$evidence"
)
set -- reflect --project "$project" --role reviewer --skill ponytail \
  --case review-a --evidence "$evidence"
./target/release/factory preview "$@"
```

This example needs two reviewed Rust observations for the reviewer linked to `review-a`. No client starts and no file is created by the preview. Check the target against `factory skills list`, `old_sha256`, the reason, the regression example and the single `addition`. The new text is the effective instruction, one newline and the addition, without a final newline. The catalogue version stays fixed. The proposed digest identifies the revised bytes. The proposal hash binds the target, reason, case, exact change and evidence digest. The evidence digest covers sorted, distinct lines with LF endings. Reordering or duplicating a row cannot revive a withdrawn proposal.

### Compare without activation

Use [matched trials for one skill](#compare-one-built-in-skill) from two separately reviewed builds. Keep the current build and role defaults fixed for inspection. The second experimental build must contain exactly the proposed effective instruction under the same catalogue format version. No Reflect command loads a new instruction for dispatch. Each trial has its own authorisation and resource limits.

```sh
./target/release/factory preview "$@" --left current.tsv --right proposed.tsv
```

The existing comparison checks the same worker, verified model, role, environment, case versions, repetitions and other inputs. Both sets must cover the proposed regression example. Include an independent check where possible. Inspect case results and process violations even when the command succeeds. Success means the evidence matches. A simulated gain cannot establish improvement in normal use. Missing, stale, swapped or unrelated evidence gives an inconclusive result. Keep the comparison and proposal for separate human review. Nothing is activated or published.

### Ask three reviewers only with separate consent

In the same shell, preview the optional review. Set the two permission lists independently. The default team uses Claude on Anthropic for all three sessions. This gives independent inputs, without claiming different models. Confirm the named recipient for the proposal before sharing it.

```sh
set -- "$@" --max-calls 3 --slots 1 --allow claude@Anthropic \
  --limit claude@Anthropic --share-proposal claude@Anthropic
./target/release/factory preview "$@"
```

Only `factory select --approve "$selection_sha256" "$@"` with that review selection can start clients. The local proposal digest alone cannot. Each session gets the public addition, role, version, instruction digests, reason with counts, regression case description and its own question. It receives neither raw notes, conversation history, task references, project source nor prior findings. Review the displayed fields before consenting. The three checks cover scope, regression evidence and privacy. They run in separate temporary directories in sequence. Use trusted executable clients. Each can consume quota and has the usual 180-second timeout. Cost is unknown.

A refusal, invalid note, cancellation or loss of eligibility stops pending calls. Inspect the private `.factory/reflect-<selection_sha256>.tsv` in the project for each started call and final coverage. Only complete coverage produces three findings in the corresponding `.txt`. Verify its `summary_sha256` and read each note as untrusted advice. Keep the reservation to prevent reuse.

To decline a proposal, leave it unselected. To withdraw it, create `.factory/reflect-<proposal_sha256>.withdrawn` in the project and keep it in place. The marker blocks subsequent previews, comparisons and pending reviews for that exact proposal. To cancel only a review, create the corresponding `.factory/reflect-<selection_sha256>.cancel`. An already running client may finish. Prior records and active instructions remain unchanged. As elsewhere, local hashes check consistency in a trusted project. They cannot authenticate the author of a replaced set of records.

Run `cargo test --frozen --test replay reflect_` for the disposable workflows. These use only simulated clients.

## Qualify one reviewed regression case

Use a trusted macOS checkout with the same prerequisites as [offline replay](#replay-one-case-offline). A link or accepted draft only authorises inspection. Execution requires its own approval. The tests and references run as code in isolated copies. Review the exact files first, including imports and assertions, and use only synthetic data. The local hashes detect changes but cannot authenticate a person or protect against someone who can replace all the records.

Use the `review_factory_feedback` helper [above](#review-an-observation) with the current feedback and report. From that checkout, choose one of the following.

- For the linked Rust case, inspect [the fixture](../src/bootstrap/team/replay/fixtures.rs) and [input](../tests/catalogue/inputs.rs). Set `case_name=qa-deadline`. At 2500 ms, the two-second reference must reject a successful startup. The faulty three-second version accepts it and fails the assertion on line 2. A ten-second stall would pass both tests.
- For the accepted `null` draft, set `case_name=null`. In the same private run directory, write the two files below next to `null.input` and `null.key`. Use a filename stem distinct from the shared case IDs. Each file must be regular UTF-8 text up to 4 KiB. Keep a single Node test with one `assert.` call on its own line ending in `);`. Confirm it tests the intended difference. Here a null name should become an empty string. The faulty reference returns the string `'null'` and fails line 5.

Write `null.test` with the regression probe.

```js
import test from 'node:test';
import assert from 'node:assert/strict';
import {name} from '../src/catalog.mjs';
test('null is blank', () => {
  assert.equal(name({name:null}), '');
});
```

Write `null.suite` with an independent control that must pass on both versions. This case uses the singular `name` export. The catalogue's plural `names` checks remain in their original cases.

```js
import test from 'node:test';
import assert from 'node:assert/strict';
import {name} from '../src/catalog.mjs';
test('keeps a valid name', () => {
  assert.equal(name({name:'A'}), 'A');
});
```

Preview the exact case, current check version, reference digests including controls, acceptance digest and assertion line. Compare them to the intended inputs. Only after a separate review, copy this preview's approval digest into the second command.

```sh
review_factory_feedback --qualify "$case_name"
review_factory_feedback --qualify "$case_name" --execute '<approval-sha256>'
```

The same approved test runs on both references. Rust must report a single assertion failure at the reviewed file and line. Node must report one TAP failure with `ERR_ASSERTION` and a matching first stack frame. The simulated QA worker receives only the reviewed input. The private key, feedback and check code stay out of its prompt. No provider is contacted.

Only `outcome=pass`, `reason=defect_detected` and the complete ordered process can produce `qualified=true`. A probe passing both versions misses the defect. Failure on the correct version, a failed control, an unrelated error, a missing runtime, build failure, timeout or incomplete evidence is inconclusive. A handled stop can pass the process check independently. A missing mandatory stage blocks qualification even with a passing outcome. Read the verdict fields even when the command exits successfully.

To look up a result without executing either reference again, supply the returned attempt ID.

```sh
review_factory_feedback --qualify "$case_name" --reuse '<attempt-id>'
```

The reader rechecks the current private decision, original report, feedback, approved inputs, checks and evidence under `target/replays/<attempt-id>/`. Correcting the feedback or removing its decision withdraws it from reuse. Preserve both records and exact files until no longer needed. Changed or missing evidence cannot establish qualification. This lookup is separate from the shared catalogue evaluators. Qualification leaves the original project and active suites unchanged. Adding a case to a suite still requires review.

Run the additional host checks from the checkout root after a release build, with a working Node executable on the trusted PATH.

```sh
CARGO_BIN_EXE_factory="$PWD/target/release/factory" rustc --edition 2024 --test -D warnings checks/qualify_host.rs -o target/qualify-host
./target/qualify-host qualify_
```

## Compare a change to QA guidance

Use this check for one project's QA stage. Choose a target case and a different, relevant case that the author did not see while drafting. The operator confirms this separation and the origin of the trials. The CLI cannot independently prove either declaration. The current supported pair is `qa-deadline` and `qa-order`, in either order. The latter uses the Node catalogue origin `docs/examples/catalog/tests/catalog.test.mjs`.

1. Link [two reviewed observations](#review-an-observation) from the same project to the two catalogue cases. [Qualify each case](#qualify-one-reviewed-regression-case) separately. Keep both attempt IDs. The examples below only reuse those results, checking the same report, observation, review, case, checks and successful process again. A new build that changes check inputs requires fresh qualification.
2. Record both versions in a new private file directly under that project's `.factory/`. Use mode 0600, UTF-8, exactly six LF-terminated lines and literal tabs between the five reference fields. Each reference gives the case, run ID, report SHA-256, feedback ID and qualification attempt ID. Replace all placeholders below. Keep the prior file and the original team unchanged.

```text
origin=simulated
withheld_when_drafting=true
current=Inspect the visible contract.
proposed=Check an observable boundary.
target=qa-deadline	<run-a>	<report-sha-a>	<feedback-id-a>	<qualification-a>
reserved=qa-order	<run-b>	<report-sha-b>	<feedback-id-b>	<qualification-b>
```

Use the exact current project instruction, or an empty `current=` for the default. Review both lines as material that may be sent to a provider. The new instruction must differ and be nonblank. The [team guidance limits](teams.md) apply to each instruction. The CLI blocks literal private observation values and answer-key fields. A person still needs to check for paraphrases, hints, secrets and relevance. Only the chosen instruction enters the normal QA prompt. The plan, feedback, answer key and test fixtures stay local.

From the Factory checkout, preview one attempt with a [specific model](#request-a-specific-model).

```sh
plan=/path/to/project/.factory/revision.tsv
FACTORY_USAGE=structured ./target/release/factory trial --case qa-deadline --version 1 --role qa --adapter claude --max-calls 1 --model claude-sonnet-4-6 --guidance "$plan" current
```

Inspect the worker, model, input, project, version, guidance and revision digests. The guidance digest covers the exact value after the equals sign without the LF. The revision digest covers the entire file. A private `guidance.tsv` snapshot beside the preview preserves both versions. Only after approving **this one invocation**, repeat the same command with `--attempt <id> --approve <approval_sha256>`. Each approval can start one client and may incur costs. Declaring `simulated` does **not** substitute a test double. Use an isolated PATH containing only trusted doubles for simulations. Declare `live` only for separately authorised and independently confirmed service trials.

Assign repetition numbers before testing. Collect at least two complete pairs per case, each pair using a new `current` and a new `proposed` attempt. This means at least eight separate previews and approvals. Keep the environment, worker, verified model, role, collaborators, scope and checks fixed. Save two [private manifests](#compare-matched-trials) with all attempts, including failures. Preserve the environment description, plan, manifests and attempt directories until the review ends. Compare without making any further calls.

```sh
./target/release/factory compare --guidance "$plan" --left current.tsv --right proposed.tsv
```

- The report identifies the two manifests and versions by digest and lists each repetition, reliability, time and available costs per case. Plain `compare --role` refuses guided records. Older unbound trials cannot prove the guidance. Unknown prices remain unavailable.
- A returned QA test earns credit only if its bytes after `ACCEPTANCE` and the first LF match the independently qualified test exactly. This includes the final LF. A different test remains inconclusive and is never executed. A confirmed model returning a malformed answer with the recorded invalid-response stop counts as a failure.
- A process violation or any paired regression gives `guidance=blocked`, even if totals tie or cost drops. A target gain requires a previously unsuccessful attempt to become verified, no unresolved pairs and verified proposed results on every reserved repetition. It can yield `guidance=improved` only for declared live evidence. A simulated gain gives `signal=target_gain` and `guidance=inconclusive`.
- Exit 0 means the comparison ran. Missing, stale, unpaired, conflicting or insufficient evidence yields an inconclusive verdict and exit 1. Invalid arguments exit 2. A verdict never grants approval. The command leaves the prior instructions in place and prints `activated=false`.

To reproduce the simulation only, run `./target/qualify-host guidance::` after the host build above. The test uses temporary projects and a fake client. It demonstrates a gain, a tied total with a new failure, a process violation and a test missing its final LF.

## Track a QA improvement

Start with [a recurring QA problem](teams.md#prioritise-recurring-problems) or a separately reviewed draft. Prepare the private plan, approved attempts and paired manifests [as above](#compare-a-change-to-qa-guidance). Run this command from the Factory checkout that holds the attempts.

```sh
./target/release/factory compare --guidance "$plan" --left current.tsv --right proposed.tsv --track
```

The command rechecks both versions, the verified model, matching environment, at least two pairs per case and the reserved case. It prints `proposed_sha256` for the exact proposed text. The ordinary comparison stays read-only. Adding `--track` allows one local write per revision. Neither command starts a trial, contacts a provider or activates an instruction.

| Tracking result | Meaning | Exit |
|---|---|---|
| `recorded` | First verified gain for this revision, with declared live origin. | 0 |
| `unchanged` | The exact same manifests still verify. This is a repeat check. | 0 |
| `retained` | A fresh proposed batch still improves on the current instructions and preserves each previously verified success. | 0 |
| `regression` | The comparison is blocked or a previously successful proposal now fails a matched repetition. | 1 |
| `inconclusive` | Missing, incompatible or stale evidence, simulated origin, no proven gain or a storage error. | 1 |

Keep the owner-only file `.factory/improvement-<revision_sha256>.tsv` and the referenced attempts private. The file holds a checksum and the two original manifests. Each check validates the checksum and re-evaluates the underlying evidence. A copied, damaged or stale reference cannot confer approval. A checksum detects accidental changes. The operator remains responsible for the truth of the declared origin and environment.

To recheck, repeat the command with the same plan, worker, verified model, environment, case versions and repetition numbers. Keep the current side fixed if desired. Every proposed attempt must be new and start after the last original proposed attempt, using the recorded Unix seconds. A missing date, a tie with that last second or partial reuse cannot prove retention. A detected loss takes precedence. For example, a proposal dropping from two successes to one still beats a current instruction with zero successes. The command reports `guidance=improved` for that pair of manifests and `tracking=regression` against the saved reference. Use the tracking result and exit code for this check.

The first reference stays in place. Once it exists, the approval command below also checks it and refuses a regressing or unverifiable batch. This check neither withdraws a past approval nor changes ongoing work. For later project outcomes use [the local follow-up](teams.md#follow-up-after-a-reviewed-qa-change). To exercise the full loop without a provider, run `./target/qualify-host guidance::tracking_preserves_the_first_gain_and_blocks_a_later_loss` after the host build above. That test uses temporary data and a client double, including when it exercises the declared-live branch.

## Approve optional QA guidance

A comparison never switches the team. To make one reviewed revision available, run the following command at the Factory root, using the same project plan, paired manifests and saved trials as above.

```sh
factory guidance --plan "$plan" --left current.tsv --right proposed.tsv
```

Only `guidance=improved` can produce a review. The command repeats the comparison locally, displays the exact current and proposed instructions, the two cases, the reason, the model and the hashes of the project, worker, revision and manifests. Inspect `replaces` for the currently approved version of this task. A dash means none. Keep the output private. A missing, conflicting, stale, simulated or unverified comparison gives `guidance=unavailable` and exit 1.

After human review, repeat that command with **one** choice.

- `--approve "$review_sha256"` makes this version available for explicit selection and prints a fresh `approval_sha256`. It supersedes any approval shown by `replaces`.
- `--decline "$review_sha256"` declines the proposal and clears the approval shown by `replaces`. Omit the decision entirely to keep the current approval available.
- To withdraw an existing approval without its evidence files, use `factory guidance --project "$project" --withdraw "$approval_sha256"`. To restore a previous version, review and approve its original files again. Prior selection hashes stay invalid.

### Select the instruction for one stage

Follow the [stage preview](preview.md) with an approved plan for the matching task. The guidance plan above and the task plan below are separate files. The operator confirms the meaning of the task. The Factory also requires the same project, QA worker `qa-01`, client identity, pinned model and exact prior note. The plan must select only `src/doctor/tools.rs` for Rust `qa-deadline` or `src/catalog.mjs` for Node `qa-order`. The reserved case cannot substitute for the target. For example, with `qa qa-01 claude | Inspect the visible contract.` in a valid team, use the same explicit model and client configuration as the trials.

```sh
FACTORY_USAGE=structured factory preview qa --lang en --baseline full --max-calls 1 \
  --allow claude@Anthropic --limit claude@Anthropic --model qa=claude-sonnet-4-6 \
  --issue-file "$issue_file" \
  --guidance qa-deadline "$approval_sha256" "$plan" current.tsv proposed.tsv -- \
  --project "$project" --team "$team" --plan "$task_id" --approve "$task_plan_sha256"
```

Inspect the exact change. To authorise **one** invocation, replace `preview` with `select --approve "$selection_sha256"` and keep all other arguments and settings. This can incur costs. Evidence and limits are checked again. The worker receives only the approved note in the normal QA prompt. The generated test still requires review. Omitting `--guidance` leaves the configured team unchanged. A rejected request stops before a client call and never switches versions.

The private project journal `.factory/guidance-<target>.tsv` links decisions and confirmed uses by SHA-256. A confirmed model response counts as a use even if the subsequent QA step fails. A missing receipt gives no evidence of use. Withdrawal preserves past receipts. Keep the original plans, private records and manifests. Integrity checks detect edited or reordered rows, but a person able to replace the entire local history can restore an older copy. The trial origin is an operator declaration. Confirm provider provenance independently.

Run `cargo test --frozen guidance` and the host simulation above to check the decision rules and refusals offline. The positive decision tests use controlled inputs and a counting double. They never promote a simulated comparison.
