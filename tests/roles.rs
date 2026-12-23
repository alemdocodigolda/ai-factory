use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_factory"))
        .env("PATH", "/nonexistent")
        .args(args)
        .output()
        .unwrap()
}

fn successful(args: &[&str]) -> String {
    let output = run(args);
    assert!(output.status.success(), "{args:?} failed");
    assert!(output.stderr.is_empty());
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn catalogue_and_team_files_work_without_providers() {
    let roles = successful(&["roles", "list"]);
    let ids = [
        "product",
        "architect",
        "engineer",
        "qa",
        "security",
        "reviewer",
        "release",
    ];
    assert_eq!(roles.lines().count(), ids.len());
    for (id, line) in ids.iter().zip(roles.lines()) {
        let kind = if matches!(*id, "engineer" | "reviewer") {
            "required"
        } else {
            "optional"
        };
        assert!(line.starts_with(&format!("{id} [{kind}] ")));
        assert!(line.contains(" — "));
    }
    let full = successful(&["teams", "show", "full"]);
    assert_eq!(full.lines().count(), ids.len());
    for (id, row) in ids.iter().zip(full.lines()) {
        let fields: Vec<_> = row.split_whitespace().collect();
        assert_eq!(fields.len(), 3);
        assert_eq!(fields[0], *id);
        assert_eq!(fields[1], format!("{id}-01"));
        assert!(matches!(fields[2], "codex" | "claude"));
    }
    assert_eq!(
        successful(&["teams", "show", "default"]),
        "engineer engineer-01 codex\nreviewer reviewer-01 claude\n"
    );
    let help = successful(&["--help"]);
    assert!(help.contains("factory roles list") && help.contains("factory teams show"));
    for args in [
        vec!["roles", "list", "extra"],
        vec!["teams", "show"],
        vec!["teams", "show", "PRIVATE_MARKER"],
        vec!["teams", "show", "full", "extra"],
    ] {
        let out = run(&args);
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&out.stderr).contains("PRIVATE_MARKER"));
    }
}

#[test]
fn rejects_wrong_actions_and_keeps_catalogue_distinct_from_agents() {
    for args in [
        vec!["roles", "show"],
        vec!["teams", "list", "full"],
        vec!["roles"],
        vec!["teams", "show", "DEFAULT"],
    ] {
        assert_eq!(run(&args).status.code(), Some(2));
    }
    let agents = successful(&["agents", "list"]);
    for row in successful(&["teams", "show", "full"]).lines() {
        let adapter = row.split_whitespace().last().unwrap();
        assert!(
            agents
                .lines()
                .any(|a| a.starts_with(&format!("{adapter}: ")))
        );
    }
}

#[test]
fn explicit_presets_reach_preflight_and_unknown_ones_are_rejected() {
    let status = |key: &str, value: &str| {
        let out = run(&[
            "run",
            "--project",
            "/nonexistent",
            key,
            value,
            "--accept",
            "case.rs",
            "--file",
            "src/main.rs",
            "Goal",
        ]);
        assert!(!String::from_utf8_lossy(&out.stderr).contains("PRIVATE_MARKER"));
        out.status.code()
    };
    for name in ["default", "full"] {
        assert_eq!(status("--preset", name), Some(1));
    }
    assert_eq!(status("--preset", "PRIVATE_MARKER"), Some(2));
    assert_eq!(status("--team", "default"), Some(1));
    let help = successful(&["--help"]);
    assert!(help.contains("--preset"));
    for selector in ["--plan", "--accept"] {
        assert!(
            help.lines()
                .any(|line| line.starts_with("factory run --project <dir>")
                    && line.contains(&format!("[--require-security] [--retry] {selector}")))
        );
    }
}
