use super::*;
fn repeated() -> Finding {
    Finding::Repeat("evidence".into())
}
fn clean() -> Finding {
    Finding::Clean("verified".into())
}
#[test]
fn observed_proportions_are_stable_across_rereads_and_missing_is_separate() {
    for _ in 0..2 {
        let mut r = Report::default();
        for f in [clean(), repeated(), repeated(), clean()] {
            r.before.add(&f);
        }
        for f in [clean(), clean(), repeated(), clean()] {
            r.after.add(&f);
        }
        assert_eq!(
            r.before.summary("baseline", "v1"),
            "side=baseline guidance_sha256=v1 eligible=4 affected=2 missing=0 checked=4 observed=2/4"
        );
        assert_eq!(
            r.after.summary("later", "v2"),
            "side=later guidance_sha256=v2 eligible=4 affected=1 missing=0 checked=4 observed=1/4"
        );
        assert_eq!(r.status(), "observed");
        r.after.add(&Finding::Missing);
        assert!(
            r.after
                .summary("later", "v2")
                .ends_with("eligible=5 affected=1 missing=1 checked=4 observed=1/4")
        );
        assert_eq!(r.status(), "inconclusive");
    }
}
#[test]
fn retries_cannot_count_a_run_or_qa_call_twice() {
    let mut r = Report::default();
    assert_eq!(r.status(), "inconclusive");
    assert!(
        r.after
            .summary("later", "note")
            .ends_with("observed=inconclusive")
    );
    r.unique(["1", "2", "3", "4"]).unwrap();
    assert!(r.unique(["1", "2", "3", "4"]).is_err());
    assert!(r.unique(["4", "5", "6", "7"]).is_err());
    assert!(r.unique(["8", "8", "9", "10"]).is_err());
    r.unique(["5", "6", "7", "8"]).unwrap();
    r.before.add(&Finding::Missing);
    r.after.add(&clean());
    assert_eq!(r.status(), "inconclusive");
    r.before.missing = 0;
    r.excluded = 1;
    assert_eq!(r.status(), "inconclusive");
}

#[test]
fn a_positive_note_cannot_clear_a_failed_or_declined_run() {
    let mut c = ResultCheck {
        state: "review_required",
        checks: "passed",
        quality: "unsupported",
        human: "pending",
        metrics: None,
    };
    assert!(verified(&c));
    c.checks = "failed";
    assert!(!verified(&c));
    c.checks = "passed";
    c.human = "decline";
    assert!(!verified(&c));
    c.human = "approve";
    c.quality = "failed";
    assert!(!verified(&c));
    c.quality = "passed";
    assert!(verified(&c));
}

use crate::bootstrap::{
    process::Temp,
    team::{feedback, project},
};
use std::{fs, os::unix::fs::PermissionsExt};

fn hash(text: &str) -> String {
    project::sha256(text.as_bytes()).unwrap()
}
fn write(dir: &Path, name: &str, text: &str) -> String {
    let p = dir.join(name);
    fs::write(&p, text).unwrap();
    fs::set_permissions(p, fs::Permissions::from_mode(0o600)).unwrap();
    hash(text)
}

fn note(root: &Path, run: &str, report: &str, category: &str, observed: &str) -> String {
    let (dir, scope, _) = feedback::select(root, run, &hash(report)).unwrap();
    let data = format!(
        "category={category}\nexpected=Deadline\nobserved={observed}\nrole=qa\ncriterion=CA-01\n"
    );
    feedback::simulated_feedback(&dir, &scope, &data)
}

pub(super) fn original(root: &Path) -> Change {
    let run = "factory.Original01";
    let dir = root.join(".factory").join(run);
    fs::create_dir_all(&dir).unwrap();
    let report = format!(
        "profile=Rust\nbase_sha256={}\nstate=failed\n",
        "a".repeat(64)
    );
    let sha = write(&dir, "report.txt", &report);
    let id = note(root, run, &report, "missed_requirement", "Late");
    let plan = format!(
        "current=Check.\nproposed=Check edges.\ntarget=qa-deadline\t{run}\t{sha}\t{id}\tqualified\n"
    );
    let mut c = Change::from_plan(root, &plan).unwrap();
    assert_eq!(c.target, "qa-deadline");
    assert!(Change::from_plan(root, &plan.replace("qa-deadline", "unknown-case")).is_err());
    assert!(
        c.link
            .contains(&format!("original_feedback={id} case=qa-deadline@1"))
    );
    // Use the short simulated plan from the shared test-only approval fixture.
    c.revision = hash("current=Check.\nproposed=Check edges.\n");
    c
}

