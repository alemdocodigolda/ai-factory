use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_factory");

#[test]
fn rejects_unregistered_agents_before_running_anything() {
    let output = Command::new(BIN)
        .env("PATH", "/nonexistent")
        .args([
            "run",
            "--project",
            "/nonexistent",
            "--agent",
            "PRIVATE_MARKER",
            "Implementa factory version",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let err = String::from_utf8(output.stderr).unwrap();
    assert!(err.contains("agente"));
    assert!(!err.contains("PRIVATE_MARKER"));
}

#[test]
fn refuses_non_factory_project_without_creating_a_task() {
    let dir = std::env::temp_dir().join(format!("factory-empty-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let result = Command::new(BIN)
        .env("PATH", "/nonexistent")
        .args(["run", "--project"])
        .arg(&dir)
        .args(["--agent", "codex", "Implementa factory version"])
        .output()
        .unwrap();
    assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
    std::fs::remove_dir(dir).unwrap();
    assert_eq!(result.status.code(), Some(1));
}

#[test]
fn lists_supported_adapter_without_executing_a_provider() {
    let out = Command::new(BIN)
        .env("PATH", "/nonexistent")
        .args(["agents", "list"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains("codex: ausente")
    );
}

#[test]
fn checks_both_flags_and_goal_before_project_access() {
    let status = |project: &str, agent: &str, goal: &str| {
        Command::new(BIN)
            .env("PATH", "/nonexistent")
            .args(["run", project, "/nonexistent", agent, "codex", goal])
            .output()
            .unwrap()
            .status
            .code()
    };
    assert_eq!(status("--bad", "--agent", "factory version"), Some(2));
    assert_eq!(status("--project", "--bad", "factory version"), Some(2));
    assert_eq!(status("--project", "--agent", "other"), Some(2));
    let boundary = format!("{:500}", "factory version");
    assert_eq!(status("--project", "--agent", &boundary), Some(1));
    assert_eq!(
        status("--project", "--agent", &format!("{boundary}!")),
        Some(2)
    );
}

#[test]
fn lists_the_provider_and_distinguishes_unsupported_tools() {
    let output = Command::new(BIN)
        .env("PATH", "/nonexistent")
        .args(["agents", "list"])
        .output()
        .unwrap();
    let listing = String::from_utf8(output.stdout).unwrap();
    assert!(listing.contains("codex: ausente (OpenAI)"));
    assert!(!listing.contains("opencode"));
}

#[test]
fn accepts_registration_but_rejects_ambiguous_tasks() {
    let status = |goal: &str| {
        Command::new(BIN)
            .env("PATH", "/nonexistent")
            .args(["run", "--project", "/nonexistent", "--agent", "codex", goal])
            .output()
            .unwrap()
            .status
            .code()
    };
    assert_eq!(status("Regista Claude Code"), Some(1));
    assert_eq!(
        status("Regista Claude Code e implementa factory version"),
        Some(2)
    );
}

#[test]
fn accepts_team_requests_independent_of_pilot_phrases() {
    let output = Command::new(BIN)
        .env("PATH", "/nonexistent")
        .args([
            "run",
            "--project",
            "/nonexistent",
            "--team",
            "missing.team",
            "--accept",
            "check.rs",
            "--file",
            "src/lib.rs",
            "Count available formats",
        ])
        .output()
        .unwrap();
    // A valid request reaches local preflight even for a previously unknown goal.
    assert_eq!(output.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("Count available formats"));
}

#[test]
fn team_arguments_fail_closed_before_preflight() {
    let status = |flags: [&str; 4], test: &str, goal: &str| {
        let [project, team, accept, file] = flags;
        Command::new(BIN)
            .env("PATH", "/nonexistent")
            .args([
                "run",
                project,
                "/nonexistent",
                team,
                "missing.team",
                accept,
                test,
                file,
                "src/a.rs",
                goal,
            ])
            .output()
            .unwrap()
            .status
            .code()
    };
    let flags = ["--project", "--team", "--accept", "--file"];
    for i in 0..flags.len() {
        let mut bad = flags;
        bad[i] = "--bad";
        assert_eq!(status(bad, "test.rs", "goal"), Some(2));
    }
    assert_eq!(status(flags, "test.rs", "  "), Some(2));
    assert_eq!(status(flags, "test.sh", "goal"), Some(2));
    assert_eq!(status(flags, "test.rs", &"g".repeat(2000)), Some(1));
    assert_eq!(status(flags, "test.rs", &"g".repeat(2001)), Some(2));
}
