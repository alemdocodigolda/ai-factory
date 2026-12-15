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

#[test]
fn two_attempts_per_case_preserve_originals_and_match_without_ids_or_times() {
    let w = Workspace::fixture();
    let node = env::split_paths(&env::var_os("PATH").unwrap())
        .map(|p| p.join("node"))
        .find(|p| p.is_file())
        .expect("Use a trusted Node runtime on PATH");
    std::os::unix::fs::symlink(node, w.0.join("bin/node")).unwrap();
    let originals = [
        "original",
        "Cargo.toml",
        "bin/codex",
        "bin/claude",
        "bin/gh",
    ]
    .map(|p| w.0.join(p));
    let before = originals.each_ref().map(|p| hash(p));
    for id in [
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
    ] {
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
