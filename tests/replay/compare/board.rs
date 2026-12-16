use super::*;
use std::os::unix::fs::{MetadataExt, symlink};

const SELECT: &str = "demo/.factory/trials.tsv";
const LEFT: &str = "demo/.factory/trials-left.tsv";
const RIGHT: &str = "demo/.factory/trials-right.tsv";

fn select(w: &Workspace, role: &str, a: &str, b: &str) {
    fs::create_dir_all(w.0.join("demo/.factory")).unwrap();
    let info = w.0.join("demo").metadata().unwrap();
    manifest(w, LEFT, a);
    manifest(w, RIGHT, b);
    manifest(
        w,
        SELECT,
        &format!(
            "v1\t{}:{}\n{role}\t{}\t{}\n",
            info.dev(),
            info.ino(),
            digest(&w.0.join(LEFT)),
            digest(&w.0.join(RIGHT))
        ),
    );
}

fn page(w: &Workspace, lang: &str) -> String {
    let html = w.invoke(&["board", "--project", "demo", "--lang", lang], 0);
    assert!(html.starts_with("<!doctype html>"));
    for private in [
        "worker_sha256",
        "target/replays",
        "PRIVATE_CASE",
        "excluded_control=",
        "manifest=",
        "approval_sha256",
        "PRIVATE_SELECTION",
    ] {
        assert!(!html.contains(private), "{private}");
    }
    html
}

#[test]
fn team_pairs_agree_with_the_cli_when_totals_tie_and_the_project_stays_untouched() {
    let w = matched_reviews();
    let left = fs::read_to_string(w.0.join("a.tsv")).unwrap();
    let right = fs::read_to_string(w.0.join("b.tsv")).unwrap();
    let cli = w.invoke(&ARGS, 0);
    assert!(cli.contains("gains=1 regressions=1 unchanged=2"));
    select(&w, "reviewer", &left, &right);
    let decision = w.0.join("demo/.factory/decision.txt");
    fs::write(&decision, "PRIVATE_SELECTION").unwrap();
    let html = page(&w, "en");
    for expected in [
        "Matched trials · Review",
        "Declared simulation",
        "Trial window",
        "Small sample",
        "Matched pairs · 4",
        "Gains · 1",
        "Regressions · 1",
        "Controls excluded · 1",
        "review-b</th><td>1</td><td>1</td><td>Regression",
        "review-c</th><td>1</td><td>1</td><td>Gain",
        "0.20 USD (4/4)",
        "Unavailable (0/4)",
        "codex",
        "claude",
    ] {
        assert!(html.contains(expected), "{expected}");
    }
    assert_eq!(html.matches("<td>2/4</td>").count(), 2);
    assert_eq!(html.matches("Model unverified").count(), 2);
    for line in left.lines().chain(right.lines()) {
        for value in line.split('\t').take(4) {
            assert!(!html.contains(value));
        }
    }
    assert_eq!(html, page(&w, "en"));
    assert!(page(&w, "pt").contains("Ensaios comparáveis · Revisão"));
    assert_eq!(fs::read_to_string(decision).unwrap(), "PRIVATE_SELECTION");
    for name in ["codex", "claude"] {
        assert_eq!(
            fs::read_to_string(w.0.join(format!("bin/{name}.calls"))).unwrap(),
            "called\n".repeat(4)
        );
    }
}

#[test]
fn team_rejects_foreign_linked_changed_or_inconsistent_evidence_on_refresh() {
    let w = fixture();
    let a = observe(&w, "review-a", "codex", "APPROVE", "-\t-");
    let b = observe(&w, "review-a", "claude", "APPROVE", "-\t-");
    let rejected = || {
        let html = page(&w, "en");
        assert!(html.contains("Trial evidence unavailable"));
        assert!(!html.contains("Matched pairs ·"));
    };
    select(&w, "product", &a, &b);
    assert!(page(&w, "en").contains("Unsupported trial role"));
    select(&w, "reviewer", &a, &b);
    let saved = w.0.join("old");
    fs::rename(w.0.join("demo"), &saved).unwrap();
    fs::create_dir(w.0.join("demo")).unwrap();
    fs::rename(saved.join(".factory"), w.0.join("demo/.factory")).unwrap();
    rejected();
    select(&w, "reviewer", &a, &b);
    assert!(page(&w, "en").contains("Matched pairs · 1"));
    manifest(&w, LEFT, &a.replace("simulated", "live"));
    rejected();
    manifest(&w, SELECT, "PRIVATE_SELECTION\n");
    rejected();
    select(&w, "reviewer", &a, &b);
    let valid = fs::read_to_string(w.0.join(SELECT)).unwrap();
    manifest(&w, SELECT, &format!("{valid}\n"));
    rejected();
    manifest(&w, SELECT, &valid.replace("reviewer\t", ""));
    rejected();
    for file in [LEFT, RIGHT, SELECT] {
        select(&w, "reviewer", &a, &b);
        let source = w.0.join(file);
        let copy = source.with_extension("copy");
        fs::rename(&source, &copy).unwrap();
        symlink(&copy, &source).unwrap();
        rejected();
        fs::remove_file(&source).unwrap();
        fs::hard_link(&copy, &source).unwrap();
        rejected();
        fs::remove_file(&source).unwrap();
        fs::rename(&copy, &source).unwrap();
        fs::set_permissions(&source, fs::Permissions::from_mode(0o644)).unwrap();
        rejected();
    }
    for bad in [
        b.repeat(2),
        b.replace("simulated", "live"),
        b.replace(b.split('\t').nth(1).unwrap(), &"0".repeat(64)),
        "PRIVATE_SELECTION\n".into(),
    ] {
        select(&w, "reviewer", &a, &bad);
        rejected();
    }
    select(&w, "reviewer", &a, &b);
    let dir =
        w.0.join("target/replays")
            .join(b.split('\t').next().unwrap());
    let original = dir.with_extension("original");
    fs::rename(&dir, &original).unwrap();
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    for file in fs::read_dir(original).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), dir.join(file.file_name())).unwrap();
    }
    rejected();
}

