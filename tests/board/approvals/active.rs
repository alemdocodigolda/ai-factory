use super::*;
use std::os::unix::fs::PermissionsExt;

fn register(p: &Project, rows: &str) -> std::path::PathBuf {
    let dir = p.0.metadata().unwrap();
    let path = p.0.join(".factory/active.tsv");
    fs::write(&path, format!("v1\t{}:{}\n{rows}", dir.dev(), dir.ino())).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    path
}

fn session(p: &Project, run: &str, at: u64, minutes: u64) -> String {
    let report = fs::read_to_string(p.0.join(".factory").join(run).join("report.txt")).unwrap();
    let hash = efficiency::write(&p.0.join("key"), &report);
    format!("active\t{run}\t{hash}\t{at}\t{minutes}\n")
}

#[test]
fn active_time_counts_only_approved_tasks_and_their_rework_in_this_period() {
    let p = Project::new();
    inbox::proposal(&p);
    let text = fs::read_to_string(p.report()).unwrap();
    let at = today() - 7 * DAY;
    let failed = "factory.Failed0001";
    let other = "factory.Other00001";
    let old = "factory.Earlier001";
    let later = "factory.Repeat0001";
    decide(&p, ID, &text, "approve", Some(at + 2 * 3_600_000));
    let proof = fs::read(p.report().with_file_name("decision.txt")).unwrap();
    write(
        &p,
        failed,
        "report.txt",
        &format!("repository=PRIVATE_MARKER/tool\nissue=4\n{BASE}state=failed\n"),
    );
    decide(
        &p,
        other,
        &text.replace("issue=4", "issue=7"),
        "decline",
        Some(at + DAY),
    );
    decide(
        &p,
        old,
        &text.replace("issue=4", "issue=9"),
        "approve",
        Some(at - DAY),
    );
    decide(&p, later, &text, "approve", Some(at + DAY));
    let first = session(&p, ID, at + 3_600_000, 9);
    let fixed = session(&p, ID, at + 3_600_000, 4).replacen("active", "correct", 1);
    let rows = first
        + &fixed
        + &session(&p, failed, at, 2)
        + &session(&p, other, at + DAY, 19)
        + &session(&p, old, at - 2 * DAY, 3)
        + &session(&p, later, at + DAY * 2, 0);
    let path = register(&p, &rows);
    let bytes = fs::read(&path).unwrap();
    let page = p.render(EN, 0);
    assert_eq!(page, p.render(EN, 0));
    let week = period(&page, 7);
    assert!(week.contains("Active review time"));
    assert!(week.contains("6 min / 1") && week.contains("6.00 min/task"));
    assert!(week.contains("3 min / 1") && week.contains("+3.00 min/task"));
    assert!(period(&page, 30).contains("9 min / 2"));
    assert!(page.contains("Active time · 2 min") && page.contains("Active time · 0 min"));
    assert!(p.render(&[], 0).contains("Tempo ativo · 4 min"));
    assert!(p.render(&[], 0).contains("+3,00 min/tarefa"));
    assert_eq!(
        proof,
        fs::read(p.report().with_file_name("decision.txt")).unwrap()
    );
    assert_eq!(bytes, fs::read(&path).unwrap());
}

#[test]
fn active_time_reconciles_twenty_four_approvals_and_withholds_partial_averages() {
    let p = Project::new();
    inbox::proposal(&p);
    let text = fs::read_to_string(p.report()).unwrap();
    let at = today() - 3 * DAY;
    let mut rows = String::new();
    for i in 1..=24 {
        let run = if i == 4 {
            ID.into()
        } else {
            format!("factory.Activity{i:02}")
        };
        decide(
            &p,
            &run,
            &text.replace("issue=4", &format!("issue={i}")),
            "approve",
            Some(at + DAY),
        );
        if i == 24 {
            register(&p, &rows);
            let page = p.render(EN, 0);
            let week = period(&page, 7);
            assert!(week.contains("23/24") && !week.contains("min/task"));
        }
        rows += &session(&p, &run, at + i * 6 * 60_000, 6);
    }
    register(&p, &rows);
    let html = p.render(EN, 0);
    for days in [7, 30] {
        let panel = period(&html, days);
        assert!(panel.contains("<b>6.00 min/task · 144 min / 24</b>"));
        assert!(!panel.contains("+6.00 min/task"));
    }
}

