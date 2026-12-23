use super::*;
use crate::selection::local_run::{CONTENT, SOURCE, TASK, git, local, setup};

const LIB: &str = "src/lib.rs";
const RUST: &str = "pub fn value() -> u32 { 0 }\n";
const RUST_TEST: &str = "#[test] fn check() { assert_eq!(probe::value(), 1); }";

fn fixture(rust: bool, satisfied: bool) -> Project {
    let p = Project::new();
    let (source, before, case, test) = if rust {
        rust_project(&p);
        fs::write(
            p.0.join("tests/suite.rs"),
            "#[test] fn original() { assert!(probe::value() <= 1); }",
        )
        .unwrap();
        (LIB, RUST, "case.rs", RUST_TEST)
    } else {
        node_project(&p);
        (SOURCE, BEFORE, "case.mjs", TEST)
    };
    fs::write(
        p.0.join(source),
        if satisfied {
            before.replace('0', "1")
        } else {
            before.into()
        },
    )
    .unwrap();
    fs::write(p.0.join(case), format!("{test}\n// PRIVATE_TEST\n")).unwrap();
    p.stub(
        "claude",
        r#"
if /usr/bin/grep -q '^Role: Security Engineer' "$HOME/claude"; then
    printf '%s\n' "$SECURITY"
elif [ "$CLAUDE" = tamper ]; then
    for copy in "$HOME"/.factory/factory.*/candidate/src/a.mjs; do
        echo changed > "$copy"
    done
    printf APPROVE
else
    printf %s "$CLAUDE"
fi"#,
    );
    setup(&p);
    p
}

fn start(p: &Project, args: &[&str], change: &str) -> (String, Command) {
    let hash = preview(p, args);
    assert!(!p.0.join("calls").exists());
    let mut cmd = command(p, &hash, args);
    cmd.env("CODEX", change)
        .env("SECURITY", "APPROVE\nNo issues")
        .env("CLAUDE", "APPROVE");
    (hash, cmd)
}

fn dir(p: &Project, hash: &str) -> PathBuf {
    let proof = record(p, hash);
    let id = value(&proof, "trace=").split('\t').nth(2).unwrap();
    p.0.join(".factory").join(id)
}

#[test]
fn local_proposals_retain_scope_and_test_proof_without_disclosing_the_case() {
    for (rust, source, before, test, count) in [
        (true, LIB, RUST, "case.rs", 1),
        (false, SOURCE, BEFORE, "case.mjs", 2),
    ] {
        let p = fixture(rust, false);
        let refs = git(&p, &["show-ref"]);
        let head = git(&p, &["rev-parse", "HEAD"]);
        let after = before.replace('0', "1");
        let args = local(source, test);
        let (hash, mut cmd) = start(
            &p,
            &args,
            &format!("EDIT {source}\n{before}WITH\n{after}END EDIT"),
        );
        result(&mut cmd, 0);
        result(&mut command(&p, &hash, &args), 1);
        let text = report(&p, &hash);
        let run = dir(&p, &hash);
        assert_eq!(fs::metadata(&run).unwrap().permissions().mode() & 0o077, 0);
        let checked = result(
            p.cli().args([
                "task",
                "check",
                "--project",
                ".",
                "--profile",
                if rust { "rust" } else { "node" },
                "--local-task",
                "count",
            ]),
            0,
        );
        assert_eq!(
            value(&text, "task_review_sha256="),
            value(&checked, "review_sha256=")
        );
        for key in ["project_sha256=", "base_sha256=", "task_sha256="] {
            assert_eq!(value(&text, key), value(&checked, key));
        }
        for line in [
            "local_task=local:count",
            "security_required=true",
            "security_decision=approved",
            "review=approved",
            "base_satisfied=false",
            "candidate_satisfied=true",
            &format!("base_passed={count}"),
            &format!("candidate_passed={count}"),
            &format!("file={source}"),
            &format!("revision={head}"),
        ] {
            assert!(text.lines().any(|entry| entry == line), "{text}");
        }
        assert!(text.ends_with("state=review_required\n"));
        for key in [
            "task=",
            "issue=",
            "repository=",
            "branch=",
            "attempt=",
            "plan_sha256=",
            "review_sha256=",
        ] {
            assert!(!text.lines().any(|s| s.starts_with(key)), "{key}");
        }
        assert_eq!(value(&text, "task_sha256="), digest(&p.0.join(TASK)));
        assert_eq!(value(&text, "acceptance_sha256="), digest(&p.0.join(test)));
        assert_eq!(
            value(&text, "patch_sha256="),
            digest(&run.join("change.patch"))
        );
        assert_eq!(
            value(&text, "security_patch_sha256="),
            value(&text, "patch_sha256=")
        );
        assert_eq!(read(run.join("base").join(source)), before);
        assert_eq!(read(run.join("candidate").join(source)), after);
        assert!(read(run.join("change.patch")).contains(source));
        assert_eq!(read(p.0.join(source)), before);
        assert_eq!(read(p.0.join(TASK)), CONTENT);
        assert_eq!(git(&p, &["show-ref"]), refs);
        assert_eq!(
            git(&p, &["status", "--porcelain", "--untracked-files=no"]),
            ""
        );
        let prompt = read(p.0.join("codex"));
        assert!(prompt.contains("Allow counting") && prompt.contains("CA-01=Return one"));
        for private in ["PRIVATE_TEST", "PRIVATE_CONTENT", &head] {
            assert!(!prompt.contains(private));
        }
        assert_eq!(read(p.0.join("calls")), "codex\nclaude\nclaude\n");
        let proof = record(&p, &hash);
        assert_eq!(value(&proof, "max_calls="), "3");
        assert_eq!(proof.matches("dispatch=").count(), 3);
        assert!(!p.0.join("github").exists());
    }
}

