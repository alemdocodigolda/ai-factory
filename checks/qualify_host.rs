// On the macOS host each reference enters its own Factory sandbox.
include!("../tests/feedback.rs");
use cases::{NODE, execute, field, prepare};
mod guidance;

fn node(p: &Project) {
    let runtime = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join("node"))
        .find(|path| path.is_file())
        .unwrap();
    symlink(runtime, p.0.join("node")).unwrap();
}

#[test]
fn qualify_both_cases_after_approval_and_reuse_only_intact_evidence() {
    for name in ["qa-deadline", "null"] {
        let p = Project::new();
        let id = prepare(&p, name);
        if name == "null" {
            node(&p);
        }
        let originals = || {
            let mut hashes = fs::read_dir(p.dir())
                .unwrap()
                .map(|entry| digest(&entry.unwrap().path()))
                .collect::<Vec<_>>();
            hashes.sort();
            hashes
        };
        let before = originals();
        let out = execute(&p, &id, name);
        let attempt = field(&out, "attempt=");
        let root = p.0.join("target/replays");
        let dir = root.join(attempt);
        let path = dir.join("attempt.txt");
        let report = fs::read_to_string(&path).unwrap();
        assert!(
            out.ends_with("outcome=pass\nreason=defect_detected\nprocess=pass\nqualified=true\n"),
            "{out} {report}"
        );
        for entry in [
            "base_passed=1",
            "base_satisfied=true",
            "candidate_passed=1",
            "candidate_satisfied=false",
        ] {
            assert!(report.contains(entry));
        }
        assert!(report.contains(if name == "null" {
            "assertion=candidate:5"
        } else {
            "assertion=candidate:2"
        }));
        if name == "null" {
            fs::remove_file(p.0.join("node")).unwrap();
        }
        let reuse = ["--qualify", name, "--reuse", attempt];
        assert_eq!(p.decide(&id, &reuse), out);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        assert_eq!(
            fs::read_to_string(dir.join(format!("usage-{attempt}.tsv"))).unwrap(),
            format!("v1\trun\t{attempt}\t-\n")
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), report);
        assert_eq!(before, originals());
        assert!(!p.0.join("tests").exists());
        assert!(!p.0.join("src").exists());
        fs::write(&path, report.replace("proof_sha256=", "stale=")).unwrap();
        let stale = p.decide(&id, &reuse);
        assert!(stale.contains("outcome=inconclusive"));
        assert!(stale.ends_with("process=pass\nqualified=false\n"));
        // A consistent outcome still needs the mandatory candidate stage.
        let trace = dir.join("stages-v1.tsv");
        let stages = fs::read_to_string(&trace).unwrap();
        let (skipped, _) = stages.split_once("begin\tcandidate\t").unwrap();
        let simulate = |rows: &str, state: &str| {
            fs::write(&trace, rows).unwrap();
            let changed = report.replace(field(&report, "stages_sha256="), &digest(&trace));
            let (prefix, _) = changed.split_once("proof_sha256=").unwrap();
            fs::write(&path, format!("{prefix}state={state}\n")).unwrap();
            let proof = digest(&path);
            fs::write(
                &path,
                format!("{prefix}proof_sha256={proof}\nstate={state}\n"),
            )
            .unwrap();
            p.decide(&id, &reuse)
        };
        let blocked = simulate(skipped, "complete");
        assert!(blocked.contains("outcome=pass\n"));
        assert!(blocked.ends_with("process=violation\nqualified=false\n"));
        let timeout = simulate(
            &format!("{skipped}begin\tcandidate\t-\t-\nend\tfailed\t90000\nstop\ttimeout\n"),
            "failed",
        );
        assert!(timeout.contains("outcome=inconclusive\n"));
        assert!(timeout.ends_with("process=pass\nqualified=false\n"));
        fs::write(trace, stages).unwrap();
        fs::write(path, report).unwrap();
        if name == "null" {
            fs::remove_file(p.decision(&id)).unwrap();
        } else {
            fs::write(
                p.input(),
                format!(
                    "{}supersedes={id}\n",
                    INPUT.replace("two seconds", "one second")
                ),
            )
            .unwrap();
            assert_ne!(p.submit(), id);
        }
        refused(&mut p.review(&id, &reuse), 1);
    }
}

#[test]
fn qualify_refuses_weak_broken_and_unrelated_failures() {
    let p = Project::new();
    let id = prepare(&p, "null");
    node(&p);
    for (test, expected) in [
        (
            NODE.replace("name:null", "name:''"),
            "fail\nreason=defect_missed",
        ),
        (
            NODE.replace("), ''", "), 'wrong'"),
            "inconclusive\nreason=reference_unverified",
        ),
        (
            NODE.replace(
                "  assert.",
                "  if (name({name:null})) throw Error('unrelated');\n  assert.",
            ),
            "inconclusive",
        ),
        (NODE.replace("import test", "broken test"), "inconclusive"),
    ] {
        fs::write(p.dir().join("null.test"), test).unwrap();
        let result = execute(&p, &id, "null");
        assert!(result.contains(&format!("outcome={expected}")), "{result}");
        assert!(result.ends_with("qualified=false\n"));
    }
    fs::write(p.dir().join("null.test"), NODE).unwrap();
    fs::write(p.dir().join("null.suite"), NODE).unwrap();
    let result = execute(&p, &id, "null");
    assert!(result.contains("outcome=inconclusive"));
    assert!(result.ends_with("qualified=false\n"));
}
