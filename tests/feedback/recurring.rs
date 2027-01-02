use super::*;

const B: &str = "factory.Example124";
const C: &str = "factory.Example125";

const NONE: &str = "Ainda não há feedback recorrente.\n";

#[test]
fn a_history_without_attempts_says_that_nothing_recurs() {
    let p = Project::new();
    fs::remove_dir_all(p.dir()).unwrap();
    assert_eq!(p.recurring(), NONE);
}

#[test]
fn automatic_keeps_controls_visible_without_opening_a_problem() {
    let p = Project::new();
    for (run, issue, reason, signal) in [
        (ID, 1, "review_refused", "changes_requested"),
        (B, 2, "approval_refused", "refused"),
        (C, 3, "scope_refused", "refused"),
    ] {
        let dir = p.attempt(run, issue, Some(reason));
        let path = dir.join("report.txt");
        let mut report = fs::read_to_string(&path).unwrap().replace(
            "state=failed",
            &format!("automatic_feedback={signal}\nstate=failed"),
        );
        if run == ID {
            report = report.replace("=qa\n", "=reviewer\n");
            let stages = dir.join("stages-v1.tsv");
            let trace = fs::read_to_string(&stages).unwrap();
            fs::write(stages, trace.replace("\tqa\t", "\treviewer\t")).unwrap();
        }
        fs::write(path, report).unwrap();
        assert!(!dir.join("feedback.tsv").exists());
    }
    let text = p.summary("--automatic", 0);
    assert!(
        text.starts_with("automatic=complete attempts=3 tasks=3 extra_attempts=0 unresolved=0\n")
    );
    assert!(
        text.contains(
            "signal=changes_requested stage=reviewer reason=review_refused human=missing"
        )
    );
    assert_eq!(text.matches("signal=refused ").count(), 2);
    assert_eq!(p.improve(), "improve=none candidates=0\n");
    assert_eq!(p.recurring(), NONE);
    let html = p.board(&[]);
    history::evolution(&html, &[("changes", 1), ("refusals", 2), ("proposals", 0)]);
    assert!(html.contains("Revisor pediu alterações"));
    assert!(html.contains("Recusa de controlo"));
    assert!(html.contains("Sem problemas recorrentes"));
}

#[test]
fn automatic_verifies_a_stop_once_and_rejects_a_mismatched_label_or_trace() {
    let p = Project::new();
    p.attempt(ID, 17, Some("timeout"));
    let raw = fs::read_to_string(p.report()).unwrap();
    let report = raw.replace("state=failed", "automatic_feedback=failed\nstate=failed");
    fs::write(p.report(), &report).unwrap();
    p.note(ID, &INPUT.replace("PRIVATE_NOTE", "timeout"));
    let text = p.summary("--automatic", 0);
    assert_eq!(
        text.matches("signal=failed stage=qa reason=timeout")
            .count(),
        1
    );
    assert_eq!(p.recurring().matches("group=problem").count(), 1);
    for bad in [
        report.replace(&"a".repeat(64), "bad-digest"),
        report.replace("profile=Node", "profile=PRIVATE"),
        report.replace("automatic_feedback=failed", "automatic_feedback=PRIVATE"),
        report.replace("state=failed", "elapsed_ms=1\nstate=failed"),
        report.replace("issue=17", "issue=17\nissue=18"),
        report.replace("repository=PRIVATE/project\n", ""),
        report.replace("dispatch=qa", "dispatch=engineer"),
        format!("automatic_feedback=failed\n{report}"),
        report.replace("stop_reason=timeout", "stop_reason=checks_failed"),
        report.replace("state=failed", "state=already_satisfied"),
        report.replace("state=failed", "state=review_required"),
        report.replace("state=failed", "state=failed\nextra=true"),
    ] {
        fs::write(p.report(), bad).unwrap();
        assert_eq!(
            p.summary("--automatic", 1),
            format!(
                "automatic=incomplete attempts=0 tasks=0 extra_attempts=0 unresolved=1\nunresolved run={ID}\n"
            )
        );
    }
    fs::write(p.report(), &report).unwrap();
    fs::remove_file(p.dir().join("stages-v1.tsv")).unwrap();
    assert!(p.summary("--automatic", 1).contains("unresolved=1"));
}

