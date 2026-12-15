use super::{REVIEW, Workspace, approve, client, field, fs, run};
use std::os::unix::fs::{PermissionsExt, symlink};

fn qa() -> Vec<&'static str> {
    let mut args = REVIEW.to_vec();
    args[2] = "qa-order";
    args[6] = "qa";
    args
}

#[test]
fn retaining_a_test_needs_explicit_consent_bound_to_the_preview() {
    let w = Workspace::fixture();
    let mut unsupported = REVIEW.to_vec();
    unsupported.push("--keep-test");
    w.invoke(&unsupported, 2);
    let mut args = qa();
    let bin = client(&w, "codex", "printf 'ACCEPTANCE\\nPRIVATE_MARKER'");
    let preview = w.invoke(&args, 0);
    let id = field(&preview, "attempt");
    let hash = field(&preview, "approval_sha256");
    args.push("--keep-test");
    w.invoke(&approve(&args, &id, &hash), 1);
    let keep = w.invoke(&args, 0);
    let keep_id = field(&keep, "attempt");
    let keep_hash = field(&keep, "approval_sha256");
    args.pop();
    w.invoke(&approve(&args, &keep_id, &keep_hash), 1);
    assert!(!bin.with_extension("calls").exists());
    w.invoke(&approve(&args, &id, &hash), 0);
    let dir = w.0.join("target/replays").join(&id);
    assert!(!dir.join("qa.test").exists());
    let test = dir.join("qa.test");
    fs::write(&test, "PRIVATE_MARKER").unwrap();
    fs::set_permissions(test, fs::Permissions::from_mode(0o600)).unwrap();
    w.invoke(
        &["trial", "verify", "--attempt", &id, "--assertion", "1"],
        1,
    );
}

#[test]
fn trial_verification_is_private_and_requires_the_exact_reviewed_test_and_assertion() {
    let w = Workspace::fixture();
    let mut args = qa();
    args.push("--keep-test");
    client(
        &w,
        "codex",
        "printf 'ACCEPTANCE\\n// PRIVATE_MARKER\\nassert.equal(1,1);'",
    );
    let (report, _) = run(&w, &args, 0);
    let id = field(&report, "attempt");
    let dir = w.0.join("target/replays").join(&id);
    let test = dir.join("qa.test");
    assert_eq!(field(&report, "retained_test"), "qa.test");
    let source = fs::read_to_string(&test).unwrap();
    assert_eq!(source, "// PRIVATE_MARKER\nassert.equal(1,1);");
    assert_eq!(test.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    let mut verify = vec!["trial", "verify", "--attempt", &id, "--assertion", "2"];
    let preview = w.invoke(&verify, 0);
    assert_eq!(field(&preview, "qa_sha256"), field(&report, "qa_sha256"));
    let approval = field(&preview, "approval_sha256");
    assert_ne!(approval, field(&report, "approval_sha256"));
    assert!(!preview.contains("verification="));
    verify.extend(["--approve", &id]);
    assert!(w.invoke(&verify, 1).is_empty());
    verify.truncate(6);
    verify[5] = "1";
    assert_ne!(field(&w.invoke(&verify, 0), "approval_sha256"), approval);
    verify.extend(["--approve", &approval]);
    assert!(w.invoke(&verify, 1).is_empty());
    verify.truncate(6);
    verify[5] = "0";
    w.invoke(&verify, 2);
    verify[5] = "3";
    w.invoke(&verify, 1);
    verify[5] = "2";
    fs::write(&test, format!("{source}\n")).unwrap();
    w.invoke(&verify, 1);
    verify.extend(["--approve", &approval]);
    assert!(w.invoke(&verify, 1).is_empty());
    verify.truncate(6);
    fs::write(&test, &source).unwrap();
    fs::set_permissions(&test, fs::Permissions::from_mode(0o644)).unwrap();
    w.invoke(&verify, 1);
    fs::rename(&test, dir.join("saved")).unwrap();
    fs::set_permissions(dir.join("saved"), fs::Permissions::from_mode(0o600)).unwrap();
    symlink("saved", &test).unwrap();
    w.invoke(&verify, 1);
    fs::remove_file(&test).unwrap();
    fs::hard_link(dir.join("saved"), &test).unwrap();
    w.invoke(&verify, 1);
    assert_eq!(fs::read_to_string(dir.join("attempt.txt")).unwrap(), report);
    assert_eq!(
        fs::read_to_string(w.0.join("bin/codex.calls")).unwrap(),
        "called\n"
    );
}

#[test]
fn failed_or_unrelated_trials_never_authorize_execution() {
    let w = Workspace::fixture();
    let mut args = qa();
    args.push("--keep-test");
    client(&w, "codex", "echo REQUEST_CHANGES");
    let (report, _) = run(&w, &args, 1);
    let id = field(&report, "attempt");
    assert!(
        !w.0.join("target/replays")
            .join(&id)
            .join("qa.test")
            .exists()
    );
    w.invoke(
        &["trial", "verify", "--attempt", &id, "--assertion", "1"],
        1,
    );
    let (review, _) = run(&w, &REVIEW, 0);
    let id = field(&review, "attempt");
    w.invoke(
        &["trial", "verify", "--attempt", &id, "--assertion", "1"],
        1,
    );
    w.invoke(
        &["trial", "verify", "--attempt", "../bad", "--assertion", "1"],
        1,
    );
    w.invoke(&["trial", "verify", "--attempt", &id], 2);
    w.invoke(
        &[
            "trial",
            "verify",
            "--attempt",
            &id,
            "--assertion",
            "1",
            "--force",
        ],
        2,
    );
}
