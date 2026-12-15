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

fn original(root: &Path) -> Change {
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

fn simulated(root: &Path, n: usize, later: bool, finding: &str) -> String {
    let h = "a".repeat(64);
    let plan = format!("factory.P{n:09}");
    let qa = format!("factory.Q{n:09}");
    let run = format!("factory.R{n:09}");
    let review = format!("plan_sha256={h}\nacceptance_sha256={h}\n");
    let key = save(
        root,
        "qa",
        &qa,
        &plan,
        &hash(if later { "Check edges." } else { "Check." }),
        &review,
    );
    let report = format!(
        "profile=Rust\nissue=17\nrepository=PRIVATE/project\nbranch=main\nrevision={}\ngoal_sha256={h}\nfile=src/doctor/tools.rs\nplan_sha256={h}\nreview_sha256={}\nbase_sha256={h}\nacceptance_sha256={h}\nengineer=dev codex OpenAI\nreviewer=judge claude Anthropic\nbase_passed=5\nbase_satisfied=false\ndispatch=engineer\ncandidate_passed=5\ncandidate_satisfied=true\nquality_base_sha256={h}\nquality_candidate_sha256={h}\nquality_test_sha256={h}\nquality_functions=1\nquality_coverage=100\nquality_crap_max=2\nquality_duplicates=0\nquality_executed=1\nquality_killed=1\nquality_survived=0\nquality_uncovered=0\nquality=passed\ndispatch=reviewer\nreview=approved\ncandidate_sha256={h}\npatch_sha256={h}\nstate=review_required\n",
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