#[test]
fn automatic_rejects_an_impossible_worker_stop_even_if_the_files_agree() {
    let p = Project::new();
    for (reason, signal) in [
        ("checks_failed", "checks_failed"),
        ("review_refused", "changes_requested"),
    ] {
        p.attempt(ID, 17, Some(reason));
        let report = fs::read_to_string(p.report()).unwrap().replace(
            "state=failed",
            &format!("automatic_feedback={signal}\nstate=failed"),
        );
        fs::write(p.report(), report).unwrap();
        assert!(p.summary("--automatic", 1).contains("attempts=0"));
        assert!(p.summary("--improve", 1).contains("candidates=0"));
    }
}

#[test]
fn automatic_counts_pilot_check_failures_without_assuming_a_team_or_a_retry() {
    let p = Project::new();
    let header = format!(
        "task=factory version\nagent=codex\nprovider=OpenAI\nbase_sha256={}\n",
        "a".repeat(64)
    );
    for run in [ID, B] {
        let dir = p.0.join(".factory").join(run);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("report.txt"), format!("{header}stop_stage=base\nstop_reason=checks_failed\nelapsed_ms=10\nautomatic_feedback=checks_failed\nstate=failed\n")).unwrap();
    }
    let text = p.summary("--automatic", 0);
    assert!(
        text.starts_with("automatic=complete attempts=2 tasks=2 extra_attempts=0 unresolved=0\n")
    );
    assert_eq!(
        text.matches("signal=checks_failed stage=base reason=checks_failed")
            .count(),
        2
    );
    let improve = p.improve();
    assert!(improve.contains("action=manual_review group=problem profile=Rust stage=base category=stop criterion=- reason=checks_failed attempts=2 tasks=2"));
    for suffix in [
        "base_passed=5\nbase_satisfied=false\nstop_stage=base\nstop_reason=checks_failed\nautomatic_feedback=checks_failed\nstate=failed\n",
        "attempt=1\nstop_stage=base\nstop_reason=checks_failed\nautomatic_feedback=checks_failed\nstate=failed\n",
        "candidate_passed=5\nstop_stage=base\nstop_reason=checks_failed\nautomatic_feedback=checks_failed\nstate=failed\n",
        "issue=13\nrepository=PRIVATE/project\nstop_stage=base\nstop_reason=checks_failed\nautomatic_feedback=checks_failed\nstate=failed\n",
        "stop_stage=candidate\nstop_reason=checks_failed\nautomatic_feedback=checks_failed\nstate=failed\n",
        "base_passed=5\nbase_satisfied=false\nattempt=1\nstop_stage=base\nstop_reason=checks_failed\nautomatic_feedback=checks_failed\nstate=failed\n",
        "base_passed=5\nbase_satisfied=true\nattempt=1\nstop_stage=candidate\nstop_reason=checks_failed\nautomatic_feedback=checks_failed\nstate=failed\n",
        "base_passed=5\nbase_satisfied=false\nattempt=1\ncandidate_passed=6\nstop_stage=candidate\nstop_reason=checks_failed\nautomatic_feedback=checks_failed\nstate=failed\n",
        "base_passed=5\nbase_satisfied=false\nattempt=1\ncandidate_passed=6\ncandidate_satisfied=true\nstop_stage=candidate\nstop_reason=checks_failed\nautomatic_feedback=checks_failed\nstate=failed\n",
        "stop_stage=base\nstop_reason=timeout\nautomatic_feedback=checks_failed\nstate=failed\n",
        "stop_stage=qa\nstop_reason=checks_failed\nautomatic_feedback=checks_failed\nstate=failed\n",
        "automatic_feedback=checks_failed\nstate=failed\n",
        "automatic_feedback=failed\nstate=review_required\n",
    ] {
        fs::write(p.report(), format!("{header}{suffix}")).unwrap();
        assert!(p.summary("--automatic", 1).contains("unresolved=1"));
        assert!(p.summary("--improve", 1).contains("candidates=0"));
    }
    fs::write(
        p.report(),
        format!("{header}automatic_feedback=failed\nstate=failed\n"),
    )
    .unwrap();
    assert!(
        p.summary("--automatic", 0)
            .contains("signal=failed stage=- reason=-")
    );
    fs::write(p.report(), format!("{header}base_passed=5\nbase_satisfied=true\nautomatic_feedback=already_satisfied\nstate=already_satisfied\n")).unwrap();
    assert!(
        p.summary("--automatic", 0)
            .contains("signal=already_satisfied stage=- reason=-")
    );
    assert_eq!(p.improve(), "improve=none candidates=0\n");
}

