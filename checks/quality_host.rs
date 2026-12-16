// Compile as a host test so the CLI can enter the normal macOS sandbox.
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Command};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

impl Fixture {
    fn new() -> Self {
        let out = Command::new("/usr/bin/mktemp").arg("-d").output().unwrap();
        assert!(out.status.success());
        let root = fs::canonicalize(String::from_utf8(out.stdout).unwrap().trim()).unwrap();
        for dir in ["src", "tests", "bin", ".metrics", "tools"] {
            fs::create_dir(root.join(dir)).unwrap();
        }
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname='limits'\nversion='1.0.0'\nedition='2024'\n[workspace]\n",
        )
        .unwrap();
        fs::write(
            root.join("Cargo.lock"),
            "version = 4\n[[package]]\nname = \"limits\"\nversion = \"1.0.0\"\n",
        )
        .unwrap();
        fs::write(
            root.join("src/lib.rs"),
            "pub fn starts(ms:u32)->bool { ms <= 3000 }\n",
        )
        .unwrap();
        fs::write(
            root.join("tests/check.rs"),
            "#[test] fn early() { assert!(limits::starts(10)); }",
        )
        .unwrap();
        fs::write(
            root.join("independent.rs"),
            "#[test] fn exact() { assert!(limits::starts(2000)); assert!(!limits::starts(2001)); }",
        )
        .unwrap();
        fs::write(
            root.join("quality.toml"),
            "[build]\nrustc = '/usr/bin/false'\n",
        )
        .unwrap();
        fs::write(root.join(".metrics/crap.edn"), "PRIVATE_STALE").unwrap();
        fs::write(
            root.join("crapper.py"),
            "raise RuntimeError('PRIVATE_PROJECT')",
        )
        .unwrap();
        for (name, answer) in [
            (
                "codex",
                "FILE src/lib.rs\npub fn starts(ms:u32)->bool { ms <= 2000 }\nEND FILE",
            ),
            ("claude", "APPROVE"),
        ] {
            let path = root.join("bin").join(name);
            fs::write(
                &path,
                format!("#!/bin/sh\n[ \"$(/usr/bin/grep -Fc 'Skill ub-mode (v1)')\" = 1 ] || exit 1\nprintf '%s' '{answer}'\n"),
            )
            .unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        Self(root)
    }
    fn run(&self, home: &std::path::Path) -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_factory"))
            .current_dir(&self.0)
            .env_clear()
            .envs(std::env::vars_os().filter(|(k, _)| k == "LLVM_PROFILE_FILE"))
            .env("PYTHONPATH", &self.0)
            .env("PATH", self.0.join("bin"))
            .env("HOME", home)
            .args([
                "run",
                "--project",
                ".",
                "--preset",
                "default",
                "--accept",
                "independent.rs",
                "--file",
                "src/lib.rs",
                "limit",
            ])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let dir = fs::read_dir(self.0.join(".factory"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.is_dir())
            .unwrap();
        let report = fs::read_to_string(dir.join("report.txt")).unwrap();
        assert_eq!(
            fs::read_to_string(self.0.join(".metrics/crap.edn")).unwrap(),
            "PRIVATE_STALE"
        );
        assert_eq!(
            fs::read(self.0.join("src/lib.rs")).unwrap(),
            fs::read(dir.join("base/src/lib.rs")).unwrap()
        );
        assert_eq!(
            fs::read_to_string(dir.join("candidate/src/lib.rs")).unwrap(),
            "pub fn starts(ms:u32)->bool { ms <= 2000 }\n"
        );
        assert!(!report.contains("PRIVATE") && !report.contains("pub fn"));
        assert!(!report.contains("Give each decision one owner"));
        assert!(report.contains("base_passed=1\nbase_satisfied=false"));
        assert!(report.contains("candidate_passed=1\ncandidate_satisfied=true"));
        assert_eq!(report.matches("dispatch=").count(), 2);
        assert_eq!(report.matches("\nquality=").count(), 1);
        report
    }
}
#[test]
fn rust_quality_uses_only_current_evidence() {
    let report = Fixture::new().run(&std::env::home_dir().unwrap());
    for line in [
        "quality=passed",
        "quality_functions=1",
        "quality_crap_max=1",
        "quality_coverage=100",
        "quality_duplicates=0",
        "quality_executed=1",
        "quality_killed=1",
        "quality_survived=0",
        "quality_uncovered=0",
    ] {
        assert!(
            report.lines().any(|s| s == line),
            "{line} missing\n{report}"
        );
    }
}
#[test]
fn missing_tools_do_not_reuse_checkout_evidence() {
    let fixture = Fixture::new();
    let report = fixture.run(&fixture.0);
    assert!(report.contains("quality=unavailable\n"));
    assert!(!report.contains("quality=passed"));
}

#[test]
fn existing_duplicate_and_surviving_mutation_require_review() {
    let fixture = Fixture::new();
    fs::write(
        fixture.0.join("src/other.rs"),
        "pub fn starts(ms:u32)->bool { ms <= 2000 }\n",
    )
    .unwrap();
    fs::write(
        fixture.0.join("independent.rs"),
        "#[test] fn late(){ assert!(!limits::starts(2500)); }",
    )
    .unwrap();
    let report = fixture.run(&std::env::home_dir().unwrap());
    assert!(report.contains("quality=review\n"), "{report}");
    assert!(report.contains("quality_duplicates=1\n"), "{report}");
    assert!(report.contains("quality_survived=1\n"), "{report}");
}