fn save(root: &Path, stage: &str, id: &str, plan: &str, note: &str, output: &str) -> String {
    let key = hash(id);
    let dir = root
        .join(".factory")
        .join(if stage == "qa" { plan } else { id });
    fs::create_dir_all(&dir).unwrap();
    let h = "a".repeat(64);
    let header = format!("v1\t{stage}\t{id}\t{plan}\n");
    let mut record = format!(
        "format=1\nselection_sha256={key}\nstage={stage}\nprofile=Rust\ncontext_sha256={h}\nchecks_sha256={h}\nenvironment_sha256={h}\nmax_calls=2\n"
    );
    let mut stages = header.clone();
    let mut usage = header.clone();
    let (name, file) = if stage == "qa" {
        let role = "qa\tqa-01\tclaude\tAnthropic\tclaude-sonnet-4-6";
        record += &format!(
            "assignment={role}\t{h}\t{note}\ntrace={header}dispatch={role}\nclient_status=returned\nreported_model=claude-sonnet-4-6\nmodel_verification=verified\n"
        );
        stages += "begin\tworker\tqa\tclaude\nend\tok\t37\n";
        usage += "worker\tqa\tclaude\tAnthropic\tclaude-sonnet-4-6\t5\t3\t0\t-\t0.100001\tUSD\n";
        (format!("qa-{id}.tsv"), "review.txt")
    } else {
        let eng = "engineer\tdev\tcodex\tOpenAI\t-";
        let rev = "reviewer\tjudge\tclaude\tAnthropic\t-";
        record += &format!(
            "assignment={eng}\t{h}\t{h}\nassignment={rev}\t{h}\t{h}\ntrace={header}dispatch={eng}\nclient_status=returned\ndispatch={rev}\nclient_status=returned\n"
        );
        stages += "begin\tbase\t-\t-\nend\tok\t10\nbegin\tworker\tengineer\tcodex\nend\tok\t20\nbegin\tcandidate\t-\t-\nend\tok\t40\nbegin\tworker\treviewer\tclaude\nend\tok\t20\n";
        usage += "worker\tengineer\tcodex\tOpenAI\t-\t5\t3\t0\t-\t0.100001\tUSD\nworker\treviewer\tclaude\tAnthropic\t-\t5\t3\t0\t-\t0.100001\tUSD\n";
        ("stages-v1.tsv".into(), "report.txt")
    };
    let stages = write(&dir, &name, &stages);
    let usage = write(&dir, &format!("usage-{id}.tsv"), &usage);
    let output = write(&dir, file, output);
    record += &format!(
        "stages_sha256={stages}\nusage_sha256={usage}\noutput_sha256={output}\nstate=complete\n"
    );
    write(
        &root.join(".factory"),
        &format!("selection-{key}.tsv"),
        &record,
    );
    key
}

