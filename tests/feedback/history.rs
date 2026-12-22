use super::*;
use std::os::unix::fs::MetadataExt;

const SECOND: &str = "factory.Example124";
const PLAN: &str = "factory.Example125";

impl Project {
    pub(super) fn request(&self, run: &str, flag: &str, value: &str) -> Command {
        let dir = self.0.join(".factory").join(run);
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_factory"));
        cmd.current_dir(&self.0).env("PATH", &self.0).args([
            "feedback",
            "--project",
            ".",
            "--run",
            run,
            "--report",
            &digest(&dir.join("report.txt")),
            flag,
            value,
        ]);
        cmd
    }

    fn history(&self, run: &str, id: &str) -> String {
        let out = self.request(run, "--history", id).output().unwrap();
        assert!(out.status.success(), "exit {:?}", out.status.code());
        assert!(out.stderr.is_empty());
        let text = String::from_utf8(out.stdout).unwrap();
        for marker in [
            "PRIVATE",
            "src/",
            ".factory/",
            "https://",
            "--confirm",
            "--approve",
            "merged",
        ] {
            assert!(!text.contains(marker));
        }
        text
    }
}

fn includes(text: &str, rows: &[&str]) {
    for &expected in rows {
        assert!(
            text.lines().any(|value| value == expected),
            "missing {expected}"
        );
    }
}

#[test]
fn manual_history_never_turns_a_worker_recommendation_into_a_human_decision() {
    let p = Project::new();
    let report = format!(
        "profile=Node\nbase_sha256={}\nreview=approved\nbase_passed=3\nbase_satisfied=false\nstate=review_required\n",
        "a".repeat(64)
    );
    fs::write(p.report(), report).unwrap();
    let id = p.submit();
    let text = p.history(ID, &id);
    includes(
        &text,
        &[
            &format!("run={ID}"),
            &format!("feedback_id={id}"),
            &format!("report_sha256={}", digest(&p.report())),
            "profile=Node",
            "issue=missing",
            "state=review_required",
            "base_passed=3",
            "base_satisfied=false",
            "worker_review=approved",
            "human_decision=missing",
            "plan=missing",
            "stages=missing",
            "category=missed_requirement",
            "criterion=CA-01",
            "role=qa",
        ],
    );
}

fn planned(p: &Project, run: &str, profile: &str) -> String {
    planned_in(p, run, profile, PLAN, "PRIVATE/project")
}

fn planned_in(p: &Project, run: &str, profile: &str, plan_id: &str, repo: &str) -> String {
    let plan = p.0.join(".factory").join(plan_id);
    let dir = p.0.join(".factory").join(run);
    fs::create_dir_all(&plan).unwrap();
    fs::create_dir_all(&dir).unwrap();
    let header = format!(
        "profile={profile}\nissue=17\nrepository={repo}\nbranch=PRIVATE_BRANCH\nrevision={}\ngoal_sha256={}\n",
        "a".repeat(40),
        "b".repeat(64)
    );
    let base = format!("base_sha256={}\n", "c".repeat(64));
    let files = "file=src/PRIVATE_SOURCE\n";
    fs::write(
        plan.join("plan.txt"),
        format!("{header}{base}criterion=PRIVATE_CRITERION\n{files}"),
    )
    .unwrap();
    let test = plan.join(if profile == "Rust" {
        "acceptance.rs"
    } else {
        "acceptance.test.mjs"
    });
    fs::write(&test, "PRIVATE_TEST").unwrap();
    let test_sha = digest(&test);
    let plan_sha = digest(&plan.join("plan.txt"));
    fs::write(
        plan.join("review.txt"),
        format!("plan_sha256={plan_sha}\nacceptance_sha256={test_sha}\n"),
    )
    .unwrap();
    let review = digest(&plan.join("review.txt"));
    let proposal = if run == ID { "d" } else { "e" }.repeat(64);
    let report = format!(
        "{header}plan_sha256={plan_sha}\nreview_sha256={review}\n{files}engineer=PRIVATE codex OpenAI\nreviewer=judge claude Anthropic\n{base}acceptance_sha256={test_sha}\nbase_passed=3\nbase_satisfied=false\ndispatch=engineer\ncandidate_passed=3\ncandidate_satisfied=true\ndispatch=reviewer\nreview=approved\ncandidate_sha256={proposal}\npatch_sha256={proposal}\nelapsed_ms=105\nstate=review_required\n"
    );
    fs::write(dir.join("report.txt"), report).unwrap();
    fs::write(plan.join("stages-v1.tsv"),format!("v1\tplan\t{plan_id}\t{plan_id}\nbegin\tworker\tproduct\tcodex\nend\tok\t10\nbegin\tworker\tarchitect\tclaude\nend\tok\t20\n")).unwrap();
    fs::write(dir.join("stages-v1.tsv"),format!("v1\trun\t{run}\t{plan_id}\nbegin\tbase\t-\t-\nend\tok\t0\nbegin\tworker\tengineer\tcodex\nend\tok\t40\nbegin\tcandidate\t-\t-\nend\tok\t30\nbegin\tworker\treviewer\tclaude\nend\tok\t30\n")).unwrap();
    fs::write(dir.join("note.txt"), INPUT).unwrap();
    let out = p
        .request(run, "--input", dir.join("note.txt").to_str().unwrap())
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout)
        .unwrap()
        .trim()
        .strip_prefix("feedback_id=")
        .unwrap()
        .into()
}

