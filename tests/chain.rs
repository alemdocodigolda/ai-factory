use std::{fs, path::Path, process::Command};

const PLAN: &str = "goal=g\ntest=whole.mjs\nCA-01=c\n\nPART 01\ngoal=g\ncovers=CA-01\nedit=src/a.mjs\ncreate=src/b.mjs\ntest=one.mjs\ncontract=c\n";

struct Project(std::path::PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn chain(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_factory"))
        .current_dir(root)
        .env("PATH", "/nonexistent")
        .arg("chain")
        .args(args)
        .output()
        .unwrap();
    let text = [output.stdout, output.stderr].concat();
    (output.status.code(), String::from_utf8(text).unwrap())
}

fn project(name: &str) -> Project {
    let path = std::env::temp_dir().join(format!("factory-chain-{name}-{}", std::process::id()));
    for dir in ["src", "tests"] {
        fs::create_dir_all(path.join(dir)).unwrap();
    }
    let project = Project(path);
    for (name, text) in [
        ("package.json", "{}"),
        ("src/a.mjs", "export const a = 1;\n"),
        ("one.mjs", "PRIVATE one"),
        ("whole.mjs", "PRIVATE whole"),
        ("plan", PLAN),
    ] {
        fs::write(project.0.join(name), text).unwrap();
    }
    project
}

const REVIEW: [&str; 6] = ["--project", ".", "--preset", "default", "--plan", "plan"];

#[test]
fn a_plan_is_reviewed_without_workers_or_files_and_only_its_digest_is_accepted() {
    let project = project("review");
    let root = &project.0;
    let (code, text) = chain(root, &REVIEW);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.starts_with("part=01 edit=src/a.mjs create=src/b.mjs read=\n"));
    assert!(text.contains("engineer=engineer-01 codex@OpenAI source\n"));
    assert!(text.contains("reviewer=reviewer-01 claude@Anthropic diff\n"));
    assert!(text.contains("parts=1 max_calls=5\nreview_sha256="));
    assert!(!text.contains("PRIVATE"));
    let wrong = [&REVIEW[..], &["--approve", "0"]].concat();
    let (code, text) = chain(root, &wrong);
    assert!(code == Some(1) && text.contains("Reveja o plano outra vez."));
    assert!(!root.join(".factory").exists());
}

#[test]
fn a_missing_plan_or_test_is_named_without_the_system_error() {
    let project = project("missing");
    let root = &project.0;
    for name in ["one.mjs", "whole.mjs", "plan"] {
        let text = fs::read(root.join(name)).unwrap();
        fs::remove_file(root.join(name)).unwrap();
        let expected = format!("Encadeamento interrompido. O ficheiro {name} não existe.\n");
        assert_eq!(chain(root, &REVIEW), (Some(1), expected));
        fs::write(root.join(name), text).unwrap();
    }
    fs::remove_file(root.join("plan")).unwrap();
    fs::create_dir(root.join("plan")).unwrap();
    let (code, text) = chain(root, &REVIEW);
    assert!(code == Some(1) && !text.contains("não existe"), "{text}");
}

#[test]
fn incomplete_chain_arguments_are_refused() {
    let root = Path::new(".");
    assert_eq!(chain(root, &REVIEW[..4]).0, Some(2));
    assert_eq!(
        chain(root, &[&REVIEW[..], &["--approve"]].concat()).0,
        Some(2)
    );
    assert_eq!(
        chain(root, &[&REVIEW[..], &["--yes", "0"]].concat()).0,
        Some(2)
    );
    for index in [0, 2, 4] {
        let mut args = REVIEW;
        args[index] = "--other";
        assert_eq!(chain(root, &args).0, Some(2));
    }
}
