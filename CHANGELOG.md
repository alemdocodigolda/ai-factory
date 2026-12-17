# Changelog

## Unreleased

- Learning compares reviewed instruction versions for roles beyond QA. See confirmed recurrences, missing checks and links to the original stages. Automated QA follow-up and approvals remain separate.

- Learning now compares recurrences for a reviewed QA instruction. Inspect paired attempts, quality, elapsed time and known costs. Gaps, duplicates and incompatible evidence keep the comparison inconclusive.

- Added Learning to the project board. Review distinct tasks and attempts per observation, inspect missing evidence and open the matching attempt or recorded role.

- Show seven project outcomes in Team with sample sizes, evidence gaps and links to confirmed draft PRs.

- Added Team to the project board. Expand a role to inspect recorded workers and open their exact stages in Production. Compare median durations and coverage over 7 or 30 complete UTC days.

- Added first-proposal approval rates to Overview. Compare the daily figures and inspect each initial decision. Later approvals leave the initial result unchanged.

- Added 7-day and 30-day comparisons of distinct human-approved tasks to Overview. Daily counts link to their decisions. Gaps in the local record suppress the change.

- Added a read-only Overview tab to the local board. Pending decisions link to the exact plan, generated test, approved question or proposal in Production. Stopped work and records needing inspection stay separate.

- Added an expandable task path to Kanban cards. A verified plan, QA retries, selected test and execution stages share one card. Skipped and interrupted stages stay distinct from successful work.

- Added a private delivery receipt for issue runs. The Kanban distinguishes a local approval, a confirmed push and a dated link to a confirmed GitHub draft. Integration still requires separate confirmation.

- Added an optional private queue to the Kanban. Planned tasks show approved titles before their first attempt. The matching run keeps the title and replaces the waiting card.

- Fixed the Kanban attention filter and totals after a local decision. Cards show the choice, keep dated proposal and decision history when available, and separate pending decisions from stopped runs and evidence to inspect.

- Added local project history to the Kanban. Team plans, QA retries and runs keep their recorded order after file timestamps change. The board identifies a uniquely verified QA attempt and labels missing dates or ambiguous links. Stage icons accompany the status labels, and narrow screens show one card per attempt.

- Fixed the English Kanban summary when exactly one task needs attention.

- Fixed the Kanban card so it identifies whether the baseline or the proposal passed or failed the acceptance test. A pending task with a failed baseline now explains that work has yet to start.

- Added Factory progress to the local project board in Portuguese and English. It shows verified outcomes, extra attempts, requests for changes, refusals and ranked improvement proposals. Single-run views keep project totals private.

- Team and single-agent runs now record one automatic outcome in the local report. Use `factory feedback --project <dir> --automatic` to review check failures, requests for changes, refusals, human decisions and extra attempts. Verified pilot check failures also appear in recurring feedback.

- Added `factory feedback --project <dir> --improve` to rank recurring problems and suggest changes. Optional `factory compare --guidance … --track` records the first verified QA gain privately and checks new comparisons against it. A regression or unverifiable reference blocks a new approval for that comparison.

- Added `factory replay --all` to check the full offline catalogue, report worker and control results separately and identify the first case to investigate when a change fails verification.

- Added `factory align` to review and save project decisions locally. Supervised previews and selections can opt in with `--alignment` to constrain destinations and security review and include approved guidance.

- Added `factory discover --project <dir>` for a read-only inventory of existing projects. It points to instructions, observed project conventions, possible execution profiles and decisions that need human review.

- Added optional private retention of generated QA tests in standard trials. After independent review, `factory trial verify` checks the exact test against the correct and faulty references without starting an agent or changing the original verdict.

- Clarified QA and review prompts in supervised trials. Recognise bounded Markdown and consistent review reasons, preserve historical records and keep different prompts out of worker comparisons. Generated tests still require independent review.

- Added a local QA follow-up report that separates verified repeat observations, clean checks and missing evidence for an explicitly selected instruction version.

- Added local review, approval and withdrawal of improved QA guidance. Each stage still requires an explicit selection and separate approval.

- Added `factory compare --project` for two explicitly selected local attempts. It reconciles dispatches, timings and evidenced costs, flags regressions and keeps human acceptance separate.

- Added `factory preview` to check a stage, data destinations, model choices and call limits offline. The review digest grants no permission to run.

- Added `factory recommend model` to compare two eligible model configurations by cost per verified success or median duration. Trials now record their start time for the 30-day evidence window. Existing comparisons remain readable.

- Added optional `factory trial --guidance` for explicitly approved QA instructions and read-only `factory compare --guidance` for qualified target and reserved cases. Simulations stay descriptive and comparisons never activate instructions.

- Added `factory feedback --review … --qualify` for separately approved offline regression checks and read-only reuse of evidence from the exact reviewed case.

- Added optional `factory trial --model <id>` for three pinned Claude models in structured mode. Consent includes the requested model and a missing or mismatched identity stops the trial.

