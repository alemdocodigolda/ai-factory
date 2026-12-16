use super::{Fixture, RUN};
use std::{fs, os::unix::fs::PermissionsExt, process::Output};

impl Fixture {
    fn offline(&self, args: &str) -> Output {
        let bin = self.0.join("sentinels");
        if !bin.exists() {
            fs::create_dir(&bin).unwrap();
            for name in ["git", "gh", "codex", "claude", "curl", "node", "cargo"] {
                let script = bin.join(name);
                fs::write(&script, "#!/bin/sh\n: > \"$HOME/unexpected\"\nexit 1\n").unwrap();
                fs::set_permissions(script, fs::Permissions::from_mode(0o700)).unwrap();
            }
        }
        let out = self
            .command(env!("CARGO_BIN_EXE_factory"))
            .env("PATH", bin)
            .args(args.split_ascii_whitespace())
            .output()
            .unwrap();
        assert!(!self.0.join("unexpected").exists());
        for bytes in [&out.stdout, &out.stderr] {
            let text = String::from_utf8_lossy(bytes);
            for hidden in ["PRIVATE_MARKER", "export const", "team/tool"] {
                assert!(!text.contains(hidden));
            }
        }
        out
    }

    fn panel(&self, lang: &str) -> String {
        let out = self.offline(&format!("board --project . --run {RUN} --lang {lang}"));
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap()
    }
}

fn request(html: &str, choice: &str) -> String {
    let prefix = format!(
        "factory decide --project . --run {RUN} --gate review --choice {choice} --confirm "
    );
    let token = html
        .split_once(&prefix)
        .unwrap()
        .1
        .split_once("</code>")
        .unwrap()
        .0;
    assert_eq!(token.len(), 64);
    assert!(token.bytes().all(|b| b.is_ascii_hexdigit()));
    format!("{prefix}{token}")
        .strip_prefix("factory ")
        .unwrap()
        .into()
}

