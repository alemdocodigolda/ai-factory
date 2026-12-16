use super::*;

const TEST: &str = "acceptance.test.mjs";
const CASE: &str =
    "import test from 'node:test';\ntest('names', () => { throw Error('unreviewed'); });";
const BEFORE: &str = "codex\nclaude\n";
const AFTER: &str = "codex\nclaude\ncodex\n";

fn plan(profile: &str, path: &str) -> (Project, PathBuf, String) {
    let p = repo();
    fs::write(p.0.join(path), "SELECTED_SOURCE").unwrap();
    git(&p, &["commit", "-qm", "selected", "--", path]);
    let mut args = PLAN;
    args[3] = profile;
    result(
        p.cli()
            .arg("plan")
            .args(args)
            .env("CLAUDE", format!("APPROVE\n{path}")),
        0,
    );
    let file = &p.plans()[0];
    for runner in ["node", "cargo", "rustc"] {
        p.stub(runner, r#"echo execution >> "$HOME/unexpected"; exit 1"#);
    }
    (p, file.parent().unwrap().into(), digest(file))
}

fn options<'a>(dir: &'a Path, approval: &'a str) -> Vec<&'a str> {
    let id = dir.file_name().unwrap().to_str().unwrap();
    let mut args = selection::planned("qa", id, approval);
    let pos = args.iter().position(|v| *v == "--issue-file").unwrap();
    args.drain(pos..pos + 2);
    args
}

fn no_follow_up(p: &Project, calls: &str) {
    assert_eq!(read(p.0.join("calls")), calls);
    assert!(!p.0.join("github").exists());
    assert!(!p.0.join("unexpected").exists());
    for e in fs::read_dir(p.0.join(".factory")).unwrap() {
        assert!(!e.unwrap().path().join("report.txt").exists());
    }
}

#[test]
fn approved_qa_shares_only_the_reviewed_goal_criterion_and_sources_on_both_profiles() {
    for (profile, source, target, case) in [
        ("node", "src/a.mjs", TEST, CASE),
        (
            "rust",
            "src/lib.rs",
            "acceptance.rs",
            "#[test]\nfn names() { panic!(\"unreviewed\"); }",
        ),
    ] {
        let (p, dir, plan) = plan(profile, source);
        let head = git(&p, &["rev-parse", "HEAD"]);
        let index = digest(&p.0.join(".git/index"));
        let args = options(&dir, &plan);
        let view = result(p.cli().arg("preview").args(&args), 0);
        no_follow_up(&p, BEFORE);
        assert!(view.contains("role=qa") && !view.contains("SELECTED_SOURCE"));
        let sha = value(&view, "selection_sha256=");
        let output = result(
            command(&p, sha, &args).env("CODEX", format!("ACCEPTANCE\n{case}")),
            0,
        );
        no_follow_up(&p, AFTER);
        let prompt = read(p.0.join("codex"));
        assert!(prompt.contains("Allow counting") && prompt.contains("Count distinct names"));
        assert!(prompt.contains(&format!("FILE {source}\nSELECTED_SOURCE\nEND FILE")));
        for private in [
            "PRIVATE_",
            "Private title",
            "Private condition",
            "local:81",
            "src/b.mjs",
            "tests/private.mjs",
            &plan,
            head.trim(),
            p.0.to_str().unwrap(),
        ] {
            assert!(!prompt.contains(private), "{private}");
        }
        let receipt = record(&p, sha);
        assert_eq!(receipt.matches("dispatch=").count(), 1);
        assert!(receipt.contains("dispatch=qa\t") && receipt.ends_with("state=complete\n"));
        let test = dir.join(target);
        let review = dir.join("review.txt");
        assert_eq!(read(&test), case);
        assert_eq!(
            read(&review),
            format!("plan_sha256={plan}\nacceptance_sha256={}\n", digest(&test))
        );
        for file in [&review, &test] {
            assert_eq!(fs::metadata(file).unwrap().permissions().mode() & 0o077, 0);
        }
        let reviewed = digest(&review);
        assert_eq!(value(&output, "review_sha256="), reviewed);
        assert_eq!(value(&receipt, "output_sha256="), reviewed);
        let attempt = value(&receipt, "trace=").split('\t').nth(2).unwrap();
        let history = read(dir.join(format!("history-{attempt}.tsv")));
        assert_eq!(
            history.split('\t').nth(2),
            Some("a2acd44fb26fb45043742bd2a01a899c95a8eff564cf56ee4a1831caa59157e4")
        );
        result(&mut command(&p, sha, &args), 1);
        result(p.stage("qa", FULL, &dir).args(["--approve", &plan]), 1);
        result(
            p.stage("run", DEFAULT, &dir).args(["--approve", &reviewed]),
            1,
        );
        assert_eq!(digest(&review), reviewed);
        assert_eq!(read(&test), case);
        assert_eq!(digest(&dir.join("plan.txt")), plan);
        assert_eq!(digest(&p.0.join(".git/index")), index);
        assert_eq!(git(&p, &["rev-parse", "HEAD"]), head);
        assert_eq!(
            git(&p, &["status", "--porcelain", "--untracked-files=no"]),
            ""
        );
        no_follow_up(&p, AFTER);
    }
}

#[test]
fn plan_approval_never_replaces_selection_permissions_or_a_single_call() {
    let (p, dir, plan) = plan("node", "src/a.mjs");
    let wrong = "0".repeat(64);
    result(&mut p.stage("qa", FULL, &dir), 2);
    result(p.stage("qa", FULL, &dir).args(["--approve", &wrong]), 1);
    result(p.stage("qa", DEFAULT, &dir).args(["--approve", &plan]), 1);
    let args = options(&dir, &plan);
    let sha = preview(&p, &args);
    result(&mut command(&p, &wrong, &args), 1);
    result(&mut command(&p, &plan, &args), 1);
    result(p.cli().arg("preview").args(options(&dir, &wrong)), 1);
    for (key, value) in [
        ("--max-calls", "0"),
        ("--max-calls", "2"),
        ("--limit", "none"),
        ("--allow", "claude@Anthropic"),
    ] {
        let mut bad = args.clone();
        let pos = bad.iter().position(|s| *s == key).unwrap();
        bad[pos + 1] = value;
        result(p.cli().arg("preview").args(&bad), 1);
        result(&mut command(&p, &sha, &bad), 1);
    }
    let mut protected = args.clone();
    let separator = protected.iter().position(|v| *v == "--").unwrap();
    protected.insert(separator, "--require-security");
    result(p.cli().arg("preview").args(protected), 1);
    let mut missing = args.clone();
    let baseline = missing.iter().position(|v| *v == "--baseline").unwrap();
    missing[baseline + 1] = "default";
    result(p.cli().arg("preview").args(missing), 1);
    let id = dir.file_name().unwrap().to_str().unwrap();
    result(
        p.cli()
            .arg("preview")
            .args(selection::planned("qa", id, &plan)),
        1,
    );
    assert!(!dir.join("review.txt").exists());
    no_follow_up(&p, BEFORE);
}

#[test]
fn copied_plans_and_changes_after_preview_stop_before_sharing_code() {
    for change in [
        "copy", "project", "task", "head", "source", "plan", "client",
    ] {
        let (p, dir, plan) = plan("node", "src/a.mjs");
        let args = options(&dir, &plan);
        let sha = preview(&p, &args);
        let original = dir.join("plan.txt");
        match change {
            "copy" => {
                let copy = dir.with_file_name("factory.NewCopy001");
                fs::create_dir(&copy).unwrap();
                for file in ["plan.txt", "stages-v1.tsv"] {
                    fs::copy(dir.join(file), copy.join(file)).unwrap();
                }
                result(p.stage("qa", FULL, &copy).args(["--approve", &plan]), 1);
                result(p.cli().arg("preview").args(options(&copy, &plan)), 1);
            }
            "project" => {
                let other = repo();
                let copy = other.0.join(".factory").join(dir.file_name().unwrap());
                fs::create_dir(&copy).unwrap();
                for file in ["plan.txt", "stages-v1.tsv"] {
                    fs::copy(dir.join(file), copy.join(file)).unwrap();
                }
                result(other.stage("qa", FULL, &copy).args(["--approve", &plan]), 1);
                assert!(!other.0.join("calls").exists() && !other.0.join("github").exists());
            }
            _ => {
                match change {
                    "task" => {
                        fs::write(p.0.join(TASK), format!("{CONTENT}CA-02=change\n")).unwrap()
                    }
                    "head" => {
                        git(&p, &["commit", "--allow-empty", "-qm", "next"]);
                    }
                    "source" => fs::write(p.0.join("src/a.mjs"), "changed").unwrap(),
                    "client" => p.stub("codex", "exit 1"),
                    _ => fs::write(&original, read(&original).replace("src/a.mjs", "src/b.mjs"))
                        .unwrap(),
                }
                result(&mut command(&p, &sha, &args), 1);
                if change != "client" {
                    result(p.stage("qa", FULL, &dir).args(["--approve", &plan]), 1);
                }
            }
        }
        assert!(!dir.join("review.txt").exists());
        no_follow_up(&p, BEFORE);
    }
}

#[test]
fn bad_output_failure_or_drift_leaves_no_review_and_preserves_attempts() {
    let (p, dir, plan) = plan("node", "src/a.mjs");
    let args = options(&dir, &plan);
    let sha = preview(&p, &args);
    result(command(&p, &sha, &args).env("CODEX", "ACCEPTANCE\n  "), 1);
    let refused = record(&p, &sha);
    assert_eq!(value(&refused, "output_sha256="), "-");
    assert!(refused.ends_with("state=failed\n"));
    let attempt = value(&refused, "trace=").split('\t').nth(2).unwrap();
    let log = dir.join(format!("qa-{attempt}.tsv"));
    let previous = read(&log);
    let direct = || {
        let mut cmd = p.stage("qa", FULL, &dir);
        cmd.args(["--approve", &plan]);
        cmd
    };
    result(&mut command(&p, &sha, &args), 1);
    no_follow_up(&p, AFTER);
    for reply in [
        "REQUEST_CHANGES".to_owned(),
        format!("ACCEPTANCE\n{}", "a".repeat(32769)),
    ] {
        result(direct().env("CODEX", reply), 1);
    }
    p.stub("codex", "exit 1");
    result(&mut direct(), 1);
    p.stub(
        "codex",
        r#"echo CA-02=change >> "$HOME/.factory/tasks/81.txt"; printf %s "$CODEX""#,
    );
    result(direct().env("CODEX", format!("ACCEPTANCE\n{CASE}")), 1);
    assert!(!dir.join("review.txt").exists() && !dir.join(TEST).exists());
    fs::write(p.0.join(TASK), CONTENT).unwrap();
    p.stub("codex", r#"printf %s "$CODEX""#);
    result(direct().env("CODEX", format!("ACCEPTANCE\n{CASE}")), 0);
    assert_eq!(read(log), previous);
    assert_eq!(read(dir.join(TEST)), CASE);
    assert_eq!(record(&p, &sha), refused);
    no_follow_up(&p, &format!("{BEFORE}{}", "codex\n".repeat(6)));
}

#[test]
fn a_new_digest_cannot_authorise_bad_scope_or_an_incomplete_attempt() {
    let (p, dir, plan) = plan("node", "src/a.mjs");
    let file = dir.join("plan.txt");
    let original = read(&file);
    for invalid in [
        original.replace("Count distinct names", " "),
        original.replace("Count distinct names", &"x".repeat(1001)),
        original.replace("src/a.mjs", "tests/private.mjs"),
        original.replace("src/a.mjs", "src/missing.mjs"),
        original.replace("local:81", "local:../81"),
        format!("{original}issue=81\n"),
    ] {
        fs::write(&file, invalid).unwrap();
        let digest = digest(&file);
        result(p.stage("qa", FULL, &dir).args(["--approve", &digest]), 1);
        result(p.cli().arg("preview").args(options(&dir, &digest)), 1);
    }
    fs::write(&file, original).unwrap();
    let stages = dir.join("stages-v1.tsv");
    fs::write(&stages, read(&stages).replace("end\tok", "end\tfailed")).unwrap();
    result(p.stage("qa", FULL, &dir).args(["--approve", &plan]), 1);
    no_follow_up(&p, BEFORE);
}

#[test]
fn changing_the_plan_during_the_qa_call_discards_the_response() {
    let (p, dir, plan) = plan("node", "src/a.mjs");
    p.stub(
        "codex",
        r#"echo file=src/b.mjs >> "$PLAN"; printf %s "$CODEX""#,
    );
    result(
        p.stage("qa", FULL, &dir)
            .args(["--approve", &plan])
            .env("PLAN", dir.join("plan.txt"))
            .env("CODEX", format!("ACCEPTANCE\n{CASE}")),
        1,
    );
    assert!(!dir.join("review.txt").exists() && !dir.join(TEST).exists());
    no_follow_up(&p, AFTER);
}

#[test]
fn a_plan_copied_over_another_completed_attempt_cannot_authorise_qa() {
    let (p, dir, approval) = plan("node", "src/a.mjs");
    result(
        p.cli()
            .arg("plan")
            .args(PLAN)
            .env("CLAUDE", "APPROVE\nsrc/b.mjs"),
        0,
    );
    let other = p
        .plans()
        .into_iter()
        .find(|f| f.parent() != Some(&dir))
        .unwrap();
    let target = other.parent().unwrap();
    fs::copy(dir.join("plan.txt"), &other).unwrap();
    result(p.cli().arg("preview").args(options(target, &approval)), 1);
    result(
        p.stage("qa", FULL, target)
            .args(["--approve", &approval])
            .env("CODEX", format!("ACCEPTANCE\n{CASE}")),
        1,
    );
    assert!(!target.join(TEST).exists() && !target.join("review.txt").exists());
    no_follow_up(&p, &BEFORE.repeat(2));
}

// A QA approval covers the exact plan and test. Running still needs a fresh selection.
#[test]
fn local_run_preview_rechecks_plan_review_and_project_before_execution() {
    let (p, dir, scope) = plan("node", "src/a.mjs");
    let qa = options(&dir, &scope);
    let qa_key = preview(&p, &qa);
    result(
        command(&p, &qa_key, &qa).env("CODEX", format!("ACCEPTANCE\n{CASE}")),
        0,
    );
    let id = dir.file_name().unwrap().to_str().unwrap();
    let review = digest(&dir.join("review.txt"));
    let mut run = selection::planned("run", id, &review);
    result(p.cli().arg("preview").args(&run), 1);
    let issue = run.iter().position(|v| *v == "--issue-file").unwrap();
    run.drain(issue..issue + 2);
    let key = preview(&p, &run);
    result(&mut command(&p, &qa_key, &run), 1);
    let mut wrong = run.clone();
    *wrong.last_mut().unwrap() = &scope;
    result(p.cli().arg("preview").args(&wrong), 1);
    result(&mut command(&p, &key, &wrong), 1);
    let mut protected = run.clone();
    protected.insert(issue, "--require-security");
    result(p.cli().arg("preview").args(&protected), 1);
    let other = repo();
    let copy = other.0.join(".factory").join(id);
    fs::create_dir(&copy).unwrap();
    for file in ["plan.txt", "stages-v1.tsv", TEST, "review.txt"] {
        fs::copy(dir.join(file), copy.join(file)).unwrap();
    }
    result(&mut command(&other, &key, &run), 1);
    assert!(!other.0.join("calls").exists() && !other.0.join("github").exists());
    for path in [
        dir.join("plan.txt"),
        dir.join(TEST),
        dir.join("review.txt"),
        p.0.join(TASK),
        p.0.join("src/a.mjs"),
    ] {
        let bytes = read(&path);
        fs::write(&path, format!("{bytes}\n")).unwrap();
        result(&mut command(&p, &key, &run), 1);
        fs::write(path, bytes).unwrap();
        assert_eq!(key, preview(&p, &run));
    }
    no_follow_up(&p, AFTER);
}