#[test]
fn automatic_pilot_stop_preserves_an_unattributed_manual_note() {
    let p = Project::new();
    let header = format!(
        "task=factory version\nagent=codex\nprovider=OpenAI\nbase_sha256={}\n",
        "a".repeat(64)
    );
    fs::write(p.report(), format!("{header}base_passed=5\nbase_satisfied=false\nattempt=1\nstop_stage=candidate\nstop_reason=checks_failed\nautomatic_feedback=checks_failed\nstate=failed\n")).unwrap();
    let id = p.submit();
    let text = p.recurring();
    assert_eq!(text.matches("group=problem ").count(), 1);
    assert!(text.contains("group=unresolved "));
    assert!(text.contains(&format!("feedback_id={id}")));
    assert!(p.summary("--improve", 1).contains("unresolved run="));
    assert!(
        p.summary("--automatic", 0)
            .contains("signal=checks_failed stage=candidate")
    );
}

#[test]
fn automatic_satisfied_base_requires_both_skip_records() {
    let p = Project::new();
    let stages = p.dir().join("stages-v1.tsv");
    let report = format!(
        "profile=Node\nbase_sha256={}\nbase_passed=5\nbase_satisfied=true\nautomatic_feedback=already_satisfied\nstate=already_satisfied\n",
        "a".repeat(64)
    );
    fs::write(p.report(), &report).unwrap();
    let trace = format!(
        "v1\trun\t{ID}\t-\nbegin\tbase\t-\t-\nend\tok\t0\nskip\tworkers\nskip\tcandidate\n"
    );
    fs::write(&stages, &trace).unwrap();
    assert!(
        p.summary("--automatic", 0)
            .contains("signal=already_satisfied")
    );
    fs::write(&stages, trace.replace("skip\tworkers\n", "")).unwrap();
    assert!(p.summary("--automatic", 1).contains("attempts=0"));
    assert!(p.summary("--improve", 1).contains("unresolved run="));
}

impl Project {
    pub(super) fn attempt(&self, run: &str, issue: u32, reason: Option<&str>) -> PathBuf {
        let dir = self.0.join(".factory").join(run);
        fs::create_dir_all(&dir).unwrap();
        let base = format!(
            "profile=Node\nrepository=PRIVATE/project\nissue={issue}\nbase_sha256={}\nbase_passed=5\nbase_satisfied=false\ndispatch=qa\n",
            "a".repeat(64)
        );
        let header =
            format!("v1\trun\t{run}\t-\nbegin\tbase\t-\t-\nend\tok\t0\nbegin\tworker\tqa\tcodex\n");
        let (report, stages) = match reason {
            Some(code) => (
                format!("{base}stop_stage=qa\nstop_reason={code}\nstate=failed\n"),
                format!("{header}end\tfailed\t1\nstop\t{code}\n"),
            ),
            None => (
                format!("{base}dispatch=reviewer\nreview=approved\nstate=review_required\n"),
                format!("{header}end\tok\t11\nbegin\tworker\treviewer\tclaude\nend\tok\t4\n"),
            ),
        };
        fs::write(dir.join("report.txt"), report).unwrap();
        fs::write(dir.join("stages-v1.tsv"), stages).unwrap();
        dir
    }

    pub(super) fn note(&self, run: &str, text: &str) -> String {
        let path = self.0.join(".factory").join(run).join("note.txt");
        fs::write(&path, text).unwrap();
        let out = self
            .request(run, "--input", path.to_str().unwrap())
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout)
            .unwrap()
            .trim()
            .strip_prefix("feedback_id=")
            .unwrap()
            .to_owned()
    }

    fn recurring(&self) -> String {
        self.summary("--recurring", 0)
    }

    pub(super) fn improve(&self) -> String {
        self.summary("--improve", 0)
    }

    pub(super) fn summary(&self, action: &str, code: i32) -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_factory"))
            .current_dir(&self.0)
            .env("PATH", &self.0)
            .args(["feedback", "--project", ".", action])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code));
        assert!(out.stderr.is_empty());
        let text = String::from_utf8(out.stdout).unwrap();
        if action == "--automatic" {
            assert!(!text.contains("repository="));
            assert!(!text.contains("feedback_id="));
        }
        for secret in [
            "PRIVATE",
            "Deadline",
            "src/",
            ".factory/",
            "https://",
            "expected=",
            "observed=",
        ] {
            assert!(!text.contains(secret));
        }
        text
    }
}

