use super::*;
use std::fs;

const GATES: &str = "profile=Rust
engineer=dev codex OpenAI
reviewer=judge claude Anthropic
dispatch=engineer
dispatch=reviewer
review=approved
base_passed=1
candidate_passed=1
base_satisfied=false
candidate_satisfied=true
acceptance_sha256=3bd51ab9c14f9514ea37fac91f5f245e93cf5733bd39ca1652e5525a1d67b5d1
state=review_required
";

#[test]
fn only_complete_unambiguous_approvals_pass() {
    assert_eq!(gates(GATES).unwrap(), Profile::Rust);
    for line in GATES.lines() {
        assert!(gates(&GATES.replace(line, "")).is_err(), "{line}");
        assert!(gates(&format!("{GATES}{line}\n")).is_err(), "{line}");
    }
    for (before, after) in [
        ("review_required", "failed"),
        ("review_required", "already_satisfied"),
        ("approved", "rejected"),
        ("candidate_passed=1", "candidate_passed=2"),
        ("passed=1", "passed=0"),
        ("base_satisfied=false", "base_satisfied=true"),
        ("candidate_satisfied=true", "candidate_satisfied=false"),
        ("Rust", "unknown"),
        ("dev codex OpenAI", ""),
        ("3bd5", "gbd5"),
        ("3bd5", "bd5"),
    ] {
        assert!(gates(&GATES.replace(before, after)).is_err(), "{after}");
    }
    let extra = GATES.replace(
        "dispatch=reviewer",
        "qa=a codex OpenAI\ndispatch=qa\nqa_decision=approved\ndispatch=reviewer",
    );
    assert!(gates(&extra).is_ok());
    assert!(gates(&extra.replace("qa_decision=approved", "qa_decision=denied")).is_err());
    assert!(gates(&extra.replace("dispatch=qa", "dispatch=other")).is_err());
}

#[test]
fn approvals_bind_the_exact_local_run_without_following_links() {
    let tmp = Temp::new().unwrap();
    let dir = project::create_run(&tmp.path).unwrap();
    let id = dir.file_name().unwrap().to_str().unwrap();
    assert_eq!(run_dir(&tmp.path, id).unwrap(), dir);
    for bad in [
        "../factory.1234567890",
        "factory.../abcdefg",
        "factory.123456789",
    ] {
        fs::create_dir_all(dir.parent().unwrap().join(bad)).ok();
        assert!(run_dir(&tmp.path, bad).is_err());
    }
    std::os::unix::fs::symlink(&dir, dir.parent().unwrap().join("factory.0123456789")).unwrap();
    assert!(run_dir(&tmp.path, "factory.0123456789").is_err());
    let path = dir.join("report.txt");
    fs::write(&path, GATES).unwrap();
    let hash = project::sha256(GATES.as_bytes()).unwrap();
    assert_eq!(approved(&dir, &hash).unwrap(), GATES);
    fs::write(&path, format!("{GATES}file=src/b.rs\n")).unwrap();
    assert!(approved(&dir, &hash).is_err());
}

#[test]
fn limits_edits_to_existing_authorized_source_files() {
    let base = Files::from([
        ("src/a.rs".into(), "old".into()),
        ("src/b.rs".into(), "old".into()),
    ]);
    let report = "file=src/a.rs";
    let mut next = base.clone();
    assert!(changes(&base, &next, report).is_err());
    next.insert("src/a.rs".into(), "new".into());
    assert_eq!(changes(&base, &next, report).unwrap(), ["src/a.rs"]);
    assert!(changes(&base, &next, "file=src/b.rs").is_err());
    next.insert("src/c.rs".into(), "new".into());
    assert!(changes(&base, &next, report).is_err());
    let created = "file=src/a.rs\ncreate=src/c.rs";
    assert_eq!(
        changes(&base, &next, created).unwrap(),
        ["src/a.rs", "src/c.rs"]
    );
    assert!(changes(&base, &next, "file=src/a.rs\ncreate=src/b.rs").is_err());
    next.remove(Path::new("src/b.rs"));
    assert!(changes(&base, &next, created).is_err());
}

#[test]
fn rejects_stale_snapshots_and_substituted_patches_even_with_an_updated_patch_digest() {
    let tmp = Temp::new().unwrap();
    let dir = &tmp.path;
    let base = Files::from([("src/a.rs".into(), "old\n".into())]);
    let next = Files::from([("src/a.rs".into(), "new\n".into())]);
    project::save(&dir.join("base"), &base).unwrap();
    project::save(&dir.join("candidate"), &next).unwrap();
    let base_id = format!("base_sha256={}", project::digest(&base).unwrap());
    assert!(verify_snapshot(&next, &base_id, "base_sha256").is_err());
    let patch = review::diff(dir, &base, &next).unwrap();
    let hash = format!(
        "patch_sha256={}",
        project::sha256(patch.as_bytes()).unwrap()
    );
    fs::write(dir.join("change.patch"), "invalid").unwrap();
    assert!(verified_patch(dir, &hash, &base, &next).is_err());
    let other = format!("patch_sha256={}", project::sha256(b"invalid").unwrap());
    assert!(verified_patch(dir, &other, &base, &next).is_err());
}

