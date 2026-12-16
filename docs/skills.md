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

Each entry gives its stable ID, status, default, intended roles, trigger and capabilities. The header identifies the source revision of each family. Team QA and run commands take their role defaults from portable entries marked `default=yes`. [Preview the recipients and byte limits](preview.md#send-reviewed-skills-to-one-worker) before selecting a stage. Listing skills never adds text to a prompt, grants permissions or changes which agents run. [Review skill preferences](preview.md#review-skill-preferences) for a project, a role on one team or a single supervised stage.

| Status | What the executable includes |
|---|---|
| `portable` | Adapted instructions for Ponytail full and UB Mode by default. The [task and role rules](preview.md#automatic-pstack-guidance) can add pstack guidance for architecture, test-first development, debugging and impact review. |
| `coordinator-unavailable` | Descriptions of interrogate, arena, swarm and reflect. These workflows only produce [suggestions](preview.md#workflow-suggestions) with missing capabilities and example call counts. |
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

## Review a project skill

Choose one skill by name in a trusted working directory. Factory reads only `.agents/skills/<name>/SKILL.md` and its optional reference. It never searches a home directory or another checkout for a missing skill. The built-in catalogue, `discover` and manual stages do not import project skills.

For example, the file `.agents/skills/dates/SKILL.md` might contain the following text.

```md
---
name: dates
description: Date conventions
reference: references/calendar.md
---
Use ISO dates.
```

In this example, put `Keep leap days.` in `.agents/skills/dates/references/calendar.md`. Omit the `reference` field for a standalone skill.

- Use UTF-8 with LF line endings and no other control characters. Both files together may contain up to 16 KiB. Use regular, non-executable files with one hard link and real directories throughout.
- Each field occupies one line. Write `name` and `description` once each. The body and description must contain text. Factory treats values literally. Unknown fields, including tools and scripts, produce `unsupported_field`.
- Use the exact folder name, up to 64 lowercase ASCII letters or digits with single hyphens between groups. Factory reserves `project`, `pstack` and all built-in names, including the last part of each pstack ID.
- At most one reference is allowed. Use `references/<name>.md` with the same spelling rules. The reference is plain text. A missing, linked, oversized, nested or remote reference produces `unsupported_reference`. Body and reference text cannot contain the Markdown link marker `](`, `://`, `include:` or `reference:`. Factory never runs project scripts.

Review in a private terminal. This step prints the description and full instructions, including any reference, with escaped line breaks. It sends nothing and creates no files.

```sh
factory skills inspect --project . dates
```

Check the source, dependencies, text-only capability and every instruction. Reject anything that asks for private data or broader permissions. The `sha256` value covers the text a worker would receive. The `review_sha256` value also binds the canonical project root and exact source, including metadata. After review, replace the placeholder with that second value.

```sh
factory skills inspect --project . dates --approve REVIEW_SHA256
```

Keep the resulting `approval_sha256` private. Factory creates one mode-600 receipt in `.factory/` containing the name, review digest and approval time. Keep that directory outside Git and under your control. This records a content decision only. It grants no calls or publication rights.

For a separate [supervised preview](preview.md#send-reviewed-skills-to-one-worker), add `--skill engineer=project/APPROVAL_SHA256` before `--`, replacing the placeholder with the receipt ID. Compare `skill=project/dates`, the worker, destination and `sha256` with your review. Version `v1` identifies the instruction format. Only the selected worker gets the body and declared reference. The complete block, including built-in choices, headings and separators, must fit 2,048 bytes per worker. Select each project name at most once per worker. Approving the resulting selection can incur provider charges.

To cancel a receipt, use the same project and approval ID.

```sh
factory skills withdraw --project . APPROVAL_SHA256
```

Withdrawal appends a marker to that receipt. The source may already have changed or disappeared. Factory checks the approval in preview, again at selection and just before sending the worker's request. A changed document, changed reference, copied receipt from another project or withdrawn approval stops use. Review again for a new receipt and selection. Withdrawing one receipt leaves other approvals intact and cannot recall data already sent.

Run `cargo test --frozen --test planning skills::local::` for the disposable projects and simulated clients.
