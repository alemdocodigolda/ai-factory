use super::*;
use crate::bootstrap::process::Temp;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    time::Duration,
};

#[test]
fn a_mixed_or_unknown_plan_source_cannot_produce_a_task_history() {
    let tmp = Temp::new().unwrap();
    let dir = project::create_run(&tmp.path).unwrap();
    let id = super::super::id(&dir).unwrap();
    let plan = format!("v1\tplan\t{id}\t{id}");
    assert!(Clock::new(&tmp.path, "v1\tplan", "local_task=local:81\n").is_err());
    for evidence in [
        "local_task=other:81\n",
        "local_task=local:81\nissue=81\n",
        "local_task=local:81\nrepository=Team/Tool\n",
        "local_task=local:81\nrepository=Team/Tool\nissue=81\n",
    ] {
        assert!(Clock::new(&tmp.path, &plan, evidence).is_err());
        assert!(!dir.join(format!("history-{id}.tsv")).exists());
    }
}

#[test]
fn tied_and_reversed_dates_keep_one_project_order() {
    let tmp = Temp::new().unwrap();
    let dir = project::create_run(&tmp.path).unwrap();
    let id = super::super::id(&dir).unwrap();
    let other = "factory.ABCDEFGHIJ";
    let evidence = "repository=Team/Tool\nissue=42\n";
    let plan = format!("v1\tplan\t{id}\t{id}");
    let qa = format!("v1\tqa\t{other}\t{id}");
    let mut first = Clock::new(&tmp.path, &plan, evidence).unwrap();
    let mut second = Clock::new(&tmp.path, &qa, evidence).unwrap();
    assert!(Clock::new(&tmp.path, &plan, evidence).is_err());
    let now = UNIX_EPOCH + Duration::from_millis(123);
    first.append("begin", "product", now).unwrap();
    first.append("end", "product", now).unwrap();
    second
        .append("begin", "qa", now - Duration::from_millis(1))
        .unwrap();
    let p = project_id(&tmp.path).unwrap();
    let t = project::sha256(b"team/tool#42").unwrap();
    let file = dir.join(format!("history-{id}.tsv"));
    let text = project::regular(&file).unwrap();
    assert!(text.starts_with(&format!("v1\t{p}\t{t}\tplan\t{id}\t{id}\n1\t")));
    assert!(text.ends_with("\tstart\t-\n3\t123\tbegin\tproduct\n4\t123\tend\tproduct\n"));
    let qa = project::regular(&dir.join(format!("history-{other}.tsv"))).unwrap();
    assert!(qa.starts_with(&format!("v1\t{p}\t{t}\tqa\t{other}\t{id}\n2\t")));
    assert!(qa.ends_with("\tstart\t-\n5\t122\tbegin\tqa\n"));
    for path in [file, tmp.path.join(".factory/history-sequence-v1")] {
        assert_eq!(
            fs::metadata(path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}

#[test]
fn locked_invalid_or_exhausted_counters_are_never_reset() {
    let tmp = Temp::new().unwrap();
    let path = tmp.path.join("counter");
    assert_eq!(next(&path).unwrap(), 1);
    let locked = File::open(&path).unwrap();
    locked.try_lock().unwrap();
    assert!(next(&path).is_err());
    locked.unlock().unwrap();
    assert_eq!(next(&path).unwrap(), 2);
    for bad in [
        "",
        "1",
        "00000000000000000000",
        "000000000000000000001",
        "18446744073709551615",
    ] {
        fs::write(&path, bad).unwrap();
        assert!(next(&path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), bad);
    }
}

#[test]
fn private_counter_rejects_both_kinds_of_link_and_public_modes() {
    let tmp = Temp::new().unwrap();
    let path = tmp.path.join("counter");
    let link = tmp.path.join("link");
    assert_eq!(next(&path).unwrap(), 1);
    symlink(&path, &link).unwrap();
    assert!(next(&link).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(next(&path).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(next(&path).unwrap(), 2);
    fs::hard_link(&path, tmp.path.join("hard")).unwrap();
    assert!(next(&path).is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "00000000000000000002");
}

#[test]
fn ignores_a_replaced_attempt_directory() {
    let tmp = Temp::new().unwrap();
    let dir = project::create_run(&tmp.path).unwrap();
    let actual = tmp.path.join("actual");
    let id = super::super::id(&dir).unwrap();
    let mut trace = super::super::Trace::run(&dir, None).unwrap();
    fs::rename(&dir, &actual).unwrap();
    symlink(&actual, &dir).unwrap();
    trace = trace.dated(&tmp.path, "");
    trace.checks("base", || Ok(())).unwrap();
    assert!(!actual.join(format!("history-{id}.tsv")).exists());
}

#[test]
fn mid_attempt_failure_leaves_only_the_dated_prefix() {
    let tmp = Temp::new().unwrap();
    let dir = project::create_run(&tmp.path).unwrap();
    let id = super::super::id(&dir).unwrap();
    let mut trace = super::super::Trace::run(&dir, None)
        .unwrap()
        .dated(&tmp.path, "");
    let log = dir.join(format!("history-{id}.tsv"));
    let counter = tmp.path.join(".factory/history-sequence-v1");
    let before = project::regular(&log).unwrap();
    let locked = File::open(counter).unwrap();
    locked.try_lock().unwrap();
    let result = trace.checks("base", || {
        locked.unlock()?;
        Ok(42)
    });
    assert_eq!(result.unwrap(), 42);
    trace.satisfied().unwrap();
    assert_eq!(project::regular(&log).unwrap(), before);
    let stages = project::regular(&dir.join("stages-v1.tsv")).unwrap();
    assert!(stages.contains("begin\tbase\t-\t-\nend\tok\t"));
    assert!(stages.ends_with("skip\tworkers\nskip\tcandidate\n"));
}