#[test]
fn each_first_decision_resolves_only_its_proposal_after_refresh() {
    for (choice, pt, en) in [
        ("approve", "Aprovada", "Approved"),
        ("decline", "Recusada", "Declined"),
        ("changes", "Alterações pedidas", "Changes requested"),
    ] {
        let repo = Fixture::new();
        let dir = repo.0.join(".factory").join(RUN);
        let path = dir.join("report.txt");
        let original = fs::read_to_string(&path).unwrap();
        let report = format!("proposal_ready_utc_ms=1709164800123\n{original}");
        fs::write(&path, &report).unwrap();
        let pending = repo.panel("en");
        assert!(pending.contains("Pending decisions <b>1</b>"));
        assert_eq!(pending.matches(r#"data-gate="proposal""#).count(), 1);
        assert!(pending.contains("<summary>Approve</summary>"));
        assert!(pending.contains("<summary>Decline</summary>"));
        assert!(pending.contains("<summary>Request changes</summary>"));
        assert!(pending.contains("Proposal ready · <time data-utc=\"1709164800123\""));
        assert!(repo.panel("pt").contains("Decisões pendentes <b>1</b>"));
        let cmd = request(&pending, choice);
        assert!(repo.offline(&cmd).status.success());
        let stamp = dir.join("decision-time.tsv");
        let first = fs::read_to_string(&stamp).unwrap();
        assert_eq!(
            stamp.metadata().unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(!repo.offline(&cmd).status.success());
        assert_eq!(fs::read_to_string(&stamp).unwrap(), first);
        for (lang, label, none, needs) in [
            ("pt", pt, "Decisões pendentes <b>0</b>", "0 a pedir atenção"),
            ("en", en, "Pending decisions <b>0</b>", "0 need attention"),
        ] {
            let page = repo.panel(lang);
            assert_eq!(page, repo.panel(lang));
            assert!(page.contains(none) && page.contains(needs));
            assert!(!page.contains(r#"data-gate="proposal""#));
            assert!(page.contains(&format!("<span class=\"status\">{label}</span>")));
            assert!(page.contains(&format!("{label} · <time data-utc=")));
            let prefix = if lang == "en" {
                "Human decision"
            } else {
                "Decisão humana"
            };
            assert!(page.contains(&format!("{prefix} · {label}</b>")));
            assert!(!page.contains("factory decide"));
        }
        fs::remove_file(stamp).unwrap();
        let legacy = repo.panel("en");
        assert!(legacy.contains(&format!("{en} · Date unavailable")));
        assert!(legacy.contains("0 need attention"));
        let other = repo.0.join(".factory/factory.Example124");
        fs::create_dir(&other).unwrap();
        fs::write(other.join("report.txt"), &report).unwrap();
        fs::File::open(&path)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH)
            .unwrap();
        let board = repo.offline("board --project . --lang en");
        let page = String::from_utf8(board.stdout).unwrap();
        assert!(page.contains("Pending decisions <b>1</b>"));
        assert!(page.contains(&format!("{en} · Date unavailable")));
        assert!(page.contains("factory decide --project . --run factory.Example124"));
        assert!(page.contains(r#"aria-controls="gate-factory.Example124""#));
    }
}

#[test]
fn copied_decisions_and_untrusted_dates_do_not_transfer_authority() {
    let repo = Fixture::new();
    let dir = repo.0.join(".factory").join(RUN);
    let report = dir.join("report.txt");
    let original = fs::read_to_string(&report).unwrap();
    for (ms, expected) in [
        ("253402300799999", "<time data-utc=\"253402300799999\""),
        ("253402300800000", "Date unavailable"),
        ("+123", "Date unavailable"),
    ] {
        fs::write(&report, format!("proposal_ready_utc_ms={ms}\n{original}")).unwrap();
        assert!(
            repo.panel("en")
                .contains(&format!("Proposal ready · {expected}"))
        );
    }
    let cmd = request(&repo.panel("en"), "changes");
    assert!(repo.offline(&cmd).status.success());
    let stamp = dir.join("decision-time.tsv");
    let saved = fs::read_to_string(&stamp).unwrap();
    let ms = saved.split('\t').nth(1).unwrap();
    fs::write(&stamp, saved.replace(ms, "123")).unwrap();
    let page = repo.panel("en");
    assert!(page.contains("Changes requested · Date unavailable"));
    assert!(page.contains("0 need attention"));
    fs::rename(&dir, dir.with_file_name("previous")).unwrap();
    fs::create_dir(&dir).unwrap();
    for name in ["decision.txt", "report.txt"] {
        fs::copy(dir.with_file_name("previous").join(name), dir.join(name)).unwrap();
    }
    fs::write(&stamp, saved).unwrap();
    let copied = repo.panel("en");
    assert!(copied.contains("Check evidence <b>1</b>"));
    assert!(copied.contains("Invalid or stale decision"));
    assert!(!copied.contains("factory decide") && !copied.contains("Changes requested ·"));
    assert!(!repo.offline(&cmd).status.success());
}

#[test]
fn stale_decisions_and_incomplete_reports_need_inspection_not_approval() {
    let repo = Fixture::new();
    let dir = repo.0.join(".factory").join(RUN);
    let cmd = request(&repo.panel("en"), "approve");
    assert!(repo.offline(&cmd).status.success());
    let decision = dir.join("decision.txt");
    let record = fs::read_to_string(&decision).unwrap();
    fs::write(&decision, record.repeat(2)).unwrap();
    for (id, report) in [
        ("factory.Example124", "profile=Node\nstate=failed\n"),
        ("factory.Example125", "profile=Node\nstate=review_required"),
    ] {
        let path = repo.0.join(".factory").join(id);
        fs::create_dir(&path).unwrap();
        fs::write(path.join("report.txt"), report).unwrap();
    }
    let out = repo.offline("board --project . --lang en");
    let page = String::from_utf8(out.stdout).unwrap();
    for expected in [
        "3 need attention",
        "Pending decisions <b>0</b>",
        "Stopped <b>1</b>",
        "Check evidence <b>2</b>",
        "Invalid or stale decision",
    ] {
        assert!(page.contains(expected), "{expected}");
    }
    assert!(!page.contains("factory decide") && !page.contains("Approved · <time"));
    assert!(!repo.offline(&cmd).status.success());
}

#[test]
fn human_approval_is_local_and_delivery_still_requires_its_own_permissions() {
    let repo = Fixture::new();
    let dir = repo.0.join(".factory").join(RUN);
    let text = fs::read_to_string(dir.join("report.txt")).unwrap();
    let pt = repo.panel("pt");
    let en = repo.panel("en");
    assert!(pt.contains("Recomendação do revisor") && pt.contains("sem custos"));
    assert!(en.contains("Reviewer recommendation") && en.contains("no cost"));
    for html in [&pt, &en] {
        assert!(html.contains(&format!(".factory/{RUN}/")));
        for artifact in [
            "report.txt",
            "base/",
            "candidate/",
            "change.patch",
            "GitHub",
        ] {
            assert!(html.contains(artifact));
        }
        for key in ["revision=", "candidate_sha256=", "patch_sha256="] {
            let value = text.split_once(key).unwrap().1.lines().next().unwrap();
            assert!(html.contains(value));
        }
    }
    assert!(!dir.join("decision.txt").exists());
    let approve = request(&pt, "approve");
    assert_eq!(approve, request(&en, "approve"));
    assert!(repo.offline(&approve).status.success());
    assert_eq!(fs::read_to_string(dir.join("report.txt")).unwrap(), text);
    let decision = dir.join("decision.txt");
    assert_eq!(
        decision.metadata().unwrap().permissions().mode() & 0o777,
        0o600
    );
    let record = fs::read_to_string(&decision).unwrap();
    assert_eq!(
        record,
        format!(
            "{RUN} review approve {}\n",
            approve.split_whitespace().last().unwrap()
        )
    );
    for choice in ["approve", "decline", "changes"] {
        assert_eq!(repo.offline(&request(&pt, choice)).status.code(), Some(1));
    }
    assert_eq!(fs::read_to_string(&decision).unwrap(), record);
    for args in [
        format!("deliver --project . --run {RUN}"),
        format!(
            "deliver --project . --run {RUN} --approve {} --commit --push --draft-pr",
            approve.split_whitespace().last().unwrap()
        ),
    ] {
        assert!(!repo.offline(&args).status.success());
    }
    for action in ["refs", "push", "pr"] {
        assert!(!repo.0.join(action).exists());
    }
    assert!(repo.deliver("FAIL_PR", "no").status.success());
    let page = repo.delivered("en");
    assert!(page.contains("Human decision") && page.contains("Approved"));
    assert!(page.contains("data-state=\"review\""));
    assert!(page.contains("Merge unconfirmed"));
    assert!(!page.contains("Delivery and merge remain unconfirmed."));
    assert!(!page.contains("factory decide") && !page.contains("data-state=\"done\""));
}

#[test]
fn refusals_and_requested_changes_prevent_delivery_before_any_external_step() {
    for (choice, label) in [("decline", "Recusada"), ("changes", "Alterações pedidas")] {
        let repo = Fixture::new();
        let cmd = request(&repo.panel("pt"), choice);
        assert!(repo.offline(&cmd).status.success());
        let page = repo.panel("pt");
        assert!(page.contains(label));
        assert!(!page.contains("factory decide"));
        repo.stub("git", ": > \"$HOME/unexpected\"; exit 1");
        repo.stub("gh", ": > \"$HOME/unexpected\"; exit 1");
        assert!(!repo.deliver("FAIL_PR", "no").status.success());
        let record = repo.0.join(".factory").join(RUN).join("decision.txt");
        let text = fs::read_to_string(&record).unwrap();
        fs::write(&record, text.replace(choice, "approve")).unwrap();
        assert!(!repo.deliver("FAIL_PR", "no").status.success());
        assert!(repo.panel("en").contains("Invalid or stale decision"));
    }
}

#[test]
fn refuses_tampered_commands_and_replay_in_another_run() {
    let repo = Fixture::new();
    let dir = repo.0.join(".factory").join(RUN);
    let command = request(&repo.panel("en"), "approve");
    for altered in [
        command.replace("review", "plan"),
        command.replace("approve", "PRIVATE_MARKER"),
        command.replace("--confirm", "--approve"),
        command.split_once(" --confirm").unwrap().0.to_owned(),
    ] {
        assert_eq!(repo.offline(&altered).status.code(), Some(2));
    }
    for altered in [
        command.replace("approve", "decline"),
        command.replace(RUN, "../PRIVATE_MARKER"),
        format!("{command}a"),
    ] {
        assert_eq!(repo.offline(&altered).status.code(), Some(1));
    }
    let different = "factory.Different1";
    let moved = dir.with_file_name(different);
    fs::rename(&dir, &moved).unwrap();
    let other = command.replace(RUN, different);
    assert_eq!(repo.offline(&other).status.code(), Some(1));
    assert!(!moved.join("decision.txt").exists());
    fs::rename(&moved, &dir).unwrap();
    assert!(repo.offline(&command).status.success());
    fs::rename(&dir, &moved).unwrap();
    let page = repo.offline(&format!("board --project . --run {different} --lang en"));
    assert!(
        String::from_utf8(page.stdout)
            .unwrap()
            .contains("Invalid or stale decision")
    );
}

#[test]
fn refuses_incomplete_reports_and_tampered_or_linked_files() {
    let repo = Fixture::new();
    let dir = repo.0.join(".factory").join(RUN);
    let command = request(&repo.panel("en"), "approve");
    let report = dir.join("report.txt");
    let text = fs::read_to_string(&report).unwrap();
    for invalid in [
        text.replace("branch=main", "branch="),
        text.replace("revision=", "revision=1"),
        text.replace("revision=", "revision=PRIVATE_MARKER"),
        text.replace("goal_sha256=", "unknown="),
        text.replace("file=src/", "unknown="),
        text.replace("state=review_required", "state=failed"),
        text.replace("issue=8", "issue=8\nissue=9"),
        text.trim_end().to_owned(),
    ] {
        fs::write(&report, invalid).unwrap();
        assert!(!repo.panel("en").contains("factory decide"));
        assert_eq!(repo.offline(&command).status.code(), Some(1));
    }
    fs::write(&report, text.replace("elapsed_ms=1", "elapsed_ms=2")).unwrap();
    assert_eq!(repo.offline(&command).status.code(), Some(1));
    fs::write(&report, &text).unwrap();
    for path in [
        repo.0.join("src/a.mjs"),
        dir.join("base/src/a.mjs"),
        dir.join("candidate/src/a.mjs"),
        dir.join("change.patch"),
    ] {
        let original = fs::read(&path).unwrap();
        fs::write(&path, "PRIVATE_MARKER").unwrap();
        assert_eq!(repo.offline(&command).status.code(), Some(1));
        fs::write(path, original).unwrap();
    }
    for name in ["report.txt", "base", "candidate", "change.patch"] {
        let orig = dir.join(name);
        let moved = repo.0.join("saved");
        fs::rename(&orig, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &orig).unwrap();
        assert_eq!(repo.offline(&command).status.code(), Some(1), "{name}");
        fs::remove_file(orig).unwrap();
        fs::rename(moved, dir.join(name)).unwrap();
    }
    assert!(!dir.join("decision.txt").exists());
}

#[test]
fn refuses_stale_or_linked_evidence_before_resuming() {
    let repo = Fixture::new();
    let dir = repo.0.join(".factory").join(RUN);
    let command = request(&repo.panel("pt"), "approve");
    let outside = repo.0.join("outside");
    let decision = dir.join("decision.txt");
    std::os::unix::fs::symlink(&outside, &decision).unwrap();
    assert!(!repo.offline(&command).status.success());
    assert!(!outside.exists());
    assert!(repo.panel("pt").contains("Decisão inválida"));
    assert!(!repo.deliver("FAIL_PR", "no").status.success());
    fs::remove_file(&decision).unwrap();
    assert!(repo.offline(&command).status.success());
    let report = dir.join("report.txt");
    let text = fs::read_to_string(&report).unwrap();
    fs::write(&report, text.replace("elapsed_ms=1", "elapsed_ms=2")).unwrap();
    assert!(repo.panel("pt").contains("Decisão inválida"));
    assert!(!repo.deliver("FAIL_PR", "no").status.success());
    fs::write(&report, &text).unwrap();
    fs::write(dir.join("change.patch"), "PRIVATE_MARKER").unwrap();
    assert!(!repo.deliver("FAIL_PR", "no").status.success());
    for name in ["refs", "push", "pr"] {
        assert!(!repo.0.join(name).exists());
    }
}

#[test]
fn copying_the_same_report_and_id_to_a_new_run_directory_cannot_replay_consent() {
    let repo = Fixture::new();
    let dir = repo.0.join(".factory").join(RUN);
    let command = request(&repo.panel("en"), "approve");
    let old = repo.0.join("old");
    fs::rename(&dir, &old).unwrap();
    fs::create_dir(&dir).unwrap();
    for file in ["report.txt", "base", "candidate", "change.patch"] {
        fs::rename(old.join(file), dir.join(file)).unwrap();
    }
    assert_eq!(repo.offline(&command).status.code(), Some(1));
    assert!(!dir.join("decision.txt").exists());
    let fresh = request(&repo.panel("en"), "approve");
    assert_ne!(command, fresh);
    assert!(repo.offline(&fresh).status.success());
}

const LINK: &str = "https://github.com/team/tool/pull/11";

impl Fixture {
    fn delivered(&self, lang: &str) -> String {
        let out = self
            .command(env!("CARGO_BIN_EXE_factory"))
            .env("PATH", self.0.join("sentinels"))
            .args(["board", "--project", ".", "--lang", lang])
            .output()
            .unwrap();
        assert!(out.status.success());
        assert!(!self.0.join("unexpected").exists());
        let html = String::from_utf8(out.stdout).unwrap();
        assert_eq!(html.matches(&format!("href=\"{LINK}\"")).count(), 1);
        assert!(html.contains("rel=\"noopener noreferrer\""));
        assert!(html.contains("PR #11</a>"));
        let rest = html.replace(LINK, "");
        for marker in [
            "team/tool",
            "PRIVATE_MARKER",
            "export const",
            "factory decide",
        ] {
            assert!(!rest.contains(marker), "{marker}");
        }
        html
    }

    fn approve(&self) {
        let command = request(&self.panel("en"), "approve");
        assert!(self.offline(&command).status.success());
    }
}

#[test]
fn one_dated_link_survives_refresh_in_both_languages_without_replaying_delivery() {
    let repo = Fixture::new();
    repo.approve();
    let dir = repo.0.join(".factory").join(RUN);
    let unconfirmed = repo.panel("en");
    assert!(unconfirmed.contains("Delivery and merge remain unconfirmed."));
    assert!(!unconfirmed.contains("href=\"https://github.com/"));
    assert!(repo.deliver("FAIL_PR", "no").status.success());
    let file = dir.join("delivery.tsv");
    let bytes = fs::read(&file).unwrap();
    assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    let log = fs::read(repo.0.join("pr")).unwrap();
    for (lang, label) in [("pt", "criado em"), ("en", "created on")] {
        let page = repo.delivered(lang);
        assert!(page.contains(&format!("PR #11</a> {label} <time data-utc=")));
        assert_eq!(page, repo.delivered(lang));
    }
    assert_eq!(fs::read(&file).unwrap(), bytes);
    assert_eq!(fs::read(repo.0.join("pr")).unwrap(), log);
    let other = Fixture::new();
    other.approve();
    fs::copy(
        &file,
        other.0.join(".factory").join(RUN).join("delivery.tsv"),
    )
    .unwrap();
    assert!(!other.panel("en").contains("PR #11"));
    let valid = String::from_utf8(bytes).unwrap();
    let report = dir.join("report.txt");
    let original = fs::read_to_string(&report).unwrap();
    for field in [
        "patch_sha256=",
        "revision=",
        "issue=8",
        "repository=team/tool",
    ] {
        let changed = if field.ends_with('=') {
            format!(
                "{field}{}",
                "1".repeat(if field.starts_with("revision") {
                    40
                } else {
                    64
                })
            )
        } else {
            format!("{field}9")
        };
        let row = original
            .lines()
            .find(|line| line.starts_with(field))
            .unwrap();
        fs::write(&report, original.replace(row, &changed)).unwrap();
        assert!(!repo.panel("en").contains("PR #11"));
    }
    fs::write(&report, original).unwrap();
    for damage in [
        valid.replace("draft\t11", "draft\t12"),
        valid.trim_end().to_owned(),
        format!("{valid}extra\n"),
    ] {
        fs::write(&file, damage).unwrap();
        let page = repo.panel("en");
        assert!(page.contains("Push confirmed") && !page.contains("PR #"));
    }
    fs::write(&file, b"invalid\n").unwrap();
    assert!(!repo.panel("pt").contains("PR #11"));
    fs::remove_file(&file).unwrap();
    assert_eq!(unconfirmed, repo.panel("en"));
}

#[test]
fn unconfirmed_draft_keeps_only_the_push_and_a_manual_reconciliation_step() {
    for (key, value) in [
        ("FAIL_PR", "yes"),
        ("FAIL_PR", "timeout"),
        ("DRAFT_URL", "https://github.com/team/other/pull/11"),
        (
            "DRAFT_URL",
            "https://github.com/team/tool/pull/11?PRIVATE_MARKER",
        ),
        ("DRAFT_URL", "https://github.com.fake/team/tool/pull/11"),
        ("DRAFT_URL", "https://github.com/team/tool/pull/11\nother"),
    ] {
        let repo = Fixture::new();
        repo.approve();
        let out = repo.deliver(key, value);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&out.stderr).contains("PRIVATE_MARKER"));
        let page = repo.panel("pt");
        assert!(page.contains("Envio confirmado") && page.contains("Confirma o PR no GitHub"));
        assert!(repo.panel("en").contains("Push confirmed"));
        assert!(!page.contains("href=\"https://github.com/"));
        assert_eq!(
            fs::read_to_string(repo.0.join("push"))
                .unwrap()
                .lines()
                .count(),
            1
        );
    }
}

#[test]
fn receipt_write_failure_never_repeats_a_push_or_claims_a_draft() {
    let repo = Fixture::new();
    repo.approve();
    fs::create_dir(repo.0.join(".factory").join(RUN).join("delivery.tsv")).unwrap();
    let out = repo.deliver("FAIL_PR", "no");
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("GitHub"));
    assert!(!repo.0.join("pr").exists());
    assert!(!repo.panel("en").contains("PR #11"));
    assert_eq!(
        fs::read_to_string(repo.0.join("push"))
            .unwrap()
            .lines()
            .count(),
        1
    );
}

#[test]
fn a_new_attempt_keeps_the_older_draft_in_its_own_history() {
    let repo = Fixture::new();
    repo.approve();
    assert!(repo.deliver("FAIL_PR", "no").status.success());
    let latest = repo.0.join(".factory/factory.NewAttempt");
    fs::create_dir(&latest).unwrap();
    fs::write(
        latest.join("report.txt"),
        "profile=Node\nissue=8\nrepository=team/tool\nstate=failed\n",
    )
    .unwrap();
    let page = repo.delivered("en");
    let (card, history) = page.split_once("Attempt history</h3>").unwrap();
    assert!(!card.contains(LINK));
    let (_, old) = history.split_once(&format!("<code>{RUN}</code>")).unwrap();
    assert!(old.contains(LINK));
    let current = repo.offline("board --project . --run factory.NewAttempt");
    assert!(
        !String::from_utf8(current.stdout)
            .unwrap()
            .contains("PR #11")
    );
}

#[test]
fn confirmed_delivery_without_a_separate_decision_cannot_reopen_the_inbox() {
    let repo = Fixture::new();
    assert!(repo.panel("en").contains("Pending decisions <b>1</b>"));
    assert!(repo.deliver("FAIL_PR", "no").status.success());
    let board = repo.delivered("en");
    assert!(board.contains("Pending decisions <b>0</b>"));
    assert!(!board.contains("data-gate=\"proposal\""));
}

#[path = "decision/interactive.rs"]
mod interactive;
