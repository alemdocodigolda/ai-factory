use super::selection::{command, plan, planned, preview, project, record, result, stage, value};
#[path = "local_run.rs"]
mod local_run;
use super::*;

const TEST: &str = "import test from 'node:test'; import assert from 'node:assert/strict'; import {value} from '../src/a.mjs'; test('check',()=>assert.equal(value,1));";
const BEFORE: &str = "export const value = 0;\n";
const CHANGE: &str = "EDIT src/a.mjs\nexport const value = 0;\nWITH\nexport const value = 1;\nEND EDIT";

#[test]
fn aligned_run_keeps_role_notes_and_separate_human_review() {
    let p = project();
    node_project(&p);
    fs::write(p.0.join("src/a.mjs"), BEFORE).unwrap();
    fs::write(p.0.join("case.mjs"), TEST).unwrap();
    fs::write(
        p.0.join("team"),
        "engineer dev codex | Keep the API\nreviewer check claude | Verify the test\n",
    )
    .unwrap();
    fs::write(p.0.join("decisions.txt"), "").unwrap();
    fs::set_permissions(p.0.join("decisions.txt"), fs::Permissions::from_mode(0o600)).unwrap();
    let id = align::save(
        &p,
        "profile=node\nsource=manual\nmanager=none\nlimit=codex@OpenAI,claude@Anthropic\nsecurity=optional\nguidance=PRIVATE_HINT\n",
    );
    let mut run = stage("run", "2");
    run.extend([
        "--team",
        "team",
        "--accept",
        "case.mjs",
        "--file",
        "src/a.mjs",
        "--issue",
        "13",
    ]);
    let run = align::aligned(run, &id);
    let hash = preview(&p, &run);
    result(
        command(&p, &hash, &run)
            .env("CODEX", CHANGE)
            .env("CLAUDE", "APPROVE"),
        0,
    );
    for (worker, own_note) in [("codex", "Keep the API"), ("claude", "Verify the test")] {
        let prompt = read(p.0.join(worker));
        assert!(prompt.contains(&format!("Project guidance: PRIVATE_HINT {own_note}\n")));
    }
    assert!(report(&p, &hash).ends_with("state=review_required\n"));
    assert_eq!(read(p.0.join("src/a.mjs")), BEFORE);
}

fn report(p: &Project, hash: &str) -> String {
    let proof = record(p, hash);
    let id = value(&proof, "trace=").split('\t').nth(2).unwrap();
    let dir = p.0.join(".factory").join(id);
    let path = dir.join("report.txt");
    assert_eq!(value(&proof, "output_sha256="), digest(&path));
    assert_eq!(
        value(&proof, "usage_sha256="),
        digest(&dir.join(format!("usage-{id}.tsv")))
    );
    assert_eq!(
        value(&proof, "stages_sha256="),
        digest(&dir.join("stages-v1.tsv"))
    );
    assert_eq!(value(&proof, "environment_sha256=").len(), 64);
    read(path)
}

