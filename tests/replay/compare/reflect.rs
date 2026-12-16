use super::*;

const FIRST: &str = "factory.Example123";
const SECOND: &str = "factory.Example124";
const RETRY: &str = "factory.Example125";
const SOURCE: &str = "8cf8bc943e10782bc93f8f532a8c1b882d5178b5940a34c3ebe3cc75acb0be9a";
const COMMAND: [&str; 11] = [
    "reflect",
    "--project",
    "project",
    "--role",
    "reviewer",
    "--skill",
    "ponytail",
    "--case",
    "review-a",
    "--evidence",
    "project/.factory/approved.tsv",
];
const PANEL: [&str; 10] = [
    "--max-calls",
    "3",
    "--slots",
    "1",
    "--allow",
    "claude@Anthropic",
    "--limit",
    "claude@Anthropic",
    "--share-proposal",
    "claude@Anthropic",
];

fn local(w: &Workspace, tail: &[&str], code: i32) -> String {
    let out = w.invoke(&[&["preview"][..], &COMMAND, tail].concat(), code);
    for marker in [
        "PRIVATE",
        "repository=",
        "expected=",
        "observed=",
        "src/",
        "factory.Example",
    ] {
        assert!(!out.contains(marker), "{out}");
    }
    out
}

fn feedback(w: &Workspace, run: &str, hash: &str, tail: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_factory"))
        .current_dir(&w.0)
        .env("PATH", w.0.join("bin"))
        .args([
            "feedback",
            "--project",
            "project",
            "--run",
            run,
            "--report",
            hash,
        ])
        .args(tail)
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

fn occurrence(w: &Workspace, run: &str, issue: u32) -> String {
    let dir = format!("project/.factory/{run}");
    fs::create_dir_all(w.0.join(&dir)).unwrap();
    let report = format!(
        "profile=Rust\nrepository=PRIVATE/project\nissue={issue}\nbase_sha256={}\nbase_passed=5\nbase_satisfied=false\ndispatch=reviewer\nreview=approved\nstate=review_required\n",
        "a".repeat(64)
    );
    let name = format!("{dir}/report.txt");
    manifest(w, &name, &report);
    let digest_report = digest(&w.0.join(name));
    let header = format!("v1\trun\t{run}\t-\n");
    let stages = format!(
        "{header}begin\tbase\t-\t-\nend\tok\t1\nbegin\tworker\treviewer\tclaude\nend\tok\t1\n"
    );
    let usage = format!("{header}worker\treviewer\tclaude\tAnthropic\t-\t-\t-\t-\t-\t-\t-\n");
    let body = format!(
        "{header}reviewer\tclaude@Anthropic\tplanned,sent,verified\t1\tponytail\tv1\t{SOURCE}\tdefault\n"
    );
    manifest(w, &format!("{dir}/stages-v1.tsv"), &stages);
    manifest(w, &format!("{dir}/usage-{run}.tsv"), &usage);
    manifest(w, "synthetic", &format!("{body}\0{stages}\0{usage}"));
    let sealed = format!("{body}sha256={}\n", digest(&w.0.join("synthetic")));
    manifest(w, &format!("{dir}/skills-{run}.tsv"), &sealed);
    let input = format!("{dir}/input.txt");
    manifest(
        w,
        &input,
        "category=missed_requirement\nrole=reviewer\ncriterion=CA-01\nexpected=PRIVATE_EXPECTED\nobserved=PRIVATE_ACTUAL\n",
    );
    let id = field(
        &feedback(w, run, &digest_report, &["--input", &input]),
        "feedback_id",
    );
    let choices = feedback(
        w,
        run,
        &digest_report,
        &["--review", &id, "--match", "docs/examples/count.rs"],
    );
    let proof = field(
        choices.split_once("case=review-a\n").unwrap().1,
        "review_sha256",
    );
    feedback(
        w,
        run,
        &digest_report,
        &["--review", &id, "--link", "review-a", "1", &proof],
    );
    format!("{run}\t{digest_report}\t{id}\n")
}

fn evidence(w: &Workspace) -> String {
    let rows = occurrence(w, FIRST, 12) + &occurrence(w, SECOND, 13);
    manifest(w, COMMAND[10], &rows);
    rows
}

#[test]
fn reflect_needs_two_distinct_reviewed_tasks_for_one_sent_version() {
    let w = fixture();
    let rows = evidence(&w);
    let retry = occurrence(&w, RETRY, 12);
    let first = rows.lines().next().unwrap();
    let catalogue = w.invoke(&["skills", "list"], 0);
    for bad in [
        "".into(),
        format!("{first}\n"),
        format!("{first}\n{first}\n"),
        format!("{first}\n{retry}"),
        format!("{rows}PRIVATE_NOTE\n"),
    ] {
        manifest(&w, COMMAND[10], &bad);
        assert!(!local(&w, &[], 1).contains("addition="));
    }
    manifest(&w, COMMAND[10], &(rows + &retry));
    let out = local(&w, &[], 0);
    for marker in [
        "stage=reflect",
        "calls=0",
        "activated=false",
        "human_review=required",
        "role=reviewer",
        "skill=ponytail",
        "version=v1",
        SOURCE,
        "evidence_sha256=",
        "proposal_sha256=",
        "new_sha256=",
        "tasks=2",
        "attempts=3",
        "category=missed_requirement",
        "criterion=CA-01",
        "regression=review-a",
        "Reject extra arguments",
        "addition=For CA-01,",
    ] {
        assert!(out.contains(marker), "{marker} missing from {out}");
    }
    assert_eq!(out.matches("addition=").count(), 1);
    assert!(field(&out, "addition").starts_with("For CA-01, trace the required behavior"));
    assert_eq!(
        field(&out, "evidence_sha256"),
        digest(&w.0.join(COMMAND[10]))
    );
    assert_eq!(catalogue, w.invoke(&["skills", "list"], 0));
    assert!(!w.0.join("bin/claude.calls").exists());
    assert_eq!(
        fs::read_dir(w.0.join("project/.factory")).unwrap().count(),
        4
    );
}

#[test]
fn reflect_rejects_stale_skills_decisions_evidence_and_another_project() {
    let w = fixture();
    let rows = evidence(&w);
    let id = rows
        .lines()
        .next()
        .unwrap()
        .split('\t')
        .next_back()
        .unwrap();
    let dir = w.0.join(format!("project/.factory/{FIRST}"));
    for file in [
        "feedback.tsv".into(),
        "report.txt".into(),
        format!("skills-{FIRST}.tsv"),
        format!("case-{id}.txt"),
    ] {
        let path = dir.join(file);
        let before = fs::read_to_string(&path).unwrap();
        fs::write(&path, format!("{before}PRIVATE_STALE\n")).unwrap();
        local(&w, &[], 1);
        fs::write(path, before).unwrap();
    }
    for (index, value) in [
        (3, "--wrong"),
        (5, "--wrong"),
        (7, "--wrong"),
        (9, "--wrong"),
        (4, "engineer"),
        (6, "ub-mode"),
        (8, "review-b"),
    ] {
        let mut args = COMMAND;
        args[index] = value;
        w.invoke(&[&["preview"][..], &args].concat(), 1);
    }
    let path = w.0.join(COMMAND[10]);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    local(&w, &[], 1);
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::rename(w.0.join("project"), w.0.join("other")).unwrap();
    let mut args = COMMAND;
    args[2] = "other";
    args[10] = "other/.factory/approved.tsv";
    w.invoke(&[&["preview"][..], &args].concat(), 1);
    assert!(!w.0.join("bin/claude.calls").exists());
}

fn approve_panel(w: &Workspace, hash: &str, code: i32) -> String {
    w.invoke(
        &[&["select", "--approve", hash][..], &COMMAND, &PANEL].concat(),
        code,
    )
}

#[test]
fn reflect_requires_separate_consent_and_collects_three_independent_findings() {
    let w = fixture();
    evidence(&w);
    fs::create_dir(w.0.join("project/src")).unwrap();
    for file in [
        "project/src/private.rs",
        "history",
        "unrelated-chat",
        "plugin",
        "personal",
    ] {
        fs::write(w.0.join(file), "PRIVATE_SOURCE").unwrap();
    }
    let agent = w.0.join("bin/claude");
    fs::write(
        &agent,
        r#"#!/bin/sh
set -eu
input=$(/bin/cat)
case "$input" in
  *"seat=scope"*) seat=scope;;
  *"seat=regression"*) seat=regression;;
  *"seat=privacy"*) seat=privacy;;
  *) exit 5;;
