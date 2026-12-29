use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

const TASK: &str = "title=PRIVATE title\ngoal=Count names\nCA-01=Equal names count once\n";
const REVIEW: [&str; 8] = [
    "--project",
    ".",
    "--preset",
    "full",
    "--divide",
    "names",
    "--profile",
    "node",
];

struct Project(std::path::PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn factory(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    // Git is the only program available, so a worker could never start.
    let output = Command::new(env!("CARGO_BIN_EXE_factory"))
        .current_dir(root)
        .env("PATH", root.join("bin"))
        .arg("chain")
        .args(args)
        .output()
        .unwrap();
    let text = [output.stdout, output.stderr].concat();
    (output.status.code(), String::from_utf8(text).unwrap())
}

fn project() -> Project {
    let path = std::env::temp_dir().join(format!("factory-divide-{}", std::process::id()));
    for dir in ["src", "tests", "bin", ".factory/tasks"] {
        fs::create_dir_all(path.join(dir)).unwrap();
    }
    let project = Project(path);
    let root = &project.0;
    let code = "export function count(names) {\n    return names.PRIVATE;\n}\n";
    let git = "#!/bin/sh\nexec /usr/bin/git \"$@\"\n";
    let task = ".factory/tasks/names.txt";
    for (name, text, mode) in [
        ("package.json", "{}", 0o644),
        ("src/names.mjs", code, 0o644),
        ("tests/names.test.mjs", "PRIVATE", 0o644),
        ("bin/git", git, 0o755),
        (task, TASK, 0o600),
    ] {
        fs::write(root.join(name), text).unwrap();
        fs::set_permissions(root.join(name), fs::Permissions::from_mode(mode)).unwrap();
    }
    let identity = ["-c", "user.name=Test", "-c", "user.email=test@example.test"];
    for args in [
        &["init", "-q"][..],
        &["add", "package.json", "src", "tests"],
        &["commit", "-qm", "first"],
    ] {
        let mut git = Command::new("/usr/bin/git");
        let git = git.current_dir(root).env("GIT_CONFIG_GLOBAL", "/dev/null");
        assert!(git.args(identity).args(args).status().unwrap().success());
    }
    project
}

#[test]
fn a_division_is_reviewed_without_workers_and_only_its_digest_is_accepted() {
    let project = project();
    let root = &project.0;
    let (code, text) = factory(root, &REVIEW);
    assert_eq!(code, Some(0), "{text}");
    assert!(
        text.starts_with("src/names.mjs 59 bytes: count\n"),
        "{text}"
    );
    assert!(text.contains("\narchitect=architect-01 claude@Anthropic map\n"));
    assert!(text.contains("\nqa=qa-01 codex@OpenAI source\n"));
    assert!(text.contains("\nmax_calls=10\nreview_sha256="));
    assert!(!text.contains("PRIVATE"));
    let wrong = [&REVIEW[..], &["--approve", "0"]].concat();
    let (code, text) = factory(root, &wrong);
    assert!(code == Some(1) && text.contains("Reveja a divisão outra vez."));
    let kept = fs::read_dir(root.join(".factory")).unwrap();
    assert_eq!(kept.count(), 1, "only the task folder");
}

#[test]
fn incomplete_division_arguments_are_refused() {
    let root = Path::new(".");
    let mut refused = vec![
        REVIEW[..6].to_vec(),
        [&REVIEW[..], &["--approve"]].concat(),
        [&REVIEW[..], &["--yes", "0"]].concat(),
    ];
    for (index, other) in [
        (0, "--other"),
        (2, "--other"),
        (5, "Bad id"),
        (6, "--other"),
        (7, "python"),
    ] {
        let mut args = REVIEW.to_vec();
        args[index] = other;
        refused.push(args);
    }
    for args in refused {
        assert_eq!(factory(root, &args).0, Some(2), "{args:?}");
    }
}
