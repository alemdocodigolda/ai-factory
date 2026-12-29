use super::super::{board, evidence::read_report, feedback::recurring};
use super::{record::reports, *};
use crate::bootstrap::{Adapter, ResultSet, process::Temp, validate::Failure};

const PLAN: &str = "\
goal=Export the history
test=whole.mjs
CA-01=The first value changes
CA-02=The second value follows the first

PART 01
goal=Change the first value
covers=CA-01
edit=src/a.mjs
create=src/new.mjs
test=one.mjs
contract=The first value is new.

PART 02
goal=Change the second value
covers=CA-02
after=01
edit=src/b.mjs
read=src/new.mjs
test=two.mjs
contract=The second value is new.
";

// A test names a file and the text it must hold. The suite runs the tests kept from earlier parts.
pub(super) fn holds(root: &Path, test: &str) -> io::Result<bool> {
    test.lines().try_fold(true, |all, line| {
        let (name, text) = line.split_once('=').unwrap();
        Ok(all && project::regular(&root.join(name))?.trim_end() == text)
    })
}

pub(super) fn check(profile: Profile, root: &Path, test: &str) -> io::Result<ResultSet> {
    let files = profile.snapshot(root)?;
    let kept = files.iter().filter(|(path, _)| path.starts_with("tests"));
    let mut passed = 0;
    for (path, test) in kept {
        if !holds(root, test)? {
            let name = format!("not ok 1 - {}", path.display());
            return Err(Failure::error("Testes Node falharam", name));
        }
        passed += 1;
    }
    Ok(ResultSet {
        passed,
        satisfied: holds(root, test)?,
    })
}

pub(super) struct Fixture {
    pub(super) tmp: Temp,
}

impl Fixture {
    pub(super) fn new() -> Self {
        let tmp = Temp::new().unwrap();
        let files = [
            ("package.json", "{}"),
            ("src/a.mjs", "old a\n"),
            ("src/b.mjs", "old b\n"),
            ("src/c.mjs", "PRIVATE\n"),
            ("tests/first.test.mjs", "src/c.mjs=PRIVATE\n"),
        ];
        let files = files.map(|(name, text)| (name.into(), text.into()));
        let fixture = Self { tmp };
        project::save(&fixture.root(), &Files::from(files)).unwrap();
        fixture.write("team", "engineer dev-1 claude\nreviewer qa-1 codex\n");
        fixture.write("one.mjs", "src/a.mjs=new a\n");
        fixture.write("two.mjs", "src/b.mjs=new b\n");
        fixture.write("whole.mjs", "src/a.mjs=new a\nsrc/b.mjs=new b\n");
        fixture.write("plan", PLAN);
        fixture
    }

    pub(super) fn root(&self) -> PathBuf {
        self.tmp.path.join("root")
    }

    pub(super) fn write(&self, name: &str, text: &str) {
        fs::write(self.tmp.path.join(name), text).unwrap();
    }

    fn with<T>(&self, agent: Propose, act: impl FnOnce(Chain) -> io::Result<T>) -> io::Result<T> {
        let hooks = Hooks {
            simulate: Some(agent),
            check,
            probe: |_, root, test| holds(root, test),
        };
        let team = self.tmp.path.join("team").into_os_string();
        let config = Config::parse(&"--team".into(), &team).unwrap();
        let root = self.root();
        act(Chain::read(
            &root,
            &config,
            &self.tmp.path.join("plan"),
            hooks,
        )?)
    }

    pub(super) fn run(&self, agent: Propose) -> io::Result<()> {
        self.with(agent, |chain| chain.run())
    }

    pub(super) fn error(&self, agent: Propose) -> String {
        self.run(agent).unwrap_err().to_string()
    }

    fn step(&self, index: usize) -> PathBuf {
        let dir = self.with(good, |chain| chain.dir()).unwrap();
        dir.join(format!("{index:02}"))
    }

    // Workers called by every attempt of one part, or by the last review.
    fn calls(&self, root: &Path) -> usize {
        let found = reports(root).unwrap();
        let lines = found.iter().flat_map(|(_, text)| text.lines());
        lines.filter(|line| line.starts_with("dispatch=")).count()
    }
}

const FIRST: &str =
    "EDIT src/a.mjs\nold a\nWITH\nnew a\nEND EDIT\nCREATE src/new.mjs\nshared\nEND EDIT";
const SECOND: &str = "EDIT src/b.mjs\nold b\nWITH\nnew b\nEND EDIT";

pub(super) fn good(worker: &Adapter, prompt: &str) -> io::Result<String> {
    Ok(match worker.id {
        "codex" => "APPROVE",
        _ if prompt.contains("This is part 1 of 2") => FIRST,
        _ => SECOND,
    }
    .into())
}

