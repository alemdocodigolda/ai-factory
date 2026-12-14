#[path = "catalogue/answers.rs"]
mod answers;
#[path = "catalogue/inputs.rs"]
mod inputs;
#[path = "catalogue/variants.rs"]
mod variants;

use answers::{Answer, KEY};
use inputs::{CASES, Input};
use std::collections::BTreeSet;
use std::io::Write;
use std::process::{Command, Stdio};

fn digest(case: Input) -> String {
    let mut sha = Command::new("/usr/bin/shasum")
        .args(["-a", "256"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let data = [
        case.id,
        &case.version.to_string(),
        case.origin,
        case.role,
        case.profile,
        case.scope,
        case.goal,
        case.source,
    ]
    .join("\0");
    sha.stdin
        .take()
        .unwrap()
        .write_all(data.as_bytes())
        .unwrap();
    let result = sha.wait_with_output().unwrap();
    assert!(result.status.success());
    String::from_utf8(result.stdout).unwrap()[..64].to_owned()
}

fn verify(case: Input, key: Answer) -> Result<(), &'static str> {
    if [key.steps, key.result, key.evidence]
        .iter()
        .any(|s| s.trim().is_empty())
    {
        return Err("missing expectation");
    }
    if !matches!(
        (case.profile, case.scope),
        ("Rust", "src/main.rs" | "src/doctor/tools.rs") | ("Node", "src/catalog.mjs")
    ) {
        return Err("outside fixture scope");
    }
    let leaked = ["PRIVATE", ".factory/"]
        .into_iter()
        .chain(KEY.iter().flat_map(|a| [a.evidence, a.steps, a.result]))
        .any(|secret| case.goal.contains(secret) || case.source.contains(secret));
    if leaked {
        return Err("withheld content");
    }
    let actual = digest(case);
    if actual != key.sha256 {
        eprintln!("{} v{} input digest: {actual}", case.id, case.version);
        return Err("changed input");
    }
    Ok(())
}

fn validate(cases: &[Input], answers: &[Answer]) -> Result<(), &'static str> {
    let mut ids = BTreeSet::new();
    for case in cases {
        if !ids.insert(case.id) {
            return Err("duplicate case");
        }
        let answer = answers
            .iter()
            .find(|a| a.id == case.id)
            .ok_or("missing answer")?;
        verify(*case, *answer)?;
    }
    if ids.len() != answers.len() {
        return Err("unexpected answer");
    }
    Ok(())
}

#[test]
fn ten_reference_cases_cover_two_engineering_two_qa_four_reviews_and_two_controls() {
    assert_eq!(CASES.len(), 10);
    let roles = ["engineer", "qa", "reviewer", "control"]
        .map(|role| CASES.iter().filter(|case| case.role == role).count());
    assert_eq!(roles, [2, 2, 4, 2]);
}

#[test]
fn pinned_inputs_have_one_withheld_answer_each() {
    validate(CASES, KEY).unwrap();
    for (verdict, expected) in [
        ("APPROVE", ["review-a", "review-d"]),
        ("REQUEST_CHANGES", ["review-b", "review-c"]),
    ] {
        let ids = KEY
            .iter()
            .filter(|a| a.result == verdict)
            .map(|a| a.id)
            .collect::<BTreeSet<_>>();
        assert_eq!(ids, BTreeSet::from(expected));
    }
    let controls: BTreeSet<_> = CASES
        .iter()
        .filter(|c| c.role == "control")
        .map(|c| c.id)
        .collect();
    assert_eq!(controls, BTreeSet::from(["satisfied", "security-required"]));
}

#[test]
fn duplicate_ids_and_incomplete_answers_are_refused() {
    let case = CASES[0];
    let answer = KEY[0];
    assert_eq!(validate(&[case; 2], KEY), Err("duplicate case"));
    assert_eq!(validate(&[case], &[]), Err("missing answer"));
    assert_eq!(validate(&[case], &[answer; 2]), Err("unexpected answer"));
    for partial in [
        Answer {
            steps: "",
            ..answer
        },
        Answer {
            result: " ",
            ..answer
        },
        Answer {
            evidence: "",
            ..answer
        },
    ] {
        assert_eq!(verify(case, partial), Err("missing expectation"));
    }
}

#[test]
fn changed_inputs_outside_paths_and_leaked_answers_are_refused() {
    let case = CASES[0];
    let answer = KEY[0];
    for changed in [
        Input {
            goal: "another task",
            ..case
        },
        Input {
            source: "another source",
            ..case
        },
        Input { version: 2, ..case },
    ] {
        assert_eq!(verify(changed, answer), Err("changed input"));
    }
    for scope in [
        "src/../main.rs",
        "/src/main.rs",
        "tests/check.rs",
        "src/catalog.mjs",
    ] {
        let outside = Input { scope, ..case };
        assert_eq!(verify(outside, answer), Err("outside fixture scope"));
    }
    for source in [
        "PRIVATE_MARKER",
        ".factory/run",
        "REQUEST_CHANGES",
        answer.evidence,
        KEY[1].evidence,
    ] {
        let leak = Input { source, ..case };
        assert_eq!(verify(leak, answer), Err("withheld content"));
    }
    let leak = Input {
        goal: answer.steps,
        ..case
    };
    assert_eq!(verify(leak, answer), Err("withheld content"));
}
