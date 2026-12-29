#[path = "planning/align.rs"]
mod align;
#[path = "planning/local.rs"]
mod local;
#[path = "planning/preview.rs"]
mod preview;
#[path = "planning/selection.rs"]
mod selection;

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn read(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path).unwrap()
}

fn digest(path: &Path) -> String {
    let hashed = Command::new("/usr/bin/shasum")
        .args(["-a", "256"])
        .arg(path)
        .output()
        .unwrap();
    assert!(hashed.status.success());
    String::from_utf8(hashed.stdout).unwrap()[..64].to_owned()
}

impl Project {
    fn new() -> Self {
        let tmp = Command::new("/usr/bin/mktemp")
            .arg("-d")
            .arg(std::env::temp_dir().join("planning.XXXXXXXX"))
            .output()
            .unwrap();
        assert!(tmp.status.success());
        let root = Self(fs::canonicalize(String::from_utf8(tmp.stdout).unwrap().trim()).unwrap());
        for dir in ["bin", "src", "tests"] {
            fs::create_dir(root.0.join(dir)).unwrap();
        }
        let paths =
            "Cargo.toml Cargo.lock package.json src/a.mjs src/b.mjs src/lib.rs tests/private.mjs";
        for path in paths.split_whitespace() {
            fs::write(root.0.join(path), "PRIVATE_CONTENT").unwrap();
        }
        fs::write(root.0.join("src/inline.mjs"), "#[test]").unwrap();
        root.stub("git", r#"
case "$*" in
    "rev-parse --show-prefix"|"status --porcelain --untracked-files=no"|"ls-files --others -- src tests") ;;
    "rev-parse HEAD") echo abc;;
    "remote get-url --all origin") echo https://github.com/team/tool.git;;
    *) exit 1;;
esac"#);
        root.stub("gh", r#"
case "$*" in
    "api --hostname github.com graphql "*"number=13 "*) printf 'team/tool\nmain\nabc\n13\n%s\n' "$GOAL";;
    *) exit 1;;