#[test]
fn team_marks_partial_pairs_and_unavailable_charges_and_keeps_currencies_separate() {
    let w = fixture();
    fs::create_dir_all(w.0.join("demo/.factory")).unwrap();
    assert!(page(&w, "en").contains("No trials selected"));
    let a = observe(&w, "review-a", "codex", "APPROVE", "0.05\tUSD");
    let a2 = observe(&w, "review-a", "codex", "APPROVE", "0.01\tEUR").replace("\t1\t", "\t2\t");
    let b = observe(&w, "review-a", "claude", "REQUEST_CHANGES", "0.00\tUSD");
    let b2 = observe(&w, "review-a", "claude", "APPROVE", "-\t-").replace("\t1\t", "\t2\t");
    let extra = observe(&w, "review-b", "claude", "APPROVE", "1.00\tEUR");
    select(&w, "reviewer", &a, &b2);
    assert!(page(&w, "en").contains("No matched trials with the same inputs"));
    select(
        &w,
        "reviewer",
        &format!("{a}{a2}"),
        &format!("{b}{b2}{extra}"),
    );
    let html = page(&w, "en");
    for expected in [
        "Matched pairs · 2",
        "0.01 EUR (1/2)<br>0.05 USD (1/2)",
        "Unavailable (1/2)</td><td>1</td>",
        "review-a</th><td>1</td><td>2</td>",
        "<td>1/2</td>",
        "<td>2/2</td>",
    ] {
        assert!(html.contains(expected), "{expected}");
    }
    assert!(!html.contains("1.00 EUR"));
    assert!(!html.contains("0.00 USD"));
    let (fixed, _) = w.replay("review-a", 0);
    select(&w, "reviewer", &a, &entry(&w, &field(&fixed, "attempt")));
    assert!(page(&w, "en").contains("Trial evidence unavailable"));
}

#[test]
fn team_shows_only_confirmed_models_and_uses_the_same_measured_median_as_the_cli() {
    let w = fixture();
    let model = "claude-sonnet-4-6";
    let a = model_trial(&w, "review-a", model, model, 0);
    let b = model_trial(&w, "review-a", "", "claude-opus-4-6", 0);
    let id = a.split('\t').next().unwrap();
    let dir = w.0.join("target/replays").join(id);
    let trace = dir.join("stages-v1.tsv");
    let raw = fs::read_to_string(&trace).unwrap();
    let prefix = raw.split_once("end\tok\t").unwrap().0;
    fs::write(&trace, format!("{prefix}end\tok\t1234\n")).unwrap();
    let report = fs::read_to_string(dir.join("attempt.txt")).unwrap();
    let report = report.replace(&field(&report, "stages_sha256"), &digest(&trace));
    let report = report.replace(
        &format!("started_unix={}\n", field(&report, "started_unix")),
        "",
    );
    let a = seal(&w, id, report);
    manifest(&w, "a.tsv", &a);
    manifest(&w, "b.tsv", &b);
    assert!(w.invoke(&ARGS, 0).contains("median_ms=1234(1/1)"));
    select(&w, "reviewer", &a, &b);
    let html = page(&w, "en");
    assert!(html.contains(model));
    assert!(html.contains("1234 ms (1/1)") && html.contains("Incomplete dates"));
    assert_eq!(html.matches("Model unverified").count(), 1);
    assert!(!html.contains("claude-opus-4-6"));
}

#[test]
fn team_reports_qa_as_incomplete_and_an_engineering_attempt_without_a_runtime_as_unverified() {
    let w = fixture();
    for (role, case, status) in [("qa", "qa-order", 0), ("engineer", "count-names", 1)] {
        let run = |agent| {
            let mut args = REVIEW;
            args[2] = case;
            args[6] = role;
            args[8] = agent;
            fs::write(
                w.0.join(format!("bin/{agent}.answer")),
                "ACCEPTANCE\nthrow Error('PRIVATE_CASE');\n",
            )
            .unwrap();
            let preview = w.invoke(&args, 0);
            let id = field(&preview, "attempt");
            w.invoke(
                &approve(&args, &id, &field(&preview, "approval_sha256")),
                status,
            );
            entry(&w, &id)
        };
        let a = run("codex");
        let b = run("claude");
        let mut args = ARGS;
        args[2] = role;
        manifest(&w, "a.tsv", &a);
        manifest(&w, "b.tsv", &b);
        assert!(w.invoke(&args, 0).contains("inconclusive_pairs=1"));
        select(&w, role, &a, &b);
        let html = page(&w, "en");
        assert_eq!(html.matches("<td>0/1</td>").count(), 2);
        assert!(html.contains("<td>Inconclusive</td>"));
        assert_eq!(html.contains("Incomplete QA verification"), role == "qa");
        if role == "engineer" {
            assert!(html.contains("Matched trials · Engineering"));
            assert!(html.contains("— (0/1)"));
        }
    }
}
