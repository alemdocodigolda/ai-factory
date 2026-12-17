use super::super::{Temp, inbox::Gate, options, report};
use super::*;
use std::{ffi::OsString, fs};

#[test]
fn notifications_require_a_full_project_watch() {
    fn accepts(tail: &[&str]) -> bool {
        let args: Vec<_> = ["--project", "."]
            .iter()
            .chain(tail)
            .map(OsString::from)
            .collect();
        options(&args).is_some()
    }
    assert!(accepts(&["--watch", "--notify"]));
    assert!(accepts(&["--lang", "en", "--watch", "--notify"]));
    for args in [
        &["--notify"][..],
        &["--interactive", "--notify"],
        &["--run", "factory.Example123", "--watch", "--notify"],
        &["--watch", "--notify", "--notify"],
    ] {
        assert!(!accepts(args));
    }
}

const ID: &str = "factory.Example123";

fn read(p: &Temp) -> Board {
    let mut metrics = Default::default();
    let mut board = report::tasks(&p.path, None, &mut metrics);
    metrics.history.reviews(&p.path, &mut board, false);
    board
}

fn report(p: &Temp, text: &str) {
    let dir = p.path.join(".factory").join(ID);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("report.txt"), text).unwrap();
}

fn poll(s: &mut Session, board: &Board, en: bool) -> usize {
    let mut calls = 0;
    s.observe(board, en, |cmd| {
        assert_eq!(cmd.get_program(), "/usr/bin/osascript");
        assert_eq!(cmd.get_current_dir(), Some(std::path::Path::new("/")));
        assert_eq!(cmd.get_envs().count(), 0);
        let text = if en {
            "Check the board."
        } else {
            "Consulta o quadro."
        };
        let script = format!(r#"display notification "{text}" with title "AI Factory""#);
        assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["-e", &script]);
        calls += 1;
        Ok(())
    });
    calls
}

#[test]
fn one_notification_per_gate_or_revision_in_a_session() {
    let mut s = Session::default();
    let mut b = Board::default();
    for kind in [
        Kind::Scope,
        Kind::Question("PRIVATE_MARKER".into(), None),
        Kind::Test,
        Kind::Proposal,
    ] {
        b.gates.insert(
            "PRIVATE_MARKER".into(),
            Gate {
                id: ID.into(),
                version: "a".repeat(64),
                ready: None,
                kind,
            },
        );
        assert_eq!(poll(&mut s, &b, false), 1);
        assert_eq!(poll(&mut s, &b, false), 0);
    }
    assert!(
        !s.warned,
        "successful notifications must not report delivery failure"
    );
    let mut gate = b.gates.pop_first().unwrap().1;
    assert_eq!(poll(&mut s, &b, false), 0);
    gate.version = "b".repeat(64);
    b.gates.insert("test".into(), gate);
    assert_eq!(poll(&mut s, &b, true), 1);
    assert_eq!(poll(&mut s, &b, true), 0);
    assert_eq!(poll(&mut Session::default(), &b, true), 1);
}

#[test]
fn project_watch_only_alerts_for_current_confirmed_blockers() {
    let mut s = Session::default();
    let p = Temp::new().unwrap();
    let other = Temp::new().unwrap();
    let blocked =
        "profile=Node\nsecurity_required=true\nsecurity_status=missing_worker\nstate=failed\n";
    report(&other, blocked);
    assert_eq!(poll(&mut s, &read(&p), true), 0);
    for text in [
        "profile=Rust\ndispatch=engineer\n",
        "profile=Node\nbase_passed=5\nbase_satisfied=true\nstate=already_satisfied\n",
        "profile=Rust\nstate=failed\n",
        "profile=Rust\nstop_reason=checks_failed\nstate=failed\n",
    ] {
        report(&p, text);
        assert_eq!(poll(&mut s, &read(&p), false), 0);
    }
    report(&p, blocked);
    let mut b = read(&p);
    let key = b.tasks[0][0].key.clone();
    b.gates.insert(
        key,
        Gate {
            id: "later".into(),
            version: "c".repeat(64),
            ready: None,
            kind: Kind::Scope,
        },
    );
    assert_eq!(poll(&mut s, &b, true), 1);
    assert_eq!(poll(&mut s, &read(&p), true), 1);
    assert_eq!(poll(&mut s, &read(&p), true), 0);
    report(
        &p,
        &format!(
            "task=factory version\nagent=codex\nprovider=OpenAI\nbase_sha256={}\nstop_stage=base\nstop_reason=checks_failed\nautomatic_feedback=checks_failed\nstate=failed\n",
            "a".repeat(64)
        ),
    );
    let mut verified = read(&p);
    assert_eq!(poll(&mut s, &verified, true), 1);
    let older = verified.tasks.remove(0).remove(0);
    b.gates.clear();
    b.tasks[0].push(older);
    assert_eq!(poll(&mut Session::default(), &b, true), 1);
}