#[test]
fn improve_uses_current_evidence_across_tasks_and_never_activates_a_suggestion() {
    let p = Project::new();
    p.attempt(ID, 17, None);
    p.attempt(B, 17, None);
    let first = p.note(ID, INPUT);
    let retry = p.note(B, INPUT);
    assert_eq!(p.improve(), "improve=none candidates=0\n");
    p.attempt(C, 22, None);
    let other = p.note(C, INPUT);
    let before = fs::read(p.log()).unwrap();
    let history = p.recurring();
    let text = p.improve();
    assert_eq!(p.improve(), text);
    assert!(text.starts_with(concat!(
        "improve=ready candidates=1\n",
        "priority=1 action=qa_guidance group=problem profile=Node stage=qa category=missed_requirement criterion=CA-01 reason=- attempts=3 tasks=2\n",
        "proposed=For CA-01, write a test that fails when the required behavior is missing and passes when it is present.\n",
        "proposed_sha256=9f30ef3f153937f0c57f282d90b17e3b91af7b27918ee25ee74a60a5cdfe63ce\n",
    )), "{text}");
    for id in [first, retry, other.clone()] {
        assert_eq!(text.matches(&id).count(), 1);
    }
    assert_eq!(before, fs::read(p.log()).unwrap());
    assert_eq!(p.recurring(), history);
    assert_eq!(fs::read_dir(p.0.join(".factory")).unwrap().count(), 3);
    let corrected = INPUT.replace("missed_requirement", "useful_result");
    p.note(C, &format!("{corrected}supersedes={other}\n"));
    assert_eq!(p.improve(), "improve=none candidates=0\n");
}

#[test]
fn improve_orders_by_tasks_then_attempts_then_group_and_separates_manual_review() {
    let p = Project::new();
    let d = "factory.Example126";
    for (run, issue) in [(ID, 1), (B, 2), (C, 2), (d, 3)] {
        p.attempt(run, issue, None);
    }
    for run in [ID, B, C] {
        p.note(
            run,
            &INPUT.replace("missed_requirement", "unnecessary_step"),
        );
    }
    for run in [ID, B, d] {
        p.note(run, &INPUT.replace("role=qa", "role=reviewer"));
    }
    for run in [ID, B] {
        p.note(run, INPUT);
        p.note(run, &INPUT.replace("CA-01", "CA-02"));
        p.note(run, &INPUT.replace("missed_requirement", "useful_result"));
    }
    let text = p.improve();
    assert!(text.starts_with("improve=ready candidates=4\n"));
    let rows: Vec<_> = text
        .lines()
        .filter(|s| s.starts_with("priority="))
        .collect();
    assert!(
        rows[0].starts_with(
            "priority=1 action=manual_review group=problem profile=Node stage=reviewer"
        )
    );
    assert!(rows[0].ends_with("attempts=3 tasks=3"));
    assert!(rows[1].contains("category=unnecessary_step"));
    assert!(rows[1].ends_with("attempts=3 tasks=2"));
    assert!(text.contains("proposed=For CA-01, identify which requirement each step verifies"));
    assert!(text.contains("proposed=For CA-01, trace the required behavior"));
    assert!(rows[2].contains("priority=3 action=qa_guidance"));
    assert!(rows[2].contains("criterion=CA-01"));
    assert!(rows[3].contains("criterion=CA-02"));
    assert!(text.contains("proposed=For CA-02, write a test"));
    assert_eq!(text.matches("proposed_sha256=").count(), 4);
    assert!(!text.contains("useful_result"));
}

#[test]
fn improve_keeps_technical_stops_manual_even_when_a_qa_note_matches() {
    for (reason, advice) in [
        ("invalid_response", "compare the response"),
        ("provider_unavailable", "check that the configured client"),
        ("checks_failed", "reproduce the first failing check"),
    ] {
        let p = Project::new();
        for (run, issue) in [(ID, 1), (B, 2)] {
            p.attempt(run, issue, Some(reason));
            p.note(run, &INPUT.replace("PRIVATE_NOTE", reason));
        }
        let text = p.improve();
        assert!(text.starts_with("improve=ready candidates=1\npriority=1 action=manual_review "));
        assert!(text.contains(&format!("proposed=For CA-01, {advice}")));
    }
}

#[test]
fn improve_requires_a_difference_for_a_missed_requirement_but_keeps_confirmed_stops() {
    let p = Project::new();
    for (run, issue) in [(ID, 1), (B, 2)] {
        p.attempt(run, issue, None);
        let same = INPUT.replace("PRIVATE_NOTE", "Deadline of two seconds");
        p.note(run, &same);
        p.note(run, &same.replace("missed_requirement", "unnecessary_step"));
    }
    let history = p.recurring();
    assert!(history.contains("criterion=CA-01 reason=- attempts=2 tasks=2"));
    assert_eq!(p.improve(), "improve=none candidates=0\n");
    assert_eq!(p.recurring(), history);
    for (run, issue) in [(C, 3), ("factory.Example126", 4)] {
        p.attempt(run, issue, Some("timeout"));
        p.note(
            run,
            &INPUT
                .replace("Deadline of two seconds", "timeout")
                .replace("PRIVATE_NOTE", "timeout"),
        );
    }
    let text = p.improve();
    assert!(text.starts_with("improve=ready candidates=1\npriority=1 action=manual_review "));
    assert!(
        text.contains(
            "category=missed_requirement criterion=CA-01 reason=timeout attempts=2 tasks=2"
        )
    );
}

