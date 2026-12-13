use std::{fs, os::unix::fs::PermissionsExt, process::Command};

const BIN: &str = env!("CARGO_BIN_EXE_factory");

#[test]
fn rejects_unknown_options_without_echoing_input() {
    let output = Command::new(BIN)
        .args(["doctor", "PRIVATE_MARKER"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("PRIVATE_MARKER"));
}

#[test]
fn english_report_handles_missing_tools() {
    let out = Command::new(BIN)
        .args(["doctor", "--lang", "en"])
        .env("PATH", "/nonexistent")
        .output()
        .unwrap();
    assert!(out.status.success());
    let report = String::from_utf8(out.stdout).unwrap();
    for field in [
        "CPU:",
        "macOS:",
        "Architecture:",
        "Memory:",
        "Memory pressure:",
        "Free space:",
        "Metal:",
        "GitHub: not checked",
        "ollama: missing",
        "codex: missing",
        "Ollama service:",
        "Ollama models:",
    ] {
        assert!(report.contains(field), "{field}");
    }
    assert!(out.stderr.is_empty());
    assert!(!report.contains("ai-factory"));
}

#[test]
fn portuguese_fallback_preserves_existing_command_and_private_output() {
    let dir = std::env::temp_dir().join(format!("factory-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let script = "#!/bin/sh\necho PRIVATE_MARKER\necho PRIVATE_MARKER >&2\nexit 1\n";
    for name in ["factory", "git", "gh", "ollama"] {
        let path = dir.join(name);
        fs::write(&path, script).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::os::unix::fs::symlink(BIN, dir.join("ai-factory")).unwrap();
    let run = |args: &[&str]| {
        Command::new(dir.join("ai-factory"))
            .args(args)
            .env("PATH", &dir)
            .output()
            .unwrap()
    };
    fs::write(
        dir.join("git"),
        r#"#!/bin/sh
echo PRIVATE_MARKER
echo PRIVATE_MARKER >&2
[ "$3" = user.email ]
"#,
    )
    .unwrap();
    fs::write(dir.join("codex"), "plain text").unwrap();
    fs::create_dir(dir.join("claude")).unwrap();
    let default = run(&["doctor"]);
    let checked = run(&["doctor", "--lang", "pt", "--github"]);
    assert_eq!(fs::read_to_string(dir.join("factory")).unwrap(), script);
    fs::remove_dir_all(dir).unwrap();
    assert!(
        String::from_utf8(default.stdout)
            .unwrap()
            .contains("GitHub: não verificado")
    );
    assert!(checked.status.success());
    assert!(checked.stderr.is_empty());
    let report = String::from_utf8(checked.stdout).unwrap();
    assert!(!report.contains("PRIVATE_MARKER"));
    for field in [
        "Memória:",
        "user.name: por configurar",
        "user.email: configurado",
        "claude: ausente",
        "codex: ausente",
        "GitHub: não confirmado",
        "ollama: encontrado",
        "ai-factory",
    ] {
        assert!(report.contains(field), "{field}");
    }
}

#[test]
fn discovers_multiple_agents_without_launching_them_or_flagging_itself() {
    let dir = std::env::temp_dir().join(format!("factory-agents-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    for agent in ["claude", "codex", "opencode"] {
        let path = dir.join(agent);
        fs::write(&path, "#!/bin/sh\n: > invoked\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::os::unix::fs::symlink(BIN, dir.join("factory")).unwrap();
    let result = Command::new(BIN)
        .current_dir(&dir)
        .args(["doctor", "--lang", "en"])
        .env("PATH", &dir)
        .output()
        .unwrap();
    let invoked = dir.join("invoked").exists();
    fs::remove_dir_all(dir).unwrap();
    assert!(!invoked);
    let report = String::from_utf8(result.stdout).unwrap();
    for name in ["claude", "codex", "opencode"] {
        assert!(report.contains(&format!("{name}: found")));
    }
    assert!(!report.contains("ai-factory"));
}

#[test]
fn usage_and_language_validation() {
    let help = Command::new(BIN).arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8(help.stdout).unwrap().contains("doctor"));
    for args in [
        vec!["run"],
        vec!["doctor", "--lang"],
        vec!["doctor", "--lang", "fr"],
    ] {
        assert_eq!(
            Command::new(BIN).args(args).output().unwrap().status.code(),
            Some(2)
        );
    }
}