esac"#);
        root.stub("codex", r#"printf %s "$CODEX""#);
        root.stub("claude", r#"printf %s "$CLAUDE""#);
        root
    }

    fn stub(&self, name: &str, script: &str) {
        let path = self.0.join("bin").join(name);
        let record = if matches!(name, "codex" | "claude") {
            "echo ${0##*/} >> \"$HOME/calls\"\n/bin/cat > \"$HOME/${0##*/}\""
        } else {
            ""
        };
        fs::write(&path, format!("#!/bin/sh\nset -eu\n{record}\n{script}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }

    fn cli(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_factory"));
        cmd.current_dir(&self.0)
            .env_clear()
            .envs(std::env::vars_os().filter(|(k, _)| k == "LLVM_PROFILE_FILE"))
            .env("HOME", &self.0)
            .env("TMPDIR", &self.0)
            .env("PATH", self.0.join("bin"))
            .env("GOAL", "Allow counting")
            .env("CODEX", "APPROVE\nCount distinct names")
            .env("CLAUDE", "APPROVE\nsrc/a.mjs");
        cmd
    }

    fn plan(&self, profile: &str, team: [&str; 2]) -> Command {
        let mut cmd = self.cli();
        cmd.args(["plan", "--project", ".", "--profile", profile])
            .args(team)
            .args(["--issue", "13"]);
        cmd
    }

    fn plans(&self) -> Vec<PathBuf> {
        fs::read_dir(self.0.join(".factory"))
            .into_iter()
            .flatten()
            .map(|dir| dir.unwrap().path().join("plan.txt"))
            .filter(|file| file.exists())
            .collect()
    }

    fn only_attempt(&self) -> PathBuf {
        let mut entries = fs::read_dir(self.0.join(".factory"))
            .unwrap()
            .map(|entry| entry.unwrap())
            .filter(|entry| {
                entry.file_name() != "history-sequence-v1" || !entry.file_type().unwrap().is_file()
            });
        let dir = entries.next().unwrap().path();
        assert!(dir.is_dir() && entries.next().is_none());
        dir
    }

    fn prepare(&self, profile: &str, file: &str) -> (PathBuf, String) {
        fs::write(self.0.join(file), "SELECTED_SOURCE").unwrap();
        let out = self
            .plan(profile, ["--preset", "full"])
            .env("CLAUDE", format!("APPROVE\n{file}"))
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let plan = &self.plans()[0];
        (plan.parent().unwrap().to_owned(), digest(plan))
    }

    fn stage(&self, step: &str, team: [&str; 2], dir: &Path) -> Command {
        let mut cmd = self.cli();
        cmd.args([step, "--project", "."])
            .args(team)
            .arg("--plan")
            .arg(dir.file_name().unwrap());
        cmd
    }
}

#[test]
fn plan_discloses_only_eligible_names_to_architecture_and_binds_the_review_digest() {
    let project = Project::new();
    let out = project.plan("node", ["--preset", "full"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(read(project.0.join("calls")), "codex\nclaude\n");
    let product = read(project.0.join("codex"));
    let architect = read(project.0.join("claude"));
    assert!(product.contains("Allow counting") && !product.contains("src/a.mjs"));
    assert!(architect.contains("Allow counting") && architect.contains("Count distinct names"));
    assert!(architect.contains("src/a.mjs") && architect.contains("src/b.mjs"));
    let plans = project.plans();
    assert_eq!(plans.len(), 1);
    let plan = read(&plans[0]);
    for data in [&product, &architect, &plan] {
        assert!(!data.contains("PRIVATE_CONTENT") && !data.contains("tests/private.mjs"));
        assert!(!data.contains("src/inline.mjs") && !data.contains("src/lib.rs"));
    }
    for entry in [
        "profile=Node",
        "issue=13",
        "repository=team/tool",
        "revision=abc",
        "goal_sha256=21a150f9183864e7fb1b56edd680bffd4caea584fc5fd06ea2365cb040356984",
        "base_sha256=aa7e1f3b6098b28f5391e0aa2b19a1e40ae219f5c122bd6a9c27933498b6fd53",
        "criterion=Count distinct names",
        "file=src/a.mjs",
    ] {
        assert!(plan.lines().any(|line| line == entry), "{entry}");
    }
    assert!(!plan.contains("file=src/b.mjs"));
    let digest = digest(&plans[0]);
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains(&format!("plan_sha256={digest}"))
    );
    assert_eq!(read(project.0.join("src/a.mjs")), "PRIVATE_CONTENT");
    assert!(!plans[0].with_file_name("change.patch").exists());
}

#[test]
fn custom_team_swaps_planners_for_rust() {
    let project = Project::new();
    fs::write(
        project.0.join("custom.team"),
        "product p claude\narchitect a codex\nengineer e codex\nreviewer r claude\n",
    )
    .unwrap();
    let out = project
        .plan("rust", ["--team", "custom.team"])
        .env("CLAUDE", "APPROVE\nCount values")
        .env("CODEX", "APPROVE\nsrc/lib.rs")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(read(project.0.join("calls")), "claude\ncodex\n");
    let plan = read(&project.plans()[0]);
    assert!(plan.contains("profile=Rust") && plan.contains("file=src/lib.rs"));
}

#[test]
fn untrusted_or_incomplete_requests_cannot_produce_a_plan() {
    for (profile, preset, worker, reply, exit, calls) in [
        ("bad", "full", "CODEX", "", 2, ""),
        ("node", "default", "CODEX", "", 1, ""),
        ("node", "full", "CODEX", "REQUEST_CHANGES", 1, "codex\n"),
        (
            "node",
            "full",
            "CLAUDE",
            "APPROVE\ntests/private.mjs",
            1,
            "codex\nclaude\n",
        ),
    ] {
        let project = Project::new();
        let out = project
            .plan(profile, ["--preset", preset])
            .env(worker, reply)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(exit), "{profile} {preset} {worker}");
        assert_eq!(
            fs::read_to_string(project.0.join("calls")).unwrap_or_default(),
            calls
        );
        assert!(project.plans().is_empty());
    }
}

#[test]
fn rejects_source_drift_before_saving_the_plan() {
    let project = Project::new();
    project.stub(
        "claude",
        r#"printf changed > "$HOME/src/a.mjs"
printf %s "$CLAUDE""#,
    );
    let output = project.plan("node", ["--preset", "full"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(project.plans().is_empty());
}

const FULL: [&str; 2] = ["--preset", "full"];
const DEFAULT: [&str; 2] = ["--preset", "default"];

fn blocked(cmd: &mut Command) {
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
}

#[test]
fn qa_needs_fresh_scope_approval_and_never_sends_unselected_files() {
    let p = Project::new();
    let (dir, plan) = p.prepare("node", "src/a.mjs");
    let qa = |hash: &str| {
        let mut cmd = p.stage("qa", FULL, &dir);
        cmd.args(["--approve", hash]);
        cmd
    };
    let missing = p.stage("qa", FULL, &dir).output().unwrap();
    assert_eq!(missing.status.code(), Some(2));
    blocked(&mut qa(&"0".repeat(64)));
    blocked(qa(&plan).env("GOAL", "Changed"));
    let source = p.0.join("src/b.mjs");
    fs::write(&source, "Changed").unwrap();
    blocked(&mut qa(&plan));
    fs::write(source, "PRIVATE_CONTENT").unwrap();
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\n");
    let code = "import test from 'node:test';\ntest('count', () => { throw Error('red'); });";
    let out = qa(&plan)
        .env("CODEX", format!("ACCEPTANCE\n{code}"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let prompt = read(p.0.join("codex"));
    assert!(prompt.contains("Count distinct names") && prompt.contains("SELECTED_SOURCE"));
    assert!(!prompt.contains("PRIVATE_CONTENT") && !prompt.contains("src/b.mjs"));
    let test = dir.join("acceptance.test.mjs");
    let review = dir.join("review.txt");
    assert_eq!(read(&test).trim_end(), code);
    let evidence = read(&review);
    assert!(evidence.contains(&format!("plan_sha256={plan}")));
    assert!(evidence.contains(&format!("acceptance_sha256={}", digest(&test))));
    let approval = digest(&review);
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains(&format!("review_sha256={approval}"))
    );
    blocked(&mut qa(&plan));
    let run = || p.stage("run", DEFAULT, &dir);
    assert_eq!(run().output().unwrap().status.code(), Some(2));
    blocked(run().args(["--approve", &plan]));
    blocked(run().args(["--approve", &approval]).env("GOAL", "Changed"));
    fs::write(test, "changed").unwrap();
    blocked(run().args(["--approve", &approval]));
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\n");
    assert_eq!(p.only_attempt(), dir);
    assert!(!dir.join("report.txt").exists());
}

#[test]
fn rust_qa_uses_the_configured_adapter_and_rejects_non_test_responses() {
    let p = Project::new();
    let (dir, plan) = p.prepare("rust", "src/lib.rs");
    fs::write(
        p.0.join("qa.team"),
        "engineer e codex\nqa q claude\nreviewer r claude\n",
    )
    .unwrap();
    let qa = |response: &str| {
        p.stage("qa", ["--team", "qa.team"], &dir)
            .args(["--approve", &plan])
            .env("CLAUDE", response)
            .output()
            .unwrap()
    };
    for bad in ["REQUEST_CHANGES", "ACCEPTANCE\n  "] {
        assert_eq!(qa(bad).status.code(), Some(1));
        assert!(!dir.join("acceptance.rs").exists());
        assert!(!dir.join("review.txt").exists());
    }
    let code = "#[test]\nfn count() { panic!(\"red\"); }";
    let out = qa(&format!("ACCEPTANCE\n{code}"));
    assert!(out.status.success(), "{out:?}");
    assert_eq!(read(dir.join("acceptance.rs")).trim_end(), code);
    assert_eq!(
        read(p.0.join("calls")),
        "codex\nclaude\nclaude\nclaude\nclaude\n"
    );
    assert!(!dir.join("report.txt").exists());
}

#[test]
fn separate_stage_evidence_preserves_plan_approvals_and_qa_retries() {
    let p = Project::new();
    let (dir, plan) = p.prepare("node", "src/a.mjs");
    let id = dir.file_name().unwrap().to_str().unwrap();
    let path = dir.join("stages-v1.tsv");
    let evidence = read(&path);
    assert!(evidence.starts_with(&format!("v1\tplan\t{id}\t{id}\n")));
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let steps: Vec<_> = evidence
        .lines()
        .filter(|s| s.starts_with("begin"))
        .collect();
    assert_eq!(
        steps,
        [
            "begin\tworker\tproduct\tcodex",
            "begin\tworker\tarchitect\tclaude"
        ]
    );
    assert_eq!(evidence.matches("end\tok\t").count(), 2);
    for (reply, pass) in [("PRIVATE", false), ("ACCEPTANCE\n// PRIVATE", true)] {
        let out = p
            .stage("qa", FULL, &dir)
            .args(["--approve", &plan])
            .env("CODEX", reply)
            .output()
            .unwrap();
        assert_eq!(out.status.success(), pass);
    }
    let attempts: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|f| f.file_name().to_string_lossy().starts_with("qa-factory."))
        .map(|f| read(f.path()))
        .collect();
    assert_eq!(attempts.len(), 2);
    assert_ne!(attempts[0].lines().next(), attempts[1].lines().next());
    for text in &attempts {
        assert!(text.starts_with("v1\tqa\tfactory."));
        assert!(text.contains(&format!("\t{id}\nbegin\tworker\tqa\tcodex\n")));
        for private in ["PRIVATE", "SELECTED_SOURCE", "Allow counting", "APPROVE"] {
            assert!(!text.contains(private) && !evidence.contains(private));
        }
    }
    for result in ["ok", "failed"] {
        assert!(
            attempts
                .iter()
                .any(|t| t.contains(&format!("end\t{result}\t")))
        );
    }
    assert_eq!(plan, digest(&dir.join("plan.txt")));
    assert_eq!(read(path), evidence);
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\ncodex\n");
}

#[test]
fn history_links_the_run_to_the_accepted_qa_retry_in_recorded_order() {
    let p = Project::new();
    // Linking a plan requires the full Git revision from both local and remote evidence.
    for client in ["git", "gh"] {
        let path = p.0.join("bin").join(client);
        fs::write(&path, read(&path).replace("abc", &"a".repeat(40))).unwrap();
    }
    let (dir, plan) = p.prepare("node", "src/a.mjs");
    let id = dir.file_name().unwrap().to_str().unwrap();
    let qa = |reply, code, status: &str| {
        selection::result(
            p.stage("qa", FULL, &dir)
                .args(["--approve", &plan])
                .env("CODEX", reply),
            code,
        );
        fs::read_dir(&dir)
            .unwrap()
            .find_map(|file| {
                let path = file.unwrap().path();
                let attempt = path.file_stem()?.to_str()?.strip_prefix("qa-")?;
                read(&path).contains(status).then(|| attempt.to_owned())
            })
            .unwrap()
    };
    let refused = qa("REQUEST_CHANGES", 1, "end\tfailed\t");
    let accepted = qa(
        "ACCEPTANCE\nimport test from 'node:test'; test('PRIVATE',()=>{});",
        0,
        "end\tok\t",
    );
    let review = digest(&dir.join("review.txt"));
    // The isolated PATH has no Node, so the approved run stops at the baseline.
    blocked(p.stage("run", DEFAULT, &dir).args(["--approve", &review]));
    let run = fs::read_dir(p.0.join(".factory"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.join("report.txt").is_file())
        .unwrap();
    let run_id = run.file_name().unwrap().to_str().unwrap();
    assert!(read(run.join("stages-v1.tsv")).contains("begin\tbase\t"));
    for path in [
        run.join("report.txt"),
        run.join(format!("history-{run_id}.tsv")),
    ] {
        fs::File::open(path)
            .unwrap()
            .set_modified(std::time::SystemTime::UNIX_EPOCH)
            .unwrap();
    }
    let page = selection::result(p.cli().args(["board", "--project", ".", "--lang", "en"]), 0);
    let attempts = page
        .split("data-history=\"")
        .skip(1)
        .map(|part| part.split_once('"').unwrap().0)
        .collect::<Vec<_>>();
    assert_eq!(attempts, [id, &refused, &accepted, run_id]);
    assert!(page.split('<').any(|entry| {
        entry.contains(&format!("data-history=\"{run_id}\""))
            && entry.contains(&format!("data-selected-qa=\"{accepted}\""))
    }));
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\ncodex\n");
}

#[test]
fn unavailable_history_preserves_approval_checks_and_dispatch_count() {
    let p = Project::new();
    let counter = p.0.join(".factory/history-sequence-v1");
    fs::create_dir_all(&counter).unwrap();
    let (dir, plan) = p.prepare("node", "src/a.mjs");
    blocked(
        p.stage("qa", FULL, &dir)
            .args(["--approve", &"0".repeat(64)]),
    );
    selection::result(
        p.stage("qa", FULL, &dir)
            .args(["--approve", &plan])
            .env("CODEX", "ACCEPTANCE\n// PRIVATE"),
        0,
    );
    assert!(read(dir.join("review.txt")).contains(&format!("plan_sha256={plan}")));
    let page = selection::result(p.cli().args(["board", "--project", ".", "--lang", "en"]), 0);
    assert!(!page.contains("data-history="));
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\n");
    assert!(counter.is_dir());
}

#[test]
fn protected_manual_and_planned_runs_stop_before_dispatch_without_security() {
    let p = Project::new();
    let (dir, plan) = p.prepare("node", "src/a.mjs");
    let qa = p
        .stage("qa", FULL, &dir)
        .args(["--approve", &plan])
        .env("CODEX", "ACCEPTANCE\n// never execute this test")
        .output()
        .unwrap();
    assert!(qa.status.success(), "{qa:?}");
    let review = digest(&dir.join("review.txt"));
    let id = dir.file_name().unwrap().to_str().unwrap();
    let cli = || {
        let mut cmd = p.cli();
        cmd.args([
            "run",
            "--project",
            ".",
            "--preset",
            "default",
            "--require-security",
        ]);
        cmd
    };
    blocked(cli().args(["--plan", id, "--approve", &review]));
    blocked(cli().args([
        "--accept",
        "tests/private.mjs",
        "--file",
        "src/a.mjs",
        "Probe startup",
    ]));
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\n");
    let reports = fs::read_dir(p.0.join(".factory"))
        .unwrap()
        .map(|entry| entry.unwrap().path().join("report.txt"))
        .filter(|file| file.exists())
        .collect::<Vec<_>>();
    assert_eq!(reports.len(), 2);
    for path in reports {
        let report = read(path);
        assert!(report.contains("security_required=true\nsecurity_status=missing_worker\n"));
        assert!(report.ends_with("state=failed\n"));
        assert!(!report.contains("dispatch=") && !report.contains("base_passed="));
    }
}

#[test]
fn verify_lists_every_criterion_and_rejects_stale_or_unapproved_inputs() {
    let p = Project::new();
    let goal = "Goal\n\n## Acceptance\n\n- CA-01 · First\n- CA-02 · Second";
    let out = p.plan("node", FULL).env("GOAL", goal).output().unwrap();
    assert!(out.status.success());
    let file = &p.plans()[0];
    let dir = file.parent().unwrap();
    let test = "ACCEPTANCE\nconst marker = 'PRIVATE_TEST';";
    let qa = p
        .stage("qa", FULL, dir)
        .env("GOAL", goal)
        .env("CODEX", test)
        .args(["--approve", &digest(file)])
        .output()
        .unwrap();
    assert!(qa.status.success());
    let approval = digest(&dir.join("review.txt"));
    let plan_hash = digest(file);
    let case = dir.join("case.txt");
    let header = format!("review_sha256={approval}\n");
    fs::write(&case, &header).unwrap();
    let verify = |hash: &str| {
        let mut cmd = p.cli();
        cmd.env("GOAL", goal)
            .args(["qa", "verify", "--project", ".", "--plan"])
            .arg(dir.file_name().unwrap())
            .args(["--approve", &approval, "--case"])
            .arg(&case)
            .args(["--approve-case", hash]);
        cmd
    };
    let hash = digest(&case);
    let out = verify(&hash).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(digest(file), plan_hash);
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!(
            "review_sha256={approval}\ncase_sha256={hash}\nCA-01=unverified\nCA-02=unverified\n"
        )
    );
    blocked(&mut verify("wrong"));
    assert_eq!(verify(&hash).arg("extra").status().unwrap().code(), Some(2));
    fs::write(&case, "review_sha256=wrong\n").unwrap();
    blocked(&mut verify(&digest(&case)));
    fs::write(&case, &header).unwrap();
    blocked(verify(&hash).env("GOAL", "Changed"));
    fs::write(&case, format!("{header}CASE CA-01\ninput=PRIVATE_INPUT\nassertion=1\nexpected=private\nFILE src/b.mjs\nPRIVATE_CODE\nEND FILE\n")).unwrap();
    blocked(&mut verify(&hash));
    blocked(&mut verify(&digest(&case)));
    fs::write(dir.join("acceptance.test.mjs"), "changed").unwrap();
    fs::write(&case, header).unwrap();
    blocked(&mut verify(&hash));
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\n");
    assert_eq!(read(p.0.join("src/a.mjs")), "PRIVATE_CONTENT");
}

#[test]
fn approval_and_worker_stops_are_bilingual_and_do_not_disclose_a_reply() {
    let p = Project::new();
    let (dir, plan) = p.prepare("node", "src/a.mjs");
    for (hash, code) in [
        ("PRIVATE", "approval_refused"),
        (plan.as_str(), "invalid_response"),
    ] {
        let out = p
            .stage("qa", FULL, &dir)
            .args(["--approve", hash])
            .env("CODEX", "PRIVATE_MARKER")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1));
        let text = String::from_utf8(out.stderr).unwrap();
        assert!(
            text.contains(code) && text.contains("PT") && text.contains("EN"),
            "{text}"
        );
        assert!(!text.contains("PRIVATE"));
    }
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\n");
    let qa = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .find(|f| f.file_name().to_string_lossy().starts_with("qa-factory."))
        .unwrap();
    let evidence = read(qa.path());
    assert!(evidence.contains("begin\tworker\tqa\tcodex\nend\tfailed\t"));
    assert!(evidence.ends_with("stop\tinvalid_response\n"));
    assert!(!evidence.contains("PRIVATE"));
}

#[test]
fn explains_only_an_explicit_failure_without_guessing_from_dispatch() {
    let p = Project::new();
    let (dir, _) = p.prepare("node", "src/a.mjs");
    let id = dir.file_name().unwrap();
    let path = dir.join("report.txt");
    for (project, run) in [("--project", "--bad"), ("--bad", "--run")] {
        let result = p
            .cli()
            .args(["explain", project, ".", run])
            .arg(id)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(2));
    }
    let missing = p
        .cli()
        .args(["explain", "--project", ".", "--run"])
        .arg(id)
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1));
    assert!(
        String::from_utf8(missing.stderr)
            .unwrap()
            .contains("unknown")
    );
    assert_eq!(
        p.cli().arg("explain").output().unwrap().status.code(),
        Some(2)
    );
    let explain = || {
        let out = p
            .cli()
            .args(["explain", "--project", ".", "--run"])
            .arg(id)
            .output()
            .unwrap();
        assert!(out.status.success());
        let message = String::from_utf8(out.stdout).unwrap();
        assert!(!message.contains("PRIVATE"));
        message
    };
    for text in [
        "state=failed\n",
        "dispatch=reviewer\nstate=failed\n",
        "stop_stage=reviewer\nstop_reason=review_refused\n",
        "stop_stage=reviewer\nstop_reason=PRIVATE\nstate=failed\n",
        "stop_stage=reviewer\nstop_reason=unknown\nstate=failed\n",
        "stop_stage=PRIVATE\nstop_reason=timeout\nstate=failed\n",
        "stop_stage=reviewer\nstop_reason=timeout\nstop_reason=checks_failed\nstate=failed\n",
    ] {
        fs::write(&path, text).unwrap();
        assert!(explain().starts_with("unknown unknown"), "{text}");
    }
    for state in ["already_satisfied", "review_required"] {
        fs::write(&path, format!("state={state}\n")).unwrap();
        assert_eq!(explain(), format!("{state}\n"));
    }
    fs::write(
        &path,
        "stop_stage=reviewer\nstop_reason=review_refused\nstate=failed\n",
    )
    .unwrap();
    assert!(explain().starts_with("reviewer review_refused"));
    let note = "PT O projeto original falhou antes de qualquer alteração. Nenhum agente foi chamado. | EN The original project failed before any change. No agent was called.\n";
    for (stage, reason, lines) in [
        ("base", "checks_failed", 2),
        ("base", "timeout", 2),
        ("candidate", "checks_failed", 1),
        ("engineer", "timeout", 1),
    ] {
        fs::write(
            &path,
            format!("stop_stage={stage}\nstop_reason={reason}\nstate=failed\n"),
        )
        .unwrap();
        let text = explain();
        assert!(text.starts_with(&format!("{stage} {reason} | ")), "{text}");
        assert_eq!(text.lines().count(), lines, "{text}");
        assert_eq!(text.ends_with(note), lines == 2, "{text}");
    }
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\n");
}

