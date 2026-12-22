# Self-improvement pilot · V0.5

The owner authorized local work through V0.5 without GitHub issues. This contract covers one end-to-end change to the factory itself. Codex with GPT-6 is the recommended engineering agent. The installed Codex CLI uses the owner's existing session. No commits, publication, automatic application, additional providers or unrelated tasks are authorized.

## Goal and boundaries

Run the trusted factory against its own Rust source and request the missing `factory version` command. The source checkout has no initial commit. Preserve all local edits. Use a digest of the selected files as the revision. The factory may send only the goal and CLI entry point as project context to Codex. The factory owns the acceptance test, file selection, build and approval boundary. Use at most two provider attempts for this pilot. Stop on success, permission failure or exhausted budget. A reviewable candidate is the endpoint. Human approval and application are separate steps.

| Stage | Acceptance criterion | Required evidence |
|---|---|---|
| V0.2 · agent | CA-01 Select Codex explicitly, refuse unknown agents and avoid automatic fallback | Check provider discovery, invocation mode and refusal tests |
| V0.3 · task | CA-02 Identify this Rust project, preserve uncommitted inputs, reject unsafe paths and run fixed checks under macOS process isolation | Compare source digests, test symlink refusal, sandbox denial and timeout |
| V0.4 · review | CA-03 Require a passing nonempty baseline suite, a failing version check, then a passing candidate with the same suite plus a regression test | Compare real exits and counts. Reject failed, empty or skipped checks |
| V0.5 · self-improvement | CA-04 Obtain actual code from Codex, show the candidate prints the package version, retain a reviewable diff with documentation and evidence, leave the original unchanged | Inspect the run and replay against the candidate without a second request |

The pilot targets the trusted, dependency-free AI Factory checkout on macOS with Homebrew Rust. It is not a general service for untrusted repositories. A copy protects the checkout, while sandbox policy restricts generated code. No unattended authorization or deployment is part of this milestone.

## What is implemented

This is a fixed acceptance experiment. A goal up to 500 bytes containing `factory version` selects the version task. Additional instructions cannot change the approved task or grant more access. The factory supplies the expected command syntax and output contract. Codex generates the body of the Rust command branch. The factory accepts one restricted branch up to 512 bytes, inserts it next to the existing doctor dispatcher, and adds the regression test, usage and README text. Invalid proposals stop before compilation. The identifier filter reduces the allowed vocabulary. It is not a Rust parser or an isolation boundary.

Discovery requires a trusted PATH. The adapter uses the installed [Codex non-interactive CLI](https://developers.openai.com/codex/noninteractive/) in an empty temporary working directory with a read-only policy, disabled shell tools, web search disabled, no user configuration and an ephemeral session. The source and goal travel on stdin. The external service may still receive standard client metadata. Source and goals must be safe to transmit. There is no implicit provider switch. A run stops after one attempt, including on malformed output. The two-attempt authorization applies to the supervised experiment, not a persistent spending limit.

The build runs under the macOS sandbox with an empty inherited environment, explicit Homebrew toolchain path and a private writable build directory. Source files are read-only. No network access is granted to the build. System libraries, toolchain files, system metadata and Mach lookups are allowed. The profile depends on the macOS sandbox utility and is not portable. The pilot assumes trusted local users and a trusted source tree. Concurrent adversarial mutation, malicious compilers, resource exhaustion and unrelated repositories are outside its safety claims.

The build gets 90 seconds, the existing test suite gets 300, the version probe gets five and the provider gets 180. Tool failure, denied process isolation, unexpected output or missing tests stop the run. The report records completed stages and total elapsed time. Standard error from subprocesses is suppressed. A failed stage may therefore require separate diagnosis. The baseline lists selected Rust sources and tests, Cargo.toml, Cargo.lock and README.md. Other documents and Git metadata are deliberately omitted. The copies are review inputs, not complete release packages.

## Evidence and review

The local run directory contains the baseline, optional candidate and a status report. Only a successful change produces a patch for review. Each source digest is SHA-256 over sorted relative paths and file contents, each preceded by its byte count as a little-endian 64-bit integer on the reference Mac. The patch digest covers its raw bytes. These checks detect changes and do not authenticate the reviewer. Reject any discrepancy, including changes made after validation.

Check the patch from the original directory with `git apply --check <path-to-change.patch>` and compare `shasum -a 256 <path-to-change.patch>` with the report. Inspect each changed line. No command in this milestone accepts, commits or publishes a candidate. A human must decide separately whether to apply a specific reviewed patch.

## Local pilot results · 2026-12-13

The factory invoked the Codex adapter once for the real proposal. The baseline passed 26 tests and returned status 2 for the requested command. The new regression test independently failed against that baseline. The candidate passed 27 tests, printed `factory 0.5.0` and rejected an extra argument with status 2. Formatting, Clippy and release builds passed on both versions. The patch affected only src/main.rs, tests/version.rs and README.md. Its SHA-256 was `235c8421559a28dac0bd88fec87458a96412b82e0a62838018abad84bb8592ae`. The real run recorded 10.708 seconds. Replaying the candidate without a provider returned `already_satisfied`. The original inputs remained byte-identical.

Local quality checks covered the bootstrap implementation. Crapper reported 54 functions including test helpers, maximum CRAP 9.0533. Dryer found no candidates at 0.8. The initial final mutation run killed 82 of 85 sites, with two survivors and one uncovered site. An additional isolated run supplied the missing coverage and killed the mutation of the Cargo test exit check. The two remaining changes compare the exact timeout boundary differently and substitute another invalid input inside a negative test.

To repeat the supplementary failure check, copy the baseline to a fresh directory, add only the candidate's tests/version.rs, and invoke the trusted runner against that copy with Codex absent from PATH. Expect a failed suite before provider selection. Repeat with the matching candidate entry point and expect the already-satisfied state. For a provider failure, use an unchanged baseline with Codex absent.

The patch remains a local review artifact. Its digest identifies this proposal only. No human acceptance, automatic application or production readiness is implied.
