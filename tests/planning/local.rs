#[path = "local/qa.rs"]
mod qa;

use super::{
    selection::{command, preview, record, result, stage, value},
    *,
};

const TASK: &str = ".factory/tasks/81.txt";
const CONTENT: &str = "title=Private title\ngoal=Allow counting\nCA-01=Private condition\n";
const PLAN: [&str; 8] = [
    "--project",
    ".",
    "--profile",
    "node",
    "--preset",
    "full",
    "--local-task",
    "81",
];

fn git(p: &Project, args: &[&str]) -> String {
    // The macOS git shim may warn about its cache on stderr inside the sandbox.
    let out = Command::new("/usr/bin/git")
        .current_dir(&p.0)
        .env_clear()
        .env("HOME", &p.0)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.test"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn repo() -> Project {
    let p = Project::new();
    p.stub("git", r#"exec /usr/bin/git "$@""#);
    p.stub("gh", r#"echo called >> "$HOME/github"; exit 1"#);
    git(&p, &["init", "-q", "-b", "PRIVATE_BRANCH"]);
    git(
        &p,
        &[
            "add",
            "src",
            "tests",
            "Cargo.toml",
            "Cargo.lock",
            "package.json",
        ],
    );
    git(&p, &["commit", "-qm", "PRIVATE_COMMIT"]);
    fs::create_dir_all(p.0.join(".factory/tasks")).unwrap();
    fs::write(p.0.join(TASK), CONTENT).unwrap();
    fs::set_permissions(p.0.join(TASK), fs::Permissions::from_mode(0o600)).unwrap();
    p
}

fn args(profile: &str) -> Vec<&str> {
    let mut args = stage("plan", "2");
    let file = args.iter().position(|s| *s == "--issue-file").unwrap();
    args.drain(file..file + 2);
    args.extend([
        "--profile",
        profile,
        "--preset",
        "full",
        "--local-task",
        "81",
    ]);
    args
}

#[test]
fn preview_then_select_keeps_both_local_profiles_private_and_bound() {
    for (profile, file) in [("rust", "src/lib.rs"), ("node", "src/a.mjs")] {
        let p = repo();
        assert_eq!(git(&p, &["remote"]), "");
        let head = git(&p, &["rev-parse", "HEAD"]);
        let proof = result(
            p.cli().args([
                "task",
                "check",
                "--project",
                ".",
                "--profile",
                profile,
                "--local-task",
                "81",
            ]),
            0,
        );
        let args = args(profile);
        let hash = preview(&p, &args);
        assert!(p.plans().is_empty() && !p.0.join("calls").exists());
        let output = result(
            command(&p, &hash, &args).env("CLAUDE", format!("APPROVE\n{file}")),
            0,
        );
        assert_eq!(read(p.0.join("calls")), "codex\nclaude\n");
        let product = read(p.0.join("codex"));
        let architect = read(p.0.join("claude"));
        assert!(product.contains("Allow counting") && !product.contains("src/"));
        assert!(architect.contains("Count distinct names") && architect.contains(file));
        for prompt in [product, architect] {
            for private in [
                "PRIVATE_",
                "Private title",
                "Private condition",
                "tests/private.mjs",
                "src/inline.mjs",
                "local:81",
                head.trim(),
                p.0.to_str().unwrap(),
            ] {
                assert!(!prompt.contains(private), "{private}");
            }
        }
        let plans = p.plans();
        assert_eq!(plans.len(), 1);
        let plan = &plans[0];
        assert_eq!(fs::metadata(plan).unwrap().permissions().mode() & 0o077, 0);
        let id = plan
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap();
        assert_eq!(
            read(plan),
            format!("{proof}plan_id={id}\ncriterion=Count distinct names\nfile={file}\n")
        );
        assert_eq!(value(&output, "plan_sha256="), digest(plan));
        let receipt = record(&p, &hash);
        assert_eq!(value(&receipt, "output_sha256="), digest(plan));
        assert!(receipt.ends_with("state=complete\n"));
        // The stage history stores SHA-256("local:81"), independent of the attempt ID.
        let history = read(plan.with_file_name(format!("history-{id}.tsv")));
        assert_eq!(
            history.split('\t').nth(2).unwrap(),
            "a2acd44fb26fb45043742bd2a01a899c95a8eff564cf56ee4a1831caa59157e4"
        );
        assert!(!plan.with_file_name("review.txt").exists());
        assert_eq!(git(&p, &["rev-parse", "HEAD"]), head);
        assert_eq!(
            git(&p, &["status", "--porcelain", "--untracked-files=no"]),
            ""
        );
        assert!(!p.0.join("github").exists());
    }
}

#[test]
fn changed_task_client_or_head_invalidates_selection_before_dispatch() {
    for change in ["task", "client", "head"] {
        let p = repo();
        let args = args("node");
        let hash = preview(&p, &args);
        match change {
            "task" => fs::write(p.0.join(TASK), format!("{CONTENT}CA-02=Added\n")).unwrap(),
            "client" => p.stub("claude", "exit 1"),
            _ => {
                git(&p, &["commit", "--allow-empty", "-qm", "next"]);
            }
        }
        result(&mut command(&p, &hash, &args), 1);
        assert!(!p.0.join("calls").exists() && !p.0.join("github").exists());
        assert!(p.plans().is_empty());
    }
}

#[test]
fn a_new_snapshot_between_intake_and_inventory_never_reaches_a_worker() {
    let p = repo();
    p.stub(
        "git",
        r#"if [ "$*" = "ls-files --others -- src tests" ]; then
        echo changed > src/a.mjs
    fi
    exec /usr/bin/git "$@""#,
    );
    result(p.cli().arg("plan").args(PLAN), 1);
    assert_eq!(read(p.0.join("src/a.mjs")), "changed\n");
    assert!(!p.0.join("calls").exists() && !p.0.join("github").exists());
    assert!(p.plans().is_empty());
}

#[test]
fn drift_during_planning_leaves_no_usable_approval() {
    for (agent, change) in [
        (
            "codex",
            r#"echo CA-02=Changed >> "$HOME/.factory/tasks/81.txt""#,
        ),
        ("claude", r#"echo changed > "$HOME/src/a.mjs""#),
    ] {
        let p = repo();
        let variable = agent.to_uppercase();
        p.stub(agent, &format!("{change}\nprintf %s \"${variable}\""));
        let args = args("node");
        let hash = preview(&p, &args);
        result(&mut command(&p, &hash, &args), 1);
        assert_eq!(
            read(p.0.join("calls")),
            if agent == "codex" {
                "codex\n"
            } else {
                "codex\nclaude\n"
            }
        );
        let receipt = record(&p, &hash);
        assert!(receipt.ends_with("state=failed\n") && value(&receipt, "output_sha256=") == "-");
        assert!(p.plans().is_empty() && !p.0.join("github").exists());
    }
}

#[test]
fn direct_plan_fails_closed_on_missing_roles_refusal_and_bad_paths() {
    for (team, variable, reply, calls) in [
        ("default", "CODEX", "", ""),
        ("full", "CODEX", "REQUEST_CHANGES", "codex\n"),
        (
            "full",
            "CLAUDE",
            "APPROVE\ntests/private.mjs",
            "codex\nclaude\n",
        ),
        ("full", "CLAUDE", "APPROVE\nsrc/new.mjs", "codex\nclaude\n"),
    ] {
        let p = repo();
        let mut args = PLAN;
        args[5] = team;
        result(p.cli().arg("plan").args(args).env(variable, reply), 1);
        assert_eq!(
            fs::read_to_string(p.0.join("calls")).unwrap_or_default(),
            calls
        );
        assert!(p.plans().is_empty() && !p.0.join("github").exists());
    }
}

#[test]
fn local_and_github_sources_never_fall_back_to_each_other() {
    let p = repo();
    result(p.cli().arg("plan").args(PLAN), 0);
    let path = &p.plans()[0];
    let dir = path.parent().unwrap();
    git(
        &p,
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/team/tool.git",
        ],
    );
    result(
        p.stage("run", DEFAULT, dir)
            .args(["--approve", &digest(path)]),
        1,
    );
    let mut mixed = stage("plan", "2");
    mixed.extend(&PLAN[2..]);
    fs::write(
        p.0.join("issue.txt"),
        "team/tool\nmain\nabc\n13\nAllow counting\n",
    )
    .unwrap();
    result(p.cli().arg("preview").args(mixed), 1);
    result(p.cli().arg("plan").args(PLAN).args(["--issue", "81"]), 2);
    for index in [0, 2, 6] {
        let mut malformed = PLAN;
        malformed[index] = "--unknown";
        result(p.cli().arg("plan").args(malformed), 2);
    }
    for invalid in ["../81", "local:81", ""] {
        result(p.cli().arg("plan").args(&PLAN[..7]).arg(invalid), 2);
    }
    result(p.cli().arg("plan").args(&PLAN[..7]).arg("13"), 1);
    assert!(!p.0.join("github").exists());
    result(&mut p.plan("node", FULL), 1);
    assert_eq!(read(p.0.join("github")), "called\n");
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\n");
    assert_eq!(p.plans().len(), 1);
}

#[test]
fn unrecognised_or_mixed_plan_source_never_refreshes_a_github_issue() {
    let p = Project::new();
    let (dir, _) = p.prepare("node", "src/a.mjs");
    p.stub("gh", r#"echo called >> "$HOME/github"; exit 1"#);
    let path = dir.join("plan.txt");
    let original = read(&path);
    for invalid in [
        format!("local_task=other:13\n{original}"),
        format!("local_task=local:13\n{original}"),
        format!("source=unknown\n{original}"),
        original.replace("issue=13", "issue=0"),
    ] {
        fs::write(&path, invalid).unwrap();
        let message = result(
            p.stage("qa", FULL, &dir)
                .args(["--approve", &digest(&path)]),
            1,
        );
        assert!(message.contains("invalid_response"), "{message}");
        assert!(!p.0.join("github").exists());
    }
}

#[test]
fn legacy_issue_still_needs_a_remote_refresh_with_the_same_local_id() {
    let p = selection::project();
    fs::create_dir_all(p.0.join(".factory/tasks")).unwrap();
    let task = p.0.join(".factory/tasks/13.txt");
    fs::write(&task, CONTENT).unwrap();
    fs::set_permissions(task, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(p.0.join("case.mjs"), "PRIVATE_TEST").unwrap();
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
    result(command(&p, &hash, &args).env("GOAL", "Changed remotely"), 1);
    assert!(record(&p, &hash).ends_with("stop_reason=approval_refused\nstate=failed\n"));
    assert!(!p.0.join("calls").exists());
}
