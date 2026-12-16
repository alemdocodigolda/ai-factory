use super::*;
use crate::arena::{args, setup};

const GOOD: &str = "FILE src/a.mjs\nimport assert from 'node:assert/strict';\nassert.ok(true);\nexport const value = 1;\nEND FILE";
const ALSO: &str = "FILE src/a.mjs\nimport assert from 'node:assert/strict';\nassert.ok(true);\nconst one = 1;\nexport const value = one;\nEND FILE";
const WEAK: &str =
    "FILE src/a.mjs\nimport assert from 'node:assert/strict';\nexport const value = 1;\nEND FILE";
const BAD: &str = "FILE src/a.mjs\nimport assert from 'node:assert/strict';\nassert.ok(true);\nexport const value = 2;\nEND FILE";

fn panel(p: &Project, hash: &str, args: &[&str], a: &str, b: &str, judge: &str) -> Command {
    let mut c = command(p, hash, args);
    c.env("FIRST", a).env("SECOND", b).env("CLAUDE", judge);
    c
}

fn receipt(p: &Project, hash: &str, ext: &str) -> String {
    let path = p.0.join(format!(".factory/arena-{hash}.{ext}"));
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let text = read(&path);
    for raw in [
        "PRIVATE_ACCEPTANCE",
        "PRIVATE_CONTENT",
        "export const",
        "assert.ok",
    ] {
        assert!(!text.contains(raw));
    }
    text
}

#[test]
fn arena_isolates_the_two_proposals_and_only_judges_tested_diffs() {
    let p = setup();
    node_project(&p);
    let args = args();
    let original = read(p.0.join("src/a.mjs"));
    let tests = read(p.0.join("tests/suite.test.mjs"));
    let hash = preview(&p, &args);
    let judge = "A\na\tOK\tAPI preserved\tguard kept\tsmall edit\nb\tREJECT\tmissing guard\tunsafe\trestore check";
    let out = result(&mut panel(&p, &hash, &args, GOOD, WEAK, judge), 0);
    assert!(
        out.contains("choice=a") && out.contains("calls_started=3"),
        "{out}"
    );
    let a = read(p.0.join("input-a"));
    let b = read(p.0.join("input-b"));
    let review = read(p.0.join("claude"));
    for input in [&a, &b, &review] {
        assert!(input.contains("Return one when asked"));
        assert!(!input.contains("PRIVATE_ACCEPTANCE") && !input.contains("PRIVATE_CONTENT"));
    }
    assert!(a.contains("Return one directly") && !a.contains("Use a named constant"));
    assert!(b.contains("Use a named constant") && !b.contains("Return one directly"));
    assert!(a.contains(&original) && b.contains(&original));
    assert_ne!(read(p.0.join("dir-a")), read(p.0.join("dir-b")));
    assert!(review.contains("+export const value = 1;") && !review.contains("-assert.ok(true)"));
    assert!(
        review.contains("candidate=a status=passed")
            && review.contains("candidate=b status=weakened_check")
    );
    let patch = p.0.join(format!(".factory/arena-{hash}-a.patch"));
    assert!(read(&patch).contains("+export const value = 1;"));
    assert!(!p.0.join(format!(".factory/arena-{hash}-b.patch")).exists());
    let record = receipt(&p, &hash, "tsv");
    for marker in [
        "candidate=a status=passed",
        "candidate=b status=weakened_check",
        "calls_started=3",
        "cost=unknown",
    ] {
        assert!(record.contains(marker), "{record}");
    }
    let report = receipt(&p, &hash, "txt");
    assert_eq!(
        value(&record, "summary_sha256="),
        digest(&p.0.join(format!(".factory/arena-{hash}.txt")))
    );
    for marker in [
        "choice=a",
        "human_review=required",
        "API preserved",
        "guard kept",
        "small edit",
        "cost=unknown",
        &format!("patch_sha256={}", digest(&patch)),
    ] {
        assert!(report.contains(marker), "{report}");
    }
    fs::write(&patch, "combined edit").unwrap();
    assert!(!report.contains(&digest(&patch)));
    result(&mut panel(&p, &hash, &args, GOOD, WEAK, judge), 1);
    assert_eq!(read(p.0.join("calls")).lines().count(), 3);
    assert_eq!(read(p.0.join("src/a.mjs")), original);
    assert_eq!(read(p.0.join("tests/suite.test.mjs")), tests);
}

#[test]
fn arena_preserves_ties_missing_evidence_and_no_viable_choice() {
    let p = setup();
    node_project(&p);
    let mut args = args();
    args[4] = "1";
    args.splice(9..9, ["--attempt", "trial"]);
    let both = "a\tOK\tAPI kept\tguard stays\tone line\nb\tOK\tAPI kept\tguard stays\tone constant";
    for (id, a, b, decision, expected, count) in [
        ("tie", GOOD, ALSO, "TIE", "tie", 3),
        ("missing", GOOD, ALSO, "INSUFFICIENT", "insufficient", 3),
        ("blocked", BAD, WEAK, "A", "none", 2),
        ("bypass", GOOD, WEAK, "B", "insufficient", 3),
    ] {
        args[10] = id;
        let hash = preview(&p, &args);
        let judge = format!("{decision}\n{both}");
        let out = result(&mut panel(&p, &hash, &args, a, b, &judge), 0);
        assert!(
            out.contains(&format!("choice={expected}"))
                && out.contains(&format!("calls_started={count}")),
            "{out}"
        );
    }
    assert_eq!(read(p.0.join("calls")).lines().count(), 11);
}

