use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

fn factory(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_factory"));
    cmd.current_dir(dir).env_clear().env("PATH", "/nonexistent");
    if let Some(path) = std::env::var_os("LLVM_PROFILE_FILE") {
        cmd.env("LLVM_PROFILE_FILE", path);
    }
    cmd
}

#[test]
fn skills_are_independent_of_home_project_and_tools() {
    let root = std::env::temp_dir().join(format!("factory-skills-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let first = factory(&root).args(["skills", "list"]).output().unwrap();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert!(first.stderr.is_empty());
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);

    let home = root.join("profile");
    fs::create_dir_all(home.join(".agents/skills/ponytail")).unwrap();
    let local = home.join(".agents/skills/ponytail/SKILL.md");
    fs::write(&local, "PRIVATE_MARKER").unwrap();
    for tool in ["codex", "claude", "gh", "git", "shasum", "curl", "python3"] {
        let path = home.join(tool);
        fs::write(&path, "#!/bin/sh\n: > called\nexit 1\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let second = factory(&root)
        .env("HOME", &home)
        .env("PATH", &home)
        .args(["skills", "list"])
        .output()
        .unwrap();
    assert_eq!(first, second);
    assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    assert_eq!(fs::read_to_string(local).unwrap(), "PRIVATE_MARKER");
    fs::remove_dir_all(&root).unwrap();

    let list = String::from_utf8(first.stdout).unwrap();
    assert!(!list.contains("PRIVATE_MARKER"));
    assert_eq!(
        list.lines().filter(|l| l.starts_with("pstack/")).count(),
        54
    );
    for (status, count) in [
        ("[portable]", 6),
        ("[coordinator-unavailable]", 2),
        ("[coordinator-opt-in]", 2),
        ("[host-unavailable]", 4),
        ("[unsupported]", 42),
    ] {
        assert_eq!(list.matches(status).count(), count, "{status}");
    }
    let entries = list
        .lines()
        .filter(|line| line.contains(" default="))
        .collect::<Vec<_>>();
    assert_eq!(entries.len(), 56);
    for line in entries {
        for field in [" roles=", " trigger=", " requires="] {
            assert!(line.contains(field), "{line}");
        }
        let scope = if line.contains("[portable]")
            || line.contains("[coordinator-unavailable]")
            || line.contains("[coordinator-opt-in]")
        {
            " sha256="
        } else {
            " source-sha256="
        };
        let (_, digest) = line.split_once(scope).unwrap();
        assert_eq!(digest.len(), 64);
        assert!(digest.bytes().all(|b| b.is_ascii_hexdigit()));
    }
    for expected in [
        "Factory skills v1 · adapted instructions",
        "sha256 covers embedded text including references",
        "source-sha256 covers the upstream SKILL.md",
        "ponytail [portable] default=yes mode=full",
        "security, accessibility",
        "Crapper below 10",
        "Dryer at 0.8",
        "Mutator",
        "ref=architect/references/design-red-flags.md ",
        "ref=poteto-mode/playbooks/bug-fix.md ",
        "ub-mode [portable] default=yes",
        "pstack/architect [portable] default=no",
        "pstack/tdd [portable] default=no",
        "pstack/poteto-mode [portable] default=no",
        "pstack/blast-radius [portable] default=no",
        "pstack/interrogate [coordinator-unavailable]",
        "pstack/arena [coordinator-opt-in] default=no roles=engineer,reviewer",
        "pstack/swarm [coordinator-opt-in] default=no roles=engineer,reviewer",
        "pstack/reflect [coordinator-unavailable]",
        "pstack/setup-pstack [host-unavailable]",
        "pstack/technical-writing [unsupported]",
        "pstack-codex 0.1.0",
        "c01848810e995f356b91dfcf5d1d24fa8c5dda67",
        "3da62bf3fcfd2034de41f30d920d2739e566171f",
        "9d2841a9c318bf78ebc25b1eb1e78ac0b6c5c2bd",
        "850d7f2e9f5e55dff7eb00a0a479337fe79eb22f",
        "MIT License",
        "Permission is hereby granted",
        "THE SOFTWARE IS PROVIDED",
    ] {
        assert!(list.contains(expected), "{expected}");
    }
    assert_eq!(list.matches("Copyright (c) 2026").count(), 4);
}

#[test]
fn skills_require_the_exact_command() {
    let dir = Path::new(".");
    let help = factory(dir).arg("--help").output().unwrap();
    assert!(
        String::from_utf8(help.stdout)
            .unwrap()
            .contains("factory skills list\n")
    );
    for args in [
        vec!["skills"],
        vec!["unknown", "list"],
        vec!["skills", "show"],
        vec!["skills", "list", "PRIVATE_MARKER"],
    ] {
        let error = factory(dir).args(args).output().unwrap();
        assert_eq!(error.status.code(), Some(2));
        assert!(error.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&error.stderr).contains("PRIVATE_MARKER"));
    }
}