#[test]
fn failed_runs_are_reported_even_without_notes_when_stages_are_missing_or_conflict() {
    let p = Project::new();
    let stages = p.attempt(ID, 1, Some("timeout")).join("stages-v1.tsv");
    let original = fs::read_to_string(&stages).unwrap();
    fs::remove_file(&stages).unwrap();
    assert_eq!(p.recurring(), format!("unresolved run={ID}\n"));
    assert_eq!(
        p.summary("--improve", 1),
        format!("improve=incomplete candidates=0\nunresolved run={ID}\n")
    );
    fs::write(stages, original.replace("timeout", "invalid_response")).unwrap();
    for (run, issue) in [(B, 2), (C, 3)] {
        p.attempt(run, issue, None);
        p.note(run, INPUT);
    }
    let text = p.recurring();
    assert!(text.starts_with(&format!("unresolved run={ID}\ngroup=problem ")));
    assert!(text.contains("attempts=2 tasks=2"));
    let text = p.summary("--improve", 1);
    assert!(text.starts_with("improve=incomplete candidates=1\npriority=1 action=qa_guidance "));
    assert!(text.ends_with(&format!("unresolved run={ID}\n")));
}

#[test]
fn improve_reports_incomplete_history_and_preserves_known_problems() {
    let p = Project::new();
    p.attempt(ID, 1, None);
    p.note(ID, &INPUT.replace("criterion=CA-01\n", ""));
    p.note(ID, &INPUT.replace("role=qa\n", ""));
    assert_eq!(
        p.summary("--improve", 1),
        format!("improve=incomplete candidates=0\nunresolved run={ID}\n")
    );
    fs::write(p.log(), "PRIVATE_NOTE").unwrap();
    p.attempt(B, 2, Some("timeout"));
    p.attempt(C, 3, Some("timeout"));
    let text = p.summary("--improve", 1);
    assert!(text.starts_with("improve=incomplete candidates=1\npriority=1 action=manual_review "));
    assert!(text.contains("category=stop criterion=- reason=timeout"));
    assert!(text.contains("proposed=Check the duration"));
    assert_eq!(text.matches("feedback_id=- stop=timeout").count(), 2);
}

#[test]
fn three_attempts_two_tasks_and_one_group_despite_retries_and_corrections() {
    let p = Project::new();
    for (run, issue) in [(ID, 17), (B, 17), (C, 22)] {
        p.attempt(run, issue, None);
    }
    let old = p.note(ID, &INPUT.replace("CA-01", "CA-02"));
    let fixed = format!("{INPUT}supersedes={old}\n");
    let a = p.note(ID, &fixed);
    assert_eq!(a, p.note(ID, &fixed));
    let b = p.note(B, INPUT);
    let c = p.note(C, INPUT);
    let text = p.recurring();
    assert_eq!(text, p.recurring());
    assert_eq!(text.matches("group=").count(), 1);
    assert!(text.contains("group=problem profile=Node stage=qa category=missed_requirement criterion=CA-01 reason=- attempts=3 tasks=2"));
    assert!(!text.contains(&old));
    for id in [a, b, c] {
        assert_eq!(text.matches(&id).count(), 1);
    }
}

#[test]
fn exact_terminal_code_and_role_link_both_references_once() {
    let p = Project::new();
    p.attempt(ID, 17, Some("timeout"));
    let note = INPUT
        .replace("PRIVATE_NOTE", "timeout")
        .replace("criterion=CA-01\n", "");
    let id = p.note(ID, &note);
    let result = p.recurring();
    assert_eq!(result.matches("group=").count(), 1);
    assert!(result.contains("group=problem profile=Node stage=qa category=missed_requirement criterion=- reason=timeout attempts=1 tasks=1"));
    assert!(result.contains(&format!(
        "report_sha256={} feedback_id={id} stop=timeout",
        digest(&p.report())
    )));
    let praise = INPUT
        .replace("PRIVATE_NOTE", "timeout")
        .replace("missed_requirement", "useful_result");
    let other = p.note(ID, &praise);
    let text = p.recurring();
    assert!(text.contains(&format!("feedback_id={id} stop=timeout")));
    assert!(text.contains(&format!("feedback_id={other} stop=-")));
    assert!(text.contains("group=positive"));
}

