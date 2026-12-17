# Inspect built-in skills

Run `factory skills list` before sharing a task. The macOS executable carries the catalogue, including the reviewed text, references and MIT notices. It opens no project or profile and starts no other processes. No installation, credentials or network connection are needed.

For a reproducible check from the repository root, build once and compare the same executable under two different environments. Only the shell creates the temporary directory and computes these comparison hashes.

```sh
cargo build --frozen
binary="$PWD/target/debug/factory"
empty=$(mktemp -d "$PWD/target/skills.XXXXXXXX")
(
  cd "$empty" || exit 1
  env -i "$binary" skills list | shasum -a 256
  env -i HOME="$empty" "$binary" skills list | shasum -a 256
)
rmdir "$empty"
```

Both hashes must equal `CATALOGUE_SHA256` in [skills.rs](../src/bootstrap/skills.rs). A duplicate ID, missing reference, empty instruction or altered catalogue stops the command before any output on stdout. An integrity error returns 1 with a diagnostic on stderr. Invalid arguments return 2.

## Read the catalogue

Each entry gives its stable ID, status, default, intended roles, trigger and capabilities. The header identifies the source revision of each family. Team QA and run commands take their role defaults from portable entries marked `default=yes`. [Preview the recipients and byte limits](preview.md#send-reviewed-skills-to-one-worker) before selecting a stage. Listing skills never adds text to a prompt, grants permissions or changes which agents run.

| Status | What the executable includes |
|---|---|
| `portable` | Adapted instructions for Ponytail full and UB Mode by default. The [task and role rules](preview.md#automatic-pstack-guidance) can add pstack guidance for architecture, test-first development, debugging and impact review. |
| `coordinator-opt-in` | [Swarm](preview.md#review-two-independent-files-with-swarm) needs its own preview and a single-use approval for two separate reads and one synthesis. [Reflect](reference-cases.md#propose-a-skill-revision-with-reflect) offers a local proposal and requires separate consent for three reviews. |
| `coordinator-unavailable` | Descriptions of interrogate and arena. These workflows only produce [suggestions](preview.md#workflow-suggestions) with missing capabilities and example call counts. |
| `host-unavailable` | Inventory only. These entries require profile, history or integration access. |
| `unsupported` | Inventory only. The remaining entries have no reviewed instructions or capability requirements in Factory. |

For a bundled adaptation, `sha256` covers the UTF-8 instruction line and any following `ref=` line, joined by a single newline with no final newline. The referenced notes appear in full in their adapted form. For inventory-only entries, `source-sha256` covers the original `SKILL.md` in the pinned pstack-codex directory. No source path is resolved at runtime.

## Verify the sources

[The embedded assets](../src/bootstrap/skills/assets.rs) contain the source links, adapted text and combined MIT notice. Compare each revision's `LICENSE` before updating an asset. Retain all copyright notices and the permission and warranty text.

| ID | Source of the reviewed text or inventory |
|---|---|
| `ponytail` | [Ponytail full](https://github.com/DietrichGebert/ponytail/blob/c01848810e995f356b91dfcf5d1d24fa8c5dda67/skills/ponytail/SKILL.md) and its [licence](https://github.com/DietrichGebert/ponytail/blob/c01848810e995f356b91dfcf5d1d24fa8c5dda67/LICENSE) |
| `ub-mode` | [UB Mode](https://github.com/unclebob/ub-mode/blob/3da62bf3fcfd2034de41f30d920d2739e566171f/SKILL.md) and its [licence](https://github.com/unclebob/ub-mode/blob/3da62bf3fcfd2034de41f30d920d2739e566171f/LICENSE) |
| `pstack/<name>` | [pstack-codex 0.1.0](https://github.com/solimancifuentes/pstack-codex/tree/9d2841a9c318bf78ebc25b1eb1e78ac0b6c5c2bd/plugins/pstack-codex) provides 54 `skills/<name>/SKILL.md` entries. Check its `LICENSE`, `NOTICE` and `provenance.json` for the [original pstack 0.15.25](https://github.com/cursor/plugins/tree/850d7f2e9f5e55dff7eb00a0a479337fe79eb22f/pstack). |

The catalogue digest covers the complete listing, including metadata, sources and notices. It detects unintended drift against the reviewed bytes. It cannot authenticate a replacement executable. Changes to the text and the expected digest need review together.

## Check a team attempt

After a supervised stage, use the selection digest printed by `select`. Use the directory ID under `.factory/` for a direct plan or team run. For QA, take the attempt ID from `qa-<attempt>.tsv` inside the plan directory. A retry has its own ID.

```sh
factory skills evidence --project . --selection "$selection_sha256"
factory skills evidence --project . --attempt "$attempt"
factory skills evidence --project . --attempt "$qa_attempt" --plan "$plan"
```

Compare the stage, role, destination, skill ID, adaptation version, SHA-256 and reason with [the preview](preview.md#send-reviewed-skills-to-one-worker). The reason is `explicit` for a named choice, `default` for a role default or `task` for an automatic pstack match. The digest covers the effective instructions for this role after removing overlap. Roles without skills show `skill=-`. Each line counts one role exactly once, even with multiple skills. Reading it again neither dispatches work nor changes the count.

| Status | Calls | What happened |
| --- | --- | --- |
| `planned,skipped` | 0 | The baseline passed, a prior step stopped, or a reserved selection failed its preflight. |
| `planned,failed` | 0 | The worker step failed before the client could start. |
| `planned,sent,failed` | 1 | The client started with the request on standard input. A timeout, refusal or other worker failure followed. |
| `planned,sent,verified` | 1 | The client started and the existing local worker checks passed. |

A started process proves dispatch to the local client. Remote consumption and improvements in behaviour need separate evidence. A verified step grants no approval for the rest of the stage or delivery.

The private `skills-<attempt>.tsv` sits beside the stage and usage files. A separate `.factory/skills-<selection-sha256>.tsv` binds a completed selection receipt and stores skipped rows only if the stage never opened. Preview and rejected, unreserved approvals leave no attempt. The evidence files contain identifiers, hashes and the fields above. They omit instructions, prompts, replies, secrets and project paths.

The reader checks private files, attempt links, the catalogue and SHA-256 digests locally. Digests detect inconsistent files. Anyone able to replace all files can also recompute them. Missing, old, partial or inconsistent evidence returns `skills=unknown` with exit code 1. Invalid syntax returns 2. A recording failure leaves the original stage result and approvals unchanged.