esac
echo "$seat" >> "$0.calls"
printf '%s' "$input" > "$0.$seat"
pwd > "$0.$seat.cwd"
printf 'APPROVE\nfinding-%s' "$seat"
"#,
    )
    .unwrap();
    let plain = local(&w, &[], 0);
    let panel = local(&w, &PANEL, 0);
    let hash = field(&panel, "selection_sha256");
    assert!(panel.contains("calls=3") && panel.contains("max_concurrency=1"));
    for (i, v) in [
        (1, "2"),
        (1, "4"),
        (3, "2"),
        (5, "none"),
        (7, "local"),
        (9, "codex@OpenAI"),
    ] {
        let mut bad = PANEL;
        bad[i] = v;
        local(&w, &bad, 1);
        w.invoke(
            &[&["select", "--approve", &hash][..], &COMMAND, &bad].concat(),
            1,
        );
    }
    approve_panel(&w, &field(&plain, "proposal_sha256"), 1);
    // Keep the addition and the counts fixed but replace one observation by another approved run.
    let rows = fs::read_to_string(w.0.join(COMMAND[10])).unwrap();
    let changed = occurrence(&w, RETRY, 12) + rows.split_once('\n').unwrap().1;
    manifest(&w, COMMAND[10], &changed);
    let fresh = local(&w, &PANEL, 0);
    assert_eq!(field(&fresh, "addition"), field(&plain, "addition"));
    assert_ne!(
        field(&fresh, "proposal_sha256"),
        field(&plain, "proposal_sha256")
    );
    assert_ne!(field(&fresh, "selection_sha256"), hash);
    approve_panel(&w, &hash, 1);
    manifest(&w, COMMAND[10], &rows);
    assert!(!w.0.join("bin/claude.calls").exists());
    let out = approve_panel(&w, &hash, 0);
    assert!(out.contains("coverage=complete calls_started=3") && out.contains("activated=false"));
    approve_panel(&w, &hash, 1);
    assert_eq!(
        fs::read_to_string(w.0.join("bin/claude.calls")).unwrap(),
        "scope\nregression\nprivacy\n"
    );
    let report =
        fs::read_to_string(w.0.join(format!("project/.factory/reflect-{hash}.txt"))).unwrap();
    let mut sessions = std::collections::BTreeSet::new();
    for seat in ["scope", "regression", "privacy"] {
        let prompt = fs::read_to_string(w.0.join(format!("bin/claude.{seat}"))).unwrap();
        assert!(
            prompt.contains(&field(&plain, "addition"))
                && prompt.contains(&field(&plain, "new_sha256"))
        );
        for private in [
            "PRIVATE",
            "factory.Example",
            "finding-",
            ".factory",
            "feedback_id=",
        ] {
            assert!(!prompt.contains(private));
        }
        assert!(report.contains(&format!("finding-{seat}")));
        assert!(
            sessions
                .insert(fs::read_to_string(w.0.join(format!("bin/claude.{seat}.cwd"))).unwrap())
        );
    }
    for file in [
        "project/src/private.rs",
        "history",
        "unrelated-chat",
        "plugin",
        "personal",
    ] {
        assert_eq!(
            fs::read_to_string(w.0.join(file)).unwrap(),
            "PRIVATE_SOURCE"
        );
    }
}