#[test]
fn arena_stops_when_baseline_is_satisfied_or_a_judge_refuses() {
    let p = setup();
    node_project(&p);
    let args = args();
    let hash = preview(&p, &args);
    result(
        &mut panel(&p, &hash, &args, GOOD, ALSO, "REQUEST_CHANGES"),
        1,
    );
    assert!(receipt(&p, &hash, "tsv").contains("coverage=incomplete calls_started=3"));
    assert!(!p.0.join(format!(".factory/arena-{hash}.txt")).exists());
    fs::write(p.0.join("src/a.mjs"), "export const value = 1;").unwrap();
    let hash = preview(&p, &args);
    result(
        &mut panel(&p, &hash, &args, GOOD, ALSO, "REQUEST_CHANGES"),
        1,
    );
    assert_eq!(read(p.0.join("calls")).lines().count(), 3);
    assert!(receipt(&p, &hash, "tsv").contains("coverage=incomplete calls_started=0"));
}

#[test]
fn arena_unavailable_client_prevents_a_second_call_with_one_slot() {
    let p = setup();
    node_project(&p);
    fs::write(p.0.join("bin/codex"), "#!/missing/interpreter\n").unwrap();
    let mut args = args();
    args[4] = "1";
    let hash = preview(&p, &args);
    let out = result(&mut panel(&p, &hash, &args, GOOD, ALSO, "A"), 1);
    assert!(out.contains("coverage=incomplete calls_started=0"));
    let record = receipt(&p, &hash, "tsv");
    assert!(
        record.contains("seat=a started=0 status=unavailable")
            && record.contains("seat=b started=0 status=skipped")
    );
    assert!(!p.0.join("calls").exists());
}

#[test]
fn arena_blocks_runtime_bypasses_and_out_of_scope_test_edits() {
    let p = setup();
    node_project(&p);
    let args = args();
    let hash = preview(&p, &args);
    let bypass = GOOD.replace("export const", "process.exit(0);\nexport const");
    let outside = "FILE tests/suite.test.mjs\n// bypass\nEND FILE";
    let out = result(&mut panel(&p, &hash, &args, &bypass, outside, "A"), 0);
    assert!(out.contains("choice=none") && out.contains("calls_started=2"));
    let record = receipt(&p, &hash, "tsv");
    assert!(
        record.contains("candidate=a status=weakened_check")
            && record.contains("candidate=b status=invalid_proposal")
    );
    assert!(!p.0.join("claude").exists());
    assert_eq!(read(p.0.join("calls")).lines().count(), 2);
}

#[test]
fn arena_cancels_pending_calls_and_rechecks_the_case_before_sharing() {
    let p = setup();
    node_project(&p);
    let mut args = args();
    args[4] = "1";
    for (script, calls) in [
        (
            r#"/usr/bin/touch "$HOME/.factory/arena-$APPROVAL.cancel""#,
            1,
        ),
        (
            r#"if [ "$seat" = b ]; then echo stale >> "$HOME/case.mjs"; fi"#,
            2,
        ),
    ] {
        let path = p.0.join("bin/codex");
        let original = read(&path);
        fs::write(&path, format!("{original}\n{script}\n")).unwrap();
        let hash = preview(&p, &args);
        let out = result(
            panel(&p, &hash, &args, GOOD, ALSO, "A").env("APPROVAL", &hash),
            1,
        );
        assert!(
            out.contains(&format!("coverage=incomplete calls_started={calls}")),
            "{out}"
        );
        assert!(!p.0.join("claude").exists());
        assert!(!p.0.join(format!(".factory/arena-{hash}.txt")).exists());
        fs::write(&path, original).unwrap();
    }
}

#[test]
fn arena_rust_needs_quality_proof_even_after_both_tests_pass() {
    let p = setup();
    rust_project(&p);
    fs::write(p.0.join("src/lib.rs"), "pub fn value()->usize{0}\n").unwrap();
    fs::write(
        p.0.join("tests/suite.rs"),
        "#[test] fn suite(){assert!(probe::value()<3);}",
    )
    .unwrap();
    fs::write(
        p.0.join("case.rs"),
        "#[test] fn case(){assert_eq!(probe::value(),1);}\n",
    )
    .unwrap();
    fs::set_permissions(p.0.join("case.rs"), fs::Permissions::from_mode(0o600)).unwrap();
    let mut args = args();
    args[20] = "case.rs";
    args[22] = "src/lib.rs";
    let out = result(p.cli().arg("preview").args(&args), 0);
    assert!(out.contains("profile=Rust checks=suite,acceptance quality=required"));
    let hash = value(&out, "selection_sha256=");
    let pass = "FILE src/lib.rs\npub fn value()->usize{1}\nEND FILE";
    let skip = "FILE src/lib.rs\n#[cfg(test)] pub fn value()->usize{1}\nEND FILE";
    let out = result(&mut panel(&p, hash, &args, pass, skip, "A"), 0);
    assert!(out.contains("choice=insufficient"), "{out}");
    let proof = receipt(&p, hash, "tsv");
    assert!(
        proof.contains("candidate=a status=unverified")
            && proof.contains("candidate=b status=weakened_check")
    );
    assert!(!p.0.join("claude").exists());
}
