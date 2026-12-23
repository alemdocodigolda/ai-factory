// The normal Rust suite also runs inside the Factory sandbox, which cannot start a second sandbox.
#[path = "../tests/replay.rs"]
mod replay;

use replay::Workspace;
use std::{env, fs, process::Command};

fn normalized(report: &str, trace: &str) -> (String, String) {
    let summary = report
        .lines()
        .filter(|line| {
            !line.starts_with("attempt=")
                && !line.starts_with("stages_sha256=")
                && !line.starts_with("proof_sha256=")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let stages = trace
        .lines()
        .skip(1)
        .map(|row| {
            if row.starts_with("end\t") {
                let (result, ms) = row.rsplit_once('\t').unwrap();
                ms.parse::<u128>().unwrap();
                result
            } else {
                row
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    (summary, stages)
}

fn check(id: &str, report: &str, trace: &str) {
    assert!(report.ends_with("state=complete\n"));
    let workers = report
        .lines()
        .filter_map(|line| line.strip_prefix("dispatch="))
        .collect::<Vec<_>>();
    let stages = trace
        .lines()
        .filter_map(|line| line.strip_prefix("begin\t"))
        .collect::<Vec<_>>();
    assert_eq!(stages.len(), trace.matches("end\tok\t").count());
    match id {
        "agents-count" | "count-names" => {
            assert_eq!(workers, ["engineer", "reviewer"]);
            assert_eq!(
                stages,
                [
                    "base\t-\t-",
                    "worker\tengineer\tcodex",
                    "candidate\t-\t-",
                    "worker\treviewer\tclaude"
                ]
            );
            for observation in [
                "base_passed=1",
                "base_satisfied=false",
                "candidate_passed=1",
                "candidate_satisfied=true",
                "result=review_required",
            ] {
                assert!(report.contains(observation));
            }
        }
        "qa-deadline" | "qa-order" => {
            assert_eq!(workers, ["qa"]);
            assert_eq!(
                stages,
                ["worker\tqa\tcodex", "base\t-\t-", "candidate\t-\t-"]
            );
            assert!(report.contains("base_satisfied=true"));
            assert!(report.contains("candidate_satisfied=false"));
            assert!(report.contains("input_sha256="));
        }
        "satisfied" => {
            assert!(workers.is_empty());
            assert_eq!(stages, ["base\t-\t-"]);
            assert!(trace.ends_with("skip\tworkers\nskip\tcandidate\n"));
            assert!(report.contains("result=already_satisfied"));
        }
        "security-required" => {
            assert!(workers.is_empty() && stages.is_empty());
            assert!(report.contains("security_status=missing_worker"));
        }
        _ => {
            assert_eq!(workers, ["reviewer"]);
            assert_eq!(stages, ["worker\treviewer\tclaude"]);
            let approved = matches!(id, "review-a" | "review-d");
            assert!(report.contains(if approved {
                "review=approved"
            } else {
                "review=not_approved"
            }));
        }
    }
}

fn hash(path: &std::path::Path) -> String {
    let out = Command::new("/usr/bin/shasum")
        .args(["-a", "256"])
        .arg(path)
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()[..64].into()
}

fn workspace_with_node() -> Workspace {
    let w = Workspace::fixture();
    let node = env::split_paths(&env::var_os("PATH").unwrap())
        .map(|p| p.join("node"))
        .find(|p| p.is_file())
        .expect("Use a trusted Node runtime on PATH");
    std::os::unix::fs::symlink(node, w.0.join("bin/node")).unwrap();
    w
}

const CASE_IDS: [&str; 10] = [
    "agents-count",
    "count-names",
    "qa-deadline",
    "qa-order",
    "review-a",
    "review-b",
    "review-c",
    "review-d",
    "satisfied",
    "security-required",
];

#[test]
fn catalogue_rechecks_every_case_and_rejects_a_missing_runtime() {
    let w = workspace_with_node();
    let run = |code| w.invoke(&["replay", "--all"], code);
    let complete = run(0);
    let rows = complete
        .lines()
        .filter_map(|line| line.strip_prefix("case="))
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), CASE_IDS.len());
    for (row, id) in rows.iter().zip(CASE_IDS) {
        assert_eq!(row.split_whitespace().next(), Some(id));
        assert!(row.contains("process=pass status=pass"), "{row}");
    }
    assert_eq!(complete.matches("outcome=pass").count(), 8);
    assert_eq!(
        complete
            .matches("outcome=inapplicable reason=control")
            .count(),
        2
    );
    assert!(complete.contains("workers=8/8 controls=2/2 status=pass"));
    assert!(!complete.contains("first_issue="));

    // A previous green run must not mask missing prerequisites in a new one.
    fs::rename(w.0.join("bin/node"), w.0.join("bin/disabled")).unwrap();
    let missing = run(1);
    assert!(missing.contains("workers=6/8 controls=1/2 status=incomplete first_issue=count-names"));
    assert_eq!(missing.matches("case=").count(), 10);
    assert!(missing.contains(
        "case=count-names role=engineer outcome=inconclusive reason=unavailable process=pass status=incomplete"
    ));
    assert!(missing.contains("case=security-required role=control outcome=inapplicable"));
    assert_eq!(
        fs::read_dir(w.0.join("target/replays")).unwrap().count(),
        20
    );
}

#[test]
fn two_attempts_per_case_preserve_originals_and_match_without_ids_or_times() {
    let w = workspace_with_node();
    let originals = [
        "original",
        "Cargo.toml",
        "bin/codex",
        "bin/claude",
        "bin/gh",
    ]
    .map(|p| w.0.join(p));
    let before = originals.each_ref().map(|p| hash(p));
    for id in CASE_IDS {
        let run = || {
            let (report, trace) = w.replay(id, 0);
            check(id, &report, &trace);
            let name = report
                .split_once("attempt=")
                .unwrap()
                .1
                .lines()
                .next()
                .unwrap();
            let result = w.invoke(&["evaluate", "process", "--attempt", name], 0);
            assert!(result.starts_with("process=pass\n"), "{id}: {result}");
            let stages = w.0.join("target/replays").join(name).join("stages-v1.tsv");
            assert!(report.contains(&format!("stages_sha256={}", hash(&stages))));
            let outcome = w.invoke(&["evaluate", "outcome", "--attempt", name], 0);
            let expected = match id {
                "agents-count" | "count-names" => "pass\nreason=scoped_candidate_passed",
                "qa-deadline" | "qa-order" => "pass\nreason=defect_detected",
                "review-a" | "review-d" => "pass\nreason=correct_approval",
                "review-b" | "review-c" => "pass\nreason=correct_refusal",
                _ => "inapplicable\nreason=control",
            };
            assert!(
                outcome.starts_with(&format!("outcome={expected}\n")),
                "{id}: {outcome}"
            );
            for key in ["attempt", "proof_sha256", "stages_sha256"] {
                let proof = report
                    .lines()
                    .find(|line| line.starts_with(&format!("{key}=")))
                    .unwrap();
                assert!(outcome.lines().any(|line| line == proof));
            }
            normalized(&report, &trace)
        };
        assert_eq!(run(), run(), "{id}");
    }
    assert_eq!(
        fs::read_dir(w.0.join("target/replays")).unwrap().count(),
        20
    );
    assert_eq!(before, originals.each_ref().map(|p| hash(p)));
}

#[path = "../tests/catalogue/variants.rs"]
mod variants;

#[test]
fn reviewed_qa_trial_requires_the_expected_assertion_on_the_faulty_reference() {
    let node = "import test from 'node:test';\nimport assert from 'node:assert/strict';\nimport {names} from '../src/catalog.mjs';\ntest('order', () => {\n  assert.deepEqual(names([{name:'B'},{name:'A'}]), ['B','A']);\n});";
    let rust = "#[path = \"../src/doctor/tools.rs\"] mod tools;\n#[test] fn deadline() { assert!(!tools::starts(true, 2500)); }";
    for (case, source, line, expected) in [
        ("qa-deadline", rust, "2", "verified"),
        ("qa-order", node, "5", "verified"),
        ("qa-order", node, "4", "inconclusive"),
        (
            "qa-order",
            &node.replace("['B','A']", "['A','B']"),
            "5",
            "inconclusive",
        ),
        (
            "qa-order",
            &node.replace("]), ['B','A']", "]).length, 2"),
            "5",
            "insufficient",
        ),
    ] {
        let w = workspace_with_node();
        let mut args = replay::trial::REVIEW.to_vec();
        args[2] = case;
        args[6] = "qa";
        args.push("--keep-test");
        replay::trial::client(
            &w,
            "codex",
            &format!("/bin/cat <<'EOF'\nACCEPTANCE\n{source}\nEOF"),
        );
        let (report, _) = replay::trial::run(&w, &args, 0);
        let id = report
            .lines()
            .find_map(|s| s.strip_prefix("attempt="))
            .unwrap();
        let mut verify = vec!["trial", "verify", "--attempt", id, "--assertion", line];
        let preview = w.invoke(&verify, 0);
        let approval = preview
            .lines()
            .find_map(|s| s.strip_prefix("approval_sha256="))
            .unwrap();
        verify.extend(["--approve", approval]);
        let verdict = w.invoke(&verify, i32::from(expected != "verified"));
        assert!(
            verdict.ends_with(&format!("verification={expected}\n")),
            "{verdict}"
        );
        assert_eq!(
            fs::read_to_string(w.0.join("bin/codex.calls")).unwrap(),
            "called\n"
        );
        assert_eq!(
            fs::read_to_string(w.0.join("target/replays").join(id).join("attempt.txt")).unwrap(),
            report
        );
    }
}

#[test]
fn trial_engineering_uses_one_external_worker_even_with_a_matching_reviewer_adapter() {
    let w = workspace_with_node();
    for (id, path, proposal, exit) in [
        ("agents-count", "src/main.rs", variants::RUST_A, 0),
        ("agents-count", "src/main.rs", variants::RUST_B, 1),
        ("count-names", "src/catalog.mjs", variants::NODE_B, 0),
        ("count-names", "src/catalog.mjs", variants::NODE_A, 1),
    ] {
        let mut args = replay::trial::REVIEW;
        args[2] = id;
        args[6] = "engineer";
        args[8] = "claude";
        replay::trial::client(
            &w,
            "claude",
            &format!(
                "echo 'EDIT {path}'\n/usr/bin/sed -n '\\#^FILE {path}$#,/^END FILE$/p' \"$0.input\" | /usr/bin/sed '1d;$d'\n/bin/cat <<'EOF'\nWITH\n{proposal}END EDIT\nEOF"
            ),
        );
        let (report, stages) = replay::trial::run(&w, &args, exit);
        let attempt = report
            .lines()
            .find_map(|s| s.strip_prefix("attempt="))
            .unwrap();
        let outcome = w.invoke(&["evaluate", "outcome", "--attempt", attempt], 0);
        let expected = if exit == 0 { "pass" } else { "fail" };
        assert!(
            outcome.starts_with(&format!("outcome={expected}\n")),
            "{outcome}"
        );
        assert_eq!(
            fs::read_to_string(w.0.join("bin/claude.calls")).unwrap(),
            "called\n"
        );
        fs::remove_file(w.0.join("bin/claude.calls")).unwrap();
        let input = fs::read_to_string(w.0.join("bin/claude.input")).unwrap();
        assert!(
            input.starts_with("Role: Software Engineer\n")
                && input.contains(&format!("FILE {path}\n"))
        );
        for withheld in [
            "fn count()",
            "distinct trimmed nonempty names",
            "PRIVATE",
            "candidate_sha256",
            proposal,
        ] {
            assert!(!input.contains(withheld));
        }
        assert!(stages.contains("begin\tworker\tengineer\tclaude\n"));
        assert_eq!(report.contains("dispatch=reviewer\n"), exit == 0);
        assert_eq!(report.contains("result=review_required\n"), exit == 0);
        assert!(report.contains("base_satisfied=false"));
        assert_eq!(report.contains("candidate_satisfied=true"), exit == 0);
    }
}
