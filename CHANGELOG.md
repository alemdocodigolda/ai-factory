# Changelog

## Unreleased

- `factory feedback --recurring` now lists a failed attempt without a note when its stage record is missing or contradicts the report. Before, it said that there was no recurring feedback.

- `factory chain --plan` now names a missing plan or test file, and `factory feedback --recurring` says when there is no recurring feedback yet. Before, they printed a raw system error and an empty line.

- When `factory chain --divide` writes the test of the whole change, QA now also receives the tests already written for the parts and the real binary names. It is told to accept every correct solution instead of a fixed list of phrases.

- A Claude call that fails because the sign-in expired or the usage limit was reached now says so. Before, it stopped with an unknown cause.

- Added `factory chain --divide` to turn a private local task into a chain plan. An architect proposes the parts from file names, sizes and public function names, and QA writes one test for each part and one for the whole change. A plan with a criterion without a part, a circular dependency or an oversized part is refused before QA is called, and each test must fail on the current project. A worker that refuses gives its reason. You still review and approve the plan before any code is written.

- Added `factory chain --status` to show which parts of a chain are finished and how many calls each has spent, without calling workers.

- Added `factory setup` to choose one project folder once. Later commands use it when `--project` is left out, and refuse any other folder or GitHub repository.

- A Rust project with a Cargo configuration file in it or above it is refused with a clear reason. Before, its checks failed without one.

- Codex and Claude Code now start inside a macOS sandbox that closes personal and external folders. Codex works from a private state folder with a copy of its sign-in, and Claude Code can read its own state but not change it. Your other projects stay out of reach even if a client ignores its options.

- Added `factory chain` to run a larger change as one to eight parts from a plan you write. One approval covers the plan, tests, team and call ceiling. Later parts build on accepted ones, earlier tests keep running, an interrupted chain resumes without repeating finished parts, and the complete diff gets a final test and review.

- Supervised runs can create files. Each new path needs its own `--create`, and anything else is refused.

- Added `--retry` to `factory run`. After a reply that cannot be applied, does not compile, fails a check or is refused by the reviewer, the engineer gets the reason and one new attempt. The reason stays in the private `failure.txt` of the failed attempt even without the flag.

- Supervised engineers now return only the lines they change instead of complete files. The coordinator applies each edit when its quoted lines appear exactly once, keeps every other line as it was, and refuses missing, repeated or overlapping quotes.

- Supervised runs can now edit Rust sources that end with embedded test modules. Workers receive only the code above the tests, and the original tests are added back unchanged.

- Added supervised execution for reviewed local plans and generated tests. The private proposal retains its plan, test and task evidence for a separate decision.

- Fixed the Kanban attention filter and totals after a local decision. Cards show the choice, keep dated proposal and decision history when available, and separate pending decisions from stopped runs and evidence to inspect.

- Added local project history to the Kanban. Team plans, QA retries and runs keep their recorded order after file timestamps change. The board identifies a uniquely verified QA attempt and labels missing dates or ambiguous links. Stage icons accompany the status labels, and narrow screens show one card per attempt.

- Fixed supervised runs on the Factory source. Its own suite now passes in the check sandbox, and the suite and Rust quality time limits fit its duration.

- Fixed the English Kanban summary when exactly one task needs attention.

- Fixed the Kanban card so it identifies whether the baseline or the proposal passed or failed the acceptance test. A pending task with a failed baseline now explains that work has yet to start.

- Added Factory progress to the local project board in Portuguese and English. It shows verified outcomes, extra attempts, requests for changes, refusals and ranked improvement proposals. Single-run views keep project totals private.

- Fixed Node checks with current Homebrew Node. The check sandbox denies its global OpenSSL file, which stopped Node before any test ran.

- Team and single-agent runs now record one automatic outcome in the local report. Use `factory feedback --project <dir> --automatic` to review check failures, requests for changes, refusals, human decisions and extra attempts. Verified pilot check failures also appear in recurring feedback.

- Added `factory feedback --project <dir> --improve` to rank recurring problems and suggest changes. Optional `factory compare --guidance … --track` records the first verified QA gain privately and checks new comparisons against it. A regression or unverifiable reference blocks a new approval for that comparison.

- `factory explain` now says when the original project failed before any change and no agent was called.

- Added `factory replay --all` to check the full offline catalogue, report worker and control results separately and identify the first case to investigate when a change fails verification.

- Added `factory align` to review and save project decisions locally. Supervised previews and selections can opt in with `--alignment` to constrain destinations and security review and include approved guidance.

- Added `factory discover --project <dir>` for a read-only inventory of existing projects. It points to instructions, observed project conventions, possible execution profiles and decisions that need human review.

- Added optional private retention of generated QA tests in standard trials. After independent review, `factory trial verify` checks the exact test against the correct and faulty references without starting an agent or changing the original verdict.

- Clarified QA and review prompts in supervised trials. Recognise bounded Markdown and consistent review reasons, preserve historical records and keep different prompts out of worker comparisons. Generated tests still require independent review.

- Added a local QA follow-up report that separates verified repeat observations, clean checks and missing evidence for an explicitly selected instruction version.

- Added local review, approval and withdrawal of improved QA guidance. Each stage still requires an explicit selection and separate approval.

- Added `factory compare --project` for two explicitly selected local attempts. It reconciles dispatches, timings and evidenced costs, flags regressions and keeps human acceptance separate.

- Added QA generation for reviewed local plans. One QA worker can receive the selected sources and prepare a private test for separate review. Generation never runs the test or contacts GitHub for local tasks.

- Added `factory plan --local-task <id>` and supervised `preview plan` and `select` for private Rust and Node tasks. The plan binds the criterion and existing paths to the reviewed checkout and task version. No GitHub origin is required.

- Added `factory task check` for private, numbered tasks in local Git projects. The offline review links a stable task ID to its contents, checkout, profile and HEAD without invoking workers or a remote.

- Added supervised `preview` and `select` for `run --accept` with a private Git task. The proposal records local evidence, keeps the acceptance case out of worker requests and stops if the task changes.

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

- Added `factory deliver --local-branch --commit` for an approved local proposal. The command creates one commit on a new local branch, with a private reservation to prevent repeated delivery. It leaves the checkout in place and needs no remote.

- Grouped local retries by project and stable task ID across Kanban and feedback. Each attempt retains its task version, evidence and individual decision.

- Added terminal decisions for supervised local proposals. The Kanban shows the local ID and task digest prefix. Confirmation verifies the exact proposal and records one private choice without changing Git or starting delivery.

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
