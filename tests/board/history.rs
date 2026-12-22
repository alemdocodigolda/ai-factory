use super::metrics::{PLAN, QA, SECOND, write};
use super::*;

#[test]
fn legacy_runs_stay_separate_without_an_invented_date() {
    let p = Project::new();
    for id in [ID, SECOND] {
        write(&p, id, "report.txt", "profile=Rust\nstate=failed\n");
    }
    let html = p.render(&["--lang", "en"], 0);
    assert_eq!(html.matches("data-attempts=\"1\"").count(), 2);
    assert_eq!(html.matches("Date unavailable").count(), 2);
    assert!(!html.contains("data-history="));
    assert!(html.contains("Incomplete history"));
    assert!(!html.contains("Attempt · UTC start"));
}

const RETRY: &str = "factory.TestRun002";
const CLOCK: u64 = 1_709_164_800_123; // 2024-02-29 00:00:00.123 UTC

struct Fixture {
    p: Project,
    project: String,
    task: String,
    review: String,
}

impl Fixture {
    fn events(&self, phase: &str, id: &str, first: u64, labels: &[&str]) -> PathBuf {
        let dir = if phase == "qa" { PLAN } else { id };
        let mut data = format!(
            "v1\t{}\t{}\t{phase}\t{id}\t{PLAN}\n",
            self.project, self.task
        );
        for (i, label) in std::iter::once("start\t-")
            .chain(labels.iter().copied())
            .enumerate()
        {
            data += &format!("{}\t{CLOCK}\t{label}\n", first + i as u64);
        }
        write(&self.p, dir, &format!("history-{id}.tsv"), &data)
    }

    fn qa(&self, id: &str, seq: u64) -> PathBuf {
        write(
            &self.p,
            PLAN,
            &format!("qa-{id}.tsv"),
            &format!("v1\tqa\t{id}\t{PLAN}\nbegin\tworker\tqa\tcodex\nend\tok\t7\n"),
        );
        self.events(
            "qa",
            id,
            seq,
            &["begin\tqa", "end\tqa", &format!("output\t{}", self.review)],
        )
    }

    fn new() -> Self {
        let p = Project::new();
        let dir = p.0.join(".factory").join(PLAN);
        fs::create_dir(&dir).unwrap();
        let project = efficiency::write(
            &p.0.join("key"),
            p.0.canonicalize().unwrap().to_str().unwrap(),
        );
        let task = efficiency::write(&p.0.join("key"), "private_marker/tool#42");
        let body = format!(
            "profile=Rust\nrepository=PRIVATE_MARKER/tool\nissue=42\nbranch=main\nrevision={}\ngoal_sha256={}\nbase_sha256={}\n",
            "a".repeat(40),
            "b".repeat(64),
            "c".repeat(64)
        );
        let plan = efficiency::write(
            &dir.join("plan.txt"),
            &format!("{body}criterion=PRIVATE_MARKER\nfile=src/main.rs\n"),
        );
        let test = efficiency::write(&dir.join("acceptance.rs"), "PRIVATE_MARKER");
        let manifest = format!("plan_sha256={plan}\nacceptance_sha256={test}\n");
        let review = efficiency::write(&dir.join("review.txt"), &manifest);
        let f = Self {
            p,
            project,
            task,
            review,
        };
        write(
            &f.p,
            PLAN,
            "stages-v1.tsv",
            &format!(
                "v1\tplan\t{PLAN}\t{PLAN}\nbegin\tworker\tproduct\tcodex\nend\tok\t0\nbegin\tworker\tarchitect\tcodex\nend\tok\t8\n"
            ),
        );
        f.events(
            "plan",
            PLAN,
            1,
            &[
                "begin\tproduct",
                "end\tproduct",
                "begin\tarchitect",
                "end\tarchitect",
                &format!("output\t{plan}"),
            ],
        );
        write(
            &f.p,
            PLAN,
            &format!("qa-{QA}.tsv"),
            &format!(
                "v1\tqa\t{QA}\t{PLAN}\nbegin\tworker\tqa\tcodex\nend\tfailed\t9\nstop\ttimeout\n"
            ),
        );
        f.events("qa", QA, 7, &["begin\tqa", "end\tqa"]);
        f.qa(RETRY, 11);
        for id in [ID, SECOND] {
            write(
                &f.p,
                id,
                "report.txt",
                &format!(
                    "{body}file=src/main.rs\n{manifest}review_sha256={}\nbase_passed=4\nbase_satisfied=true\nstate=already_satisfied\n",
                    f.review
                ),
            );
            write(
                &f.p,
                id,
                "stages-v1.tsv",
                &format!(
                    "v1\trun\t{id}\t{PLAN}\nbegin\tbase\t-\t-\nend\tok\t6\nskip\tworkers\nskip\tcandidate\n"
                ),
            );
        }
        // IDs sort the other way round. Neither names nor timestamps can break the tie.
        for (id, seq) in [(SECOND, 20), (ID, 25)] {
            f.events(
                "run",
                id,
                seq,
                &[
                    "begin\tbase",
                    "end\tbase",
                    "skip\tworkers",
                    "skip\tcandidate",
                ],
            );
        }
        f
    }
}

