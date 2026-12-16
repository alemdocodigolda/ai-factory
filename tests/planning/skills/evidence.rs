use super::*;

fn by(p: &Project, key: &str, id: &str, plan: Option<&str>, code: i32) -> String {
    let mut c = p.cli();
    c.args(["skills", "evidence", "--project", ".", key, id]);
    if let Some(plan) = plan {
        c.args(["--plan", plan]);
    }
    let out = result(&mut c, code);
    assert!(!out.contains("PRIVATE") && !out.contains(p.0.to_str().unwrap()));
    if code == 1 {
        assert_eq!(out, "skills=unknown\n");
    }
    out
}

fn trace_id(receipt: &str) -> &str {
    value(receipt, "trace=").split('\t').nth(2).unwrap()
}

pub(super) fn observed(p: &Project, hash: &str, plan: Option<&str>) -> String {
    let text = record(p, hash);
    let id = trace_id(&text);
    let path =
        p.0.join(".factory")
            .join(plan.unwrap_or(id))
            .join(format!("skills-{id}.tsv"));
    let saved = read(&path);
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let out = by(p, "--attempt", id, plan, 0);
    assert_eq!(out, by(p, "--selection", hash, None, 0));
    assert_eq!(out, by(p, "--attempt", id, plan, 0));
    assert_eq!(read(path), saved);
    assert_eq!(text, record(p, hash));
    for raw in [
        "PRIVATE",
        "Count distinct names",
        "Allow counting",
        "ACCEPTANCE",
        "Map inputs",
        "Revise a design",
        "Choose one public behaviour",
        "REQUEST_CHANGES",
        "src/a.mjs",
        p.0.to_str().unwrap(),
    ] {
        assert!(!out.contains(raw) && !saved.contains(raw), "{raw}");
    }
    out
}

#[test]
fn skills_follow_actual_plan_calls_and_keep_qa_retries_separate() {
    let p = project();
    let args = with(plan(), &["architect=pstack/architect"]);
    let view = result(p.cli().arg("preview").args(&args), 0);
    let hash = value(&view, "selection_sha256=");
    let sha = view
        .split_once(" sha256=")
        .unwrap()
        .1
        .split_whitespace()
        .next()
        .unwrap();
    assert!(!p.0.join(".factory").exists());
    result(&mut command(&p, hash, &args), 0);
    let out = observed(&p, hash, None);
    assert!(
        out.contains("stage=plan")
            && out.contains(
                "role=architect destination=claude@Anthropic status=planned,sent,verified calls=1"
            )
    );
    assert!(out.contains(&format!(
        "skill=pstack/architect version=v1 sha256={sha} reason=explicit"
    )));
    assert!(out.contains(
        "role=product destination=codex@OpenAI status=planned,sent,verified calls=1 skill=-"
    ));
    let file = p.plans().pop().unwrap();
    let plan_id = file
        .parent()
        .unwrap()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap();
    let approval = digest(&file);
    assert_eq!(trace_id(&record(&p, hash)), plan_id);
    let first = with(
        planned("qa", plan_id, &approval),
        &["qa=pstack/tdd", "qa=ub-mode"],
    );
    let a = preview(&p, &first);
    result(command(&p, &a, &first).env("CODEX", "REQUEST_CHANGES"), 1);
    let refused = observed(&p, &a, Some(plan_id));
    assert!(refused.contains("stage=qa") && refused.contains("status=planned,sent,failed calls=1"));
    assert_eq!(refused.matches("calls=1").count(), 1);
    assert!(refused.contains("skill=pstack/tdd ") && refused.contains("skill=ub-mode "));
    let mut retry = first.clone();
    retry.splice(11..11, ["--attempt", "retry"]);
    let b = preview(&p, &retry);
    result(
        command(&p, &b, &retry).env("CODEX", "ACCEPTANCE\n// PRIVATE"),
        0,
    );
    let success = observed(&p, &b, Some(plan_id));
    assert!(success.contains("status=planned,sent,verified calls=1"));
    assert_ne!(trace_id(&record(&p, &a)), trace_id(&record(&p, &b)));
    assert_eq!(refused, observed(&p, &a, Some(plan_id)));
    assert_eq!(digest(&file), approval);
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\ncodex\n");
}

