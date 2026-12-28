use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

impl Fixture {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("factory-setup-{name}-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let fixture = Self(root.canonicalize().unwrap());
        for project in ["one", "two"] {
            for dir in ["src", "tests"] {
                fs::create_dir_all(fixture.0.join(project).join(dir)).unwrap();
            }
            fixture.git(project, &["init", "-q"]);
        }
        fixture
    }

    fn git(&self, project: &str, args: &[&str]) {
        let mut git = Command::new("git");
        let status = git.current_dir(self.0.join(project)).args(args).status();
        assert!(status.unwrap().success());
    }

    fn origin(&self, url: &str) {
        self.git("one", &["remote", "add", "origin", url]);
    }

    fn factory(&self, args: &[&str]) -> (Option<i32>, String, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_factory"))
            .current_dir(&self.0)
            .env("FACTORY_CONFIG_DIR", self.0.join("config"))
            .args(args)
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (
            output.status.code(),
            text(output.stdout),
            text(output.stderr),
        )
    }

    fn file(&self) -> PathBuf {
        self.0.join("config/setup.txt")
    }

    fn text(&self, project: &str, repository: &str) -> String {
        let path = self.0.join(project);
        format!("project={}\nrepository={repository}\n", path.display())
    }
}

#[test]
fn one_setup_fills_in_the_project_and_refuses_any_other() {
    let fixture = Fixture::new("limit");
    let other = ["discover", "--project", "two"];
    assert_eq!(fixture.factory(&other).0, Some(0));
    assert_eq!(fixture.factory(&["setup"]).0, Some(1));
    fixture.origin("git@github.com:Team/tool.git");
    let saved = fixture.text("one", "Team/tool");
    let (code, text, _) = fixture.factory(&["setup", "--project", "one"]);
    assert_eq!((code, &text), (Some(0), &saved));
    assert_eq!(fixture.factory(&["setup"]).1, saved);
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(fixture.file()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);

    let given = fixture.factory(&["discover", "--project", "one/../one"]);
    assert_eq!(given.0, Some(0));
    assert_eq!(fixture.factory(&["discover"]), given);
    for args in [
        &other[..],
        &["discover", "--project", "absent"],
        &[
            "compare",
            "--project",
            "two",
            "--baseline",
            "a",
            "--candidate",
            "b",
        ],
        &["preview", "run", "--", "--project", "two", "goal"],
    ] {
        let (code, text, error) = fixture.factory(args);
        assert!(code == Some(1) && text.is_empty(), "{args:?}");
        assert!(error.contains("Projeto fora da configuração"), "{error}");
    }
    assert_eq!(fixture.factory(&["agents", "list"]).0, Some(0));
}

#[test]
fn the_project_goes_where_each_command_expects_it() {
    let fixture = Fixture::new("position");
    fs::create_dir(fixture.0.join("one/.factory")).unwrap();
    fixture.factory(&["setup", "--project", "one"]);
    for (short, long) in [
        (
            &["task", "check", "--profile", "node", "--local-task", "81"][..],
            2,
        ),
        (&["explain", "--run", "x"], 1),
        (
            &["qa", "--preset", "full", "--plan", "x", "--approve", "y"],
            1,
        ),
        (&["board"], 1),
        (
            &[
                "qa",
                "verify",
                "--plan",
                "x",
                "--approve",
                "y",
                "--case",
                "z",
                "--approve-case",
                "w",
            ],
            2,
        ),
    ] {
        let mut full = short.to_vec();
        full.splice(long..long, ["--project", "one"]);
        let result = fixture.factory(short);
        assert_eq!(result, fixture.factory(&full), "{short:?}");
        assert_ne!(result.0, Some(2), "{short:?}");
    }
}