pub(super) fn simulated(root: &Path, n: usize, later: bool, finding: &str) -> String {
    let h = "a".repeat(64);
    let plan = format!("factory.P{n:09}");
    let qa = format!("factory.Q{n:09}");
    let run = format!("factory.R{n:09}");
    let plan_hash = hash(&plan_text());
    let test = hash("PRIVATE TEST");
    let review = format!("plan_sha256={plan_hash}\nacceptance_sha256={test}\n");
    let key = save(
        root,
        "qa",
        &qa,
        &plan,
        &hash(if later { "Check edges." } else { "Check." }),
        &review,
    );
    let report = format!(
        "profile=Rust\nissue=17\nrepository=PRIVATE/project\nbranch=main\nrevision={}\ngoal_sha256={h}\nfile=src/doctor/tools.rs\nplan_sha256={plan_hash}\nreview_sha256={}\nbase_sha256={h}\nacceptance_sha256={test}\nengineer=dev codex OpenAI\nreviewer=judge claude Anthropic\nbase_passed=5\nbase_satisfied=false\ndispatch=engineer\ncandidate_passed=5\ncandidate_satisfied=true\nquality_base_sha256={h}\nquality_candidate_sha256={h}\nquality_test_sha256={test}\nquality_functions=1\nquality_coverage=100\nquality_crap_max=2\nquality_duplicates=0\nquality_executed=1\nquality_killed=1\nquality_survived=0\nquality_uncovered=0\nquality=passed\ndispatch=reviewer\nreview=approved\ncandidate_sha256={h}\npatch_sha256={h}\nstate=review_required\n",
        "b".repeat(40),
        hash(&review)
    );
    let result = save(root, "run", &run, &plan, &h, &report);
    match finding {
        "repeat" => {
            note(root, &run, &report, "missed_requirement", "Late");
        }
        "clean" => {
            note(root, &run, &report, "useful_result", "Deadline");
        }
        "other" => {
            note(root, &run, &report, "useful_result", "Something else");
        }
        _ => {}
    }
    format!("{key}\t{result}")
}

#[test]
fn simulated_records_reconcile_real_reader_and_never_grant_a_cli_approval() {
    let dir = Temp::new().unwrap();
    let root = &dir.path;
    let c = original(root);
    let mut pairs = Vec::new();
    for i in 0..4 {
        let a = simulated(root, i, false, if i < 2 { "repeat" } else { "clean" });
        let b = simulated(root, i + 4, true, if i == 0 { "repeat" } else { "clean" });
        pairs.push(format!("{a}\t{b}"));
    }
    let missing = format!(
        "{}\t{}",
        simulated(root, 8, false, "other"),
        simulated(root, 9, true, "none")
    );
    assert!(Report::default().pair(root, &c, &pairs[0]).is_err());
    let keys = pairs
        .iter()
        .chain([&missing])
        .map(|s| s.split('\t').nth(2).unwrap())
        .collect::<Vec<_>>();
    guidance::simulated_uses(root, &keys);
    let log = root.join(".factory/guidance-qa-deadline.tsv");
    let before = fs::read(&log).unwrap();
    assert!(!observe(root, &c, "bad"));
    assert!(observe(root, &c, &pairs.join("\n")));
    for _ in 0..2 {
        let mut r = Report::default();
        for row in &pairs {
            r.pair(root, &c, row).unwrap();
        }
        assert!(r.show(&c));
        assert_eq!(
            (
                r.before.affected,
                r.before.eligible,
                r.after.affected,
                r.after.eligible
            ),
            (2, 4, 1, 4)
        );
        assert!(r.pair(root, &c, &pairs[1]).is_err());
        r.pair(root, &c, &missing).unwrap();
        assert_eq!((r.before.missing, r.after.missing), (1, 1));
        assert!(!r.show(&c));
    }
    assert_eq!(before, fs::read(&log).unwrap());
    assert!(Report::default().pair(root, &c, "bad").is_err());
    let mut first = pairs[0].split('\t').collect::<Vec<_>>();
    first[1] = pairs[1].split('\t').nth(1).unwrap();
    assert!(Report::default().pair(root, &c, &first.join("\t")).is_err());
    let mut different = c;
    different.revision = hash("another");
    assert!(Report::default().pair(root, &different, &pairs[0]).is_err());
}

#[test]
fn the_usage_must_identify_the_same_task_revision_and_both_notes() {
    let dir = Temp::new().unwrap();
    let c = original(&dir.path);
    let mut usage = Usage {
        target: c.target,
        approval_sha256: hash("proof"),
        revision_sha256: c.revision.clone(),
        current_sha256: c.original.clone(),
        guidance_sha256: c.proposed.clone(),
    };
    assert!(c.matches(&usage));
    usage.target = "qa-order";
    assert!(!c.matches(&usage));
    usage.target = c.target;
    usage.current_sha256.clear();
    assert!(!c.matches(&usage));
    usage.current_sha256 = c.original.clone();
    usage.guidance_sha256.clear();
    assert!(!c.matches(&usage));
    usage.guidance_sha256 = c.proposed.clone();
    usage.revision_sha256.clear();
    assert!(!c.matches(&usage));
}

