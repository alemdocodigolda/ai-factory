use super::*;
use process::Temp;

pub(super) fn fixture(dir: &Path) -> Files {
    let base = Files::from([
        ("Cargo.toml".into(), include_str!("../../Cargo.toml").into()),
        ("Cargo.lock".into(), String::new()),
        ("README.md".into(), "Example\n".into()),
        (
            "src/main.rs".into(),
            "let usage = \"factory doctor\";\n        Some(\"doctor\") => {}\n".into(),
        ),
        ("tests/fixed.rs".into(), "fixed".into()),
    ]);
    project::save(dir, &base).unwrap();
    base
}

fn job(goal: &str) -> Job<'_> {
    Job {
        goal,
        task: Task::Version,
        adapter: &AGENTS[0],
    }
}

pub(super) fn example(_: &Adapter, source: &str) -> io::Result<String> {
    assert!(source.contains("doctor"));
    Ok("Some(\"version\") if args.as_slice().is_empty() => {\n    println!(\"factory {}\", env!(\"CARGO_PKG_VERSION\"));\n    return ExitCode::SUCCESS;\n}".into())
}

#[test]
fn stops_without_a_provider_on_replay_or_failure() {
    let tmp = Temp::new().unwrap();
    let dir = tmp.path.join("root");
    let base = fixture(&dir);
    let agent = |_: &Adapter, _: &str| panic!("provider must not run");
    let checked = |_: &Path, _: Task| {
        Ok(ResultSet {
            passed: 5,
            satisfied: true,
        })
    };
    let failed = |_: &Path, _: Task| Err(Error::other("refused"));
    for check in [checked as Check, failed] {
        let task = project::create_run(&dir).unwrap();
        let mut report = fs::File::create_new(task.join("report.txt")).unwrap();
        assert!(!matches!(
            pilot(&task, &base, job("test"), &mut report, agent, check),
            Ok(Some(_))
        ));
        assert!(!task.join("candidate").exists());
    }
}

#[test]
fn patch_is_scoped_to_the_reviewed_change_and_detects_drift() {
    let tmp = Temp::new().unwrap();
    let root = tmp.path.join("root");
    let base = fixture(&root);
    let task = project::create_run(&root).unwrap();
    let mut report = fs::File::create_new(task.join("report.txt")).unwrap();
    let files = pilot(&task, &base, job("test"), &mut report, example, |dir, _| {
        let added = dir.join("tests/version.rs").is_file();
        Ok(ResultSet {
            passed: if added { 6 } else { 5 },
            satisfied: added,
        })
    })
    .unwrap()
    .unwrap();
    assert_eq!(files[Path::new("tests/fixed.rs")], "fixed");
    review::finish(&root, &task, &base, &files, &mut report).unwrap();
    let patch = fs::read_to_string(task.join("change.patch")).unwrap();
    assert!(patch.contains("--- /dev/null\n+++ b/tests/version.rs"));
    assert!(patch.contains("--- a/src/main.rs"));
    assert!(files[Path::new("src/main.rs")].contains("let usage = \"factory version"));
    assert!(patch.contains("+++ b/src/main.rs"));
    assert!(patch.contains("+++ b/README.md"));
    assert_eq!(project::snapshot(&root).unwrap(), base);
    fs::write(task.join("candidate/src/main.rs"), "tampered").unwrap();
    assert!(review::finish(&root, &task, &base, &files, &mut report).is_err());
}