#[test]
fn ambiguous_connections_cannot_hide_or_duplicate_a_stop() {
    let p = Project::new();
    p.attempt(ID, 17, Some("invalid_response"));
    for raw in [
        INPUT.into(),
        INPUT.replace("PRIVATE_NOTE", "timeout"),
        INPUT.replace("PRIVATE_NOTE", "invalid_response"),
        INPUT
            .replace("PRIVATE_NOTE", "invalid_response")
            .replace("CA-01", "CA-02"),
        INPUT
            .replace("PRIVATE_NOTE", "invalid_response")
            .replace("role=qa", "role=reviewer"),
    ] {
        p.note(ID, &raw);
    }
    let text = p.recurring();
    assert_eq!(text.matches("group=problem").count(), 1);
    assert_eq!(text.matches("stop=invalid_response").count(), 1);
    assert_eq!(text.matches("group=unresolved").count(), 5);
    assert!(
        text.contains(
            "stage=qa category=stop criterion=- reason=invalid_response attempts=1 tasks=1"
        )
    );
}

#[test]
fn controls_are_excluded_but_specific_human_challenges_stay_visible() {
    let p = Project::new();
    p.attempt(ID, 17, Some("approval_refused"));
    p.attempt(B, 17, Some("scope_refused"));
    let dir = p.attempt(C, 22, None);
    fs::write(
        dir.join("report.txt"),
        format!(
            "profile=Node\nbase_sha256={}\nbase_satisfied=true\nstate=already_satisfied\n",
            "a".repeat(64)
        ),
    )
    .unwrap();
    fs::write(
        dir.join("stages-v1.tsv"),
        format!("v1\trun\t{C}\t-\nbegin\tbase\t-\t-\nend\tok\t0\nskip\tworkers\nskip\tcandidate\n"),
    )
    .unwrap();
    assert_eq!(p.recurring(), NONE);
    let a = p.note(ID, INPUT);
    let c = p.note(C, &INPUT.replace("role=qa\n", ""));
    let text = p.recurring();
    assert!(!text.contains("group=problem"));
    assert_eq!(text.matches("group=challenge").count(), 2);
    assert!(text.contains("stage=base"));
    for id in [a, c] {
        assert!(text.contains(&id));
    }
}

#[test]
fn same_role_alone_never_groups_distinct_observations() {
    let p = Project::new();
    p.attempt(ID, 17, None);
    let dir = p.attempt(B, 17, None);
    let report = dir.join("report.txt");
    fs::write(
        &report,
        fs::read_to_string(&report).unwrap().replace("Node", "Rust"),
    )
    .unwrap();
    p.note(B, INPUT);
    for raw in [
        INPUT.into(),
        INPUT.replace("CA-01", "CA-02"),
        INPUT.replace("role=qa", "role=reviewer"),
        INPUT.replace("missed_requirement", "unnecessary_step"),
        INPUT.replace("PRIVATE_NOTE", "PRIVATE_OTHER"),
        INPUT.replace("criterion=CA-01\n", ""),
        INPUT.replace("PRIVATE_NOTE", "timeout"),
        INPUT.replace("role=qa", "role=engineer"),
    ] {
        p.note(ID, &raw);
    }
    let text = p.recurring();
    assert_eq!(text.matches("group=problem").count(), 6);
    assert_eq!(text.matches("group=unresolved").count(), 3);
    assert_eq!(text.matches("attempts=1 tasks=1").count(), 9);
    assert!(text.contains("profile=Rust"));
}

#[test]
fn stale_incomplete_and_conflicting_stage_records_are_never_counted() {
    let p = Project::new();
    let dir = p.attempt(ID, 17, Some("timeout"));
    let id = p.note(ID, &INPUT.replace("PRIVATE_NOTE", "timeout"));
    let stages = dir.join("stages-v1.tsv");
    let original = fs::read_to_string(&stages).unwrap();
    for bad in [
        original.replace("timeout", "invalid_response"),
        original.replace("timeout", "PRIVATE"),
        original.replace("\tqa\t", "\treviewer\t"),
        original.replace("end\tfailed\t1\nstop\ttimeout\n", ""),
        original.replace("failed", "ok"),
        format!("{original}skip\tcandidate\n"),
        original.replace("stop\ttimeout\n", ""),
        format!("v1\trun\t{ID}\t-\n"),
        format!("v1\trun\t{ID}\t-\nbegin\tworker\tqa\tcodex\nend\tok\t1\n"),
    ] {
        fs::write(&stages, bad).unwrap();
        let text = p.recurring();
        assert!(text.contains("group=unresolved"));
        assert!(text.contains(&id));
        assert!(!text.contains("group=problem"));
    }
}