#[test]
fn protected_approval_requires_the_security_worker_and_the_reviewed_patch() {
    let patch = "a".repeat(64);
    let secure = GATES.replace(
        "dispatch=reviewer",
        "security=sec codex OpenAI\ndispatch=security\nsecurity_decision=approved\ndispatch=reviewer",
    );
    let evidence =
        format!("security_required=true\nsecurity_patch_sha256={patch}\npatch_sha256={patch}\n");
    let report = format!("{evidence}{secure}");
    assert!(gates(&report).is_ok());
    assert!(gates(&format!("{evidence}{GATES}")).is_err());
    assert!(gates(&format!("security_status=missing_worker\n{report}")).is_err());
    for bad in ["short".to_string(), "x".repeat(64)] {
        assert!(gates(&report.replace(&patch, &bad)).is_err());
    }
    for line in evidence.lines().chain([
        "security=sec codex OpenAI",
        "dispatch=security",
        "security_decision=approved",
        "review=approved",
    ]) {
        let mut lines: Vec<_> = report.lines().filter(|l| *l != line).collect();
        assert!(gates(&lines.join("\n")).is_err(), "missing {line}");
        lines.extend([line, line]);
        assert!(gates(&lines.join("\n")).is_err(), "duplicate {line}");
    }
    for (before, after) in [
        ("security_required=true", "security_required=false"),
        (
            "security_decision=approved",
            "security_decision=not_approved",
        ),
        ("security_patch_sha256=a", "security_patch_sha256=b"),
        ("review=approved", "review=not_approved"),
    ] {
        assert!(gates(&report.replace(before, after)).is_err(), "{after}");
    }
}

#[test]
fn a_reviewed_rust_proposal_requires_quality_for_the_same_candidate_and_test() {
    let tmp = Temp::new().unwrap();
    let id = "factory.0123456789";
    let base = Files::from([
        ("Cargo.toml".into(), "[workspace]\n".into()),
        ("Cargo.lock".into(), "version = 4\n".into()),
        ("tests/check.rs".into(), "#[test] fn check() {}\n".into()),
        ("src/lib.rs".into(), "pub fn value()->bool {false}\n".into()),
    ]);
    let mut next = base.clone();
    next.insert("src/lib.rs".into(), "pub fn value()->bool {true}\n".into());
    let root = tmp.path.join("checkout");
    project::save(&root, &base).unwrap();
    let dir = &root.join(".factory").join(id);
    fs::create_dir_all(dir).unwrap();
    project::save(&dir.join("base"), &base).unwrap();
    project::save(&dir.join("candidate"), &next).unwrap();
    let patch = review::diff(dir, &base, &next).unwrap();
    fs::write(dir.join("change.patch"), &patch).unwrap();
    let candidate = project::digest(&next).unwrap();
    let legacy = format!(
        "file=src/lib.rs\nbase_sha256={}\ncandidate_sha256={candidate}\npatch_sha256={}\n{GATES}",
        project::digest(&base).unwrap(),
        project::sha256(patch.as_bytes()).unwrap()
    );
    assert!(proposal(&root, dir, &legacy).is_err());
    let unavailable = format!(
        "repository=team/tool\nissue=17\nbranch=topic\nrevision={}\ngoal_sha256={candidate}\nquality=unavailable\n{legacy}",
        "a".repeat(40)
    );
    fs::write(dir.join("report.txt"), &unavailable).unwrap();
    assert!(proposal(&root, dir, &unavailable).is_err());
    record_refusal(&root, id, dir, &unavailable);
    let test = field(GATES, "acceptance_sha256").unwrap();
    let base_id = project::digest(&base).unwrap();
    let report = format!(
        "quality=passed\nquality_base_sha256={base_id}\nquality_candidate_sha256={candidate}\nquality_test_sha256={test}\nquality_functions=1\nquality_coverage=100\nquality_crap_max=9.9999\nquality_duplicates=0\nquality_executed=1\nquality_killed=1\nquality_survived=0\nquality_uncovered=0\n{legacy}"
    );
    assert!(proposal(&root, dir, &report).is_ok());
    for (before, after) in [
        ("quality=passed", "quality=unsupported"),
        ("quality=passed", "quality=unavailable"),
        ("quality=passed", "quality=passed\nquality=passed"),
        ("quality_candidate_sha256=", "quality_candidate_sha256=b"),
        ("quality_test_sha256=", "quality_test_sha256=b"),
        ("quality_functions=1", "quality_functions=0"),
        ("coverage=100", "coverage=NaN"),
        ("coverage=100", "coverage=101"),
        ("crap_max=9.9999", "crap_max=10"),
        ("crap_max=9.9999", "crap_max=-1"),
        ("duplicates=0", "duplicates=1"),
        ("executed=1", "executed=0"),
        ("killed=1", "killed=0"),
        ("survived=0", "survived=1"),
        ("uncovered=0", "uncovered=1"),
    ] {
        assert!(
            proposal(&root, dir, &report.replace(before, after)).is_err(),
            "{after}"
        );
    }
    fs::write(dir.join("candidate/src/lib.rs"), "changed").unwrap();
    assert!(proposal(&root, dir, &report).is_err());
}

fn record_refusal(root: &Path, id: &str, dir: &Path, text: &str) {
    use std::os::unix::fs::MetadataExt;
    let stat = dir.metadata().unwrap();
    let input = format!("{} {} {id} review decline\n{text}", stat.dev(), stat.ino());
    let proof = project::sha256(input.as_bytes()).unwrap();
    let args = [
        "--project",
        root.to_str().unwrap(),
        "--run",
        id,
        "--gate",
        "review",
        "--choice",
        "decline",
        "--confirm",
        &proof,
    ];
    assert_eq!(
        super::super::board::decide(&args.map(OsString::from)),
        ExitCode::SUCCESS
    );
    assert_eq!(
        fs::read_to_string(dir.join("decision.txt")).unwrap(),
        format!("{id} review decline {proof}\n")
    );
    assert!(super::super::board::allows_delivery(root, id, text).is_err());
}
