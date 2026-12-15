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