#[test]
fn headers_require_a_common_plan_and_verified_qa_model() {
    let headers = |a: &str, b: &str, model: &str| {
        [
            format!("trace=v1\tqa\tid\t{a}\nmodel_verification={model}\n"),
            format!("trace=v1\trun\trun\t{b}\n"),
        ]
    };
    assert!(verify_headers(&headers("a", "a", "verified")).is_ok());
    for inputs in [
        headers("a", "b", "verified"),
        headers("-", "-", "verified"),
        headers("a", "a", "unverified"),
    ] {
        assert!(verify_headers(&inputs).is_err());
    }
}

fn paired(root: &Path, later: &[&str]) -> Vec<String> {
    let rows = later
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let a = simulated(root, i, false, if i < 2 { "repeat" } else { "clean" });
            let b = simulated(root, i + 4, true, f);
            format!("{a}\t{b}")
        })
        .collect::<Vec<_>>();
    let keys = rows
        .iter()
        .map(|r| r.split('\t').nth(2).unwrap())
        .collect::<Vec<_>>();
    guidance::simulated_uses(root, &keys);
    rows
}

fn dashboard(root: &Path, rows: &[String]) -> String {
    let c = original(root);
    let events = Comparison::collect(root, c, &rows.join("\n"));
    let unavailable = events.html(
        &BTreeMap::new(),
        |_, _| false,
        |_, _| "Missed requirement",
        |_, en| en,
    );
    assert!(unavailable.contains("Inconclusive") && !unavailable.contains("data-pair"));
    let ids = (0..8)
        .map(|i| format!("factory.R{i:09}"))
        .collect::<Vec<_>>();
    let issues = ids.iter().map(|id| (id.as_str(), Some(17))).collect();
    events.html(
        &issues,
        |_, _| true,
        |_, _| "Missed requirement",
        |_, en| en,
    )
}

