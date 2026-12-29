use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const DIGEST: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

impl Project {
    // A stopped chain: part 1 failed once and then passed, part 2 was interrupted.
    fn new(name: &str) -> Self {
        let id = std::process::id();
        let project = Self(std::env::temp_dir().join(format!("factory-status-{name}-{id}")));
        let ours = format!("chain_sha256={DIGEST}\n");
        let other = format!("chain_sha256={}\n", "b".repeat(64));
        let chain = format!(".factory/chain-{DIGEST}");
        let runs = [
            ("00", "aaaaaaaaaa", "dispatch=engineer\nstate=failed\n"),
            (
                "00",
                "bbbbbbbbbb",
                "dispatch=engineer\ndispatch=reviewer\nstate=review_required\n",
            ),
            ("01", "cccccccccc", "dispatch=engineer\n"),
        ];
        for (part, run, report) in runs {
            let dir = format!("{chain}/{part}/.factory/factory.{run}");
            project.report(&dir, &format!("{ours}{report}"));
        }
        let last = "dispatch=reviewer\nstate=review_required\n";
        project.report(".factory/factory.dddddddddd", &format!("{ours}{last}"));
        project.report(".factory/factory.eeeeeeeeee", &format!("{other}{last}"));
        // The copy for the final review never holds a run of its own.
        fs::create_dir_all(project.0.join(chain).join("02/src")).unwrap();
        project
    }

    fn report(&self, dir: &str, text: &str) {
        let dir = self.0.join(dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("report.txt"), text).unwrap();
    }

    fn status(&self, digest: &str) -> (Option<i32>, String) {
        factory(&self.0, &["chain", "--project", ".", "--status", digest])
    }
}

fn factory(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_factory"));
    let command = command.current_dir(root).env("PATH", "/nonexistent");
    let output = command.args(args).output().unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    (output.status.code(), text)
}

#[test]
fn status_shows_each_started_part_and_every_call_of_one_chain() {
    let project = Project::new("whole");
    let expected = "part=01 state=done calls=3\npart=02 state=pending calls=1\ntotal_calls=5\n";
    assert_eq!(project.status(DIGEST), (Some(0), expected.into()));
    assert_eq!(fs::read_dir(project.0.join(".factory")).unwrap().count(), 3);

    // A part that was already satisfied is finished without a call.
    let run = format!(".factory/chain-{DIGEST}/01/.factory/factory.ffffffffff");
    project.report(&run, "state=already_satisfied\n");
    let (_, text) = project.status(DIGEST);
    assert!(text.contains("part=02 state=done calls=1\n"), "{text}");
}

#[test]
fn an_unknown_digest_shows_and_creates_nothing() {
    let project = Project::new("refused");
    let short = "a".repeat(63);
    let folder = project.0.join(format!(".factory/chain-{short}"));
    fs::create_dir(folder).unwrap();
    let upper = "A".repeat(64);
    let unknown = "c".repeat(64);
    for digest in ["../x", "", &short, &upper, &unknown] {
        assert_eq!(project.status(digest), (Some(1), String::new()), "{digest}");
    }
    assert!(!project.0.join(format!(".factory/chain-{unknown}")).exists());
    let extra = ["chain", "--project", ".", "--status", DIGEST, "x"];
    assert_eq!(factory(&project.0, &extra).0, Some(2));
}

#[test]
fn the_help_lists_the_status_command() {
    let (_, help) = factory(Path::new("."), &["--help"]);
    let usage = "factory chain --project <dir> --status <review-sha256>";
    assert!(help.lines().any(|line| line == usage));
}
