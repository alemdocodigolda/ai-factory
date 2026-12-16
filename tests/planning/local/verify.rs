use super::*;

pub(crate) const DEADLINE: &str = "title=PRIVATE title\ngoal=CA-88 PRIVATE deadline\nCA-01=Reject a late startup\nCA-02=Allow the exact limit\n";

pub(crate) fn prepare(p: &Project, profile: &str, file: &str, task: &str, test: &str) -> PathBuf {
    fs::write(p.0.join(TASK), task).unwrap();
    let mut args = PLAN;
    args[3] = profile;
    result(
        p.cli()
            .arg("plan")
            .args(args)
            .env("CODEX", "APPROVE\nCA-77 PRIVATE summary")
            .env("CLAUDE", format!("APPROVE\n{file}")),
        0,
    );
    let plan = &p.plans()[0];
    let dir = plan.parent().unwrap();
    result(
        p.stage("qa", FULL, dir)
            .args(["--approve", &digest(plan)])
            .env("CODEX", format!("ACCEPTANCE\n{test}")),
        0,
    );
    p.stub(
        "git",
        r#"case "$1" in
    rev-parse|config|ls-files|status) exec /usr/bin/git "$@" ;;
    *) echo unexpected >> remote; exit 1 ;;
esac"#,
    );
    dir.into()
}

pub(crate) fn check(p: &Project, dir: &Path, body: &str, code: i32, status: &str) {
    let review = digest(&dir.join("review.txt"));
    let path = dir.join("case.txt");
    fs::write(&path, format!("review_sha256={review}\n{body}")).unwrap();
    let hash = digest(&path);
    let out = p.verify(dir, &review, &hash).output().unwrap();
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("review_sha256={review}\ncase_sha256={hash}\n{status}")
    );
    assert!(out.stderr.is_empty());
    assert_eq!(digest(&path), hash);
    assert_eq!(digest(&dir.join("review.txt")), review);
}

pub(crate) fn offline(p: &Project) {
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\n");
    assert!(!p.0.join("remote").exists() && !p.0.join("github").exists());
}

const CASE: &str = "CASE CA-01\ninput=PRIVATE\nassertion=1\nexpected=PRIVATE\nFILE src/a.mjs\nPRIVATE variant\nEND FILE\n";
const TEST: &str = "throw Error('CA-66 PRIVATE test');";

#[test]
fn the_approved_task_alone_defines_every_criterion() {
    let p = repo();
    let dir = prepare(&p, "node", "src/a.mjs", DEADLINE, TEST);
    let missing = "CA-01=unverified\nCA-02=unverified\n";
    check(&p, &dir, "", 1, missing);
    let unknown = ["CA-88", "CA-77", "CA-66", "PRIVATE", "unknown"]
        .map(|id| CASE.replace("CA-01", id))
        .concat();
    check(
        &p,
        &dir,
        &unknown,
        1,
        &format!("{missing}unknown=unverified\n"),
    );
    offline(&p);
}

#[test]
fn local_ids_beyond_two_digits_still_need_proof() {
    let p = repo();
    let mut task = DEADLINE.to_owned();
    for n in 3..=100 {
        task.push_str(&format!("CA-{n:02}=ok\n"));
    }
    let dir = prepare(&p, "node", "src/a.mjs", &task, TEST);
    // No Node runtime in this fixture. A recognised variant is inconclusive.
    let mut expected = (1..=99)
        .map(|n| format!("CA-{n:02}=unverified\n"))
        .collect::<Vec<_>>();
    expected.push("CA-100=inconclusive\n".into());
    expected.sort_by_key(|line| line.split_once('=').unwrap().0.to_owned());
    check(
        &p,
        &dir,
        &CASE.replace("CA-01", "CA-100"),
        1,
        &expected.concat(),
    );
    offline(&p);
}

#[test]
fn changed_local_inputs_are_refused_before_any_verdict() {
    let p = repo();
    let dir = prepare(&p, "node", "src/a.mjs", DEADLINE, TEST);
    check(&p, &dir, CASE, 1, "CA-01=inconclusive\nCA-02=unverified\n");
    let review = digest(&dir.join("review.txt"));
    let sheet = dir.join("case.txt");
    let hash = digest(&sheet);
    let refused = || {
        let out = p.verify(&dir, &review, &hash).output().unwrap();
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(out.stdout.is_empty());
        let error = String::from_utf8(out.stderr).unwrap();
        assert!(error.starts_with("Verificação recusada.") && !error.contains("PRIVATE"));
        offline(&p);
    };
    for path in [
        p.0.join(TASK),
        dir.join("plan.txt"),
        dir.join("acceptance.test.mjs"),
        dir.join("review.txt"),
        sheet,
        p.0.join("src/a.mjs"),
    ] {
        let original = read(&path);
        let changed = original.replace("PRIVATE", "changed");
        let changed = if original == changed {
            format!("{original}\n")
        } else {
            changed
        };
        fs::write(&path, &changed).unwrap();
        refused();
        assert_eq!(read(&path), changed);
        fs::write(&path, original).unwrap();
    }
    fs::write(p.0.join(TASK), DEADLINE.replace("late", "slow")).unwrap();
    refused();
    fs::write(p.0.join(TASK), DEADLINE).unwrap();
    git(&p, &["commit", "--allow-empty", "-qm", "next"]);
    refused();
    assert_eq!(read(p.0.join(TASK)), DEADLINE);
}