fn decision(p: &Project, run: &str, choice: &str) {
    let dir = p.0.join(".factory").join(run);
    let meta = dir.metadata().unwrap();
    let report = fs::read_to_string(dir.join("report.txt")).unwrap();
    let binding = format!(
        "{} {} {run} review {choice}\n{report}",
        meta.dev(),
        meta.ino()
    );
    let fixture = p.0.join("binding");
    fs::write(&fixture, binding).unwrap();
    fs::write(
        dir.join("decision.txt"),
        format!("{run} review {choice} {}\n", digest(&fixture)),
    )
    .unwrap();
}

#[test]
fn two_attempts_share_the_plan_but_never_share_decisions_or_proposals() {
    let p = Project::new();
    let first = planned(&p, ID, "Rust");
    let second = planned(&p, SECOND, "Rust");
    let plan = p.0.join(".factory").join(PLAN);
    let later = p.0.join(".factory").join(SECOND);
    decision(&p, SECOND, "approve");
    for (run, id, proposal, choice) in [
        (ID, &first, "d", "missing"),
        (SECOND, &second, "e", "approve"),
    ] {
        let text = p.history(run, id);
        includes(
            &text,
            &[
                "issue=17",
                &format!("revision={}", "a".repeat(40)),
                "plan=verified",
                &format!("plan_id={PLAN}"),
                &format!("plan_sha256={}", digest(&plan.join("plan.txt"))),
                &format!("review_sha256={}", digest(&plan.join("review.txt"))),
                &format!("acceptance_sha256={}", digest(&plan.join("acceptance.rs"))),
                &format!("patch_sha256={}", proposal.repeat(64)),
                &format!("candidate_sha256={}", proposal.repeat(64)),
                "base_passed=3",
                "candidate_passed=3",
                "base_satisfied=false",
                "candidate_satisfied=true",
                &format!(
                    "phase=plan attempt={PLAN} stage=worker role=product adapter=codex outcome=ok elapsed_ms=10"
                ),
                &format!(
                    "phase=run attempt={run} stage=worker role=engineer adapter=codex outcome=ok elapsed_ms=40"
                ),
                "worker_review=approved",
                &format!("human_decision={choice}"),
            ],
        );
        assert!(
            text.lines()
                .any(|l| l.starts_with("scope_sha256=") && l.len() == "scope_sha256=".len() + 64)
        );
        let other = if run == ID { "e" } else { "d" };
        assert!(!text.contains(&other.repeat(64)));
    }
    refused(&mut p.request(ID, "--history", &second), 1);
    fs::copy(later.join("decision.txt"), p.dir().join("decision.txt")).unwrap();
    includes(&p.history(ID, &first), &["human_decision=stale"]);
    decision(&p, ID, "changes");
    includes(&p.history(ID, &first), &["human_decision=changes"]);
}