#[test]
fn text_calls_keep_usage_unavailable_even_if_the_reply_looks_like_metadata() {
    let p = Project::new();
    let (dir, plan) = p.prepare("rust", "src/lib.rs");
    let id = dir.file_name().unwrap().to_str().unwrap();
    let unavailable = "-\t-\t-\t-\t-\t-\t-";
    let path = dir.join(format!("usage-{id}.tsv"));
    let expected = format!(
        "v1\tplan\t{id}\t{id}\nworker\tproduct\tcodex\tOpenAI\t{unavailable}\nworker\tarchitect\tclaude\tAnthropic\t{unavailable}\n"
    );
    assert_eq!(read(&path), expected);
    assert_eq!(
        fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let spoof = r#"{"type":"turn.completed","usage":{"input_tokens":3},"secret":"PRIVATE"}"#;
    let qa = || {
        let mut cmd = p.stage("qa", FULL, &dir);
        cmd.env("CODEX", spoof).args(["--approve", &plan]);
        cmd
    };
    blocked(&mut qa());
    assert!(!dir.join("review.txt").exists());
    let success = qa()
        .env("CODEX", format!("ACCEPTANCE\n// {spoof}"))
        .output()
        .unwrap();
    assert!(success.status.success());
    assert_eq!(
        read(dir.join("acceptance.rs")).trim_end(),
        format!("// {spoof}")
    );
    let mut retries = 0;
    for item in fs::read_dir(&dir).unwrap() {
        let path = item.unwrap().path();
        let name = path.file_stem().unwrap().to_str().unwrap();
        if let Some(attempt) = name.strip_prefix("qa-factory.") {
            let path = dir.join(format!("usage-factory.{attempt}.tsv"));
            let trace = read(path);
            assert_eq!(
                trace,
                format!(
                    "v1\tqa\tfactory.{attempt}\t{id}\nworker\tqa\tcodex\tOpenAI\t{unavailable}\n"
                )
            );
            retries += 1;
        }
    }
    assert_eq!(retries, 2);
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\ncodex\n");
    assert_eq!(digest(&dir.join("plan.txt")), plan);
}

const PRODUCT_EVENTS: &str = r#"{"type":"thread.started","thread_id":"PRIVATE"}
{"type":"turn.started"}
{"type":"item.completed","item":{"type":"agent_message","text":"PRIVATE update"}}
{"type":"item.completed","item":{"type":"agent_message","text":"APPROVE\nCount distinct names"}}
{"type":"turn.completed","usage":{"input_tokens":42,"cached_input_tokens":9,"output_tokens":0,"model":"PRIVATE"}}"#;

const ARCHITECT_RESULT: &str = r#"{"type":"result","subtype":"success","is_error":false,"result":"APPROVE\nsrc/a.mjs","usage":{"input_tokens":0,"output_tokens":7,"cache_read_input_tokens":50,"cache_creation_input_tokens":8},"total_cost_usd":0.012,"modelUsage":{"claude-sonnet-4-6":{"inputTokens":0}},"api_key":"PRIVATE"}"#;

#[test]
fn structured_usage_preserves_the_plan_and_calls_both_clients_once() {
    let run = |structured: bool| {
        let p = Project::new();
        p.stub(
            "codex",
            r#"printf '%s\n' "$@" > "$HOME/codex.argv"; printf %s "$CODEX""#,
        );
        p.stub(
            "claude",
            r#"printf '%s\n' "$@" > "$HOME/claude.argv"; printf %s "$CLAUDE""#,
        );
        let mut cmd = p.plan("node", FULL);
        if structured {
            cmd.env("FACTORY_USAGE", "structured")
                .env("CODEX", PRODUCT_EVENTS)
                .env("CLAUDE", ARCHITECT_RESULT);
        }
        let output = cmd.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(read(p.0.join("calls")), "codex\nclaude\n");
        assert!(!String::from_utf8_lossy(&output.stdout).contains("PRIVATE"));
        assert!(output.stderr.is_empty());
        let plan = &p.plans()[0];
        let dir = plan.parent().unwrap();
        let id = dir.file_name().unwrap().to_str().unwrap();
        let metrics = read(dir.join(format!("usage-{id}.tsv")));
        let header = format!("v1\tplan\t{id}\t{id}\n");
        assert!(read(dir.join("stages-v1.tsv")).starts_with(&header));
        if structured {
            assert_eq!(
                metrics,
                format!(
                    "{header}worker\tproduct\tcodex\tOpenAI\t-\t42\t0\t9\t-\t-\t-\nworker\tarchitect\tclaude\tAnthropic\tclaude-sonnet-4-6\t0\t7\t50\t8\t-\t-\n"
                )
            );
        }
        (
            read(plan),
            read(p.0.join("codex.argv")),
            read(p.0.join("claude.argv")),
        )
    };
    let (plan, codex, claude) = run(false);
    let (other, events, json) = run(true);
    assert_eq!(plan, other);
    assert_eq!(events, codex.replace("\n-\n", "\n--json\n-\n"));
    assert_eq!(
        json,
        claude.replace("--output-format\ntext\n", "--output-format\njson\n")
    );
}

#[test]
fn structured_usage_does_not_retry_or_disclose_the_payload_of_a_failed_client() {
    let p = Project::new();
    p.stub("claude", r#"printf %s "$CLAUDE"; exit 42"#);
    let response = r#"{"type":"result","subtype":"error_max_turns","is_error":true,"errors":["PRIVATE"],"usage":{"input_tokens":9,"output_tokens":0,"cache_creation_input_tokens":-1},"modelUsage":{"PRIVATE_TOKEN":{}},"total_cost_usd":7.79}"#;
    let output = p
        .plan("node", FULL)
        .env("FACTORY_USAGE", "structured")
        .env("CODEX", PRODUCT_EVENTS)
        .env("CLAUDE", response)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("PRIVATE"));
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\n");
    let dir = p.only_attempt();
    let id = dir.file_name().unwrap().to_str().unwrap();
    assert_eq!(
        read(dir.join(format!("usage-{id}.tsv"))),
        format!(
            "v1\tplan\t{id}\t{id}\nworker\tproduct\tcodex\tOpenAI\t-\t42\t0\t9\t-\t-\t-\nworker\tarchitect\tclaude\tAnthropic\t-\t9\t0\t-\t-\t-\t-\n"
        )
    );
    assert!(read(dir.join("stages-v1.tsv")).contains("\nend\tfailed\t"));
    assert!(!dir.join("plan.txt").exists());
}

#[test]
fn a_known_claude_failure_is_named_without_the_raw_error() {
    const SIGN_IN: &str = "Use claude auth login no Terminal.";
    for (mode, reply, reason) in [
        (
            "text",
            "Failed to authenticate. API Error: 401 PRIVATE",
            SIGN_IN,
        ),
        (
            "text",
            "You've hit your session limit PRIVATE",
            "O limite de utilização do Claude foi atingido.",
        ),
        (
            "structured",
            r#"{"type":"result","subtype":"success","is_error":true,"result":"Failed to authenticate. API Error: 401 PRIVATE"}"#,
            SIGN_IN,
        ),
    ] {
        let p = Project::new();
        p.stub("claude", r#"printf %s "$CLAUDE"; exit 1"#);
        let product = match mode {
            "text" => "APPROVE\nCount distinct names",
            _ => PRODUCT_EVENTS,
        };
        let output = p
            .plan("node", FULL)
            .env("FACTORY_USAGE", mode)
            .env("CODEX", product)
            .env("CLAUDE", reply)
            .output()
            .unwrap();
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(text.contains("architect provider_unavailable") && !text.contains("PRIVATE"));
        assert!(text.contains(reason), "{text}");
        assert!(
            read(p.only_attempt().join("stages-v1.tsv")).ends_with("stop\tprovider_unavailable\n")
        );
    }
}

#[test]
fn structured_usage_qa_preserves_the_exact_test_and_never_falls_back_to_text() {
    let p = Project::new();
    let (dir, hash) = p.prepare("rust", "src/lib.rs");
    let attempt = |mode: &str, data: &str| {
        p.stage("qa", FULL, &dir)
            .args(["--approve", &hash])
            .env("FACTORY_USAGE", mode)
            .env("CODEX", data)
            .output()
            .unwrap()
    };
    assert_eq!(attempt("other", "PRIVATE").status.code(), Some(1));
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\n");
    assert_eq!(
        attempt("structured", "ACCEPTANCE\nfake").status.code(),
        Some(1)
    );
    assert!(!dir.join("acceptance.rs").exists());
    let events = PRODUCT_EVENTS
        .replace("APPROVE\\nCount distinct names", "ACCEPTANCE\\n// example")
        .replace("42", "0");
    assert!(attempt("structured", &events).status.success());
    assert_eq!(read(dir.join("acceptance.rs")), "// example");
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\ncodex\n");
    let attempts = fs::read_dir(&dir)
        .unwrap()
        .filter_map(|file| {
            let path = file.unwrap().path();
            let name = path.file_stem()?.to_str()?;
            let id = name.strip_prefix("qa-")?;
            let usage = read(dir.join(format!("usage-{id}.tsv")));
            assert_eq!(read(&path).lines().next(), usage.lines().next());
            Some(usage)
        })
        .collect::<Vec<_>>();
    assert_eq!(attempts.len(), 3);
    assert_eq!(
        attempts
            .iter()
            .filter(|s| s.ends_with("worker\tqa\tcodex\tOpenAI\t-\t0\t0\t-\t-\t-\t-\n"))
            .count(),
        1
    );
    assert!(attempts.iter().all(|s| !s.contains("PRIVATE")));
}
