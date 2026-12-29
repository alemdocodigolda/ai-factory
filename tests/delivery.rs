use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Command, Output},
};

const RUN: &str = "factory.Example123";
const PATCH: &str =
    "--- a/src/a.mjs\n+++ b/src/a.mjs\n@@ -1 +1 @@\n-export const a = 1;\n+export const a = 2;\n";

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn checked(cmd: &mut Command) -> String {
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{cmd:?} {out:?}");
    String::from_utf8(out.stdout).unwrap().trim_end().into()
}

impl Fixture {
    fn command(&self, name: &str) -> Command {
        let mut cmd = Command::new(name);
        cmd.current_dir(&self.0)
            .env_clear()
            .envs(std::env::vars_os().filter(|(k, _)| k == "LLVM_PROFILE_FILE"))
            .env("HOME", &self.0)
            .env("TMPDIR", &self.0)
            .env("PATH", format!("{}/bin:/usr/bin:/bin", self.0.display()))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_ALLOW_PROTOCOL", "file");
        cmd
    }

    fn git(&self, args: &[&str]) -> String {
        checked(self.command("/usr/bin/git").args(args))
    }

    fn stub(&self, name: &str, script: &str) {
        let path = self.0.join("bin").join(name);
        fs::write(&path, format!("#!/bin/sh\nset -eu\n{script}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }

    fn new() -> Self {
        let dir = checked(
            Command::new("/usr/bin/mktemp")
                .arg("-d")
                .arg(std::env::temp_dir().join("delivery.XXXXXXXX")),
        );
        let fixture = Self(fs::canonicalize(dir).unwrap());
        fs::create_dir(fixture.0.join("bin")).unwrap();
        fixture.stub(
            "git",
            r#"
case "$*" in
    "remote get-url --all origin") echo https://github.com/team/tool.git;;
    "remote get-url --push --all origin") echo "$PUSH_URL";;
    "push --no-follow-tags origin "*":refs/heads/feat/"*)
        echo "$*" >> "$HOME/push"
        exec /usr/bin/git "$@";;
    push*) echo "$*" >> "$HOME/unexpected"; exit 91;;
    *) exec /usr/bin/git "$@";;
esac"#,
        );
        fixture.stub("gh", r#"
case "$*" in
    "api --hostname github.com graphql "*)
        printf 'team/tool\nmain\n%s\n8\n%s\n' "$BASE" "$GOAL";;
    "api --hostname github.com --method POST repos/team/tool/git/refs -f ref=refs/heads/feat/"*" -f sha=$BASE"*)
        ref=${8#ref=}
        echo "$ref" >> "$HOME/refs"
        /usr/bin/git --git-dir="$HOME/remote" update-ref "$ref" "$BASE" "";;
    "pr create --repo github.com/team/tool --base main --head feat/"*" --draft --title "*" --body "*)
        echo "$*" >> "$HOME/pr"
        test "$FAIL_PR" = no
        echo https://github.com/team/tool/pull/11;;
    *) echo "$*" >> "$HOME/unexpected"; exit 91;;
esac"#);
        let run = fixture.0.join(".factory").join(RUN);
        for (root, value) in [
            (&fixture.0, 1),
            (&run.join("base"), 1),
            (&run.join("candidate"), 2),
        ] {
            fs::create_dir_all(root.join("src")).unwrap();
            fs::create_dir_all(root.join("tests")).unwrap();
            fs::write(root.join("package.json"), "{}\n").unwrap();
            fs::write(
                root.join("src/a.mjs"),
                format!("export const a = {value};\n"),
            )
            .unwrap();
            fs::write(root.join("tests/a.test.mjs"), "import '../src/a.mjs';\n").unwrap();
        }
        fixture.git(&["init", "-b", "main"]);
        fixture.git(&["config", "user.name", "Factory Test"]);
        fixture.git(&["config", "user.email", "factory@example.test"]);
        fixture.git(&["add", "src", "tests", "package.json"]);
        fixture.git(&["commit", "-m", "baseline"]);
        fixture.git(&["clone", "--bare", ".", "remote"]);
        fixture.git(&["remote", "add", "origin", "remote"]);
        let revision = fixture.git(&["rev-parse", "HEAD"]);
        // Fixed digest vectors for the two snapshots, Goal, Probe and PATCH.
        fs::write(run.join("change.patch"), PATCH).unwrap();
        fs::write(
            run.join("report.txt"),
            format!(
                "profile=Node
issue=8
repository=team/tool
branch=main
revision={revision}
goal_sha256=cdbf6975e8a35b0d03558be6822dfae166482c24fb86b0433f60e8167f5c91e4
file=src/a.mjs
engineer=engineer-01 codex OpenAI
reviewer=reviewer-01 claude Anthropic
base_sha256=5f32befe80c4c4cace22e7b33238097365c2789537c22d5314b73ad66cd55e67
acceptance_sha256=3bd51ab9c14f9514ea37fac91f5f245e93cf5733bd39ca1652e5525a1d67b5d1
base_passed=1
base_satisfied=false
dispatch=engineer
candidate_passed=1
candidate_satisfied=true
dispatch=reviewer
review=approved
candidate_sha256=6d0f77feb8c0327b9b8bf82e484061089c624de83d806cdc23704ae73ecb434a
patch_sha256=ccf6f2904504da1250aecd22fce70348826451d6ad501e0dfd68a124fbde464b
elapsed_ms=1
state=review_required
"
            ),
        )
        .unwrap();
        fixture
    }

    fn deliver(&self, key: &str, value: &str) -> Output {
        let report = self.0.join(".factory").join(RUN).join("report.txt");
        let digest = checked(
            self.command("/usr/bin/shasum")
                .args(["-a", "256"])
                .arg(report),
        );
        let out = self
            .command(env!("CARGO_BIN_EXE_factory"))
            .args([
                "deliver",
                "--project",
                ".",
                "--run",
                RUN,
                "--approve",
                &digest[..64],
                "--commit",
                "--push",
                "--draft-pr",
            ])
            .env("BASE", self.git(&["rev-parse", "HEAD"]))
            .env("GOAL", "Goal")
            .env("PUSH_URL", "https://github.com/team/tool.git")
            .env("FAIL_PR", "no")
            .env(key, value)
            .output()
            .unwrap();
        assert!(!self.0.join("unexpected").exists());
        out
    }

    fn assert_delivery(&self, base: &str, index: &str) -> String {
        assert_eq!(self.git(&["branch", "--show-current"]), "main");
        assert_eq!(self.git(&["rev-parse", "HEAD"]), base);
        assert_eq!(self.git(&["ls-files", "--stage"]), index);
        assert_eq!(
            fs::read_to_string(self.0.join("src/a.mjs")).unwrap(),
            "export const a = 1;\n"
        );
        let refs = fs::read_to_string(self.0.join("refs")).unwrap();
        let branch = refs
            .lines()
            .next()
            .unwrap()
            .strip_prefix("refs/heads/")
            .unwrap();
        let pr = fs::read_to_string(self.0.join("pr")).unwrap();
        assert!(pr.contains(&format!("--head {branch} --draft")) && pr.contains("Refs #8"));
        assert!(!pr.contains("Goal") && !pr.contains("sha256="));
        assert_eq!(self.git(&["--git-dir=remote", "rev-parse", "main"]), base);
        assert_eq!(
            self.git(&["--git-dir=remote", "rev-parse", &format!("{branch}^")]),
            base
        );
        assert_eq!(
            self.git(&["--git-dir=remote", "diff", "--name-only", base, branch]),
            "src/a.mjs"
        );
        assert_eq!(
            self.git(&[
                "--git-dir=remote",
                "rev-parse",
                &format!("{branch}:src/a.mjs")
            ]),
            self.git(&[
                "hash-object",
                &format!(".factory/{RUN}/candidate/src/a.mjs")
            ])
        );
        let commit = self.git(&["--git-dir=remote", "rev-parse", branch]);
        assert_eq!(
            fs::read_to_string(self.0.join("push")).unwrap(),
            format!("push --no-follow-tags origin {commit}:refs/heads/{branch}\n")
        );
        commit
    }
}