#[test]
fn changed_plans_tests_and_manifests_are_stale_and_links_are_never_followed() {
    let p = Project::new();
    let id = planned(&p, ID, "Node");
    let plan = p.0.join(".factory").join(PLAN);
    includes(&p.history(ID, &id), &["plan=verified"]);
    for name in ["plan.txt", "review.txt", "acceptance.test.mjs"] {
        let path = plan.join(name);
        let original = fs::read(&path).unwrap();
        fs::write(&path, "PRIVATE_CHANGED").unwrap();
        let result = p.history(ID, &id);
        includes(&result, &["plan=stale"]);
        assert!(!result.contains("plan_id="));
        fs::remove_file(&path).unwrap();
        includes(&p.history(ID, &id), &["plan=missing"]);
        let outside = p.0.join("outside");
        fs::write(&outside, &original).unwrap();
        symlink(&outside, &path).unwrap();
        includes(&p.history(ID, &id), &["plan=stale"]);
        fs::remove_file(&path).unwrap();
        fs::write(path, original).unwrap();
    }
    fs::write(
        plan.join("stages-v1.tsv"),
        format!("v1\tplan\t{PLAN}\t{ID}\n"),
    )
    .unwrap();
    includes(&p.history(ID, &id), &["plan_stages=stale"]);
}

#[test]
fn old_missing_interrupted_failed_and_skipped_stages_stay_distinct() {
    let p = Project::new();
    let id = p.submit();
    let path = p.dir().join("stages-v1.tsv");
    includes(
        &p.history(ID, &id),
        &[
            "issue=missing",
            "acceptance_sha256=missing",
            "stages=missing",
            "worker_review=missing",
            "candidate_satisfied=missing",
        ],
    );
    for (body, expected) in [
        ("begin\tbase\t-\t-\n", "incomplete elapsed_ms=missing"),
        ("begin\tbase\t-\t-\nend\tfailed\t0\n", "failed elapsed_ms=0"),
        (
            "begin\tbase\t-\t-\nend\tok\t0\nskip\tworkers\nskip\tcandidate\n",
            "skipped elapsed_ms=missing",
        ),
    ] {
        fs::write(&path, format!("v1\trun\t{ID}\t-\n{body}")).unwrap();
        assert!(p.history(ID, &id).contains(expected));
    }
    for bad in [
        "v9\tPRIVATE\n".into(),
        format!("v1\trun\t{SECOND}\t-\n"),
        format!("v1\trun\t{ID}\t-\nbegin\tworker\tPRIVATE\tcodex\n"),
        format!("v1\trun\t{ID}\t-\nbegin\tworker\tengineer\tPRIVATE\n"),
        format!("v1\trun\t{ID}\t-\nbegin\tbase\t-\t-\nend\tPRIVATE\t1\n"),
        format!("v1\trun\t{ID}\t-\nPRIVATE\n"),
        format!("v1\trun\t{ID}\t-\nskip\tworkers\nskip\tworkers\n"),
        format!("v1\trun\t{ID}\t-\nskip\tworkers"),
        "x".repeat(65537),
    ] {
        fs::write(&path, bad).unwrap();
        includes(&p.history(ID, &id), &["stages=stale"]);
    }
}

#[test]
fn history_requires_current_feedback_and_the_exact_report_in_the_selected_project() {
    let p = Project::new();
    let q = Project::new();
    let id = p.submit();
    let other = q.submit();
    assert_ne!(id, other);
    refused(&mut q.request(ID, "--history", &id), 1);
    let mut stale = p.request(ID, "--history", &id);
    let before = fs::read_to_string(p.report()).unwrap();
    fs::write(p.report(), format!("PRIVATE_DATA\n{before}")).unwrap();
    refused(&mut stale, 1);
    refused(&mut p.request(ID, "--history", &id), 1);
    fs::write(p.report(), before).unwrap();
    fs::write(
        p.input(),
        format!(
            "{}supersedes={id}\n",
            INPUT.replace("PRIVATE_NOTE", "PRIVATE_SECOND")
        ),
    )
    .unwrap();
    let next = p.submit();
    refused(&mut p.request(ID, "--history", &id), 1);
    includes(&p.history(ID, &next), &["category=missed_requirement"]);
    let old = fs::read_to_string(p.log()).unwrap();
    fs::write(p.log(), old.replace("PRIVATE_SECOND", "PRIVATE_CHANGED")).unwrap();
    refused(&mut p.request(ID, "--history", &next), 1);
    fs::copy(q.log(), p.log()).unwrap();
    refused(&mut p.request(ID, "--history", &other), 1);
    fs::remove_file(p.log()).unwrap();
    symlink(q.log(), p.log()).unwrap();
    refused(&mut p.request(ID, "--history", &other), 1);
    fs::remove_file(p.log()).unwrap();
    fs::hard_link(q.log(), p.log()).unwrap();
    refused(&mut p.request(ID, "--history", &other), 1);
    fs::remove_file(p.log()).unwrap();
    refused(&mut p.request(ID, "--history", &id), 1);
    assert!(!p.log().exists());
}