#[test]
fn active_time_rejects_bad_intervals_foreign_or_interrupted_records_and_distinguishes_zero() {
    let p = Project::new();
    inbox::proposal(&p);
    let text = fs::read_to_string(p.report()).unwrap();
    let at = today() - DAY;
    decide(&p, ID, &text, "approve", Some(at + 500_000));
    let row = session(&p, ID, at, 6);
    let gap = || assert!(!period(&p.render(EN, 0), 7).contains("min/task"));
    gap();
    for bad in [
        row.replace("\t6\n", "\t-1\n"),
        row.replace("\t6\n", "\t\n"),
        row.replace("active", "correct"),
        "unfinished\n".into(),
        format!(
            "{row}{}",
            row.replace("active", "correct")
                .replace(ID, "factory.Other00001")
        ),
        row.replace(ID, "factory.Other00001"),
        row.replace(row.split('\t').nth(2).unwrap(), &"a".repeat(64)),
        row.trim_end().into(),
        format!("{row}{row}"),
        format!("{row}{}", session(&p, ID, at + 60_000, 1)),
        session(&p, ID, at + DAY - 60_000, 2),
        session(&p, ID, today() + DAY, 1),
        session(&p, ID, at, u64::MAX),
    ] {
        register(&p, &bad);
        gap();
    }
    let file = register(&p, &row);
    let other = Project::new();
    let foreign = register(&other, &row);
    fs::copy(foreign, file).unwrap();
    gap();
    register(&p, &session(&p, ID, at, 0));
    assert!(period(&p.render(EN, 0), 7).contains("0.00 min/task"));
    decide(&p, ID, &text, "changes", Some(at + 500_000));
    gap();
}

#[test]
fn active_time_needs_the_current_window_and_complete_decision_history() {
    let p = Project::new();
    inbox::proposal(&p);
    let text = fs::read_to_string(p.report()).unwrap();
    let at = today() - 3 * DAY;
    decide(&p, ID, &text, "approve", Some(at));
    let unavailable = || assert!(!period(&p.render(EN, 0), 7).contains("min/task"));
    register(&p, &session(&p, ID, at - 8 * DAY, 4));
    unavailable();
    let early = session(&p, ID, 0, 1);
    let midnight = session(&p, ID, at - 60_000, 1);
    register(&p, &format!("{early}{midnight}"));
    assert!(period(&p.render(EN, 0), 7).contains("1.00 min/task"));
    let outdated = midnight.replace(midnight.split('\t').nth(2).unwrap(), &"a".repeat(64));
    let correction = midnight.replace("active", "correct");
    register(&p, &format!("{outdated}{correction}"));
    unavailable();
    register(&p, &midnight);
    decide(
        &p,
        "factory.Orphan0001",
        &text.replace("issue=4", "issue=8"),
        "approve",
        None,
    );
    unavailable();
}

#[test]
fn active_time_cannot_ignore_an_unmeasured_retry_started_in_the_window() {
    let p = Project::new();
    inbox::proposal(&p);
    let at = today() - 2 * DAY;
    let text = fs::read_to_string(p.report()).unwrap();
    decide(&p, ID, &text, "approve", Some(at));
    let run = "factory.Retry00001";
    let project = efficiency::write(
        &p.0.join("key"),
        p.0.canonicalize().unwrap().to_str().unwrap(),
    );
    let task = efficiency::write(&p.0.join("key"), "private_marker/tool#4");
    write(
        &p,
        run,
        "report.txt",
        "repository=PRIVATE_MARKER/tool\nissue=4\nprofile=Rust\nstate=failed\n",
    );
    write(
        &p,
        run,
        "stages-v1.tsv",
        &format!("v1\trun\t{run}\t-\nbegin\tbase\t-\t-\n"),
    );
    let start = |ms| {
        write(
            &p,
            run,
            &format!("history-{run}.tsv"),
            &format!(
                "v1\t{project}\t{task}\trun\t{run}\t-\n1\t{ms}\tstart\t-\n2\t{ms}\tbegin\tbase\n"
            ),
        )
    };
    register(&p, &session(&p, ID, at, 2));
    start(at - 10 * DAY);
    assert!(period(&p.render(EN, 0), 7).contains("2.00 min/task"));
    start(at + 1);
    assert!(!period(&p.render(EN, 0), 7).contains("min/task"));
}