#[test]
fn dated_attempts_survive_refresh_copy_and_equal_clocks() {
    let f = Fixture::new();
    let page = || f.p.render(&["--lang", "en"], 0);
    let html = page();
    for id in [PLAN, QA, RETRY, SECOND, ID] {
        assert_eq!(
            html.matches(&format!("data-history=\"{id}\"")).count(),
            1,
            "{id}"
        );
    }
    let attempts: Vec<_> = html
        .split("data-history=\"")
        .skip(1)
        .map(|s| s.split_once('"').unwrap().0)
        .collect();
    assert_eq!(attempts, [PLAN, QA, RETRY, SECOND, ID]);
    assert!(!html.contains("Incomplete history"));
    assert!(html.contains("UTC</time> · 1</span></th>"));
    assert!(html.contains("UTC</time> · 2 → <time"));
    assert!(html.contains("UTC</time> · 3</span>"));
    assert_eq!(
        html.matches(&format!("data-selected-qa=\"{RETRY}\""))
            .count(),
        2
    );
    for marker in [
        r#"<p data-outcome="ok"><b aria-hidden="true">✓</b> QA · Completed · 7 ms<span>"#,
        r#"<p data-outcome="failed"><b aria-hidden="true">×</b> QA · Stopped · 9 ms<span>"#,
        r#"<p data-outcome="skipped"><b aria-hidden="true">−</b> Workers · Skipped<span>"#,
        "Time limit reached.",
        "Skipped",
        "7 ms",
        "data-attempts=\"2\"",
        "data-utc=\"1709164800123\"",
    ] {
        assert!(html.contains(marker), "{marker}");
    }
    for file in [
        f.p.report(),
        f.p.0.join(".factory").join(SECOND).join("report.txt"),
    ] {
        fs::File::open(file)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH)
            .unwrap();
        assert_eq!(page(), html);
    }
    let card = html.split_once("<dialog ").unwrap().1;
    assert!(card.find(ID).unwrap() < card.find(SECOND).unwrap());
    assert!(f.p.render(&[], 0).contains("Teste selecionado"));
    let single = f.p.render(&["--run", ID], 0);
    for other in [PLAN, QA, RETRY, SECOND] {
        assert!(!single.contains(other));
    }
}

#[test]
fn ambiguous_or_changed_test_does_not_inherit_the_latest_qa() {
    let f = Fixture::new();
    let unknown = || {
        assert_eq!(
            f.p.render(&[], 0)
                .matches("data-selected-qa=\"unknown\"")
                .count(),
            2
        )
    };
    f.qa(QA, 7); // Both successful attempts have the same manifest.
    unknown();
    let other = Fixture::new();
    write(&other.p, PLAN, "acceptance.rs", "changed");
    assert_eq!(
        other
            .p
            .render(&[], 0)
            .matches("data-selected-qa=\"unknown\"")
            .count(),
        2
    );
}

#[test]
fn invalid_history_never_dates_a_run_or_discards_valid_work() {
    let f = Fixture::new();
    let path = f.p.report().with_file_name(format!("history-{ID}.tsv"));
    let valid = fs::read_to_string(&path).unwrap();
    let gap = || {
        let page = f.p.render(&["--lang", "en"], 0);
        assert!(page.contains("Incomplete history"));
        assert!(!page.contains(&format!("data-history=\"{ID}\"")));
        assert!(page.contains(&format!("data-history=\"{RETRY}\"")));
        assert!(page.contains("data-attempts=\"2\""));
    };
    for bad in [
        valid.trim_end().to_owned(),
        valid.replace(&f.project, &"f".repeat(64)),
        valid.replace(&f.task, &"e".repeat(64)),
        valid.replace("\n25\t", "\n24\t"),
        valid.replace("\n26\t", "\n25\t"),
        valid.replace("\n26\t", "\n23\t"),
        format!("{valid}PRIVATE_MARKER\n"),
    ] {
        fs::write(&path, bad).unwrap();
        gap();
    }
    let outside = f.p.0.join("outside");
    fs::write(&outside, valid).unwrap();
    fs::remove_file(&path).unwrap();
    symlink(&outside, &path).unwrap();
    gap();
    fs::remove_file(&path).unwrap();
    fs::hard_link(outside, &path).unwrap();
    gap();
}

#[test]
fn unfinished_stage_is_distinct_from_a_stop_or_skip() {
    let f = Fixture::new();
    write(
        &f.p,
        PLAN,
        &format!("qa-{QA}.tsv"),
        &format!("v1\tqa\t{QA}\t{PLAN}\nbegin\tworker\tqa\tcodex\n"),
    );
    f.events("qa", QA, 7, &["begin\tqa"]);
    let html = f.p.render(&["--lang", "en"], 0);
    assert!(html.contains("Interrupted") && html.contains("Skipped"));
    assert!(html.contains(
        r#"<p data-outcome="incomplete"><b aria-hidden="true">…</b> QA · Interrupted or in progress<span>"#
    ));
    assert!(!html.contains("Time limit reached."));
}