#[test]
fn reflect_a_matched_simulation_cannot_activate_a_revision() {
    let w = fixture();
    evidence(&w);
    let draft = local(&w, &[], 0);
    let target = trial(&w, &options(), "APPROVE");
    manifest(&w, "a.tsv", &entry(&w, &target));
    let current =
        fs::read_to_string(w.0.join(format!("target/replays/{target}/skill.txt"))).unwrap();
    let proposed = format!("{current}\n{}", field(&draft, "addition"));
    let second = trial(&w, &options(), "APPROVE");
    manifest(&w, "b.tsv", &previous(&w, &second, "v1", &proposed));
    let args = ["--left", "a.tsv", "--right", "b.tsv"];
    let result = local(&w, &args, 0);
    for marker in [
        "pairs=1",
        "origin=simulated_declared",
        "activated=false",
        "human_review=required",
        &field(&draft, "new_sha256"),
    ] {
        assert!(result.contains(marker), "{result}");
    }
    assert_eq!(draft, local(&w, &[], 0));
    local(&w, &["--left", "a.tsv", "--other", "b.tsv"], 1);
    local(&w, &["--other", "a.tsv", "--right", "b.tsv"], 1);
    local(&w, &["--left", "b.tsv", "--right", "a.tsv"], 1);
    let valid = fs::read_to_string(w.0.join("b.tsv")).unwrap();
    manifest(&w, "b.tsv", &valid.replace("simulated", "live"));
    local(&w, &args, 1);
    let unrelated = trial(&w, &options(), "APPROVE");
    manifest(
        &w,
        "b.tsv",
        &previous(&w, &unrelated, "v1", "Unrelated change"),
    );
    local(&w, &args, 1);
    assert_eq!(
        fs::read_to_string(w.0.join("bin/claude.calls")).unwrap(),
        "called\ncalled\ncalled\n"
    );
}