fn snapshot(dir: &Path) -> std::collections::BTreeMap<PathBuf, (std::time::SystemTime, Vec<u8>)> {
    fs::read_dir(dir)
        .unwrap()
        .map(|f| {
            let f = f.unwrap();
            (
                f.path(),
                (
                    f.metadata().unwrap().modified().unwrap(),
                    fs::read(f.path()).unwrap(),
                ),
            )
        })
        .collect()
}

#[test]
fn read_only_inspection_ignores_private_evidence_and_never_invokes_tools() {
    let p = Project::new();
    let id = planned(&p, ID, "Node");
    decision(&p, ID, "decline");
    let plan = p.0.join(".factory").join(PLAN);
    for binary in ["codex", "gh", "claude", "git", "node", "curl"] {
        let path = p.0.join(binary);
        fs::write(&path, "#!/bin/sh\n: > called\nexit 1\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    for name in ["change.patch", "source", "worker.log", ".env"] {
        fs::write(p.dir().join(name), "PRIVATE_TOKEN https://example.invalid").unwrap();
    }
    let evidence = snapshot(&p.dir());
    let plans = snapshot(&plan);
    for path in evidence.keys().chain(plans.keys()) {
        fs::set_permissions(path, fs::Permissions::from_mode(0o400)).unwrap();
    }
    for dir in [p.dir(), plan.clone()] {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o500)).unwrap();
    }
    let out = p.request(ID, "--history", &id).output().unwrap();
    for dir in [p.dir(), plan.clone()] {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
    }
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(!text.contains("PRIVATE"));
    assert!(!text.contains("src/"));
    includes(&text, &["plan=verified", "human_decision=decline"]);
    assert_eq!(snapshot(&p.dir()), evidence);
    assert_eq!(snapshot(&plan), plans);
    assert!(!p.0.join("called").exists());
}

#[test]
fn malformed_safe_fields_are_omitted_and_skips_do_not_imply_approval() {
    let p = Project::new();
    fs::write(
        p.input(),
        "category=useful_result\nexpected=PRIVATE\nobserved=PRIVATE\n",
    )
    .unwrap();
    let report = format!(
        "base_sha256={}\nrepository=PRIVATE\nissue=PRIVATE\nprofile=PRIVATE\nrevision=PRIVATE\nbase_passed=PRIVATE\ncandidate_sha256=PRIVATE\nreview=not_approved\nstate=failed\n",
        "b".repeat(64)
    );
    fs::write(p.report(), report).unwrap();
    let id = p.submit();
    includes(
        &p.history(ID, &id),
        &[
            "issue=missing",
            "profile=missing",
            "revision=missing",
            "base_passed=missing",
            "candidate_sha256=missing",
            "worker_review=not_approved",
            "human_decision=missing",
            "role=missing",
            "criterion=missing",
        ],
    );
    let q = Project::new();
    let report = format!(
        "profile=Rust\nbase_sha256={}\nbase_passed=3\nbase_satisfied=true\nstate=already_satisfied\n",
        "b".repeat(64)
    );
    fs::write(q.report(), report).unwrap();
    fs::write(
        q.dir().join("stages-v1.tsv"),
        format!(
            "v1\trun\t{ID}\t-\nbegin\tbase\t-\t-\nend\tok\t0\nskip\tworkers\nskip\tcandidate\n"
        ),
    )
    .unwrap();
    let done = q.submit();
    includes(
        &q.history(ID, &done),
        &[
            "state=already_satisfied",
            "base_satisfied=true",
            "worker_review=missing",
            "human_decision=missing",
            &format!(
                "phase=run attempt={ID} stage=workers role=- adapter=- outcome=skipped elapsed_ms=missing"
            ),
        ],
    );
}

#[test]
fn a_matching_decision_file_cannot_make_an_ineligible_run_approved() {
    let p = Project::new();
    planned(&p, ID, "Rust");
    let report = fs::read_to_string(p.report()).unwrap();
    fs::remove_file(p.log()).unwrap();
    fs::write(p.report(), report.replace("issue=17\n", "")).unwrap();
    let id = p.submit();
    decision(&p, ID, "approve");
    includes(
        &p.history(ID, &id),
        &["human_decision=stale", "issue=missing", "plan=stale"],
    );
}

