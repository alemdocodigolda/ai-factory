# V0.7 · Supervised engineering team

The old pilot recognizes two phrases and one manifest. The new path must take an arbitrary small feature request, an operator-selected team, explicit editable source files and a local acceptance test. One workflow must return evidence for both this repository and an unrelated project. The deliverable is a proposed change for human review.

| Criterion | Work and observable check |
|---|---|
| CA-01 | Configure one named engineer and one named reviewer from registered adapters. Swap bindings in a test. Reject missing, duplicate or unknown assignments before dispatch. Preserve the existing CLI pilot. |
| CA-02 | Accept a free-form goal with explicit existing source files. Test unauthorized paths, symlinks, invalid proposals and private input markers. Only selected sources and the goal may reach the engineer. Review only the goal and proposed change. |
| CA-03 | Reuse the local macOS sandbox to run the existing suite and a separate operator-owned acceptance test. Require a real failing case before generation, then passing checks. Stop on empty or partial results, drift, provider errors or rejection. Replay a satisfied request with zero provider calls. |
| CA-04 | Demonstrate a new behavior on the Rust CLI and a separate JavaScript project with the same workflow. Inspect both patches, reports and unchanged originals. Keep application and publication of proposals under human control. |
| CA-05 | Check formatting, tests, lint, release build, coverage, complexity, duplication and mutations. Inspect the staged changes and verify the remote branch commit. |

Scope includes CLI routing, role configuration, scoped proposals, isolated checks, reports, tests and operator instructions. Use the existing Codex and Claude Code clients with their session defaults. The initial team uses Codex for engineering and Claude Code for review. Each run allows at most one call per role. No new dependencies, arbitrary shell commands, automatic retries, self-specific rules, governance edits or automatic integration. Support is limited to trusted, dependency-free projects with the layouts below. Remote sessions may consume quota. All provider output needs human review.

## Configure the team

Use a trusted, explicitly selected text file. [The sample](../teams/development.team) has exactly two rows in this order.

```text
engineer engineer-01 codex
reviewer reviewer-01 claude
```

Each row gives a role, a distinct worker name (ASCII letters, digits and hyphens) and a registered adapter ID. Swap the last column to exchange providers. Both roles can use the same adapter in separate calls. Use distinct providers when an independent service matters. See [the adapter contract](providers.md) for client restrictions, model selection through the installed client and how to add a provider. The file cannot specify a shell command or introduce a new adapter.

Use trusted executables on PATH. The provider clients use their own signed-in sessions and run in fresh temporary directories with the existing restricted arguments. Inspect the team file before each run. Each selected adapter may receive information through its external service. The engineer receives the goal and complete selected source files, including uncommitted changes. The reviewer receives the goal and a unified diff, which includes context lines. The independent acceptance test stays local. Keep secrets out of goals and selected files. The CLI does not classify sensitive data.

## Run the examples

Build with `cargo build --frozen --release` from the repository root. Check `./target/release/factory agents list` first. The examples below can each invoke both services. The same CLI runs against either project. The positions of the flags are significant. Team and test paths are relative to the caller's working directory. Each `--file` is relative to the project root.

```sh
./target/release/factory run --project . --team teams/development.team \
  --accept docs/examples/count.rs --file src/main.rs \
  "Add factory agents count with no extra arguments to print the number of registered adapters (bootstrap::agent_ids().count()) followed by a newline and return success. Document factory agents count in the usage string. Leave invalid forms rejected and all other behavior unchanged."

./target/release/factory run --project docs/examples/catalog --team teams/development.team \
  --accept docs/examples/count.test.mjs --file src/catalog.mjs \
  "Export countNames(items) alongside names. Return the number of distinct case-sensitive names after trimming whitespace and ignoring empty names. Items have string names. Preserve input and existing behavior."
```