#[test]
fn qa_must_match_the_task_artifact_and_order_of_its_plan() {
    let f = Fixture::new();
    let path = f.qa(RETRY, 11);
    let valid = fs::read_to_string(&path).unwrap();
    let selected = |id: &str| {
        f.p.render(&["--lang", "en"], 0)
            .matches(&format!("data-selected-qa=\"{id}\""))
            .count()
    };
    for invalid in [
        valid.replace(&f.task, &"e".repeat(64)),
        valid.replace(&f.review, &"d".repeat(64)),
    ] {
        fs::write(&path, invalid).unwrap();
        assert_eq!(selected("unknown"), 2);
    }
    fs::write(
        &path,
        valid
            .lines()
            .take(4)
            .map(|s| format!("{s}\n"))
            .collect::<String>(),
    )
    .unwrap();
    let page = f.p.render(&["--lang", "en"], 0);
    assert!(page.contains("Incomplete history"));
    assert_eq!(page.matches("data-selected-qa=\"unknown\"").count(), 2);
    f.qa(RETRY, 30);
    assert_eq!(selected("unknown"), 2);
    f.qa(RETRY, 11);
    let plan = path.with_file_name(format!("history-{PLAN}.tsv"));
    let data = fs::read_to_string(&plan).unwrap();
    fs::write(plan, data.replace("\n6\t", "\n16\t")).unwrap();
    assert_eq!(selected("unknown"), 2);
}

#[test]
fn separate_manual_runs_are_dated_without_borrowing_an_issue() {
    let p = Project::new();
    let key = p.0.join("key");
    let project = efficiency::write(&key, p.0.canonicalize().unwrap().to_str().unwrap());
    for (id, seq) in [(ID, 5), (SECOND, 1)] {
        let task = efficiency::write(&key, id);
        write(&p, id, "report.txt", "profile=Rust\nstate=failed\n");
        write(
            &p,
            id,
            "stages-v1.tsv",
            &format!(
                "v1\trun\t{id}\t-\nbegin\tcandidate\t-\t-\nend\tfailed\t4\nstop\tchecks_failed\n"
            ),
        );
        write(
            &p,
            id,
            &format!("history-{id}.tsv"),
            &format!(
                "v1\t{project}\t{task}\trun\t{id}\t-\n{seq}\t{CLOCK}\tstart\t-\n{}\t{CLOCK}\tbegin\tcandidate\n{}\t{CLOCK}\tend\tcandidate\n",
                seq + 1,
                seq + 2
            ),
        );
    }
    let html = p.render(&["--lang", "en"], 0);
    assert!(html.contains("Candidate · Stopped · 4 ms"));
    assert_eq!(html.matches("data-attempts=\"1\"").count(), 2);
    assert_eq!(html.matches("data-history=\"").count(), 2);
    assert!(!html.contains("Incomplete history") && !html.contains("data-selected-qa"));
    assert!(html.find(SECOND).unwrap() < html.find(ID).unwrap());
}

#[test]
fn a_reused_attempt_id_does_not_replace_valid_history() {
    let f = Fixture::new();
    f.qa(ID, 30);
    let html = f.p.render(&["--lang", "en"], 0);
    assert!(html.contains("Incomplete history"));
    assert!(!html.contains(&format!("data-history=\"{ID}\"")));
    assert!(html.contains(&format!("data-history=\"{SECOND}\"")));
    assert!(html.contains("data-selected-qa=\"unknown\""));
}

#[test]
fn conflicting_run_sequences_do_not_erase_a_siblings_qa_link() {
    let f = Fixture::new();
    let conflict = "factory.Example125";
    fs::create_dir(f.p.0.join(".factory").join(conflict)).unwrap();
    let copy = |name: &str| {
        fs::read_to_string(f.p.report().with_file_name(name))
            .unwrap()
            .replace(ID, conflict)
    };
    write(&f.p, conflict, "report.txt", &copy("report.txt"));
    write(&f.p, conflict, "stages-v1.tsv", &copy("stages-v1.tsv"));
    write(
        &f.p,
        conflict,
        &format!("history-{conflict}.tsv"),
        &copy(&format!("history-{ID}.tsv")),
    );
    let html = f.p.render(&[], 0);
    for id in [conflict, ID] {
        assert!(!html.contains(&format!("data-history=\"{id}\"")));
    }
    assert!(html.contains(&format!(
        "data-history=\"{SECOND}\" data-selected-qa=\"{RETRY}\""
    )));
}

#[test]
fn an_orphaned_qa_output_cannot_turn_ambiguity_into_a_verified_link() {
    let f = Fixture::new();
    let history = f.qa(QA, 7);
    fs::remove_file(history.with_file_name(format!("qa-{QA}.tsv"))).unwrap();
    let page = f.p.render(&["--lang", "en"], 0);
    assert_eq!(page.matches("data-selected-qa=\"unknown\"").count(), 2);
    assert!(page.contains("Incomplete history"));
    assert!(page.contains(&format!("data-history=\"{RETRY}\"")));
    assert!(!page.contains(&format!("data-history=\"{QA}\"")));
}