#[test]
fn satisfied_local_tasks_and_broken_acceptance_never_dispatch() {
    for rust in [true, false] {
        let p = fixture(rust, true);
        let (file, test) = if rust {
            (LIB, "case.rs")
        } else {
            (SOURCE, "case.mjs")
        };
        let args = local(file, test);
        let (hash, mut cmd) = start(&p, &args, "");
        result(&mut cmd, 0);
        assert!(report(&p, &hash).ends_with("state=already_satisfied\n"));
        fs::write(p.0.join(test), "syntax error !!!").unwrap();
        let (hash, mut cmd) = start(&p, &args, "");
        result(&mut cmd, 1);
        assert!(report(&p, &hash).ends_with("state=failed\n"));
        assert!(!p.0.join("calls").exists() && !p.0.join("github").exists());
    }
}

#[test]
fn an_approved_patch_must_still_match_the_proposal_copy() {
    let p = fixture(false, false);
    let (hash, mut cmd) = start(&p, &local(SOURCE, "case.mjs"), CHANGE);
    result(cmd.env("CLAUDE", "tamper"), 1);
    let text = report(&p, &hash);
    assert!(text.contains("review=approved") && text.ends_with("state=failed\n"));
    let run = dir(&p, &hash);
    assert_eq!(read(run.join("candidate/src/a.mjs")), "changed\n");
    assert!(!run.join("change.patch").exists());
    assert_eq!(read(p.0.join(SOURCE)), BEFORE);
}

#[test]
fn task_drift_scope_and_review_failures_do_not_publish_a_patch() {
    for (case, calls) in [
        ("drift", 1),
        ("scope", 1),
        ("security", 2),
        ("review", 3),
        ("rejected_test", 1),
    ] {
        let p = fixture(false, false);
        if case == "drift" {
            p.stub(
                "codex",
                r#"echo 'CA-02=Changed' >> "$HOME/.factory/tasks/count.txt"; printf %s "$CODEX""#,
            );
        }
        let refs = git(&p, &["show-ref"]);
        let (hash, mut cmd) = start(&p, &local(SOURCE, "case.mjs"), CHANGE);
        match case {
            "scope" => cmd.env("CODEX", CHANGE.replace("a.mjs", "b.mjs")),
            "security" => cmd.env("SECURITY", "REQUEST_CHANGES"),
            "review" => cmd.env("CLAUDE", "REQUEST_CHANGES"),
            "rejected_test" => cmd.env("CODEX", CHANGE.replace("= 1", "= 2")),
            _ => &mut cmd,
        };
        result(&mut cmd, 1);
        assert!(report(&p, &hash).ends_with("state=failed\n"));
        assert!(!dir(&p, &hash).join("change.patch").exists());
        assert_eq!(read(p.0.join("calls")).lines().count(), calls, "{case}");
        assert_eq!(git(&p, &["show-ref"]), refs);
        assert_eq!(read(p.0.join(SOURCE)), BEFORE);
        assert!(!p.0.join("github").exists());
    }
}

