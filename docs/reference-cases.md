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

This step sends nothing. Inspect `target/replays/<attempt>/preview.txt`, the selected [case](../tests/catalogue/inputs.rs) and [role](../src/bootstrap/roles.rs). The permitted input comprises the role instructions, the goal and one named synthetic file. A reviewer receives the proposed file. The answer key, tests, alternative proposals and project files stay local. The preview identifies the provider and adapter with hashes of the exact input, case, fixtures, baseline, checks and worker configuration. The worker hash covers the effective arguments, resolved client path and file identity. Plain text is the default. To use [structured usage](providers.md#per-invocation-usage), set `FACTORY_USAGE=structured` for both preview and confirmation. A change of protocol invalidates the approval before dispatch. Recheck the installed client's account, destination and settings separately. The factory cannot attest those external settings or the model.

**A live experiment requires separate permission.** One invocation of a CLI can use quota, incur costs or make multiple internal service requests. This budget limits only CLI invocations. Do not confirm when a price, service request count, model or endpoint guarantee is required. The command rejects extra limits, other budgets and both control cases.

Only after independent approval, repeat the same arguments with the printed attempt and SHA-256 replacing the two placeholders. The following command can contact the provider.

```sh
./target/release/factory trial --case review-a --version 1 --role reviewer --adapter codex --max-calls 1 --attempt <attempt> --approve <approval_sha256>
```

The factory reconstructs the preview and compares every byte and the supplied approval hash. Exclusive creation of `attempt.txt` consumes the approval before checks or dispatch. A concurrent confirmation cannot reuse it. A failure, timeout, interruption or refusal requires a fresh preview and separate approval. Keep the private attempt directory intact. The local records protect against accidental reuse in a trusted checkout. They cannot protect against someone who controls the files and executable.

| Role | Behaviour after approval |
|---|---|
| Engineer | The ordinary isolated base and candidate checks run. Only the engineer can invoke the selected client. The reviewer stays simulated even if both use the same adapter name. The candidate and patch are discarded. |
| QA | Only the QA parser runs on the answer. A valid test yields its SHA-256 and `result=review_required`. The test is discarded without execution. A generated test needs independent review of its exact bytes before any execution in another workflow. |
| Reviewer | Only `APPROVE` and `REQUEST_CHANGES` produce a review decision. A refusal is an observed decision. Any other reply fails the trial. |

Read `attempt.txt` and `stages-v1.tsv` beside the preview. The directory uses mode 0700 and files use 0600. A preview alone is no result. `mode=offline` identifies the fixed simulations. In `mode=trial`, `origin=adapter` identifies the selected role's CLI path, including a test double. This does not establish a service request, a model or a charge. Only the selected adapter attempt contributes a [usage row](teams.md#inspect-provider-usage) in `usage-<attempt>.tsv`, including a failed call. Text clients mark all measurements unavailable. Other dispatches are simulated and do not enter provider totals. `client_status` records a return, timeout, unavailable executable or failure. A returned answer can still fail validation. A missing final state means incomplete evidence. No trial retries, switches clients, publishes a patch or grants delivery approval.

Run `cargo test --frozen trial` for local consent and refusal checks. The host command above also validates Rust and Node candidates, including known failures. Tests use counting doubles with a private PATH and no real clients.

## Check the process of one attempt

Use the attempt directory name printed by `factory replay`. This read-only command verifies the local attempt, expected case, configuration, baseline, test and stage digest. It does not start a client, retry a failed step, execute code from a record or change a decision.

```sh
./target/release/factory evaluate process --attempt factory.Example123
```

- `process=pass` means a recorded sequence followed the case rules. A valid refusal, a correctly handled failure or an unavailable prerequisite before dispatch can pass the process check. Check the separate outcome before assigning worker credit.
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