- Added a read-only `factory compare` command for matched trials of one role, showing changes by case, process violations, duration and usage coverage by currency.

- Added a two-step `factory trial` command for one explicitly authorised worker on a fixed case. Replays stay offline and generated QA tests remain unexecuted.

- Added a read-only process verdict for evaluation attempts, including required stops, first deviations and incomplete evidence.

- Added `factory evaluate outcome` to check the quality of a recorded attempt using reviewed assertions, explicit decisions and local evidence. Older reports without a proof digest are inconclusive.

- Added `factory replay` for one versioned offline case with simulated workers, isolated checks and private evidence kept apart from ordinary runs.

- Added `factory feedback --project <dir> --recurring` to compare distinct attempts and tasks, verify matching stop references and keep ambiguous evidence and human challenges separate from problem counts.

- Added optional `factory select --approve` for one reviewed stage, with a single-use receipt, a call limit and independent plan, test and delivery approvals.

- Added `factory recommend` for offline role selection, with separate planning, QA and execution limits, explicit specialist and reviewer constraints, and reasons for blocked recommendations.
- Added local Kanban metrics for distinct tasks and attempts, stage durations, stop reasons and per-provider usage coverage in Portuguese and English.

- Added private per-worker usage records linked to team attempts. Plain text remains the default. Optional `FACTORY_USAGE=structured` reads Codex JSONL and Claude JSON in the same invocation, preserving known counts and marking missing evidence unavailable.

- Added automatic Crapper, Dryer and Mutator checks for changed Rust team proposals. The local board shows numeric summaries and delivery requires passing evidence for the reviewed candidate and test.

- Added bounded stop reasons for team work and a read-only, bilingual explanation of a local run.

- Added `factory eligible` to list matching workers and exclusions for a stage, role and data scope without starting clients or changing manual team selection.

- Added local, per-attempt stage timings and outcomes for team planning, QA and execution without changing approved reports.

- Added bilingual proposal review details and `factory decide` to record one local operator decision per issue run. Declines and requests for changes block delivery. Approval still requires a separate explicit delivery command.

- Added `factory board` for a read-only local Kanban with task history, test evidence, a single-run filter and optional live refresh in Portuguese and English.

- Added `factory feedback` to record private observations and corrections against a specific local run and report, with no change to approvals or worker inputs.

- Added `factory feedback --history` to inspect one current observation, verified plan references, stage outcomes and the associated local review decision without changing evidence.

- Added `factory qa verify` to report which issue criteria an approved Rust or Node test detects using reviewed faulty variants. It makes no AI calls and leaves manual runs unchanged.

- Added `factory run --require-security` to require an existing Security worker and bind its decision to the tested patch before human review.

- `factory doctor` now checks whether the first Node executable on PATH starts within two seconds. It distinguishes missing, operational and failed startup in Portuguese and English, discards process output, avoids implicit shell execution and stops the probe's process group on timeout where permitted.

- Added ten versioned reference cases with separate answer keys and offline checks for the Rust and Node examples.

- Added local feedback review to link a confirmed catalogue revision, decline a note or check a synthetic Node QA draft without executing it or modifying the shared catalogue.

## 1.0.0

- Added `factory plan` to propose a criterion and eligible source paths from a GitHub issue using the configured Product and Architecture workers.
- Added `factory qa` to generate one private Rust or JavaScript acceptance case after scope approval. A second approval over the plan and test lets `factory run --plan` use the existing isolated checks and review process.

## 0.9.0

- Team runs can read an open GitHub issue with `--issue <number>` and record its repository, revision, selected files and goal digest in local evidence.
- Added `factory deliver` for explicitly approved issue proposals. It creates a separate commit and branch and requests a draft PR while preserving the operator's checkout.
- Pull requests now report formatting, test, Clippy and release build results on macOS through GitHub Actions.

## 0.8.0

- Embedded seven role descriptions and two reusable team templates. Inspect them offline with `roles list` and `teams show default|full`.
- Added explicit `--preset default` and `--preset full` runs. Project team files can select additional roles, assign registered adapters and add guidance for each worker. Optional roles produce private notes and can stop the run. The existing two-role workflow, separate acceptance case and human review remain mandatory.

## 0.7.0

- Added a configurable two-person team for free-form requests on existing, explicitly selected source files. Codex and Claude Code can exchange roles.
- Added Rust and JavaScript checks with a separate acceptance test, a reviewer decision and a local patch for human review. Included two reproducible examples. The earlier single-agent pilot remains available.

## 0.6.0

- Added explicit Codex and Claude Code selection, agent and provider reporting, and isolated validation for an adapter registration task.

## 0.5.0

- Added a read-only macOS diagnostic report in Portuguese and English, with an optional GitHub check and local Ollama discovery.
- Added a supervised self-improvement pilot for the AI Factory CLI, with a read-only Codex adapter, isolated Rust checks and a local review patch.