fn reviewed_plan(p: &Project, rust: bool) -> (PathBuf, String) {
    let (profile, source, case) = if rust {
        ("rust", LIB, RUST_TEST)
    } else {
        ("node", SOURCE, TEST)
    };
    result(
        p.cli()
            .args([
                "plan",
                "--project",
                ".",
                "--profile",
                profile,
                "--preset",
                "full",
                "--local-task",
                "count",
            ])
            .env("CLAUDE", format!("APPROVE\n{source}")),
        0,
    );
    let path = p.plans()[0].clone();
    let dir = path.parent().unwrap();
    result(
        p.stage("qa", FULL, dir)
            .args(["--approve", &digest(&path)])
            .env("CODEX", format!("ACCEPTANCE\n{case}\n// PRIVATE_TEST")),
        0,
    );
    (dir.into(), digest(&dir.join("review.txt")))
}

fn planned_args<'a>(plan: &'a Path, approval: &'a str) -> Vec<&'a str> {
    let mut args = local(SOURCE, "case.mjs");
    args.truncate(args.iter().position(|v| *v == "--accept").unwrap());
    args.extend([
        "--plan",
        plan.file_name().unwrap().to_str().unwrap(),
        "--approve",
        approval,
    ]);
    args
}

#[test]
fn planned_local_proposals_retain_reviewed_evidence_and_require_a_separate_decision() {
    for rust in [false, true] {
        let p = fixture(rust, false);
        let (source, before, name) = if rust {
            (LIB, RUST, "acceptance.rs")
        } else {
            (SOURCE, BEFORE, "acceptance.test.mjs")
        };
        let refs = git(&p, &["show-ref"]);
        let (plan, approval) = reviewed_plan(&p, rust);
        let args = planned_args(&plan, &approval);
        let hash = preview(&p, &args);
        let after = before.replace('0', "1");
        assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\n");
        result(
            command(&p, &hash, &args)
                .env(
                    "CODEX",
                    format!("EDIT {source}\n{before}WITH\n{after}END EDIT"),
                )
                .env("SECURITY", "APPROVE\nNo issues")
                .env("CLAUDE", "APPROVE"),
            0,
        );
        result(&mut command(&p, &hash, &args), 1);
        let text = report(&p, &hash);
        let run = dir(&p, &hash);
        assert!(text.ends_with("state=review_required\n"));
        for line in [
            "local_task=local:count",
            "security_required=true",
            "security_decision=approved",
            "review=approved",
            "base_satisfied=false",
            "candidate_satisfied=true",
            &format!("file={source}"),
        ] {
            assert!(text.lines().any(|entry| entry == line), "{text}");
        }
        assert_eq!(
            value(&text, "plan_id="),
            plan.file_name().unwrap().to_str().unwrap()
        );
        assert_eq!(value(&text, "plan_sha256="), digest(&plan.join("plan.txt")));
        assert_eq!(value(&text, "task_sha256="), digest(&p.0.join(TASK)));
        assert_eq!(value(&text, "revision="), git(&p, &["rev-parse", "HEAD"]));
        assert_eq!(value(&text, "review_sha256="), approval);
        assert_eq!(value(&text, "acceptance_sha256="), digest(&plan.join(name)));
        assert_eq!(
            value(&text, "patch_sha256="),
            digest(&run.join("change.patch"))
        );
        assert_eq!(read(run.join("candidate").join(source)), after);
        assert_eq!(read(p.0.join(source)), before);
        for worker in ["codex", "claude"] {
            let prompt = read(p.0.join(worker));
            for secret in [
                "PRIVATE_TEST",
                "PRIVATE_CONTENT",
                "CA-01=Return one",
                "local:count",
                &approval,
            ] {
                assert!(!prompt.contains(secret), "{secret}");
            }
        }
        let prompt = read(p.0.join("codex"));
        assert!(
            prompt.contains("Allow counting")
                && prompt.contains("Count distinct names")
                && prompt.contains(source)
        );
        let html = result(p.cli().args(["board", "--project", "."]), 0);
        let id = run.file_name().unwrap().to_str().unwrap();
        assert!(
            html.contains("data-selected-qa=\"") && !html.contains("data-selected-qa=\"unknown\"")
        );
        let prefix =
            format!("decide --project . --run {id} --gate review --choice approve --confirm ");
        let token = &html.split_once(&prefix).unwrap().1[..64];
        let decision = format!("{prefix}{token}");
        let note = run.join("note.txt");
        fs::write(&note,"category=missed_requirement\nexpected=One\nobserved=PRIVATE_NOTE\nrole=qa\ncriterion=CA-01\n").unwrap();
        let report_hash = digest(&run.join("report.txt"));
        let feedback = [
            "feedback",
            "--project",
            ".",
            "--run",
            id,
            "--report",
            &report_hash,
        ];
        let saved = result(
            p.cli()
                .args(feedback)
                .args(["--input", note.to_str().unwrap()]),
            0,
        );
        let feedback_id = value(&saved, "feedback_id=");
        let history = || result(p.cli().args(feedback).args(["--history", feedback_id]), 0);
        assert!(history().contains("plan=verified\n"));
        let other = Project::new();
        for folder in [&run, &plan] {
            let copy = other.0.join(".factory").join(folder.file_name().unwrap());
            fs::create_dir_all(&copy).unwrap();
            for entry in fs::read_dir(folder).unwrap() {
                let file = entry.unwrap();
                if file.file_type().unwrap().is_file() {
                    fs::copy(file.path(), copy.join(file.file_name())).unwrap();
                }
            }
        }
        result(
            other.cli().args(feedback).args(["--history", feedback_id]),
            1,
        );
        let other_run = other.0.join(".factory").join(id);
        fs::rename(
            other_run.join("feedback.tsv"),
            other_run.join("foreign.tsv"),
        )
        .unwrap();
        let other_saved = result(
            other
                .cli()
                .args(feedback)
                .args(["--input", other_run.join("note.txt").to_str().unwrap()]),
            0,
        );
        let copied = result(
            other
                .cli()
                .args(feedback)
                .args(["--history", value(&other_saved, "feedback_id=")]),
            0,
        );
        assert!(copied.contains("plan=stale"));
        let test = plan.join(name);
        let original = read(&test);
        fs::write(&test, "changed").unwrap();
        assert!(history().contains("plan=stale"));
        result(p.cli().args(decision.split_whitespace()), 1);
        assert!(!run.join("decision.txt").exists());
        fs::write(test, original).unwrap();
        result(p.cli().args(decision.split_whitespace()), 0);
        assert!(run.join("decision.txt").exists());
        assert_eq!(
            read(p.0.join("calls")),
            "codex\nclaude\ncodex\ncodex\nclaude\nclaude\n"
        );
        assert_eq!(git(&p, &["show-ref"]), refs);
        assert!(!p.0.join("github").exists());
    }
}

#[test]
fn planned_local_satisfied_or_failed_suite_stops_before_workers() {
    for (rust, broken) in [(true, false), (false, false), (false, true)] {
        let p = fixture(rust, true);
        if broken {
            fs::write(
                p.0.join("tests/suite.test.mjs"),
                "import test from 'node:test'; test('broken',()=>{throw Error('broken')});",
            )
            .unwrap();
            git(&p, &["commit", "-am", "broken"]);
        }
        let (plan, approval) = reviewed_plan(&p, rust);
        let args = planned_args(&plan, &approval);
        let hash = preview(&p, &args);
        result(&mut command(&p, &hash, &args), i32::from(broken));
        let text = report(&p, &hash);
        assert!(text.ends_with(if broken {
            "state=failed\n"
        } else {
            "state=already_satisfied\n"
        }));
        assert!(!record(&p, &hash).contains("dispatch="));
        assert!(!dir(&p, &hash).join("change.patch").exists());
        assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\n");
        assert!(!p.0.join("github").exists());
    }
}