#[test]
fn follow_up_dashboard_only_reports_checked_occurrences_and_exposes_no_instructions() {
    let temp = Temp::new().unwrap();
    let root = &temp.path;
    let rows = paired(root, &["repeat", "clean", "clean", "clean"]);
    let html = dashboard(root, &rows);
    assert_eq!(html, dashboard(root, &rows));
    for label in [
        "qa-deadline@1",
        "CA-01",
        "Missed requirement",
        "Before · 2/4",
        "Revised · 1/4",
        "Affected 1",
        "Checked 4",
        "Eligible 4",
        "Missing 0",
        "Confirmed uses 4",
        "Recurrences require review.",
        "Fewer recurrences · -1",
        "Quality · Passed",
        "coverage 100%",
        "CRAP 2",
        "127 ms",
        "0.300003 USD",
    ] {
        assert!(html.contains(label), "{label}");
    }
    assert!(html.contains(&hash("Check.")[..12]));
    assert!(html.contains(&hash("Check edges.")[..12]));
    assert_eq!(html.matches("data-pair").count(), 4);
    for i in 0..8 {
        for target in [
            format!("stage-factory.Q{i:09}-qa"),
            format!("attempt-factory.R{i:09}"),
        ] {
            assert_eq!(
                html.matches(&format!(r#"aria-controls="{target}""#))
                    .count(),
                1
            );
        }
    }
    for private in [
        "PRIVATE",
        "Check edges.",
        "Check.",
        "Deadline",
        "Late",
        "feedback_id=",
        "approval_sha256=",
        ".factory/",
        "original_feedback=",
    ] {
        assert!(!html.contains(private), "{private}");
    }
    let log = root.join(".factory/guidance-qa-deadline.tsv");
    let history = fs::read_to_string(&log).unwrap();
    assert!(history.contains("\twithdraw\t"));
    let mut duplicate = rows.clone();
    duplicate.push(rows[1].clone());
    let partial = dashboard(root, &duplicate);
    assert!(partial.contains("Inconclusive") && partial.contains("Excluded pairs 1"));
    assert!(partial.contains("Revised · 1/4") && !partial.contains("Fewer recurrences"));
    assert_eq!(partial.matches("data-pair").count(), 4);
    fs::remove_file(root.join(".factory/factory.R000000005/feedback.tsv")).unwrap();
    let missing = dashboard(root, &rows);
    assert!(missing.contains("Inconclusive") && missing.contains("Revised · 1/3"));
    assert!(missing.contains("Missing 1") && missing.contains("Missing check"));
    assert!(!missing.contains("Fewer recurrences"));
    assert_eq!(fs::read_to_string(log).unwrap(), history);
}

#[test]
fn follow_up_dashboard_distinguishes_unchanged_worse_and_empty_evidence() {
    for (findings, label) in [
        (
            ["repeat", "repeat", "clean", "clean"],
            "Unchanged rate · +0",
        ),
        (
            ["repeat", "repeat", "repeat", "clean"],
            "More recurrences · +1",
        ),
    ] {
        let temp = Temp::new().unwrap();
        let root = &temp.path;
        let pairs = paired(root, &findings);
        let html = dashboard(root, &pairs);
        assert!(html.contains(label));
        let empty = dashboard(root, &[]);
        assert!(empty.contains("Inconclusive") && empty.contains("Before · —"));
        let wrong = dashboard(
            root,
            &[pairs[0].replace(
                pairs[0].split('\t').next().unwrap(),
                pairs[1].split('\t').nth(2).unwrap(),
            )],
        );
        assert!(wrong.contains("Excluded pairs 1") && !wrong.contains("data-pair"));
    }
}

#[test]
fn follow_up_rejects_simulated_and_foreign_revisions_before_reading_pairs() {
    let temp = Temp::new().unwrap();
    let root = &temp.path;
    let c = original(root);
    let run = root.join(".factory/factory.Original01");
    let log = fs::read_to_string(run.join("feedback.tsv")).unwrap();
    let id = log[3..].split('\t').next().unwrap();
    let sha = hash(&fs::read_to_string(run.join("report.txt")).unwrap());
    let mut revision = Revision {
        text: format!(
            "current=Check.\nproposed=Check edges.\ntarget=qa-deadline\tfactory.Original01\t{sha}\t{id}\tqualified\n"
        ),
        target: c.target,
        reserved: "qa-order",
        project: hash(root.canonicalize().unwrap().to_str().unwrap()),
        origin: "live".into(),
    };
    assert!(Change::from_plan(root, &revision.text).is_ok());
    revision.origin = "simulated".into();
    assert!(Change::verified(root, revision).is_err());
    let another = Temp::new().unwrap();
    let mismatched = Revision {
        text: format!(
            "current=Check.\nproposed=Check edges.\ntarget=qa-deadline\tfactory.Original01\t{sha}\t{id}\tqualified\n"
        ),
        target: c.target,
        reserved: "qa-order",
        project: hash(another.path.canonicalize().unwrap().to_str().unwrap()),
        origin: "live".into(),
    };
    assert!(Change::verified(root, mismatched).is_err());
}

#[test]
fn follow_up_busy_guidance_and_feedback_are_inconclusive_without_delaying_a_writer() {
    use std::{sync::mpsc::channel, time::Duration};
    let temp = Temp::new().unwrap();
    let root = &temp.path;
    let rows = paired(root, &["repeat"]);
    let key = rows[0].split('\t').nth(2).unwrap();
    let record = selection::record(root, key).unwrap();
    assert!(guidance::usage(root, key, &format!("{record}\n")).is_err());
    assert!(!root.join(".factory/guidance-qa-order.tsv").exists());
    for name in [
        "guidance-qa-deadline.tsv",
        "factory.R000000004/feedback.tsv",
    ] {
        let c = original(root);
        let lock = fs::File::open(root.join(".factory").join(name)).unwrap();
        lock.lock().unwrap();
        let (tx, rx) = channel();
        std::thread::scope(|s| {
            let row = &rows[0];
            s.spawn(move || {
                let excluded = Report::default().pair(root, &c, row).is_err();
                let _ = tx.send(excluded);
            });
            let result = rx.recv_timeout(Duration::from_secs(3));
            lock.unlock().unwrap();
            assert_eq!(result, Ok(true));
        });
        assert!(
            Report::default()
                .pair(root, &original(root), &rows[0])
                .is_ok()
        );
    }
}

fn plan_text() -> String {
    let sha = "a".repeat(64);
    format!(
        "profile=Rust\nissue=17\nrepository=PRIVATE/project\nbranch=main\nrevision={}\ngoal_sha256={sha}\nbase_sha256={sha}\ncriterion=PRIVATE\nfile=src/doctor/tools.rs\n",
        "b".repeat(40)
    )
}

fn timed(root: &Path, n: usize) {
    let plan = format!("factory.P{n:09}");
    let qa = format!("factory.Q{n:09}");
    let run = format!("factory.R{n:09}");
    let local = root.join(".factory");
    let dir = local.join(&plan);
    let digest = write(&dir, "plan.txt", &plan_text());
    write(&dir, "acceptance.rs", "PRIVATE TEST");
    write(
        &dir,
        "stages-v1.tsv",
        &format!(
            "v1\tplan\t{plan}\t{plan}\nbegin\tworker\tproduct\tcodex\nend\tok\t0\nbegin\tworker\tarchitect\tcodex\nend\tok\t8\n"
        ),
    );
    let project = hash(root.canonicalize().unwrap().to_str().unwrap());
    let task = hash("private/project#17");
    let mut seq = 20 * n;
    let mut events = |folder: &Path, phase: &str, id: &str, labels: &[&str]| {
        let mut data = format!("v1\t{project}\t{task}\t{phase}\t{id}\t{plan}\n");
        for label in std::iter::once("start\t-").chain(labels.iter().copied()) {
            seq += 1;
            data += &format!("{seq}\t0\t{label}\n");
        }
        write(folder, &format!("history-{id}.tsv"), &data);
    };
    events(
        &dir,
        "plan",
        &plan,
        &[
            "begin\tproduct",
            "end\tproduct",
            "begin\tarchitect",
            "end\tarchitect",
            &format!("output\t{digest}"),
        ],
    );
    let review = hash(&fs::read_to_string(dir.join("review.txt")).unwrap());
    events(
        &dir,
        "qa",
        &qa,
        &["begin\tqa", "end\tqa", &format!("output\t{review}")],
    );
    events(
        &local.join(&run),
        "run",
        &run,
        &[
            "begin\tbase",
            "end\tbase",
            "begin\tengineer",
            "end\tengineer",
            "begin\tcandidate",
            "end\tcandidate",
            "begin\treviewer",
            "end\treviewer",
        ],
    );
}

#[test]
fn follow_up_dashboard_preserves_pair_numbers_and_links_only_the_verified_qa_stage() {
    use crate::bootstrap::team::board::{metrics, report, view};
    fn follow_up(html: &str) -> &str {
        let (_, section) = html.split_once("<section data-follow-up=").unwrap();
        section.split_once("</section>").unwrap().0
    }

    let temp = Temp::new().unwrap();
    let root = &temp.path;
    let pair = paired(root, &["clean"]);
    timed(root, 0);
    timed(root, 4);
    let page = || {
        let comparison = Comparison::collect(root, original(root), &format!("bad\n{}", pair[0]));
        let mut metrics = metrics::Summary::default();
        let mut board = report::tasks(root, None, &mut metrics);
        board.comparison = Some(comparison);
        view::render(board, true, false, metrics)
    };
    let html = page();
    let panel = follow_up(&html);
    for id in ["factory.Q000000000", "factory.Q000000004"] {
        assert!(
            panel.contains(&format!("aria-controls=\"stage-{id}-qa\"")),
            "{panel:.700}"
        );
        assert_eq!(html.matches(&format!("id=\"stage-{id}-qa\"")).count(), 1);
    }
    assert!(panel.contains("Pair 2</summary>") && !panel.contains("Pair 1</summary>"));
    assert!(!panel.contains("Recurrences require review."));
    fs::remove_file(root.join(".factory/factory.P000000004/history-factory.Q000000004.tsv"))
        .unwrap();
    let html = page();
    let panel = follow_up(&html);
    assert!(!panel.contains("aria-controls=\"stage-factory.Q000000004-qa\""));
    assert!(
        panel.contains("Stage unverified")
            && panel.contains("aria-controls=\"stage-factory.Q000000000-qa\"")
    );
}