pub(super) fn never(_: &Adapter, _: &str) -> io::Result<String> {
    panic!("no worker may be called")
}

#[test]
fn parts_run_in_order_on_the_accumulated_project() {
    let fixture = Fixture::new();
    let agent: Propose = |worker, prompt| {
        assert!(!prompt.contains("PRIVATE") && !prompt.contains("src/a.mjs=new a"));
        if worker.id == "claude" && prompt.contains("This is part 2 of 2") {
            assert!(prompt.contains("a larger change: Export the history\nCA-02: "));
            assert!(prompt.contains("An earlier part guarantees: The first value is new.\n"));
            assert!(prompt.contains("Read only, do not edit:\nFILE src/new.mjs\nshared\n"));
            assert!(!prompt.contains("CA-01") && !prompt.contains("src/a.mjs"));
        }
        good(worker, prompt)
    };
    fixture.run(agent).unwrap();
    let root = fixture.root();
    assert_eq!(
        project::regular(&root.join("src/a.mjs")).unwrap(),
        "old a\n"
    );
    let second = Profile::Node.snapshot(&fixture.step(1)).unwrap();
    assert_eq!(second[Path::new("src/a.mjs")], "new a\n");
    assert!(second.contains_key(Path::new("tests/factory_part_01.test.mjs")));
    let [(dir, report)] = &reports(&root).unwrap()[..] else {
        panic!("one final review");
    };
    assert!(report.ends_with("state=review_required\n"));
    assert!(report.contains("parts=2\nfile=src/a.mjs\nfile=src/b.mjs\ncreate=src/new.mjs\n"));
    assert_eq!(fixture.calls(&root), 1);
    assert_eq!(signal(&root), "review_required");
    assert_eq!(signal(&fixture.step(0)), "review_required");
    let (_, first) = &reports(&fixture.step(0)).unwrap()[0];
    assert!(first.contains("\npart=01\n"));
    let patch = project::regular(&dir.join("change.patch")).unwrap();
    assert!(patch.contains("+new a") && patch.contains("+new b") && patch.contains("+shared"));
    assert!(!patch.contains("factory_part"));
    fixture.run(never).unwrap();
}

// The board and automatic feedback read the outcome of the final run from the same evidence.
fn signal(root: &Path) -> &'static str {
    let id = board::ids(root).unwrap().remove(0);
    let (text, modified) = read_report(root, &id).unwrap();
    let outcome = recurring::outcome(root, &id, &text, modified);
    outcome.unwrap().signal
}

#[test]
fn other_runs_and_unfinished_directories_do_not_count_as_calls() {
    let fixture = Fixture::new();
    let directory = |root: &Path, id: &str, text: &str| {
        let dir = root.join(".factory").join(id);
        fs::create_dir_all(&dir).unwrap();
        if !text.is_empty() {
            fs::write(dir.join("report.txt"), text).unwrap();
        }
    };
    directory(&fixture.root(), "factory.aaaaaaaaaa", "dispatch=engineer\n");
    directory(&fixture.root(), "factory.bbbbbbbbbb", "");
    fixture.run(good).unwrap();
    assert_eq!(fixture.calls(&fixture.root()), 2);
}

#[test]
fn limits_are_inclusive() {
    assert!(within(MAX_PATCH).is_ok() && within(MAX_PATCH + 1).is_err());
    let fixture = Fixture::new();
    let accepted = |size: usize| {
        let text = "x".repeat(size);
        let plan = PLAN
            .replace("The first value changes", &text)
            .replace("The second value follows the first", &text);
        fixture.write("plan", &plan);
        fixture.with(never, |_| Ok(())).is_ok()
    };
    // Each criterion also counts its name, as in `CA-01: `.
    assert!(accepted(993) && !accepted(994));
}

#[test]
fn an_interrupted_chain_continues_without_repeating_finished_parts() {
    let fixture = Fixture::new();
    let stopped: Propose = |worker, prompt| match prompt.contains("This is part 2 of 2") {
        true => Err(Error::from(io::ErrorKind::NotFound)),
        false => good(worker, prompt),
    };
    assert!(fixture.error(stopped).starts_with("Parte 02."));
    fs::create_dir(fixture.step(0).with_file_name("partial")).unwrap();
    let resumed: Propose = |worker, prompt| {
        assert!(!prompt.contains("This is part 1 of 2"));
        good(worker, prompt)
    };
    fixture.run(resumed).unwrap();
    assert_eq!(fixture.calls(&fixture.step(0)), 2);
    assert_eq!(fixture.calls(&fixture.step(1)), 3);
}

