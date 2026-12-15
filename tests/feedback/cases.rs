use super::*;

impl Project {
    fn review(&self, id: &str, action: &[&str]) -> Command {
        let mut cmd = self.select();
        cmd.args(["--review", id]).args(action);
        cmd
    }

    fn decide(&self, id: &str, action: &[&str]) -> String {
        let out = self.review(id, action).output().unwrap();
        assert!(out.status.success(), "exit {:?}", out.status.code());
        assert!(out.stderr.is_empty());
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(!text.contains("PRIVATE"));
        text
    }

    fn decision(&self, id: &str) -> PathBuf {
        self.dir().join(format!("case-{id}.txt"))
    }
}

fn proof(text: &str) -> &str {
    text.lines()
        .find_map(|s| s.strip_prefix("review_sha256="))
        .unwrap()
}

#[test]
fn links_a_reviewed_deadline_once_without_touching_feedback() {
    let p = Project::new();
    let id = p.submit();
    let before = fs::read(p.log()).unwrap();
    let found = p.decide(&id, &["--match", "#17"]);
    assert!(found.contains("case=qa-deadline\nversion=1\n"));
    assert!(found.contains("2500"));
    assert!(!p.decision(&id).exists());
    let link = ["--link", "qa-deadline", "1", proof(&found)];
    assert_eq!(p.decide(&id, &link), p.decide(&id, &link));
    let receipt = fs::read_to_string(p.decision(&id)).unwrap();
    assert!(receipt.contains("case=qa-deadline\nversion=1\n"));
    assert!(
        receipt.contains(
            "input_sha256=c7712b0789cbfefb2d67e8c2a0e75e916dbb3f0ac8a511b0dad6ed32fea0c214"
        )
    );
    assert_eq!(receipt.matches("feedback_id=").count(), 1);
    assert_eq!(fs::read(p.log()).unwrap(), before);
}

const WORKER: &str = "scope=src/catalog.mjs\ngoal=Test that a null name becomes a blank.\nsource=export const name = item => item.name;\n";
const KEY: &str = "id=null-name\nversion=1\norigin=synthetic\nrole=qa\nprofile=Node\ncriterion=CA-01\nsteps=Check null without changing valid names\nresult=detect defect\nevidence=Null returns the empty string\ncorrect=export const name = item => item.name ?? '';\nfaulty=export const name = item => String(item.name);\n";

fn draft(p: &Project, worker: &str, key: &str) {
    fs::write(p.dir().join("null.input"), worker).unwrap();
    fs::write(p.dir().join("null.key"), key).unwrap();
}

fn accept(preview: &str) -> [&str; 5] {
    let input = preview
        .lines()
        .find_map(|s| s.strip_prefix("input_sha256="))
        .unwrap();
    ["--draft", "null", "--accept", input, proof(preview)]
}