fn failed_report(check: Check) -> String {
    let tmp = Temp::new().unwrap();
    let root = tmp.path.join("root");
    fixture(&root);
    assert!(run(&root, job("test"), example, check).is_err());
    let task = fs::read_dir(root.join(".factory"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(!task.join("change.patch").exists());
    assert!(!task.join("feedback.tsv").exists());
    let report = fs::read_to_string(task.join("report.txt")).unwrap();
    assert!(!report.contains("PRIVATE"));
    assert_eq!(report.matches("automatic_feedback=").count(), 1);
    assert_eq!(
        feedback::start(&["--project".into(), root.into(), "--automatic".into()]),
        ExitCode::SUCCESS
    );
    report
}

#[test]
fn pilot_operational_errors_are_not_negative_check_results() {
    let checks: [Check; 3] = [
        |_, _| Err(io::ErrorKind::TimedOut.into()),
        |_, _| Err(io::ErrorKind::PermissionDenied.into()),
        |_, _| Err(Error::other("PRIVATE temporary directory")),
    ];
    for check in checks {
        let report = failed_report(check);
        assert!(!report.contains("stop_reason="));
        assert!(report.ends_with("automatic_feedback=failed\nstate=failed\n"));
    }
}

#[test]
fn integrity_failure_is_not_a_failed_check() {
    let report = failed_report(|dir, _| {
        fs::write(dir.join("README.md"), "PRIVATE")?;
        Ok(ResultSet {
            passed: 5,
            satisfied: true,
        })
    });
    assert!(!report.contains("stop_reason="));
    assert!(report.ends_with("automatic_feedback=failed\nstate=failed\n"));
}

#[test]
fn base_check_failure_stops_before_proposal() {
    let report = failed_report(|_, _| Err(Error::new(io::ErrorKind::InvalidData, "PRIVATE")));
    assert!(!report.contains("attempt="));
    assert!(report.contains("stop_stage=base\nstop_reason=checks_failed\n"));
    assert!(report.ends_with("automatic_feedback=checks_failed\nstate=failed\n"));
}

#[test]
fn proposal_requires_both_acceptance_and_suite() {
    for validate in [
        |dir: &Path, _: Task| {
            if dir.ends_with("candidate") {
                return Err(Error::new(io::ErrorKind::InvalidData, "PRIVATE"));
            }
            Ok(ResultSet {
                passed: 5,
                satisfied: false,
            })
        },
        |dir: &Path, _: Task| {
            Ok(ResultSet {
                passed: 5,
                satisfied: dir.ends_with("candidate"),
            })
        },
        |dir: &Path, _: Task| {
            Ok(ResultSet {
                passed: if dir.ends_with("candidate") { 6 } else { 5 },
                satisfied: false,
            })
        },
    ] {
        let report = failed_report(validate);
        assert!(report.contains("base_satisfied=false\nattempt=1\n"));
        assert!(report.contains("stop_stage=candidate\nstop_reason=checks_failed\n"));
        assert!(report.ends_with("automatic_feedback=checks_failed\nstate=failed\n"));
    }
}

#[test]
fn records_outcomes_without_storing_the_goal() {
    let tmp = Temp::new().unwrap();
    let root = tmp.path.join("root");
    fixture(&root);
    let ok = |path: &Path, _: Task| {
        Ok(ResultSet {
            passed: 5 + usize::from(path.ends_with("candidate")),
            satisfied: path.ends_with("candidate"),
        })
    };
    run(&root, job("private objective"), example, ok).unwrap();
    assert!(
        run(
            &root,
            job("private objective"),
            |_, _| Err(Error::other("denied")),
            ok
        )
        .is_err()
    );
    run(&root, job("private objective"), example, |_, _| {
        Ok(ResultSet {
            passed: 6,
            satisfied: true,
        })
    })
    .unwrap();
    let mut reports = String::new();
    assert_eq!(
        feedback::start(&[
            "--project".into(),
            root.clone().into(),
            "--automatic".into()
        ]),
        ExitCode::SUCCESS
    );
    for dir in fs::read_dir(root.join(".factory")).unwrap() {
        let dir = dir.unwrap().path();
        assert!(!dir.join("feedback.tsv").exists());
        let report = fs::read_to_string(dir.join("report.txt")).unwrap();
        assert_eq!(report.matches("automatic_feedback=").count(), 1);
        assert!(!report.contains("stop_reason="));
        reports.push_str(&report);
    }
    for state in ["review_required", "failed", "already_satisfied"] {
        assert!(reports.contains(&format!("automatic_feedback={state}\nstate={state}\n")));
    }
    assert!(!reports.contains("private objective"));
}

#[test]
fn does_not_overwrite_existing_tests() {
    let tmp = Temp::new().unwrap();
    let mut base = fixture(&tmp.path.join("root"));
    let code = example(&AGENTS[0], "doctor").unwrap();
    base.insert("tests/version.rs".into(), "protected".into());
    assert!(change::candidate(&base, &code).is_err());
    base.remove(Path::new("tests/version.rs"));
    base.insert("src/main.rs".into(), "missing anchor".into());
    assert!(change::candidate(&base, &code).is_err());
}

#[test]
fn same_task_different_adapters_record_only_the_selected_provider() {
    let tmp = Temp::new().unwrap();
    let mut patches = Vec::new();
    for adapter in AGENTS {
        let root = tmp.path.join(adapter.id);
        fixture(&root);
        let job = Job {
            goal: "factory version",
            task: Task::Version,
            adapter,
        };
        run(&root, job, example, |dir, _| {
            Ok(ResultSet {
                passed: 5 + usize::from(dir.ends_with("candidate")),
                satisfied: dir.ends_with("candidate"),
            })
        })
        .unwrap();
        let task = fs::read_dir(root.join(".factory"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let report = fs::read_to_string(task.join("report.txt")).unwrap();
        assert!(report.contains(&format!(
            "agent={}\nprovider={}\n",
            adapter.id, adapter.provider
        )));
        patches.push(fs::read(task.join("change.patch")).unwrap());
    }
    assert!(patches.len() >= 2);
    assert!(patches.windows(2).all(|pair| pair[0] == pair[1]));
}

#[test]
fn registration_can_only_generate_a_bounded_adapter() {
    let tmp = Temp::new().unwrap();
    let root = tmp.path.join("source");
    let mut base = fixture(&root);
    base.insert(
        "src/bootstrap/registry.rs".into(),
        "pub(super) const AGENTS: &[Adapter] = &[CODEX];".into(),
    );
    let task = Task::from_goal("Register Claude Code").unwrap();
    let prompt = task.prompt("Register Claude Code", &base);
    assert!(!prompt.contains("factory doctor"));
    assert_eq!(task.name(), "register claude");
    assert!(task.candidate(&base, "--tools Bash").is_err());
    let groups = prompt
        .split_once("Mandatory groups:\n")
        .unwrap()
        .1
        .split_once("\nOptional groups:")
        .unwrap()
        .0;
    let candidate = task.candidate(&base, groups).unwrap();
    assert_eq!(
        candidate[Path::new("src/main.rs")],
        base[Path::new("src/main.rs")]
    );
    assert!(candidate.contains_key(Path::new("tests/claude.rs")));
}