#[test]
fn a_setup_is_changed_only_on_request() {
    let fixture = Fixture::new("replace");
    fixture.factory(&["setup", "--project", "one"]);
    let first = fixture.text("one", "-");
    let (code, _, error) = fixture.factory(&["setup", "--project", "two"]);
    assert!(code == Some(1) && error.contains("--replace"));
    assert_eq!(fs::read_to_string(fixture.file()).unwrap(), first);
    let replaced = fixture.factory(&["setup", "--project", "two", "--replace"]);
    assert_eq!(replaced.1, fixture.text("two", "-"));
    assert_eq!(fixture.factory(&["setup"]).1, replaced.1);
    assert_eq!(fs::read_dir(fixture.0.join("config")).unwrap().count(), 1);
}

#[test]
fn an_unclear_project_or_setup_stops_the_command() {
    let fixture = Fixture::new("invalid");
    fixture.origin("https://example.com/team/tool");
    for project in ["one", "one/src", "absent", "."] {
        assert_eq!(fixture.factory(&["setup", "--project", project]).0, Some(1));
    }
    for args in [
        &["setup", "one"][..],
        &["setup", "--project", "one", "--yes"],
    ] {
        assert_eq!(fixture.factory(args).0, Some(2));
    }
    assert!(!fixture.file().exists());
    fs::create_dir(fixture.0.join("config")).unwrap();
    let valid = fixture.text("one", "team/tool");
    for text in [
        "".into(),
        "project=one\nrepository=team/tool\n".into(),
        fixture.text("one", "tool"),
        format!("{valid}extra=1\n"),
        format!("{valid}project=/other\n"),
    ] {
        fs::write(fixture.file(), text).unwrap();
        let (code, _, error) = fixture.factory(&["discover", "--project", "one"]);
        assert!(
            code == Some(1) && error.contains("Comando recusado"),
            "{error}"
        );
    }
    fs::remove_file(fixture.file()).unwrap();
    std::os::unix::fs::symlink(Path::new("/dev/null"), fixture.file()).unwrap();
    assert_eq!(
        fixture.factory(&["discover", "--project", "one"]).0,
        Some(1)
    );
}

#[test]
fn an_issue_from_another_repository_is_refused_before_github() {
    let fixture = Fixture::new("repository");
    fixture.origin("https://github.com/team/tool.git");
    fs::write(fixture.0.join("one/src/a.mjs"), "export const a = 1;\n").unwrap();
    fs::write(fixture.0.join("one/package.json"), "{}").unwrap();
    fs::write(fixture.0.join("test.mjs"), "x").unwrap();
    fixture.git("one", &["add", "."]);
    let identity = ["-c", "user.name=a", "-c", "user.email=a@example.com"];
    let commit = [&identity[..], &["commit", "-qm", "x"]].concat();
    fixture.git("one", &commit);
    fixture.factory(&["setup", "--project", "one"]);
    fixture.git(
        "one",
        &[
            "remote",
            "set-url",
            "origin",
            "https://github.com/team/other",
        ],
    );
    let run = [
        "run",
        "--preset",
        "default",
        "--accept",
        "test.mjs",
        "--file",
        "src/a.mjs",
        "--issue",
        "4",
    ];
    let bin = fixture.0.join("bin");
    fs::create_dir(&bin).unwrap();
    let called = fixture.0.join("called");
    let client = bin.join("gh");
    fs::write(
        &client,
        format!("#!/bin/sh\ntouch '{}'\n", called.display()),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&client, fs::Permissions::from_mode(0o700)).unwrap();
    let request = |config: &str| {
        let path = std::env::var("PATH").unwrap();
        Command::new(env!("CARGO_BIN_EXE_factory"))
            .current_dir(&fixture.0)
            .env("FACTORY_CONFIG_DIR", fixture.0.join(config))
            .env("PATH", format!("{}:{path}", bin.display()))
            .args(run)
            .output()
            .unwrap()
    };
    let refused = request("config");
    let error = String::from_utf8(refused.stderr).unwrap();
    assert!(refused.status.code() == Some(1) && !called.exists());
    assert!(
        error.contains("Repositório fora da configuração"),
        "{error}"
    );
    // The same request reaches GitHub once the setup names that repository.
    fixture.factory(&["setup", "--project", "one", "--replace"]);
    assert_eq!(request("config").status.code(), Some(1));
    assert!(called.exists());
}