#[test]
fn matching_hashes_do_not_join_a_plan_for_a_different_issue_or_scope() {
    for (old, new) in [
        ("issue=17", "issue=18"),
        ("goal_sha256=", "goal_sha256=PRIVATE"),
        ("src/PRIVATE_SOURCE", "src/OTHER"),
    ] {
        let p = Project::new();
        planned(&p, ID, "Rust");
        let report = fs::read_to_string(p.report()).unwrap();
        fs::remove_file(p.log()).unwrap();
        fs::write(p.report(), report.replace(old, new)).unwrap();
        let id = p.submit();
        includes(&p.history(ID, &id), &["plan=stale"]);
    }
}

#[test]
fn linked_stage_and_decision_files_cannot_be_substituted() {
    let p = Project::new();
    let q = Project::new();
    let id = planned(&p, ID, "Rust");
    planned(&q, ID, "Rust");
    decision(&q, ID, "approve");
    fs::copy(q.dir().join("decision.txt"), p.dir().join("decision.txt")).unwrap();
    includes(&p.history(ID, &id), &["human_decision=stale"]);
    for name in ["stages-v1.tsv", "decision.txt"] {
        fs::remove_file(p.dir().join(name)).unwrap();
        symlink(q.dir().join(name), p.dir().join(name)).unwrap();
    }
    includes(
        &p.history(ID, &id),
        &["human_decision=stale", "stages=stale", "plan=missing"],
    );
}

#[test]
fn automatic_counts_retries_without_changing_historical_evidence() {
    let p = Project::new();
    planned(&p, SECOND, "Rust");
    planned(&p, ID, "Rust");
    decision(&p, ID, "changes");
    decision(&p, SECOND, "approve");
    let dirs = [ID, SECOND, PLAN].map(|id| p.0.join(".factory").join(id));
    let before = dirs.each_ref().map(|dir| snapshot(dir));
    let text = p.summary("--automatic", 0);
    assert_eq!(text, p.summary("--automatic", 0));
    assert_eq!(dirs.each_ref().map(|dir| snapshot(dir)), before);
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("automatic=complete attempts=2 tasks=1 extra_attempts=1 unresolved=0")
    );
    for (run, choice) in [(ID, "human=changes"), (SECOND, "human=approve")] {
        let line = lines.next().unwrap();
        assert!(line.starts_with(&format!("run={run} ")));
        let fields: Vec<_> = line.split_whitespace().collect();
        assert!(fields.contains(&"signal=review_required"));
        assert!(fields.contains(&choice));
    }
    assert_eq!(lines.next(), None);
}

#[test]
fn automatic_distinguishes_the_same_issue_number_in_another_repository() {
    let p = Project::new();
    planned(&p, ID, "Rust");
    planned_in(&p, SECOND, "Rust", "factory.Example126", "PRIVATE/other");
    decision(&p, SECOND, "decline");
    let text = p.summary("--automatic", 0);
    assert_eq!(
        text.lines().next(),
        Some("automatic=complete attempts=2 tasks=2 extra_attempts=0 unresolved=0")
    );
    assert!(text.lines().nth(1).unwrap().contains("human=missing"));
    assert!(text.lines().nth(2).unwrap().contains("human=decline"));
}

#[test]
fn automatic_excludes_a_copied_human_decision_from_totals() {
    let p = Project::new();
    planned(&p, ID, "Rust");
    planned(&p, SECOND, "Rust");
    decision(&p, ID, "approve");
    fs::copy(
        p.dir().join("decision.txt"),
        p.0.join(".factory").join(SECOND).join("decision.txt"),
    )
    .unwrap();
    let text = p.summary("--automatic", 1);
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("automatic=incomplete attempts=1 tasks=1 extra_attempts=0 unresolved=1")
    );
    assert!(lines.next().unwrap().starts_with(&format!("run={ID} ")));
    assert_eq!(lines.next().unwrap(), format!("unresolved run={SECOND}"));
    assert_eq!(lines.next(), None);
}

#[test]
fn automatic_rejects_an_incomplete_or_contradictory_team_trace() {
    let p = Project::new();
    planned(&p, ID, "Node");
    let path = p.dir().join("stages-v1.tsv");
    let original = fs::read_to_string(&path).unwrap();
    let header = original.lines().next().unwrap();
    for invalid in [
        format!("{header}\nbegin\tworker\treviewer\tclaude\nend\tok\t3\n"),
        original.replace("begin\tcandidate\t-\t-\nend\tok\t30\n", ""),
        original.replace("engineer", "qa"),
        original.replace("end\tok\t0", "end\tfailed\t0"),
    ] {
        fs::write(&path, invalid).unwrap();
        assert!(p.summary("--automatic", 1).contains("attempts=0"));
    }
}