#[test]
fn reflect_refusal_or_withdrawal_never_changes_the_active_version() {
    let w = fixture();
    evidence(&w);
    client(&w, "claude", "echo REQUEST_CHANGES");
    let initial = w.invoke(&["skills", "list"], 0);
    let draft = local(&w, &PANEL, 0);
    let hash = field(&draft, "selection_sha256");
    let out = approve_panel(&w, &hash, 1);
    assert!(out.contains("coverage=incomplete calls_started=1") && out.contains("activated=false"));
    assert!(
        !w.0.join(format!("project/.factory/reflect-{hash}.txt"))
            .exists()
    );
    let marker = format!(
        "project/.factory/reflect-{}.withdrawn",
        field(&draft, "proposal_sha256")
    );
    manifest(&w, &marker, "withdrawn\n");
    local(&w, &[], 1);
    local(&w, &PANEL, 1);
    assert_eq!(
        fs::read_to_string(w.0.join("bin/claude.calls")).unwrap(),
        "called\n"
    );
    assert_eq!(initial, w.invoke(&["skills", "list"], 0));
}

#[test]
fn reflect_reordering_or_duplicate_rows_cannot_bypass_withdrawal() {
    let w = fixture();
    let rows = evidence(&w);
    let initial = local(&w, &[], 0);
    let mut reversed = rows.lines().rev().collect::<Vec<_>>().join("\n");
    reversed.push('\n');
    manifest(&w, COMMAND[10], &(reversed + &rows));
    assert_eq!(local(&w, &[], 0), initial);
    manifest(
        &w,
        &format!(
            "project/.factory/reflect-{}.withdrawn",
            field(&initial, "proposal_sha256")
        ),
        "withdrawn\n",
    );
    local(&w, &[], 1);
}

#[test]
fn reflect_disallows_unrelated_reviews_and_unlabelled_requests() {
    let w = fixture();
    let rows = evidence(&w);
    let record = local(&w, &[], 0);
    let hash = field(&record, "proposal_sha256");
    w.invoke(&[&["select", "--approve", &hash][..], &COMMAND].concat(), 1);
    for tail in [&["--left"][..], &["--max-calls", "3"], &PANEL[..8]] {
        local(&w, tail, 1);
    }
    for i in [0, 2, 4, 6, 8] {
        let mut bad = PANEL;
        bad[i] = "--bad";
        local(&w, &bad, 1);
    }
    // Even when both replacements agree, neither can inherit the link of a superseded note.
    for row in rows.lines() {
        let parts = row.split('\t').collect::<Vec<_>>();
        let update = format!("project/.factory/{}/input.txt", parts[0]);
        manifest(
            &w,
            &update,
            &format!(
                "category=missed_requirement\nrole=reviewer\ncriterion=CA-01\nexpected=PRIVATE_EXPECTED\nobserved=PRIVATE_NEW\nsupersedes={}\n",
                parts[2]
            ),
        );
        feedback(&w, parts[0], parts[1], &["--input", &update]);
        local(&w, &[], 1);
    }
    assert!(!w.0.join("bin/claude.calls").exists());
}

#[test]
fn reflect_rechecks_the_reviewed_evidence_before_a_second_call() {
    let w = fixture();
    evidence(&w);
    client(
        &w,
        "claude",
        r#"echo PRIVATE_CHANGE >> "${0%/*}/../project/.factory/approved.tsv"
printf 'APPROVE\nfirst'"#,
    );
    let selected = local(&w, &PANEL, 0);
    let hash = field(&selected, "selection_sha256");
    let out = approve_panel(&w, &hash, 1);
    assert!(out.contains("coverage=incomplete calls_started=1"));
    assert_eq!(
        fs::read_to_string(w.0.join("bin/claude.calls")).unwrap(),
        "called\n"
    );
    assert!(
        !w.0.join(format!("project/.factory/reflect-{hash}.txt"))
            .exists()
    );
}