#[test]
fn skills_distinguish_direct_empty_assignments_from_missing_or_corrupt_evidence() {
    let p = project();
    result(&mut p.plan("node", super::super::FULL), 0);
    let dir = p.only_attempt();
    let id = dir.file_name().unwrap().to_str().unwrap();
    let out = by(&p, "--attempt", id, None, 0);
    assert_eq!(out.matches("calls=1 skill=-").count(), 2);
    let alias = p.0.join("alias");
    std::os::unix::fs::symlink(&p.0, &alias).unwrap();
    let out = result(
        p.cli()
            .args(["skills", "evidence", "--project", "alias", "--attempt", id]),
        1,
    );
    assert_eq!(out, "skills=unknown\n");
    let file = dir.join(format!("skills-{id}.tsv"));
    let original = read(&file);
    for changed in [
        original.replace(id, "factory.Other12345"),
        original.replace("verified", "PRIVATE"),
        original[..original.len() - 1].into(),
    ] {
        fs::write(&file, changed).unwrap();
        by(&p, "--attempt", id, None, 1);
    }
    fs::write(&file, &original).unwrap();
    for path in [
        dir.join("stages-v1.tsv"),
        dir.join(format!("usage-{id}.tsv")),
    ] {
        let saved = read(&path);
        fs::write(&path, format!("{saved}PRIVATE\n")).unwrap();
        by(&p, "--attempt", id, None, 1);
        fs::write(path, saved).unwrap();
    }
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    by(&p, "--attempt", id, None, 1);
    fs::remove_file(file).unwrap();
    by(&p, "--attempt", id, None, 1);
    by(&p, "--attempt", "../PRIVATE", None, 1);
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\n");
}

#[test]
fn skills_do_not_count_failed_start_satisfied_base_or_refused_preflight() {
    let p = project();
    let args = with(plan(), &["architect=pstack/architect"]);
    let key = preview(&p, &args);
    result(command(&p, &key, &args).env("GOAL", "changed"), 1);
    let stopped = by(&p, "--selection", &key, None, 0);
    assert_eq!(stopped.matches("status=planned,skipped calls=0").count(), 2);
    assert!(stopped.contains("skill=pstack/architect "));
    assert!(!p.0.join("calls").exists());
    fs::write(p.0.join("case.mjs"), "test").unwrap();
    p.stub(
        "node",
        r#"printf '# tests 1\n# pass 1\n# fail 0\n# cancelled 0\n# skipped 0\n# todo 0\n'"#,
    );
    let args = with(run(), &[UB, "reviewer=ponytail"]);
    let key = preview(&p, &args);
    result(&mut command(&p, &key, &args), 0);
    let satisfied = observed(&p, &key, None);
    assert_eq!(
        satisfied.matches("status=planned,skipped calls=0").count(),
        2
    );
    assert!(satisfied.contains("skill=ub-mode ") && satisfied.contains("skill=ponytail "));
    assert!(!p.0.join("calls").exists());

    let p = project();
    fs::write(p.0.join("bin/codex"), "#!/missing/PRIVATE\n").unwrap();
    result(&mut p.plan("node", super::super::FULL), 1);
    let dir = p.only_attempt();
    let out = by(
        &p,
        "--attempt",
        dir.file_name().unwrap().to_str().unwrap(),
        None,
        0,
    );
    assert!(out.contains("role=product destination=codex@OpenAI status=planned,failed calls=0"));
    assert!(
        out.contains("role=architect destination=claude@Anthropic status=planned,skipped calls=0")
    );
    assert!(!p.0.join("calls").exists());
}