For a new request, supply one standalone acceptance case in the same format as [the Rust example](examples/count.rs) or [the JavaScript example](examples/count.test.mjs). Write it so it can compile and run against the baseline. A missing Rust symbol at compile time is an invalid baseline. A failing assertion about CLI output is a usable failure. Review the failing assertion yourself to ensure it captures the intended behavior. To authorize several editable files, repeat `--file` before the goal.

## Project profiles

The acceptance test extension selects an existing profile. Use trusted, dependency-free projects with UTF-8 files, real `src/` and `tests/` directories and the following layouts. Files outside the snapshot are unavailable during checks.

| Test extension | Local snapshot | Isolated checks |
|---|---|---|
| `.rs` | `Cargo.toml`, `Cargo.lock`, all Rust files under `src/` and `tests/` | Homebrew Cargo build and test with `--frozen`. The separate case runs as the `factory_acceptance` integration test. Use a self-contained Cargo package with its own workspace when nested. |
| `.mjs` | `package.json`, all `.mjs` files under `src/` and `tests/` | Node on the trusted PATH, tested with 24.22.3. The built-in test runner uses TAP output and the `tests/**/*.test.mjs` pattern. The separate case runs as `tests/factory_acceptance.test.mjs`. |

Reserve the acceptance filename in each profile. The runner inserts the case only into a disposable test copy. It requires a nonempty existing suite, no failures or skipped cases and the same pass count on both versions. It checks exactly one acceptance test separately. File-only TAP subtests are rejected, so avoid naming an actual test like a test file path. Tests can pass for the wrong reason. Review their assertions and the change together.

The input goal can contain 1 to 2,000 UTF-8 bytes after trimming. Select existing files under `src/` only, up to 32 KiB of content in total. Use ASCII letters, digits, dot, underscore and hyphen in each path component. Hidden components, duplicate paths and links in captured sources are refused. Keep tests separate. A simple guard rejects editable sources containing the literal Rust markers `#[test]` or `#[cfg(test)]`. It cannot recognize every inline test or prove semantic preservation.

The engineer returns complete replacement files bounded by `FILE src/path` and `END FILE` lines. The response is limited to 64 KiB. Only a nonempty change within the selected set can reach validation. The model cannot select commands, change the test file or edit the original checkout. Build and test processes run under the macOS sandbox with a cleared environment, read-only snapshot, temporary build area and no network permission. Each check process has a 90-second limit. Each provider invocation has a 180-second limit. This profile depends on the macOS sandbox and installed toolchain. It is intended for trusted projects. It does not provide a VM, a resource quota or protection against a malicious local user.

## Decide on a result

A malformed invocation exits with 2. A failed preflight or run exits with 1. Once a run starts, inspect `report.txt` under the printed private directory. The report stores worker identities, profile, SHA-256 digests, attempted roles, test counts, acceptance results and elapsed time. It omits the goal and raw responses. The copies and diff can contain sensitive code. Keep `.factory/` out of version control in each project.

| State | Meaning and action |
|---|---|
| `already_satisfied` | The suite and acceptance case passed on the base. No provider was called. |
| `failed` | Inspect the last completed stage. A provider failure, invalid response, failed check, detected source drift or reviewer response other than `APPROVE` stops the run. There is no fallback. |
| `review_required` | The reviewer approved a tested proposal. Check `base/`, `candidate/`, `change.patch` and the report. Human acceptance is pending. |

Both successful states exit with 0. To replay a proposal, use its `candidate/` directory as `--project` while keeping the same team, acceptance test, file names and goal. Re-running on the unchanged original can consume quota again. To decline, leave the original alone. Before a separately authorized integration, verify the patch digest and current source, review the proposal and decide where to retain the regression test. The acceptance file remains outside the proposed patch.

## Observed V0.7 runs

Codex proposed changes and Claude Code approved both diffs. The CLI case preserved 48 tests. The generated command printed `2` and rejected an extra argument with exit code 2. The catalog case preserved one test and counted two distinct nonempty names after trimming. Both acceptance cases failed before generation and passed on the proposed versions. Replaying the candidates with neither provider on PATH returned `already_satisfied`. Neither proposal was applied. Future remote output may vary.