#[test]
fn stale_feedback_and_cross_project_links_are_excluded_without_writes() {
    let p = Project::new();
    let q = Project::new();
    p.attempt(ID, 17, None);
    q.attempt(ID, 17, None);
    let id = p.note(ID, INPUT);
    let other = q.note(ID, INPUT);
    assert_ne!(id, other);
    for binary in ["codex", "gh", "claude", "git", "curl"] {
        let path = p.0.join(binary);
        fs::write(&path, "#!/bin/sh\n: > called\nexit 1\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let plan = p.0.join(".factory").join(B);
    fs::create_dir(&plan).unwrap();
    symlink(q.dir(), p.0.join(".factory").join(C)).unwrap();
    let log = fs::read_to_string(p.log()).unwrap();
    fs::write(p.log(), format!("{log}{log}")).unwrap();
    let original = fs::read(p.log()).unwrap();
    let text = p.recurring();
    assert_eq!(text.matches(&id).count(), 1);
    assert!(!text.contains(&other));
    assert!(!text.contains(B));
    assert_eq!(original, fs::read(p.log()).unwrap());
    assert!(!p.0.join("called").exists());
    fs::write(p.log(), log.replace("PRIVATE_NOTE", "PRIVATE_OTHER")).unwrap();
    assert_eq!(p.recurring().trim(), format!("unresolved run={ID}"));
    fs::copy(q.log(), p.log()).unwrap();
    assert_eq!(p.recurring().trim(), format!("unresolved run={ID}"));
    fs::remove_file(p.log()).unwrap();
    symlink(q.log(), p.log()).unwrap();
    assert_eq!(p.recurring().trim(), format!("unresolved run={ID}"));
}

#[test]
fn check_failures_use_the_actual_stage_and_unknown_causes_stay_unresolved() {
    let p = Project::new();
    let a = p.attempt(ID, 12, Some("checks_failed"));
    let report = fs::read_to_string(a.join("report.txt")).unwrap();
    fs::write(
        a.join("report.txt"),
        report.replace("stop_stage=qa", "stop_stage=candidate"),
    )
    .unwrap();
    fs::write(
        a.join("stages-v1.tsv"),
        format!("v1\trun\t{ID}\t-\nbegin\tcandidate\t-\t-\nend\tfailed\t2\nstop\tchecks_failed\n"),
    )
    .unwrap();
    p.attempt(B, 5, Some("unknown"));
    let note = p.note(B, INPUT);
    let text = p.recurring();
    assert!(text.contains(
        "stage=candidate category=stop criterion=- reason=checks_failed attempts=1 tasks=1"
    ));
    assert_eq!(text.matches("group=problem").count(), 1);
    assert!(text.contains("group=unresolved"));
    assert!(text.contains(&note));
}

#[test]
fn success_requires_a_complete_and_consistent_stage_trace() {
    let p = Project::new();
    let dir = p.attempt(ID, 17, None);
    p.note(ID, INPUT);
    let stages = dir.join("stages-v1.tsv");
    let original = fs::read_to_string(&stages).unwrap();
    for bad in [
        original.replace("end\tok\t4\n", ""),
        original.replace("end\tok\t4", "end\tfailed\t4"),
    ] {
        fs::write(&stages, bad).unwrap();
        let text = p.recurring();
        assert!(text.contains("group=unresolved"));
        assert!(!text.contains("group=problem"));
    }
}

#[test]
fn a_stop_without_notes_can_recur_across_attempts_and_tasks() {
    let p = Project::new();
    p.attempt(ID, 1, Some("timeout"));
    p.attempt(B, 1, Some("timeout"));
    p.attempt(C, 2, Some("timeout"));
    let text = p.recurring();
    assert!(text.contains("category=stop criterion=- reason=timeout attempts=3 tasks=2"));
    assert_eq!(text.matches("feedback_id=- stop=timeout").count(), 3);
}

#[test]
fn repeated_ids_and_distinct_live_references_never_duplicate_an_attempt() {
    let p = Project::new();
    p.attempt(ID, 1, None);
    let first = p.note(ID, INPUT);
    let wrong = p.note(ID, &INPUT.replace("CA-01", "CA-03"));
    let next = p.note(ID, &format!("{INPUT}supersedes={wrong}\n"));
    let text = p.recurring();
    assert_eq!(text.matches("group=problem").count(), 1);
    assert!(text.contains("attempts=1 tasks=1"));
    assert!(!text.contains(&wrong));
    for id in [first, next] {
        assert!(text.contains(&id));
    }
}

#[test]
fn requires_an_explicit_project_and_respects_the_local_root() {
    let p = Project::new();
    for args in [
        ["feedback", "--wrong", ".", "--recurring"],
        ["feedback", "--wrong", ".", "--improve"],
        ["feedback", "--project", ".", "--wrong"],
    ] {
        refused(
            Command::new(env!("CARGO_BIN_EXE_factory"))
                .current_dir(&p.0)
                .args(args),
            2,
        );
    }
    symlink(&p.0, p.0.join("linked-project")).unwrap();
    refused(
        Command::new(env!("CARGO_BIN_EXE_factory"))
            .current_dir(&p.0)
            .args(["feedback", "--project", "linked-project", "--recurring"]),
        1,
    );
}

#[test]
fn follow_up_missing_or_simulated_evidence_is_inconclusive_and_private() {
    let p = Project::new();
    let before = fs::read(p.report()).unwrap();
    let plan = p.0.join(".factory/revision.tsv");
    let pairs = p.0.join("pairs.tsv");
    for fixture in [
        "",
        "origin=simulated\ncurrent=PRIVATE\nproposed=PRIVATE_NEW\n",
    ] {
        if !fixture.is_empty() {
            for (file, data) in [(&plan, fixture), (&pairs, "PRIVATE_PAIRS\n")] {
                fs::write(file, data).unwrap();
                fs::set_permissions(file, fs::Permissions::from_mode(0o600)).unwrap();
            }
        }
        let result = Command::new(env!("CARGO_BIN_EXE_factory"))
            .env_clear()
            .env("PATH", &p.0)
            .envs(std::env::vars_os().filter(|(k, _)| k == "LLVM_PROFILE_FILE"))
            .args(["feedback", "--project"])
            .arg(&p.0)
            .arg("--follow-up")
            .arg(&plan)
            .arg("--pairs")
            .arg(&pairs)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(1));
        assert_eq!(
            String::from_utf8(result.stdout).unwrap(),
            "follow_up=inconclusive\nreason=revision\n"
        );
        assert!(result.stderr.is_empty());
    }
    assert_eq!(fs::read(p.report()).unwrap(), before);
}

#[test]
fn board_keeps_ranked_proposals_project_wide_and_marks_pending_evidence() {
    let p = Project::new();
    for (run, issue) in [(ID, 1), (B, 2), (C, 3)] {
        p.attempt(run, issue, None);
        p.note(
            run,
            &INPUT
                .replace("role=qa", "role=reviewer")
                .replace("CA-01", "CA-02"),
        );
        if run != C {
            p.note(run, INPUT);
        }
    }
    let proposals = p.improve();
    assert!(proposals.contains("priority=1 action=manual_review"));
    assert!(proposals.contains("priority=2 action=qa_guidance"));
    let html = p.board(&["--lang", "en"]);
    assert!(html.contains("Factory progress"));
    assert!(html.contains("Improvement proposals"));
    history::evolution(&html, &[("proposals", 2), ("pending", 0)]);
    let (manual, qa) = html.split_once(r#"data-action="qa_guidance""#).unwrap();
    assert!(manual.contains("Manual review"));
    assert!(qa.contains("QA guidance"));
    assert!(
        manual
            .split_once(r#"data-action="manual_review""#)
            .unwrap()
            .1
            .contains("CA-02")
    );
    assert!(qa.contains("CA-01"));
    assert!(qa.contains("Write a test that fails when the required behavior is missing and passes when it is present."));

    let single = p.board(&["--run", ID]);
    assert!(!single.contains("data-action="));
    assert!(!single.contains("CA-02"));

    p.note(C, &INPUT.replace("role=qa\n", ""));
    assert!(
        p.summary("--improve", 1)
            .contains(&format!("unresolved run={C}"))
    );
    let html = p.board(&[]);
    history::evolution(&html, &[("proposals", 2), ("pending", 1)]);
    assert!(html.contains("Propostas · dados parciais"));
    assert!(html.contains("Histórico de propostas incompleto"));
    assert!(html.contains("Orientação de QA") && html.contains("Revisão manual"));
}