#[test]
fn skills_untrusted_hash_or_selection_reference_is_unknown() {
    let p = project();
    let args = with(plan(), &["architect=pstack/architect"]);
    let key = preview(&p, &args);
    result(&mut command(&p, &key, &args), 0);
    let receipt = record(&p, &key);
    let id = trace_id(&receipt);
    let log =
        p.0.join(".factory")
            .join(id)
            .join(format!("skills-{id}.tsv"));
    let data = read(&log);
    let out = observed(&p, &key, None);
    let sha = out
        .split_once("sha256=")
        .unwrap()
        .1
        .split_whitespace()
        .next()
        .unwrap();
    let edited = data.replace(sha, &"0".repeat(64));
    assert_ne!(data, edited);
    fs::write(&log, edited).unwrap();
    by(&p, "--selection", &key, None, 1);
    fs::write(&log, data).unwrap();
    let path = p.0.join(format!(".factory/selection-{key}.tsv"));
    for changed in [
        receipt.replace(value(&receipt, "output_sha256="), &"0".repeat(64)),
        receipt.replace(id, "factory.Other12345"),
        receipt.replace("dispatch=architect", "dispatch=PRIVATE"),
        receipt.replace("assignment=product", "assignment=PRIVATE"),
        receipt.replace("state=complete", "state=failed"),
        receipt.replace(value(&receipt, "usage_sha256="), &"0".repeat(64)),
        receipt.trim_end().into(),
    ] {
        fs::write(&path, changed).unwrap();
        by(&p, "--selection", &key, None, 1);
    }
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\n");
}

#[test]
fn skills_fail_closed_on_swapped_attempts_and_private_files() {
    let p = project();
    let mut args = with(plan(), &["architect=pstack/architect"]);
    let a = preview(&p, &args);
    result(&mut command(&p, &a, &args), 0);
    args.splice(11..11, ["--attempt", "separate"]);
    let b = preview(&p, &args);
    result(&mut command(&p, &b, &args), 0);
    let copied = record(&p, &b).replace(&b, &a);
    fs::write(p.0.join(format!(".factory/selection-{a}.tsv")), copied).unwrap();
    by(&p, "--selection", &a, None, 1);
    observed(&p, &b, None);
    let receipt = record(&p, &b);
    let id = trace_id(&receipt);
    let dir = p.0.join(".factory").join(id);
    let path = dir.join(format!("skills-{id}.tsv"));
    fs::hard_link(&path, p.0.join("duplicate")).unwrap();
    by(&p, "--attempt", id, None, 1);
    by(&p, "--selection", &b, None, 1);
    by(&p, "--selection", "../PRIVATE", None, 1);
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\nclaude\n");
}

#[test]
fn skills_protected_direct_run_is_skipped_before_checks() {
    let p = project();
    fs::write(p.0.join("case.mjs"), "test").unwrap();
    result(
        p.cli().args([
            "run",
            "--project",
            ".",
            "--preset",
            "default",
            "--require-security",
            "--accept",
            "case.mjs",
            "--file",
            "src/a.mjs",
            "test",
        ]),
        1,
    );
    let dir = p.only_attempt();
    let out = by(
        &p,
        "--attempt",
        dir.file_name().unwrap().to_str().unwrap(),
        None,
        0,
    );
    assert_eq!(out.matches("status=planned,skipped calls=0").count(), 2);
    assert!(read(dir.join("report.txt")).contains("security_status=missing_worker"));
    assert_eq!(read(dir.join("stages-v1.tsv")).lines().count(), 1);
    assert!(!p.0.join("calls").exists());
    for tail in [
        vec![],
        vec!["--project", ".", "--bad", "id"],
        vec!["--root", ".", "--attempt", "id"],
    ] {
        result(p.cli().args(["skills", "evidence"]).args(tail), 2);
    }
}