#[test]
fn approved_stages_do_not_grant_test_or_delivery_approval() {
    let p = project();
    node_project(&p);
    fs::write(p.0.join("src/a.mjs"), BEFORE).unwrap();
    let args = plan();
    result(&mut command(&p, &preview(&p, &args), &args), 0);
    let dir = p.plans()[0].parent().unwrap().to_owned();
    let id = dir.file_name().unwrap().to_str().unwrap();
    let scope = digest(&dir.join("plan.txt"));
    let qa = planned("qa", id, &scope);
    let qa_hash = preview(&p, &qa);
    result(
        command(&p, &qa_hash, &qa).env("CODEX", format!("ACCEPTANCE\n{TEST}")),
        0,
    );
    let review = digest(&dir.join("review.txt"));
    let run = planned("run", id, &review);
    let hash = preview(&p, &run);
    result(&mut command(&p, &hash, &planned("run", id, &scope)), 1);
    result(&mut command(&p, &qa_hash, &run), 1);
    let test = dir.join("acceptance.test.mjs");
    let content = read(&test);
    fs::write(&test, "changed").unwrap();
    result(&mut command(&p, &hash, &run), 1);
    fs::write(&test, &content).unwrap();
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\n");
    let out = result(
        command(&p, &hash, &run)
            .env("CODEX", CHANGE)
            .env("CLAUDE", "APPROVE"),
        0,
    );
    assert!(out.contains("review_required"));
    assert_eq!(
        read(p.0.join("calls")),
        "codex\nclaude\ncodex\ncodex\nclaude\n"
    );
    let proof = record(&p, &hash);
    assert_eq!(proof.matches("dispatch=").count(), 2);
    assert_eq!(value(&proof, "trace=").split('\t').next_back().unwrap(), id);
    let text = report(&p, &hash);
    assert_eq!(value(&text, "review_sha256="), review);
    assert!(text.ends_with("state=review_required\n"));
    assert_eq!(read(p.0.join("src/a.mjs")), BEFORE);
    assert_eq!(read(test), content);
    assert_eq!(read(p.0.join("src/b.mjs")), "PRIVATE_CONTENT");
}

