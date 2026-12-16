# AI Factory research register

All 26 requested URLs were checked on 2026-12-13. Dates and release identifiers are observations from the linked pages, not version pins. A live undated page does not establish current maintenance. Compatibility is documented or proposed, not tested here. The last column explains relevance to AI Factory.

## Uber Engineering

These are published accounts of Uber's systems. No license to distribute their implementations, articles or diagrams was identified. Use the ideas as design references only. The internal tools are not dependencies.

| Source | Availability and freshness | Verified practice | Local design implication |
|---|---|---|---|
| [Uber blog](https://www.uber.com/us/en/blog/) | Live, posts through Dec 10 | Lists engineering and AI articles alongside company news | Follow the article links for primary evidence |
| [Software Factory](https://www.uber.com/us/en/blog/efficient-software-factory/) | Live, Aug 27 | Managed agents handle recurring work including CI repair. A context graph connects engineering artifacts. The team measures resource use per task | Start with links from goal to files, checks and review. Bound retries and measure verified outcomes |
| [Agent skills](https://www.uber.com/us/en/blog/optimizing-ubers-agent-skills/) | Live, Nov 23 | AIFX distributes configuration and skills. Code Mode moves repeated steps into scripts. Fawkes uses review feedback as evaluation material | Keep execution deterministic. Turn recurring friction into test cases and compare both the result and the steps taken |
| [MCP Gateway](https://www.uber.com/gb/en/blog/designing-mcp-gateway/) | Live, Oct 1 | Central discovery, policy enforcement and observability across tools | Use a single local permission check before tool execution. Defer a network gateway |
| [Agent security](https://www.uber.com/us/en/blog/securing-ai-agents/) | Live, Nov 6 | Evaluates proposed actions against user intent and permission boundaries | Bind approvals to a specific change and invalidate them when it changes |

## Coding agents

| Source | Availability and freshness | Verified capability | License and commercial limits | Compatibility and relevance |
|---|---|---|---|---|
| [Factory AI](https://factory.ai/) | Redirects to [factory.com](https://factory.com/), ©2026 | Droid plans and verifies code changes | Proprietary [individual terms](https://factory.com/legal/terms-individual) restrict use to internal business purposes | Governance reference. Review potential brand overlap before distribution |
| [Factory documentation](https://docs.factory.com/) | Live, undated | Droid CLI, headless runs and TypeScript SDK | Service terms apply, no redistribution grant verified | macOS CLI, optional integration only |
| [Factory-AI/factory](https://github.com/Factory-AI/factory) | Live, ©2025–2026 | CLI setup, plugins and PR automation | All rights reserved per README | macOS and Linux examples, reference only |
| [OpenCode](https://opencode.ai/) | Live, ©2026 | Local models, skills and MCP | MIT for linked code, provider terms separate | Apple Silicon desktop, provider selection |
| [anomalyco/opencode](https://github.com/anomalyco/opencode) | Live, [v2.5.0](https://github.com/anomalyco/opencode/releases) | Planning and build agents | MIT | macOS ARM64, separate planning from execution |
| [OpenHands](https://github.com/All-Hands-AI/OpenHands) | Redirects to OpenHands/OpenHands, [v1.54.0](https://github.com/OpenHands/OpenHands/releases) | Self-hosted agent management | [MIT for inspected repository](https://github.com/OpenHands/OpenHands/blob/main/LICENSE), check other editions separately | Local, container and VM execution patterns |
| [Aider](https://github.com/Aider-AI/aider) | Live, [v0.86.0](https://github.com/Aider-AI/aider/releases) | Terminal edits with lint and test feedback | Apache-2.0 | Local model support, test feedback loop |
| [Cline](https://github.com/cline/cline) | Live, [v4.1.28](https://github.com/cline/cline/releases) | Plan and Act modes, approvals, MCP | Apache-2.0 for published code, check separate plugins | Ollama and LM Studio, approval workflow |
| [OpenAI Codex](https://github.com/openai/codex) | Live, [0.177.4](https://github.com/openai/codex/releases) | Terminal coding agent | Apache-2.0 CLI, service terms separate | Apple Silicon binary, distinguish local execution from local inference |
| [Claude Code](https://github.com/anthropics/claude-code) | Live, [v2.1.346](https://github.com/anthropics/claude-code/releases) | Terminal agent and plugins | [Proprietary terms](https://github.com/anthropics/claude-code/blob/main/LICENSE.md) | macOS CLI, no bundling assumed |

## Local inference

| Source | Availability and freshness | Verified capability | License and commercial limits | Compatibility and relevance |
|---|---|---|---|---|
| [Apple MLX](https://github.com/ml-explore/mlx) | Live, [v0.32.5](https://github.com/ml-explore/mlx/releases) | Shared-memory arrays and CPU/GPU execution | MIT | Apple Silicon compute framework |
| [MLX LM](https://github.com/ml-explore/mlx-lm) | Live, [v0.32.2](https://github.com/ml-explore/mlx-lm/releases) | Text generation, quantization and fine-tuning | MIT | Python on Apple Silicon, possible local inference |
| [oMLX](https://github.com/jundot/omlx) | Live, [0.8.6rc2](https://github.com/jundot/omlx/releases) pre-release | Continuous batching, disk caching and OpenAI-compatible serving | Apache-2.0 | M5 listed, macOS 15+, Python 3.11–3.13. Review cache retention |
| [Ollama](https://github.com/ollama/ollama) | Live, [v0.40.22](https://github.com/ollama/ollama/releases) | CLI and HTTP model management | MIT repository, separate hosted terms | macOS, check executable, running service and model availability independently |
| [LM Studio](https://lmstudio.ai/) | Live, [0.4.31, Dec 9](https://lmstudio.ai/changelog/lmstudio) | [Local HTTP APIs](https://lmstudio.ai/docs/developer) | [App terms](https://lmstudio.ai/app-terms) restrict redistribution and hosted use | [Requirements](https://lmstudio.ai/docs/app/system-requirements) list M1–M4. Confirm M5 before adoption |
| [llama.cpp](https://github.com/ggml-org/llama.cpp) | Live, [b13171](https://github.com/ggml-org/llama.cpp/releases) | Native GGUF inference and HTTP server | MIT, check bundled components | [Metal on macOS](https://github.com/ggml-org/llama.cpp/blob/master/docs/build.md), native inference option |

## Standards and conventions

| Source | Availability and freshness | Verified capability | License and commercial limits | Compatibility and relevance |
|---|---|---|---|---|
| [Agent Skills](https://agentskills.io/) | Redirects to /home, [specification](https://agentskills.io/specification) undated | SKILL.md metadata, optional scripts and assets | [Apache-2.0 code, CC BY 4.0 docs](https://github.com/agentskills/agentskills#license), check each skill | Discover metadata without running scripts |
| [MCP](https://modelcontextprotocol.io/) | Live, [2026-07-28 transports](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports) | Tools, resources and prompts via stdio or Streamable HTTP | [Transition](https://raw.githubusercontent.com/modelcontextprotocol/modelcontextprotocol/main/LICENSE) from MIT to Apache-2.0, other documentation CC BY 4.0 | Negotiate versions and capabilities before local tool use |
| [AGENTS.md](https://agents.md/) | Live, undated | Directory-specific instructions | [MIT repository](https://raw.githubusercontent.com/agentsmd/agents.md/main/LICENSE), project text separate | Share project conventions, verify client precedence |
| [OpenTelemetry](https://opentelemetry.io/) | Live, [spec 1.63.0](https://opentelemetry.io/docs/specs/otel/) | Traces, metrics, logs and filtering | [Apache-2.0 spec](https://github.com/open-telemetry/opentelemetry-specification), backend terms vary | Correlate local runs without storing prompts |
| [Requested OpenAPI URL](https://openapi.org/) | Research tool could not retrieve it. [Initiative](https://www.openapis.org/) and [OAS 3.2.1](https://spec.openapis.org/oas/latest.html) dated Sep 10 accessible | Machine-readable HTTP contracts | [Apache-2.0 spec](https://github.com/OAI/OpenAPI-Specification), service terms separate | Check generator compatibility before choosing a version |

## Evaluating changes to the Factory

Reviewed on 2026-12-15. The following projects informed the [offline catalogue check](../reference-cases.md#check-a-change-to-the-factory). No external implementation or dependency was imported.

| Project | Practice reviewed | Application here |
|---|---|---|
| [Thanh410/coding-factory](https://github.com/Thanh410/coding-factory/blob/main/evals/README.md) | Evaluate a stable set of tasks after a change. | Run the ten reviewed cases together. Keep the two coordinator controls separate from the eight worker outcomes. |
| [watt-mind/factory](https://github.com/watt-mind/factory/blob/develop/README.md#L87-L89) | The coordinator independently repeats verification. | Reopen each new private attempt and check process and outcome separately before counting success. |
| [hmzisb/software-factory](https://github.com/hmzisb/software-factory/blob/main/README.md#L68) | Compare repeated evaluations with a baseline to detect regressions. | Use the same deterministic inputs before and after each change. Keep repeated provider measurements in matched trials. |

## Adoption limits

[MIT](https://opensource.org/license/mit) and [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0) permit commercial use subject to their conditions. Preserve required notices, mark applicable changes and check attribution obligations. [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) requires attribution. Recheck the exact revision, model weights, transitive components, service agreement and trademarks before distribution. No name clearance or AI Factory license approval is implied.