#[test]
fn accepts_only_the_exact_reviewed_node_draft_and_never_executes_it() {
    let p = Project::new();
    let id = p.submit();
    let history = fs::read(p.log()).unwrap();
    fs::write(p.0.join("secret"), "PRIVATE_PROJECT_SECRET").unwrap();
    for binary in ["node", "sh", "codex", "gh", "claude"] {
        let path = p.0.join(binary);
        fs::write(&path, "#!/bin/sh\n: > called\nexit 1\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    draft(&p, WORKER, KEY);
    let preview = p.decide(&id, &["--draft", "null"]);
    assert!(preview.contains("case=null-name\nversion=1\n"));
    assert!(!preview.contains("correct="));
    assert!(!p.decision(&id).exists());
    let confirm = accept(&preview);
    draft(&p, &WORKER.replace("a blank", "a space"), KEY);
    refused(&mut p.review(&id, &confirm), 1);
    draft(&p, WORKER, KEY.trim_end());
    refused(&mut p.review(&id, &confirm), 1);
    assert!(!p.decision(&id).exists());
    draft(&p, WORKER, KEY);
    let accepted = p.decide(&id, &confirm);
    assert!(accepted.contains("decision=accepted_offline"));
    assert_eq!(accepted, p.decide(&id, &confirm));
    assert!(!p.0.join("called").exists());
    assert_eq!(fs::read(p.log()).unwrap(), history);
    assert_eq!(
        fs::read_to_string(p.dir().join("null.input")).unwrap(),
        WORKER
    );
    assert_eq!(fs::read_to_string(p.dir().join("null.key")).unwrap(), KEY);
    let receipt = fs::read_to_string(p.decision(&id)).unwrap();
    assert!(receipt.contains(&format!("feedback_id={id}")));
    assert!(!receipt.contains("PRIVATE"));
    assert!(!receipt.contains("correct="));
}

#[test]
fn mismatched_expectations_need_fresh_review_and_declined_feedback_stays_out() {
    let p = Project::new();
    let original = p.submit();
    let found = p.decide(&original, &["--match", "#17"]);
    for args in [
        vec!["--link", "qa-order", "1", proof(&found)],
        vec!["--link", "qa-deadline", "2", proof(&found)],
        vec!["--match", "#999"],
        vec!["--link", "qa-deadline", "1"],
    ] {
        refused(&mut p.review(&original, &args), 1);
    }
    assert!(!p.decision(&original).exists());
    fs::write(
        p.input(),
        format!(
            "{}supersedes={original}\n",
            INPUT.replace("two seconds", "three seconds")
        ),
    )
    .unwrap();
    let changed = p.submit();
    let link = ["--link", "qa-deadline", "1", proof(&found)];
    refused(&mut p.review(&original, &link), 1);
    refused(&mut p.review(&changed, &link), 1);
    let rechecked = p.decide(&changed, &["--match", "#17"]);
    assert_ne!(proof(&found), proof(&rechecked));
    assert_eq!(p.decide(&changed, &["--decline"]), "decision=declined\n");
    let decision = p.decision(&changed);
    let before = fs::read_to_string(&decision).unwrap();
    refused(
        &mut p.review(&changed, &["--link", "qa-deadline", "1", proof(&rechecked)]),
        1,
    );
    draft(&p, WORKER, KEY);
    let draft = p.decide(&changed, &["--draft", "null"]);
    refused(&mut p.review(&changed, &accept(&draft)), 1);
    assert_eq!(fs::read_to_string(&decision).unwrap(), before);
    assert_eq!(
        decision.metadata().unwrap().permissions().mode() & 0o777,
        0o600
    );
    fs::set_permissions(&decision, fs::Permissions::from_mode(0o644)).unwrap();
    refused(&mut p.review(&changed, &["--decline"]), 1);
}

#[test]
fn refuses_altered_or_unrelated_private_feedback() {
    let p = Project::new();
    let q = Project::new();
    let id = p.submit();
    let qid = q.submit();
    assert_ne!(id, qid);
    refused(&mut q.review(&id, &["--decline"]), 1);
    let note = fs::read_to_string(p.log()).unwrap();
    fs::write(p.log(), note.replace("PRIVATE_NOTE", "changed")).unwrap();
    refused(&mut p.review(&id, &["--decline"]), 1);
    assert!(!p.decision(&id).exists());
    assert!(!q.decision(&id).exists());
}

#[test]
fn refuses_missing_answers_invalid_versions_paths_or_duplicate_catalogue_cases() {
    let p = Project::new();
    let id = p.submit();
    for key in [
        KEY.replace("detect defect", ""),
        KEY.replace("version=1", "version=0"),
        KEY.replace("null-name", "qa-order"),
        KEY.replace("null-name", "bad/name"),
        KEY.replace("synthetic", "user"),
        KEY.replace("CA-01", "unknown"),
        KEY.replace("String(item.name)", "item.name ?? ''"),
        KEY.replace("correct=", "missing="),
        format!("{KEY}extra=PRIVATE\n"),
    ] {
        draft(&p, WORKER, &key);
        refused(&mut p.review(&id, &["--draft", "null"]), 1);
    }
    for path in [
        "src/../other.mjs",
        "tests/check.mjs",
        "/src/catalog.mjs",
        "src/main.rs",
    ] {
        draft(&p, &WORKER.replace("src/catalog.mjs", path), KEY);
        refused(&mut p.review(&id, &["--draft", "null"]), 1);
    }
    draft(&p, WORKER, KEY);
    refused(&mut p.review(&id, &["--draft", "../null"]), 1);
    fs::write(p.dir().join(".input"), WORKER).unwrap();
    fs::write(p.dir().join(".key"), KEY).unwrap();
    refused(&mut p.review(&id, &["--draft", ""]), 1);
    refused(
        &mut p.review(&id, &["--draft", "null", "--accept", "missing"]),
        1,
    );
    let input = p.dir().join("null.input");
    fs::remove_file(&input).unwrap();
    symlink(p.input(), input).unwrap();
    refused(&mut p.review(&id, &["--draft", "null"]), 1);
    assert!(!p.decision(&id).exists());
}

#[test]
fn numeric_notes_do_not_block_version_or_criterion_metadata() {
    let p = Project::new();
    fs::write(
        p.input(),
        "category=missed_requirement\nexpected=1\nobserved=0\n",
    )
    .unwrap();
    let id = p.submit();
    draft(&p, WORKER, KEY);
    assert!(p.decide(&id, &["--draft", "null"]).contains("version=1"));
}

#[test]
fn a_read_only_run_never_claims_to_have_saved_a_decision() {
    let p = Project::new();
    let id = p.submit();
    fs::set_permissions(p.dir(), fs::Permissions::from_mode(0o500)).unwrap();
    let result = p.review(&id, &["--decline"]).output().unwrap();
    fs::set_permissions(p.dir(), fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(result.status.code(), Some(1));
    assert!(result.stdout.is_empty());
    assert!(!p.decision(&id).exists());
}

#[test]
fn rejects_sentinels_hidden_references_and_raw_notes_in_the_reusable_case() {
    let p = Project::new();
    let id = p.submit();
    for secret in [
        "Deadline of two seconds",
        "PRIVATE_NOTE",
        "SECRET_TOKEN",
        ".factory/other",
        ID,
        &id,
        "REQUEST_CHANGES",
        "detect defect",
        "Null returns the empty string",
        "export const name = item => String(item.name);",
        "export const name = item => item.name ?? '';",
        "CA-01",
    ] {
        draft(&p, &WORKER.replace("a blank", secret), KEY);
        refused(&mut p.review(&id, &["--draft", "null"]), 1);
    }
    draft(
        &p,
        WORKER,
        &KEY.replace("Null returns", "Deadline of two seconds"),
    );
    refused(&mut p.review(&id, &["--draft", "null"]), 1);
    assert!(!p.decision(&id).exists());
}