impl Project {
    pub(super) fn board(&self, args: &[&str]) -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_factory"))
            .current_dir(&self.0)
            .env("PATH", &self.0)
            .args(["board", "--project", "."])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success());
        assert!(out.stderr.is_empty());
        let html = String::from_utf8(out.stdout).unwrap();
        for secret in [
            "PRIVATE_NOTE",
            "Deadline of two seconds",
            "PRIVATE/project",
            "private/project",
        ] {
            assert!(!html.contains(secret));
        }
        html
    }
}

pub(super) fn evolution(html: &str, counts: &[(&str, usize)]) {
    let class = r#"class="evolution""#;
    assert_eq!(html.matches(class).count(), 1);
    let tag = html.split('>').find(|tag| tag.contains(class)).unwrap();
    for (name, count) in counts {
        assert!(tag.contains(&format!(r#"data-{name}="{count}""#)), "{tag}");
    }
}

#[test]
fn board_counts_verified_retries_and_excludes_copied_decisions() {
    let p = Project::new();
    planned(&p, ID, "Rust");
    planned(&p, SECOND, "Rust");
    decision(&p, ID, "changes");
    decision(&p, SECOND, "decline");
    let dirs = [ID, SECOND, PLAN].map(|id| p.0.join(".factory").join(id));
    let before = dirs.each_ref().map(|dir| snapshot(dir));
    let html = p.board(&[]);
    assert_eq!(dirs.each_ref().map(|dir| snapshot(dir)), before);
    assert_eq!(fs::read_dir(p.0.join(".factory")).unwrap().count(), 3);
    assert!(html.contains("Evolução da Factory"));
    evolution(
        &html,
        &[
            ("verified", 2),
            ("tasks", 1),
            ("extra", 1),
            ("checks", 0),
            ("changes", 1),
            ("refusals", 1),
            ("unresolved", 0),
        ],
    );
    assert_eq!(html.matches(r#"data-signal="review_required""#).count(), 2);
    for human in ["changes", "decline"] {
        assert_eq!(html.matches(&format!(r#"data-human="{human}""#)).count(), 1);
    }

    let single = p.board(&["--run", ID, "--lang", "en"]);
    assert!(single.contains(r#"data-signal="review_required""#));
    assert!(single.contains(r#"data-human="changes""#));
    assert!(single.contains("Changes requested · Date unavailable"));
    assert!(!single.contains("Operator requested changes"));
    assert!(!single.contains(r#"class="evolution""#));
    assert!(!single.contains("data-action="));

    fs::copy(dirs[0].join("decision.txt"), dirs[1].join("decision.txt")).unwrap();
    assert!(
        p.summary("--automatic", 1)
            .contains(&format!("unresolved run={SECOND}"))
    );
    let html = p.board(&[]);
    evolution(
        &html,
        &[
            ("verified", 1),
            ("extra", 0),
            ("changes", 1),
            ("refusals", 0),
            ("unresolved", 1),
        ],
    );
    assert_eq!(html.matches(r#"data-human="changes""#).count(), 1);
    assert!(!html.contains(r#"data-human="decline""#));
    decision(&p, SECOND, "approve");
    let updated = p.board(&["--lang", "en"]);
    assert!(updated.contains("Approved by operator"));
    assert!(updated.contains("Operator requested changes"));
    evolution(&updated, &[("verified", 2), ("extra", 1), ("refusals", 0)]);
}

#[test]
fn feedback_rejects_mixed_local_task_origins() {
    let p = Project::new();
    let base = fs::read_to_string(p.report()).unwrap();
    let local = format!("local_task=local:81\n{base}");
    for other in ["repository=team/tool\nissue=81", "task=factory version"] {
        fs::write(p.report(), format!("{other}\n{local}")).unwrap();
        refused(&mut p.command(), 1);
        assert!(!p.log().exists());
    }
    fs::write(p.report(), local).unwrap();
    includes(&p.history(ID, &p.submit()), &["issue=missing"]);
}

#[path = "history/local.rs"]
mod local;
