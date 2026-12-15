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
