use super::*;
use crate::bootstrap::{process::Temp, team::stages::reader};
use std::{fs, os::unix::fs::symlink};

const DIR: &str = "factory.Plan000001";
const QA: &str = "factory.Test000001";
const START: &str = "1\t0\tstart\t-\n";
const CHECK: &str = "begin\tworker\tqa\tcodex\nend\tok\t9\n";
const EVENTS: &str = "3\t0\tbegin\tqa\n4\t253402300799999\tend\tqa\n";

fn inspect(
    phase: &str,
    stages: &str,
    changes: impl FnOnce(String) -> String,
) -> io::Result<Events> {
    let tmp = Temp::new().unwrap();
    let id = if phase == "qa" { QA } else { DIR };
    let plan = if phase == "run" { "-" } else { DIR };
    let reference = format!("{phase}\t{id}\t{plan}\n");
    let record = reader::parse(&format!("v1\t{reference}{stages}"), phase, id).unwrap();
    let dir = tmp.path.join(".factory").join(DIR);
    fs::create_dir_all(&dir).unwrap();
    let project = "a".repeat(64);
    let task = "b".repeat(64);
    let header = format!("v1\t{project}\t{task}\t{reference}");
    fs::write(dir.join(format!("history-{id}.tsv")), changes(header)).unwrap();
    read(&tmp.path, DIR, &project, phase, id, &record)
}

#[test]
fn qa_matches_the_plan_and_keeps_sequence_across_tied_clocks() {
    let digest = "c".repeat(64);
    let data = inspect("qa", CHECK, |head| {
        format!("{head}{START}{EVENTS}5\t0\toutput\t{digest}\n")
    })
    .unwrap();
    assert_eq!(data.stamps, [(1, 0), (3, 0), (4, 253402300799999), (5, 0)]);
    assert_eq!(data.task, "b".repeat(64));
    assert_eq!(data.output, Some(digest));
    let partial = inspect("qa", CHECK, |head| format!("{head}{START}{EVENTS}")).unwrap();
    assert_eq!(partial.output, None);
}

#[test]
fn rejects_truncated_foreign_or_misordered_events() {
    let base = format!("{START}{EVENTS}");
    for bad in [
        base.trim_end().into(),
        base.replace("start\t-", "start"),
        base.replace("start\t-", "start\t-\t-"),
        base.replace("start\t-", "start\tqa"),
        base.replace("start", "end"),
        base.replace("begin", "end"),
        base.replace("end\tqa", "end\tbase"),
        base.replace("1\t0", "0\t0"),
        base.replace("1\t0", "+1\t0"),
        base.replace("1\t0", "1\t-1"),
        base.replace("4\t253", "18446744073709551616\t253"),
        base.replace("3\t0", "1\t0"),
        base.replace("4\t253", "2\t253"),
        base.replace("253402300799999", "253402300800000"),
        format!("{base}5\t0\toutput\tbad\n"),
        format!("{base}5\t0\tend\t{}\n", "c".repeat(64)),
        format!("{base}5\t0\toutput\t{}\n\n", "c".repeat(64)),
        START.into(),
    ] {
        assert!(
            inspect("qa", CHECK, |head| format!("{head}{bad}")).is_err(),
            "{bad:?}"
        );
    }
    for (field, wrong) in [
        ("v1", "v2"),
        ("aa", "cc"),
        ("bb", "xx"),
        ("qa", "plan"),
        (QA, DIR),
        (DIR, QA),
    ] {
        assert!(
            inspect("qa", CHECK, |head| format!(
                "{}{base}",
                head.replace(field, wrong)
            ))
            .is_err(),
            "{field}"
        );
    }
}

#[test]
fn skips_and_interruptions_do_not_add_completion_events() {
    let rows = "begin\tbase\t-\t-\nend\tok\t7\nskip\tworkers\nskip\tcandidate\n";
    let events = "2\t0\tbegin\tbase\n3\t0\tend\tbase\n4\t0\tskip\tworkers\n5\t0\tskip\tcandidate\n";
    let run = |tail: &str| inspect("run", rows, |head| format!("{head}{START}{tail}"));
    assert_eq!(run(events).unwrap().stamps.len(), 5);
    assert!(run(&events.replace("skip", "end")).is_err());
    let stage = "begin\tworker\tqa\tcodex\n";
    let partial = inspect("qa", stage, |head| {
        format!("{head}{START}2\t0\tbegin\tqa\n")
    })
    .unwrap();
    assert_eq!(partial.stamps, [(1, 0), (2, 0)]);
    assert!(inspect("qa", stage, |head| format!("{head}{START}{EVENTS}")).is_err());
}

#[test]
fn output_requires_all_expected_workers_and_a_successful_plan_or_qa() {
    let output = format!("8\t0\toutput\t{}\n", "c".repeat(64));
    let stages =
        "begin\tworker\tproduct\tcodex\nend\tok\t9\nbegin\tworker\tarchitect\tcodex\nend\tok\t8\n";
    let steps =
        "2\t0\tbegin\tproduct\n3\t0\tend\tproduct\n5\t0\tbegin\tarchitect\n6\t0\tend\tarchitect\n";
    let with_output = |phase: &str, rows: &str, steps: &str| {
        inspect(phase, rows, |head| format!("{head}{START}{steps}{output}"))
    };
    assert_eq!(with_output("plan", stages, steps).unwrap().stamps.len(), 6);
    assert!(with_output("run", stages, steps).is_err());
    assert!(with_output("plan", CHECK, EVENTS).is_err());
    assert!(with_output("qa", "", "").is_err());
    assert!(with_output("qa", &CHECK.replace("ok", "failed"), EVENTS).is_err());
    assert!(
        with_output(
            "qa",
            CHECK,
            &format!("{EVENTS}6\t0\toutput\t{}\n", "c".repeat(64))
        )
        .is_err()
    );
}

#[test]
fn only_a_regular_file_in_the_attempt_directory_can_supply_events() {
    let tmp = Temp::new().unwrap();
    let dir = tmp.path.join(".factory").join(DIR);
    fs::create_dir_all(&dir).unwrap();
    let project = "a".repeat(64);
    let record = reader::parse(&format!("v1\trun\t{DIR}\t-\n"), "run", DIR).unwrap();
    let elsewhere = tmp.path.join("other.tsv");
    fs::write(
        &elsewhere,
        format!("v1\t{project}\t{project}\trun\t{DIR}\t-\n{START}"),
    )
    .unwrap();
    let path = dir.join(format!("history-{DIR}.tsv"));
    let local = |dir: &str| read(&tmp.path, dir, &project, "run", DIR, &record);
    let misplaced = tmp.path.join(".factory").join(QA);
    fs::create_dir(&misplaced).unwrap();
    fs::copy(&elsewhere, misplaced.join(path.file_name().unwrap())).unwrap();
    assert!(local(QA).is_err());
    symlink(&elsewhere, &path).unwrap();
    assert!(local(DIR).is_err());
    fs::remove_file(&path).unwrap();
    fs::hard_link(&elsewhere, &path).unwrap();
    assert!(local(DIR).is_err());
    fs::remove_file(&elsewhere).unwrap();
    assert_eq!(local(DIR).unwrap().stamps, [(1, 0)]);
}
