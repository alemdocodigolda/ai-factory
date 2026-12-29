# V0.6 · Interchangeable CLI agents

The registry separates provider selection from the work being requested. V0.6 supports a single explicitly selected CLI per run on a trusted macOS checkout. The factory can propose changes to its own registry and validate command behavior. General project editing, plugin loading, automatic fallback and approval remain out of scope.

| Criterion | Work and acceptance evidence |
|---|---|
| CA-01 | List runnable adapters by agent and provider without invoking them. Select one explicitly. Test missing executables, invalid selectors, failures and absence of fallback. |
| CA-02 | Add a bounded registration task. Ask Codex through the factory to propose Claude Code arguments. Reject additional capabilities, conflicting options and invalid output. Check the original snapshot, review the candidate and rerun after registration with the provider unavailable. |
| CA-03 | Use both providers on the same version task. Compare agent identity in reports, isolated tests, exact command output and unchanged source. Keep the candidate separate. |
| CA-04 | Run formatting, tests, Clippy, release build, coverage and quality checks. Inspect the staged diff and verify the pushed public branch by commit. |

The manual prerequisite is the registry and a second task contract. The original factory only accepts a match arm for one command. A provider may propose argument data within a reviewed capability policy. It cannot provide shell commands, paths or executable adapter source.

## Provider contract