#[test]
fn delivers_only_the_reviewed_change_and_refuses_a_second_push() {
    let repo = Fixture::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    let index = repo.git(&["ls-files", "--stage"]);
    let out = repo.deliver("FAIL_PR", "no");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains("https://github.com/team/tool/pull/11")
    );
    let commit = repo.assert_delivery(&base, &index);
    let pr = fs::read(repo.0.join("pr")).unwrap();
    assert_eq!(repo.deliver("FAIL_PR", "no").status.code(), Some(1));
    assert_eq!(repo.assert_delivery(&base, &index), commit);
    assert_eq!(fs::read(repo.0.join("pr")).unwrap(), pr);
}

#[test]
fn blocks_drift_before_remote_writes_and_keeps_a_push_if_draft_creation_fails() {
    let repo = Fixture::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    let index = repo.git(&["ls-files", "--stage"]);
    for (key, value) in [
        ("GOAL", "other"),
        ("PUSH_URL", "https://github.com/team/other.git"),
    ] {
        assert_eq!(repo.deliver(key, value).status.code(), Some(1));
        for action in ["refs", "push", "pr"] {
            assert!(!repo.0.join(action).exists());
        }
    }
    let out = repo.deliver("FAIL_PR", "yes");
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("feat/8-factory-")
    );
    repo.assert_delivery(&base, &index);
}

#[test]
fn explicit_delivery_enters_preflight_without_starting_new_agents() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_factory"))
        .args([
            "deliver",
            "--project",
            ".",
            "--run",
            "factory.Example123",
            "--approve",
            &"a".repeat(64),
            "--commit",
            "--push",
            "--draft-pr",
        ])
        .env("PATH", "/nonexistent")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn each_permission_is_mandatory_and_help_documents_the_exact_invocation() {
    let bin = env!("CARGO_BIN_EXE_factory");
    let help = checked(Command::new(bin).arg("--help"));
    assert!(help.contains("factory deliver --project <dir> --run <id> --approve <report-sha256> --commit --push --draft-pr"));
    let fields = [
        "deliver",
        "--project",
        ".",
        "--run",
        RUN,
        "--approve",
        "no",
        "--commit",
        "--push",
        "--draft-pr",
    ];
    for index in [1, 3, 5, 7, 8, 9] {
        let mut missing = fields;
        missing[index] = "--extra";
        assert_eq!(
            Command::new(bin).args(missing).status().unwrap().code(),
            Some(2)
        );
    }
    assert_eq!(
        Command::new(bin)
            .args(&fields[..9])
            .status()
            .unwrap()
            .code(),
        Some(2)
    );
}

#[path = "delivery/decision.rs"]
mod decision;

#[test]
fn a_repository_outside_the_setup_receives_nothing() {
    let repo = Fixture::new();
    let config = repo.0.join(".factory/config");
    fs::create_dir(&config).unwrap();
    for (name, code) in [("team/other", 1), ("Team/tool", 0)] {
        let setup = format!("project={}\nrepository={name}\n", repo.0.display());
        fs::write(config.join("setup.txt"), setup).unwrap();
        let out = repo.deliver("FACTORY_CONFIG_DIR", config.to_str().unwrap());
        assert_eq!(out.status.code(), Some(code), "{out:?}");
        assert_eq!(repo.0.join("push").exists(), code == 0);
    }
}