#[test]
fn a_part_that_breaks_an_earlier_one_is_refused_after_one_retry() {
    let fixture = Fixture::new();
    fixture.write(
        "plan",
        &PLAN.replace("edit=src/b.mjs", "edit=src/a.mjs\nedit=src/b.mjs"),
    );
    let breaking: Propose = |worker, prompt| match prompt.contains("This is part 2 of 2") {
        true => Ok(format!(
            "{SECOND}\nEDIT src/a.mjs\nnew a\nWITH\nbroken\nEND EDIT"
        )),
        false => good(worker, prompt),
    };
    assert!(fixture.error(breaking).starts_with("Parte 02."));
    let part = fixture.step(1);
    assert_eq!(fixture.calls(&part), 2);
    for (dir, _) in reports(&part).unwrap() {
        let reason = project::regular(&dir.join("failure.txt")).unwrap();
        assert!(reason.contains("tests/factory_part_01.test.mjs"));
    }
    assert!(
        fixture
            .error(never)
            .contains("já gastou as duas tentativas")
    );
    assert!(reports(&fixture.root()).unwrap().is_empty());
}

#[test]
fn a_refused_final_review_is_not_repeated() {
    let fixture = Fixture::new();
    let refusing: Propose = |worker, prompt| match prompt.contains("This is part") {
        true => good(worker, prompt),
        false => Ok("REQUEST_CHANGES\nThe values disagree.".into()),
    };
    assert!(fixture.error(refusing).starts_with("Conjunto."));
    assert!(fixture.error(never).contains("já foi gasta"));
    assert_eq!(signal(&fixture.root()), "changes_requested");
}

#[test]
fn a_whole_test_that_still_fails_stops_before_the_final_review() {
    let fixture = Fixture::new();
    fixture.write("whole.mjs", "src/c.mjs=other\n");
    assert!(fixture.error(good).starts_with("Conjunto."));
    let root = fixture.root();
    assert_eq!((fixture.calls(&root), signal(&root)), (0, "checks_failed"));
}

#[test]
fn unusable_tests_and_teams_stop_before_any_call() {
    let one_provider = "engineer dev-1 codex\nreviewer qa-1 codex\n";
    for (name, text, reason) in [
        ("two.mjs", "src/b.mjs=old b\n", "two.mjs já passa"),
        ("two.mjs", "src/absent.mjs=x\n", "two.mjs não é válido"),
        ("team", one_provider, "fornecedores diferentes"),
    ] {
        let fixture = Fixture::new();
        fixture.write(name, text);
        assert!(fixture.error(never).contains(reason), "{reason}");
        let started = fs::read_dir(fixture.root().join(".factory"));
        let copies = started.into_iter().flatten().flatten();
        assert!(
            copies
                .into_iter()
                .all(|dir| !dir.path().join("00").exists())
        );
    }
}

#[test]
fn changed_copies_and_records_are_refused() {
    let fixture = Fixture::new();
    fixture.run(good).unwrap();
    let copy = fixture.step(1);
    let (dir, _) = reports(&fixture.step(0)).unwrap().remove(0);
    let result = dir.join("candidate/src/a.mjs");
    fs::write(&result, "other\n").unwrap();
    assert!(fixture.error(never).contains("registo de uma parte mudou"));
    fs::write(&result, "new a\n").unwrap();
    fixture.run(never).unwrap();
    fs::write(copy.join("src/a.mjs"), "other\n").unwrap();
    assert!(fixture.error(never).contains("cópia acumulada mudou"));
}

#[test]
fn a_project_that_changes_midway_stops_before_the_next_call() {
    let fixture = Fixture::new();
    let error = fixture.with(never, |chain| {
        fs::write(chain.root.join("src/c.mjs"), "other\n")?;
        chain.run()
    });
    assert!(error.unwrap_err().to_string().contains("O projeto mudou"));
}

#[test]
fn two_runs_of_one_plan_cannot_overlap() {
    let fixture = Fixture::new();
    fixture.run(good).unwrap();
    let held = File::open(fixture.step(0).with_file_name("lock")).unwrap();
    held.lock().unwrap();
    assert!(fixture.error(never).contains("já está a correr"));
}

#[test]
fn an_oversized_total_stops_the_chain() {
    let fixture = Fixture::new();
    let agent: Propose = |worker, prompt| match worker.id {
        "codex" => Ok("APPROVE".into()),
        _ if prompt.contains("This is part 1 of 2") => {
            Ok(FIRST.replace("shared", &"y\n".repeat(25000)))
        }
        _ => panic!("the total is already too large"),
    };
    assert!(fixture.error(agent).contains("64 KiB"));
}

