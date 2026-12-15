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

## Per-invocation usage

The current team adapters receive text. Neither exposes a reliable model ID, token counts or monetary charge to the factory. The [private usage record](teams.md#inspect-provider-usage) marks these fields unavailable for every live attempt. Text resembling a usage event remains part of the proposal. There is no account lookup, price calculation, extra request or fallback.

| Client | Configured output | Separate usage fields exercised with synthetic fixtures only |
|---|---|---|
| [Codex](https://developers.openai.com/codex/noninteractive/) | `exec` writes the final message to stdout | The documented JSONL `turn.completed` event has `usage.input_tokens`, `output_tokens` and `cached_input_tokens`. Cache reads are already included in input. Cache creation is unavailable. |
| [Claude Code](https://code.claude.com/docs/en/headless) | `--print --output-format text` returns the answer | A JSON result can include `usage.input_tokens`, `output_tokens`, `cache_read_input_tokens` and `cache_creation_input_tokens`. Input excludes both cache counts. [Anthropic describes reported costs as local estimates](https://code.claude.com/docs/en/agent-sdk/cost-tracking), so the factory excludes them. |

The fixtures supply individual fields from one invocation separately from the answer. They test preservation of known counts even on failure. They do not enable or test a live JSON or JSONL transport. Enabling either requires a separate protocol decision and verification of per-call scope. Never attribute a session or account total to a worker.

Run `cargo test --frozen usage` to check the fixtures and the text-only planning and QA flow locally.

## Extending the registry

For a compatible text CLI, add one `Adapter` to [the registry](../src/bootstrap/registry.rs). Review flags against the installed version, constrain tools, and add tests for actual argument boundaries, no fallback and provider identity. A different transport or response encoding requires additional reviewed code. No repository-supplied executable definitions are loaded at runtime.

[Task selection](../src/bootstrap/task.rs) owns the allowed goals and delegates prompt construction and candidate generation. The [version task](../src/bootstrap/change.rs) receives the goal and CLI entry point. The [registration task](../src/bootstrap/registration.rs) receives only the objective and verified option groups. It adds Claude to the original Codex-only catalogue. It cannot register arbitrary providers. On the delivered catalogue it returns `already_satisfied`. Neither task reads or maintains AGENTS.md. Make sure a goal and any source sent to a provider contain no sensitive information.

## Verification

The first registration response failed the option policy before a candidate was created. With explicit allowed groups, Codex selected the order and optional arguments. The factory rendered the adapter, documentation and an independent test and verified the change on an isolated copy. The reviewed patch was then integrated into V0.6.

Both real providers subsequently received the same version task on the same input snapshot. Each candidate passed 36 tests against a 35-test baseline. The patches were byte-identical. An independent run confirmed that the added test fails on the original, the candidate prints the compiled package version and extra arguments are rejected. The version proposals are local review artifacts and are not installed by this commit.