#[test]
fn protected_refusals_and_client_changes_stop_before_review() {
    for (script, calls, status) in [
        (
            r#"echo '# replaced' >> "$HOME/bin/claude"; printf %s "$CODEX""#,
            "codex\n",
            "unavailable",
        ),
        (r#"printf %s "$CODEX""#, "codex\nclaude\n", "not_approved"),
    ] {
        let p = project();
        node_project(&p);
        p.stub("codex", script);
        fs::write(p.0.join("src/a.mjs"), BEFORE).unwrap();
        fs::write(p.0.join("case.mjs"), TEST).unwrap();
        fs::write(
            p.0.join("team"),
            "engineer e codex\nsecurity s claude\nreviewer r claude",
        )
        .unwrap();
        let mut args = stage("run", "3");
        args.splice(12..14, ["--require-security"]);
        args.extend([
            "--team",
            "team",
            "--accept",
            "case.mjs",
            "--file",
            "src/a.mjs",
            "Count",
        ]);
        let hash = preview(&p, &args);
        result(
            command(&p, &hash, &args)
                .env("CODEX", CHANGE)
                .env("CLAUDE", "REQUEST_CHANGES"),
            1,
        );
        assert_eq!(read(p.0.join("calls")), calls);
        let text = report(&p, &hash);
        assert_eq!(value(&text, "security_decision="), status);
        for log in [&text, &record(&p, &hash)] {
            assert_eq!(log.matches("dispatch=").count(), calls.lines().count());
        }
        assert_eq!(read(p.0.join("src/a.mjs")), BEFORE);
    }
}

#[test]
fn manual_satisfied_base_uses_no_calls_and_consumes_one_approval() {
    let p = project();
    node_project(&p);
    p.stub("gh", r#"echo called > "$HOME/github"; exit 1"#);
    fs::write(p.0.join("src/a.mjs"), "export const value = 1;\n").unwrap();
    fs::write(p.0.join("case.mjs"), TEST).unwrap();
    let mut args = stage("run", "2");
    args.drain(12..14);
    args.extend([
        "--preset",
        "default",
        "--accept",
        "case.mjs",
        "--file",
        "src/a.mjs",
        "Count",
    ]);
    let hash = preview(&p, &args);
    let mut protected = args.clone();
    protected.insert(12, "--require-security");
    result(&mut command(&p, &hash, &protected), 1);
    let text = result(&mut command(&p, &hash, &args), 0);
    assert!(text.contains("already_satisfied"));
    result(&mut command(&p, &hash, &args), 1);
    assert!(!p.0.join("calls").exists());
    assert!(!p.0.join("github").exists());
    let receipt = record(&p, &hash);
    assert_eq!(receipt.matches("assignment=").count(), 2);
    assert!(!receipt.contains("dispatch="));
    assert!(report(&p, &hash).ends_with("state=already_satisfied\n"));
}

#[test]
fn rust_base_is_checked_in_isolation_before_the_first_call() {
    let p = project();
    rust_project(&p);
    let src = "pub fn value() -> u8 { 1 }\n";
    fs::write(p.0.join("src/lib.rs"), src).unwrap();
    let check = "#[test] fn check() { assert_eq!(probe::value(), 1); }";
    fs::write(p.0.join("tests/suite.rs"), check).unwrap();
    fs::write(p.0.join("case.rs"), check).unwrap();
    let mut args = stage("run", "2");
    args.drain(12..14);
    args.extend([
        "--preset",
        "default",
        "--accept",
        "case.rs",
        "--file",
        "src/lib.rs",
        "Count",
    ]);
    let hash = preview(&p, &args);
    result(&mut command(&p, &hash, &args), 0);
    assert!(report(&p, &hash).ends_with("state=already_satisfied\n"));
    let receipt = record(&p, &hash);
    assert_eq!(value(&receipt, "profile="), "Rust");
    assert!(!receipt.contains("dispatch="));
    assert!(!p.0.join("calls").exists());
    assert_eq!(read(p.0.join("src/lib.rs")), src);
}

#[test]
fn manual_issue_is_rechecked_before_executing_a_reviewed_run() {
    let p = project();
    node_project(&p);
    fs::write(p.0.join("src/a.mjs"), BEFORE).unwrap();
    fs::write(p.0.join("case.mjs"), TEST).unwrap();
    let mut args = stage("run", "2");
    args.extend([
        "--preset",
        "default",
        "--accept",
        "case.mjs",
        "--file",
        "src/a.mjs",
        "--issue",
        "13",
    ]);
    let hash = preview(&p, &args);
    result(command(&p, &hash, &args).env("GOAL", "Revised remotely"), 1);
    assert!(record(&p, &hash).ends_with("stop_reason=approval_refused\nstate=failed\n"));
    assert!(!p.0.join("calls").exists());
    args.splice(11..11, ["--attempt", "retry"]);
    let next = preview(&p, &args);
    assert_ne!(hash, next);
    result(command(&p, &next, &args).env("CODEX", "REQUEST_CHANGES"), 1);
    assert_eq!(read(p.0.join("calls")), "codex\n");
    assert!(report(&p, &next).ends_with("state=failed\n"));
    assert_eq!(read(p.0.join("src/a.mjs")), BEFORE);
}

#[test]
fn comparing_two_selections_counts_a_refusal_and_never_asks_another_worker() {
    let p = project();
    node_project(&p);
    p.stub("gh", r#"echo called > "$HOME/github"; exit 1"#);
    fs::write(p.0.join("src/a.mjs"), BEFORE).unwrap();
    fs::write(p.0.join("case.mjs"), TEST).unwrap();
    let mut args = stage("run", "2");
    args.drain(12..14);
    args.extend([
        "--preset",
        "default",
        "--accept",
        "case.mjs",
        "--file",
        "src/a.mjs",
        "Count",
    ]);
    let first = preview(&p, &args);
    result(
        command(&p, &first, &args)
            .env("CODEX", CHANGE)
            .env("CLAUDE", "APPROVE"),
        0,
    );
    args.splice(12..12, ["--attempt", "refused"]);
    let next = preview(&p, &args);
    result(command(&p, &next, &args).env("CODEX", "REQUEST_CHANGES"), 1);
    let summary = result(
        p.cli().args([
            "compare",
            "--project",
            ".",
            "--baseline",
            &first,
            "--candidate",
            &next,
        ]),
        0,
    );
    for marker in [
        "comparison=matched stage=run profile=Node",
        "checks=passed human=pending",
        "state=failed stop=approval_refused",
        "ceiling_reduction=0 call_reduction=1",
        "verdict=regression",
    ] {
        assert!(summary.contains(marker), "{marker} missing from {summary}");
    }
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\n");
    assert_eq!(read(p.0.join("src/a.mjs")), BEFORE);
    assert!(!p.0.join("github").exists());
}