#[test]
fn the_approval_covers_the_plan_tests_team_and_project() {
    let fixture = Fixture::new();
    let digest = || fixture.with(good, |chain| Ok(chain.digest)).unwrap();
    let mut seen = vec![digest()];
    fixture.write("two.mjs", "src/b.mjs=newer\n");
    seen.push(digest());
    fixture.write("whole.mjs", "src/b.mjs=newer\n");
    seen.push(digest());
    fixture.write("team", "engineer dev-2 claude\nreviewer qa-1 codex\n");
    seen.push(digest());
    fixture.write("plan", &PLAN.replace("first value is new", "first is new"));
    seen.push(digest());
    fs::write(fixture.root().join("src/c.mjs"), "other\n").unwrap();
    seen.push(digest());
    assert_eq!(seen.last(), Some(&digest()));
    let count = seen.len();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), count);
}

#[test]
fn the_call_ceiling_counts_one_retry_per_part_and_the_final_review() {
    let fixture = Fixture::new();
    let ceiling = |chain: Chain| Ok(chain.max_calls(&scope::team(&chain.team)?));
    assert_eq!(fixture.with(never, ceiling).unwrap(), 9);
    // A larger team has more calls per part, and one shared provider before the engineer.
    fixture.write(
        "team",
        "product po-1 claude\nengineer dev-1 claude\nqa qa-1 claude\nreviewer lead-1 codex\n",
    );
    assert_eq!(fixture.with(never, ceiling).unwrap(), 18);
}

#[test]
fn reserved_test_names_are_refused_before_any_call() {
    let fixture = Fixture::new();
    for part in ["01", "08"] {
        let name = format!("tests/factory_part_{part}.test.mjs");
        let taken = fixture.root().join(name);
        fs::write(&taken, "src/a.mjs=old a\n").unwrap();
        assert!(fixture.error(never).contains("nome reservado"));
        fs::remove_file(taken).unwrap();
    }
}

#[test]
fn incomplete_or_ambiguous_plans_are_refused() {
    let fixture = Fixture::new();
    let part = &PLAN[PLAN.find("PART 02").unwrap()..];
    let many = (3..=9).map(|i| part.replace("PART 02", &format!("PART {i:02}")));
    let headless = &PLAN[PLAN.find("PART 01").unwrap()..];
    let uncovered = PLAN.replace("covers=CA-01", "covers=CA-02");
    let refused = [
        ("goal= uma única vez", headless.into()),
        ("precisa de uma parte", uncovered),
        ("oito partes", format!("{PLAN}{}", many.collect::<String>())),
        ("oito partes", "goal=x\n".into()),
        (
            "precisa de uma parte",
            PLAN.replace("covers=CA-02", "covers=CA-01"),
        ),
        (
            "Referência inválida",
            PLAN.replace("covers=CA-02", "covers=CA-03"),
        ),
        (
            "Referência repetida",
            PLAN.replace("covers=CA-02", "covers=CA-02,CA-02"),
        ),
        ("Referência inválida", PLAN.replace("after=01", "after=02")),
        ("after=", PLAN.replace("after=01\n", "")),
        ("Numere as partes", PLAN.replace("PART 02", "PART 03")),
        ("Campo inesperado", format!("{PLAN}note=x\n")),
        ("contract= uma única vez", format!("{PLAN}contract=x\n")),
        ("campo=valor", format!("{PLAN}words\n")),
        (
            "campo=valor",
            PLAN.replace("goal=Export the history", "goal= "),
        ),
        ("edita um ficheiro", PLAN.replace("edit=src/b.mjs\n", "")),
        (
            "CA-01= uma única vez",
            PLAN.replace("CA-01=The", "CA-03=The"),
        ),
        (
            "2000 bytes",
            PLAN.replace("=The", &format!("={}", "x".repeat(969))),
        ),
        (
            "Caminhos inválidos",
            PLAN.replace("edit=src/b.mjs", "edit=src/absent.mjs"),
        ),
        (
            "Caminhos inválidos",
            PLAN.replace("read=src/new.mjs", "read=src/b.mjs"),
        ),
        ("mesma linguagem", PLAN.replace("two.mjs", "two.rs")),
    ];
    for (reason, plan) in refused {
        fixture.write("plan", &plan);
        let error = fixture.error(never);
        assert!(error.contains(reason), "{reason}: {error}");
    }
    assert!(!fixture.root().join(".factory").exists());
}

#[test]
fn a_part_with_more_than_32_kib_of_code_is_refused() {
    let fixture = Fixture::new();
    fs::write(fixture.root().join("src/b.mjs"), "x".repeat(32769)).unwrap();
    assert!(fixture.error(never).contains("32 KiB"));
}
