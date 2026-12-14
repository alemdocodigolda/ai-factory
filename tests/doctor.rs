use std::{
    fs,
    os::unix::fs::PermissionsExt,
    process::Command,
    time::{Duration, Instant},
};

const BIN: &str = env!("CARGO_BIN_EXE_factory");

#[test]
fn node_startup_is_private_bounded_and_uses_only_the_first_executable() {
    let tmp = Command::new("/usr/bin/mktemp")
        .arg("-d")
        .arg(std::env::temp_dir().join("doctor.XXXXXXXX"))
        .output()
        .unwrap();
    assert!(tmp.status.success());
    let root = std::path::PathBuf::from(String::from_utf8(tmp.stdout).unwrap().trim());
    let first = root.join("first bin");
    let second = root.join("second");
    fs::create_dir(&first).unwrap();
    fs::create_dir(&second).unwrap();
    let executable = |dir: &std::path::Path, body: &str| {
        let node = dir.join("node");
        fs::write(&node, body).unwrap();
        fs::set_permissions(node, fs::Permissions::from_mode(0o700)).unwrap();
    };
    let check_path = |lang: &str, expected: &str, path: &std::ffi::OsStr| {
        let out = Command::new(BIN)
            .args(["doctor", "--lang", lang])
            .current_dir(&root)
            .env("PATH", path)
            .env("PRIVATE_MARKER", "sensitive")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0));
        let report = String::from_utf8(out.stdout).unwrap();
        let lines = report
            .lines()
            .filter(|l| l.starts_with("node:"))
            .collect::<Vec<_>>();
        assert_eq!(lines, [expected]);
        assert!(!report.contains("PRIVATE_MARKER"));
        assert!(out.stderr.is_empty());
        assert!(!root.join("fallback").exists());
    };
    let path = std::env::join_paths([&first, &second]).unwrap();
    let check = |lang, expected| check_path(lang, expected, &path);
    check("pt", "node: ausente");
    check("en", "node: missing");
    executable(&second, "#!/bin/sh\n: > fallback\n");
    executable(
        &first,
        r#"#!/bin/sh
[ "$#" -eq 1 ] && [ "$1" = "--version" ] || exit 1
[ -z "$PRIVATE_MARKER" ] || exit 1
[ /dev/fd/0 -ef /dev/null ] && [ /dev/fd/1 -ef /dev/null ] && [ /dev/fd/2 -ef /dev/null ] || exit 1
echo PRIVATE_MARKER
echo PRIVATE_MARKER >&2
"#,
    );
    check("pt", "node: operacional");
    check("en", "node: operational");
    executable(&first, "#!/bin/sh\nexit 17\n");
    check("pt", "node: falhou ao iniciar");
    check("en", "node: failed to start");
    executable(&first, "#!/nonexistent/factory-interpreter\n");
    check("en", "node: failed to start");
    executable(&first, ": > interpreted\nexit 0\n");
    check("en", "node: failed to start");
    assert!(!root.join("interpreted").exists());
    executable(&first, "#!/bin/sh\nkill -TERM $$\n");
    check("pt", "node: falhou ao iniciar");
    executable(&first, "#!/bin/sh\nexec /bin/sleep 2.5\n");
    check("pt", "node: falhou ao iniciar");
    executable(&first, "#!/bin/sh\necho $$ > pid\nexec /bin/sleep 10\n");
    let started = Instant::now();
    check("en", "node: failed to start");
    assert!((Duration::from_millis(1800)..Duration::from_secs(6)).contains(&started.elapsed()));
    let pid = fs::read_to_string(root.join("pid")).unwrap();
    let alive = Command::new("/bin/kill")
        .args(["-0", pid.trim()])
        .output()
        .unwrap();
    assert!(!alive.status.success());
    executable(&root, "#!/bin/sh\n[ \"$1\" = --version ]\n");
    for local in [".", "", ":"] {
        check_path("en", "node: operational", local.as_ref());
    }
    fs::remove_dir_all(root).unwrap();
}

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
