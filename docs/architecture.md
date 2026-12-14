# AI Factory · proposed architecture

AI Factory takes a business goal and returns a reviewable change, test evidence, documentation and any unmet criteria. Its own repository is the first consumer. The design is local-first. The [V0.5 pilot](bootstrap.md) and [V0.6 adapters](providers.md) implement a restricted instance of this workflow. The [team coordinator](teams.md) handles scoped changes in two project profiles. V0.8 embeds seven selectable roles in the executable. V0.9 adds [GitHub issue intake](teams.md#start-from-a-github-issue) and [approved draft delivery](teams.md#deliver-an-approved-issue-run). Capabilities beyond those contracts are proposals.

V1.0 separates [planning](teams.md#plan-an-issue), [QA generation and execution](teams.md#review-a-plan-and-test). The operator approves the plan before QA receives sources and approves the plan and test together before execution. Both planned and manual runs feed the same team coordinator.

The GitHub CLI reads issue metadata and creates a branch and draft PR. Git constructs the commit with a private index and pushes one explicit ref. The local report binds the approval to the inputs and tested patch. Neither provider adapters nor role output can initiate publication. Operators approve delivery outside the agent run and keep control of integration.

## One workflow across projects

1. A human identifies a project, goal, acceptance criteria, allowed paths and resource budget. Record the starting revision and protect existing edits.
2. A local model proposes a plan and a candidate change. Treat repository text and model output as untrusted input. Neither can grant permission.
3. A deterministic runner validates the proposed paths and actions against the approved scope. Reject path escapes, changes to governance and unknown operations. Require approval before running project code. A separate checkout protects files but cannot isolate a process from the host. Require an effective execution boundary before running untrusted code.
4. Run the approved checks against the baseline and the candidate in disposable environments. Record missing tools, timeouts, skipped tests and zero collected tests as incomplete evidence. Never allow a candidate to weaken its own acceptance checks.
5. Present the diff, documentation, results, unresolved risks and rollback steps. A reviewer can reject, request changes or approve the exact revision and diff. Changes invalidate approval. Commit, push, publication and merge remain separate decisions.

The core owns state, permissions, budgets and evidence. A project profile describes its language, toolchain, setup, build, tests and definition of success. Keep exact commands and their arguments reviewable. Do not execute discovered scripts automatically. A provider translates the planning request for a selected model. A missing local provider stops planning without an automatic cloud fallback.

The first portability check uses the Rust factory CLI and a JavaScript library with the same goal and evidence format. A mobile project may need a simulator and a firmware project may need a physical device. Report those checks as blocked when the resource is missing. Passing two examples cannot establish universal compatibility.

## Improving the factory with its own workflow

The [Uber research](research/references.md#uber-engineering) suggests a small starting point.

| Practice | First local application | Evidence |
|---|---|---|
| Managed agents and Code Mode | Let the model select a task. Run repeatable checks in approved code | Compare planned actions to executed checks |
| Context graph | Link goal, revision, changed paths, test results and review by run ID | Trace a failed check back to its input without a graph database |
| AIFX and skills | Keep reusable instructions separate from project policy | Loading a skill cannot add permissions |
| Papercuts and Fawkes | Turn repeated friction or rejected patches into a reviewed regression case | Replay the case against both versions |
| Self-healing | Propose at most one retry for an approved recoverable failure in the pilot | Stop on a repeated failure, denial or exhausted budget |
| Gateway and security | Enforce scope before each action, including actions against AI Factory | A request to change the approval rule is denied |
| Evaluation and observability | Measure outcome and execution path separately | Report checks passed, attempts, duration, approvals and failures without raw prompts or secrets |

### First proposed experiment

A user reports that an installed inference executable is being treated as a ready model. Start with a fixture where the executable exists and the local service is unavailable. If the baseline already distinguishes these states, record the passing evidence and skip the change. Otherwise require a failing test, propose a small correction and rerun both the new case and the existing suite. Reject any candidate that hides failures. Retain the approved regression case for future runs. This is a hypothetical example.

For a new feature independent of that baseline, ask the factory to add an optional offline check for the project's test runner. Show the same absent-runner case in Portuguese and English. The candidate must leave the general machine diagnosis usable when the project runner is absent.

## Decisions still open

The first CLI uses Rust. V0.6 uses an explicitly selected Codex or Claude Code session and a local macOS build sandbox. A local generation provider and portable isolation remain open decisions. No network service, database, external telemetry, new dependency or public API is required for the initial research. Apache-2.0 remains a proposal.

## Multiple agents and providers

The current doctor discovers registered adapters and additional agent executables on PATH in one run. It combines the adapter registry with the discovery-only inventory in `src/doctor/tools.rs`. The Ollama model probe lives in `src/doctor/ollama.rs`. Neither selects an agent for a task. Discovery does not grant permission to invoke an agent.

The V0.8 team configuration separates the role (such as engineer or reviewer), the agent (a configured worker), and the provider (the runtime or service). Multiple agents can share a provider. The same role can use a different approved provider on another project.

The following policy and automation work remains open.

- The project defines which roles, capabilities, data destinations and costs are allowed. A task may require local inference or an independent reviewer.
- The coordinator selects an eligible agent. If no approved agent meets the constraints, stop and report the missing capability. Never silently send local context to a remote service.
- Each provider adapter maps a scoped request to its own protocol and returns a proposal, evidence or a failure. The pipeline owns file access, testing, approval and release decisions.
- An external agent can act as a CLI client under the same permissions as any other caller. Before relying on automated interpretation, specify a versioned machine-readable report and test it across languages.

Acceptance example for the future coordinator: run the same fixture with two interchangeable adapters. Swap the implementation agent while keeping the reviewer, checks and approval policy unchanged. Disable the local adapter and verify that a local-only task makes zero remote requests.