| Agent ID | Provider | Tested client | Invocation policy |
|---|---|---|---|
| `codex` | OpenAI | 0.177.3 | [Non-interactive execution](https://developers.openai.com/codex/noninteractive/) in read-only, ephemeral mode with user configuration, shell tools and web search disabled |
| `claude` | Anthropic | 2.1.332 | [Print mode](https://code.claude.com/docs/en/cli-reference) with an empty tool list, safe and restricted modes, strict MCP configuration and no session persistence |

The CLI name is the executable name. The adapter definition provides its provider label and a fixed argument vector. `agents list` shows presence on PATH, not account validity or quota. Sessions use the operator's installed CLI and credentials. Use only a trusted PATH and trusted provider installations. Administrative settings may still apply. The model service is external. No provider is contacted by discovery, automated unit tests or an already satisfied task.

Each adapter receives the same task-specific prompt on stdin in an empty working directory. The factory accepts plain output and strips a single Rust code fence when present. A missing executable, timeout, nonzero exit or invalid proposal terminates the task without switching providers. The report stores the agent ID and provider, the task type, source digests and evaluation results. The attempt counter records an attempted dispatch, including an unavailable executable. Each invocation has its own report.

On macOS, each client also starts inside a system sandbox. It can use the network and a private folder that is removed after the call, but cannot read or change anything else in `/Users` or `/Volumes`, including your projects and its own past sessions. This limit does not depend on the client's options. Other folders, such as `/Applications`, `/opt` and the temporary directory, stay readable. Custom state folders are not supported.

- **Codex** keeps its state in the private folder and can read its own packages in `~/.codex/packages`. Factory lends it a copy of `~/.codex/auth.json` for the call and saves a complete renewal back, unless the original changed in the meantime. Codex itself never opens the original. Stopping Factory by force during a renewal can lose it and require `codex login`.
- **Claude Code** can read its own state and the login keychain, where it keeps its sign-in, but cannot change either. It cannot renew an expired sign-in there. If a call fails for that reason, sign in outside Factory with `claude auth login`. For unattended use, a token from [`claude setup-token`](https://code.claude.com/docs/en/authentication#generate-a-long-lived-token) in `CLAUDE_CODE_OAUTH_TOKEN` avoids the renewal.

## Per-invocation usage

Team planning, QA and execution default to plain text. For an already authorised invocation, set `FACTORY_USAGE=structured` on that command only. Leave it unset or use `FACTORY_USAGE=text` for the original arguments. Other values stop the adapter. The single-agent pilot remains text-only. Changing the output protocol never authorises a request.

| Client | Text | Structured mode | Unavailable or ambiguous |
|---|---|---|---|
| [Codex](https://developers.openai.com/codex/noninteractive/) | `exec` returns the answer | Add `--json` before the stdin marker. Read the last completed agent message and one final `turn.completed` event. Record `usage.input_tokens`, `output_tokens` and `cached_input_tokens`. Cache reads are included in input. | Model, cache creation, cost and currency. Multiple turns or conflicting terminal events are rejected. |
| [Claude Code](https://code.claude.com/docs/en/headless) | `--print --output-format text` returns the answer | Change only the output format to `json`. Read one successful result and record `usage.input_tokens`, `output_tokens`, `cache_read_input_tokens` and `cache_creation_input_tokens`. Both cache counts are separate from input. | Multiple or unrecognised model names. [Reported costs are client estimates](https://code.claude.com/docs/en/agent-sdk/cost-tracking), so cost and currency remain unavailable even when the estimate is zero. |

Use [the private usage record](teams.md#inspect-provider-usage) to match the attempt and role. A reported Claude model must be the sole key of the result's `modelUsage` map with an object value. The accepted [ID forms](https://platform.claude.com/docs/en/models/overview) have a known family, one digit each for major and minor, and an optional eight-digit date. A reported name alone cannot establish that the operator requested or confirmed that model. Text inside an answer is never a source of metrics.

These invocations start fresh and do not resume sessions. No account lookup, price calculation, extra request or automatic fallback occurs. A failed process can still return usage. Claude error results indicating a possible session crash or budget overrun omit the unreliable token counts. A missing result, broken JSON or incomplete capture cannot supply metrics. Invalid or repeated measurement fields stay unavailable independently.

Structured mode uses the existing macOS `/usr/bin/python3` with `-I -S -B` and the standard JSON library. The fixed decoder receives up to 2 MiB of UTF-8 output on stdin in a cleared environment. A missing interpreter, oversized output or decoder failure stops the request without replaying it. Only the answer reaches the ordinary proposal checks. The protocol is tested with synthetic clients. The versions in the table above describe the original text invocations. Verify compatibility before authorising structured use on another installation.

Run `cargo test --frozen usage` to exercise local fixtures, malformed records, explicit zero counts, approval checks, private metrics and client failures without a provider session.

The [host check](../checks/usage.rs) compares two complete Node runs with simulated clients, including the candidate patch, review decision, dispatch count and recorded units. Use a trusted Node runtime on PATH from the repository root. Each run starts its own sandbox, so the test runs outside the isolated Rust suite.

```sh
cargo build --frozen --release
CARGO_BIN_EXE_factory="$PWD/target/release/factory" rustc --edition 2024 --test -D warnings checks/usage.rs -o target/usage-host
./target/usage-host --exact same_engineering_proposal_and_review_with_both_transports
```

## Model-specific trials

Only [supervised trials](reference-cases.md#preview-a-supervised-trial) accept `--model <id>`. Omitting it preserves the original client arguments and approval format. An unrequested model in usage data alone never establishes a verified choice.

| Adapter | Can request a model | Can confirm the choice in this protocol |
|---|---|---|
| Codex | [The CLI accepts `--model`](https://developers.openai.com/codex/cli/reference/) | The [0.177.3 JSONL event definitions](https://github.com/openai/codex/blob/rust-v0.177.3/codex-rs/exec/src/exec_events.rs#L38-L64) lack a reported model ID. The factory refuses explicit selection before dispatch. |
| Claude Code | [Print mode accepts a full ID](https://code.claude.com/docs/en/cli-reference) | Structured mode checks the sole model key in the fresh invocation's [`modelUsage`](https://code.claude.com/docs/en/agent-sdk/cost-tracking). Text mode cannot verify it. |

The supported [pinned Claude IDs](https://platform.claude.com/docs/en/about-claude/models/model-ids-and-versions) are `claude-sonnet-4-6`, `claude-opus-4-6` and `claude-haiku-4-5-20251001`. Version 4.6 uses fixed IDs without dates. Haiku 4.5 needs its date. Aliases such as `sonnet` and `claude-haiku-4-5`, other IDs, suffixes and arbitrary options are rejected. The factory inserts exactly `--model` and the selected ID after `--output-format json`, preserving `--permission-mode dontAsk --tools ""`, the other restrictions and the original stdin bytes.

The check establishes what a trusted CLI reports. An installation or account might lack access to a model. [Client settings](https://code.claude.com/docs/en/model-config#fallback-model-chains) can affect actual routing. The factory requests no fallback, makes at most one CLI invocation and rejects an unconfirmed response before using its contents. It cannot guarantee the client's internal request count, cost or remote routing. Local tests use doubles only.

## Extending the registry

For a compatible text CLI, add one `Adapter` to [the registry](../src/bootstrap/registry.rs). Review flags against the installed version, constrain tools, and add tests for actual argument boundaries, no fallback and provider identity. A different transport or response encoding requires additional reviewed code. No repository-supplied executable definitions are loaded at runtime.

[Task selection](../src/bootstrap/task.rs) owns the allowed goals and delegates prompt construction and candidate generation. The [version task](../src/bootstrap/change.rs) receives the goal and CLI entry point. The [registration task](../src/bootstrap/registration.rs) receives only the objective and verified option groups. It adds Claude to the original Codex-only catalogue. It cannot register arbitrary providers. On the delivered catalogue it returns `already_satisfied`. Neither task reads or maintains AGENTS.md. Make sure a goal and any source sent to a provider contain no sensitive information.

## Verification

The first registration response failed the option policy before a candidate was created. With explicit allowed groups, Codex selected the order and optional arguments. The factory rendered the adapter, documentation and an independent test and verified the change on an isolated copy. The reviewed patch was then integrated into V0.6.

Both real providers subsequently received the same version task on the same input snapshot. Each candidate passed 36 tests against a 35-test baseline. The patches were byte-identical. An independent run confirmed that the added test fails on the original, the candidate prints the compiled package version and extra arguments are rejected. The version proposals are local review artifacts and are not installed by this commit.