#[test]
fn failures_are_local_and_do_not_repeat_or_stop_new_alerts() {
    let mut s = Session::default();
    let mut b = Board::default();
    for (i, error) in [io::ErrorKind::PermissionDenied, io::ErrorKind::TimedOut]
        .into_iter()
        .enumerate()
    {
        b.gates.insert(
            "private".into(),
            Gate {
                id: ID.into(),
                version: i.to_string(),
                ready: None,
                kind: Kind::Proposal,
            },
        );
        let mut calls = 0;
        s.observe(&b, i == 1, |_| {
            calls += 1;
            Err(error.into())
        });
        assert!(s.warned);
        assert_eq!(calls, 1);
        assert_eq!(poll(&mut s, &b, false), 0);
    }
    assert!(send(Command::new("/usr/bin/true").env_clear()).is_ok());
    assert!(send(Command::new("/usr/bin/false").env_clear()).is_err());
    assert!(send(&mut Command::new("/absent/factory-simulated-notifier")).is_err());
}

#[test]
fn a_saved_decision_cannot_trigger_an_alert_on_reopening() {
    let p = Temp::new().unwrap();
    let hash = "d".repeat(64);
    let text = format!(
        "repository=PRIVATE_MARKER/tool\nissue=4\nprofile=Rust\nengineer=dev codex OpenAI\nreviewer=judge claude Anthropic\nbase_passed=83\nbase_satisfied=false\ndispatch=engineer\nfile=src/lib.rs\nbranch=main\nrevision={}\ngoal_sha256={hash}\nbase_sha256={hash}\nacceptance_sha256={hash}\ncandidate_passed=83\ncandidate_satisfied=true\ndispatch=reviewer\nreview=approved\ncandidate_sha256={hash}\npatch_sha256={hash}\nproposal_ready_utc_ms=1709164800123\nelapsed_ms=12\nstate=review_required\n",
        "a".repeat(40)
    );
    report(&p, &text);
    let mut s = Session::default();
    assert_eq!(poll(&mut s, &read(&p), false), 1);
    let token = super::super::decision::proof(&p.path, ID, "approve", &text).unwrap();
    let dir = p.path.join(".factory").join(ID);
    super::super::decision::write_once(
        &dir.join("decision.txt"),
        &format!("{ID} review approve {token}\n"),
    )
    .unwrap();
    assert_eq!(poll(&mut Session::default(), &read(&p), false), 0);
    let next = dir.with_file_name("factory.Example124");
    fs::create_dir(&next).unwrap();
    fs::write(
        next.join("report.txt"),
        text.replace(&hash, &"c".repeat(64)),
    )
    .unwrap();
    assert_eq!(poll(&mut s, &read(&p), false), 1);
    assert_eq!(poll(&mut s, &read(&p), false), 0);
}

#[test]
fn disabled_boards_do_not_arm_the_notifier() {
    let args = ["--project", ".", "--watch", "--notify"].map(OsString::from);
    use super::super::Mode;
    assert!(matches!(options(&args[..2]).unwrap().mode, Mode::Snapshot));
    assert!(matches!(
        options(&args[..3]).unwrap().mode,
        Mode::Watch { notify: false }
    ));
    let opts = options(&args).unwrap();
    assert!(matches!(opts.mode, Mode::Watch { notify: true }));
}
