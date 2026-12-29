use super::super::tests::{Fixture, check, good, holds, never};
use super::*;
use crate::bootstrap::Adapter;
use std::{os::unix::fs::PermissionsExt, process::Command};

const TASK: &str = "title=PRIVATE title\ngoal=Export the history\nCA-01=The first value changes\nCA-02=The second value follows the first\n";
const PARTS: &str = "\
PART 01
goal=Change the first value
covers=CA-01
edit=src/a.mjs
create=src/new.mjs
contract=The first value is new.

PART 02
goal=Change the second value
covers=CA-02
after=01
edit=src/b.mjs
read=src/new.mjs
contract=The second value is new.";
const TEAM: &str =
    "architect lead-1 claude\nengineer dev-1 claude\nqa qa-1 codex\nreviewer qa-2 codex\n";

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.test"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

fn commit(root: &Path) {
    git(root, &["add", "package.json", "src", "tests"]);
    git(root, &["commit", "-qm", "change"]);
}

fn task(root: &Path, text: &str) {
    let path = root.join(".factory/tasks/history.txt");
    let _ = fs::remove_file(&path);
    save_private(&path, text).unwrap();
}

fn repo() -> Fixture {
    let fixture = Fixture::new();
    let root = fixture.root();
    let code = "export function fourth() {\n    PRIVATE\n}\n";
    fs::write(root.join("src/d.mjs"), code).unwrap();
    git(&root, &["init", "-q"]);
    commit(&root);
    fs::create_dir_all(root.join(".factory/tasks")).unwrap();
    task(&root, TASK);
    fixture.write("full", TEAM);
    fixture
}

fn hooks(agent: Propose) -> Hooks {
    Hooks {
        simulate: Some(agent),
        check,
        probe: |_, root, test| holds(root, test),
    }
}

fn request<'a>(root: &'a Path, team: &'a OsString) -> Request<'a> {
    Request {
        root,
        config: Config::parse(&"--team".into(), team).unwrap(),
        task: "history",
        profile: Profile::Node,
        approval: None,
    }
}

fn with<T>(
    fixture: &Fixture,
    agent: Propose,
    act: impl FnOnce(Division) -> io::Result<T>,
) -> io::Result<T> {
    let team = fixture.tmp.path.join("full").into_os_string();
    let root = fixture.root();
    act(Division::read(&request(&root, &team), hooks(agent))?)
}

fn error(fixture: &Fixture, agent: Propose) -> String {
    let result = with(fixture, agent, |division| division.run());
    result.unwrap_err().to_string()
}

// Replies in the order a complete division asks for them.
fn proposer(worker: &Adapter, prompt: &str) -> io::Result<String> {
    Ok(match worker.id {
        "claude" => format!("APPROVE\n{PARTS}"),
        _ if prompt.contains("This is part 1 of 2") => "ACCEPTANCE\nsrc/a.mjs=new a\n".into(),
        _ if prompt.contains("This is part 2 of 2") => "ACCEPTANCE\nsrc/b.mjs=new b\n".into(),
        _ => "ACCEPTANCE\nsrc/a.mjs=new a\nsrc/b.mjs=new b\n".into(),
    })
}

#[test]
fn a_divided_task_becomes_a_plan_that_the_chain_can_run() {
    let fixture = repo();
    let path = with(&fixture, proposer, |division| division.run()).unwrap();
    let text = project::regular(&path).unwrap();
    assert!(text.starts_with(
        "test=whole.mjs\ngoal=Export the history\nCA-01=The first value changes\nCA-02=The second value follows the first\n\nPART 01\ntest=part-01.mjs\ngoal=Change the first value\n"
    ));
    assert!(text.contains("\nPART 02\ntest=part-02.mjs\n"));
    let dir = path.parent().unwrap();
    for (name, test) in [
        ("part-01.mjs", "src/a.mjs=new a\n"),
        ("part-02.mjs", "src/b.mjs=new b\n"),
        ("whole.mjs", "src/a.mjs=new a\nsrc/b.mjs=new b\n"),
    ] {
        let path = dir.join(name);
        assert_eq!(project::regular(&path).unwrap(), test);
        let mode = path.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let usage = |start: &str| {
        let files = fs::read_dir(dir).unwrap().flatten();
        let names = files.map(|file| file.file_name().into_string().unwrap());
        names.filter(|name| name.starts_with(start)).count()
    };
    assert_eq!((usage("usage-"), usage("qa-"), usage("stages-")), (4, 3, 1));
    let team = fixture.tmp.path.join("team").into_os_string();
    let config = Config::parse(&"--team".into(), &team).unwrap();
    let hooks = hooks(good);
    let chain = Chain::read(&fixture.root(), &config, &path, hooks).and_then(|chain| chain.run());
    chain.unwrap();
}

#[test]
fn only_the_reviewed_division_calls_the_workers() {
    let fixture = repo();
    let team = fixture.tmp.path.join("full").into_os_string();
    let root = fixture.root();
    let digest = with(&fixture, never, |division| Ok(division.digest)).unwrap();
    let approve = |digest: &str, agent| {
        let digest = digest.into();
        let mut request = request(&root, &team);
        request.approval = Some(&digest);
        divide(&request, hooks(agent))
    };
    let error = approve("0", never).unwrap_err().to_string();
    assert!(error.contains("Reveja a divisão outra vez."));
    assert!(files(&fixture, "").is_empty());
    approve(&digest, proposer).unwrap();
    assert_eq!(files(&fixture, "whole.mjs").len(), 1);
}

#[test]
fn each_worker_receives_only_what_the_review_lists() {
    let fixture = repo();
    let agent: Propose = |worker, prompt| {
        assert!(!prompt.contains("PRIVATE"));
        assert_eq!(prompt.contains(FAIR), worker.id == "codex");
        if worker.id == "claude" {
            assert!(prompt.contains("Goal: Export the history\nCA-01: The first value changes\n"));
            assert!(prompt.contains(
                "public functions:\nsrc/a.mjs 6 bytes\nsrc/b.mjs 6 bytes\nsrc/c.mjs 8 bytes\nsrc/d.mjs 41 bytes: fourth\n"
            ));
            assert!(!prompt.contains("old a"));
        } else if prompt.contains("This is part 1 of 2") {
            assert!(prompt.contains("FILE src/a.mjs\nold a\n") && !prompt.contains("src/b.mjs"));
        } else if prompt.contains("This is part 2 of 2") {
            assert!(prompt.contains("An earlier part guarantees: The first value is new.\n"));
            assert!(prompt.contains("FILE src/b.mjs\nold b\n"));
            assert!(!prompt.contains("src/new.mjs") && !prompt.contains("src/a.mjs"));
        } else {
            assert!(prompt.contains("CA-01: The first") && prompt.contains("CA-02: The second"));
            assert!(prompt.contains("A part of the change guarantees: The first value is new.\nA part of the change guarantees: The second value is new.\n"));
            assert!(prompt.contains("FILE src/a.mjs\n") && prompt.contains("FILE src/b.mjs\n"));
            assert!(prompt.contains(
                "Tests already written for the parts:\nFILE part-01.mjs\nsrc/a.mjs=new a\nEND FILE\nFILE part-02.mjs\n"
            ));
        }
        proposer(worker, prompt)
    };
    with(&fixture, agent, |division| division.run()).unwrap();
}

#[test]
fn an_unusable_division_is_refused_before_any_test_is_written() {
    let cases: [(&str, Propose); 6] = [
        ("Cada critério precisa de uma parte.", |worker, _| {
            divided(worker, PARTS.replace("covers=CA-02", "covers=CA-01"))
        }),
        ("Referência inválida: 02", |worker, _| {
            let cycle = PARTS.replace("covers=CA-01\n", "covers=CA-01\nafter=02\n");
            divided(worker, cycle)
        }),
        ("mais de 32 KiB", |worker, _| {
            divided(
                worker,
                PARTS.replace("read=src/new.mjs", "read=src/big.mjs"),
            )
        }),
        ("test= uma única vez", |worker, _| {
            divided(worker, format!("{PARTS}\ntest=own.mjs"))
        }),
        ("oito partes", |worker, _| divided(worker, "none".into())),
        ("nome reservado", |worker, _| divided(worker, PARTS.into())),
    ];
    for (reason, agent) in cases {
        let fixture = repo();
        let root = fixture.root();
        fs::write(root.join("src/big.mjs"), "x".repeat(32763)).unwrap();
        if reason == "nome reservado" {
            fs::write(root.join("tests/factory_part_01.test.mjs"), "").unwrap();
        }
        commit(&root);
        let error = error(&fixture, agent);
        assert!(error.contains(reason), "{reason}: {error}");
        let path = error.rsplit(" em ").next().unwrap().trim_end_matches('.');
        assert!(Path::new(path).with_file_name("chain.plan").exists());
        assert_eq!(files(&fixture, "part-").len(), 0);
    }
}

fn divided(worker: &Adapter, parts: String) -> io::Result<String> {
    assert_eq!(worker.id, "claude", "no test may be requested");
    Ok(format!("APPROVE\n{parts}"))
}

// Files of every division whose name starts this way.
fn files(fixture: &Fixture, start: &str) -> Vec<PathBuf> {
    let runs = fs::read_dir(fixture.root().join(".factory")).unwrap();
    let runs = runs.flatten().filter(|dir| {
        let name = dir.file_name();
        name.to_string_lossy().starts_with("factory.")
    });
    let found = runs.flat_map(|dir| fs::read_dir(dir.path()).unwrap().flatten());
    let found = found.map(|file| file.path());
    let named = |path: &PathBuf| {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        name.starts_with(start)
    };
    found.filter(named).collect()
}

#[test]
fn refused_or_unreadable_replies_leave_no_plan() {
    let cases: [(&str, Propose); 6] = [
        (
            "O agente architect recusou o pedido sem indicar o motivo.",
            |_, _| Ok("REQUEST_CHANGES".into()),
        ),
        ("architect recusou o pedido: Unclear goal.", |_, prompt| {
            assert!(prompt.contains("add the reason on line two"));
            Ok("REQUEST_CHANGES\nUnclear goal.".into())
        }),
        ("invalid_response", |_, _| {
            Ok("REQUEST_CHANGES\none\ntwo".into())
        }),
        ("invalid_response", |_, _| Ok(PARTS.into())),
        ("invalid_response", |_, _| {
            Ok(format!("APPROVE\n{PARTS}\x1b"))
        }),
        ("provider_unavailable", |_, _| {
            Err(Error::from(io::ErrorKind::NotFound))
        }),
    ];
    for (reason, agent) in cases {
        let fixture = repo();
        assert!(error(&fixture, agent).contains(reason), "{reason}");
        assert!(files(&fixture, "chain.plan").is_empty());
    }
}

#[test]
fn a_test_that_cannot_judge_its_part_stops_the_next_call() {
    let cases: [(&str, Propose); 3] = [
        ("part-01.mjs já passa", |worker, prompt| {
            first_test(worker, prompt, "ACCEPTANCE\nsrc/b.mjs=old b\n")
        }),
        ("part-01.mjs não é válido", |worker, prompt| {
            first_test(worker, prompt, "ACCEPTANCE\nsrc/absent.mjs=x\n")
        }),
        ("qa recusou o pedido: No records.", |worker, prompt| {
            assert!(prompt.contains("add the reason on line two"));
            first_test(worker, prompt, "REQUEST_CHANGES\nNo records.")
        }),
    ];
    for (reason, agent) in cases {
        let fixture = repo();
        let error = error(&fixture, agent);
        assert!(error.contains(reason), "{reason}: {error}");
        assert!(error.contains("O plano e os testes já escritos ficaram em "));
        assert_eq!(files(&fixture, "chain.plan").len(), 1);
    }
}

fn first_test(worker: &Adapter, prompt: &str, reply: &str) -> io::Result<String> {
    if worker.id == "claude" {
        return proposer(worker, prompt);
    }
    assert!(prompt.contains("This is part 1 of 2"));
    Ok(reply.into())
}

#[test]
fn a_task_or_project_that_changes_midway_stops_the_division() {
    let fixture = repo();
    let error = with(&fixture, proposer, |division| {
        fs::write(division.root.join("src/c.mjs"), "other\n")?;
        division.run()
    });
    let error = error.unwrap_err().to_string();
    assert!(
        error.contains("A divisão proposta foi recusada."),
        "{error}"
    );
    assert!(files(&fixture, "part-").is_empty());
}

#[test]
fn the_review_covers_the_task_team_and_project_and_calls_nobody() {
    let fixture = repo();
    let root = fixture.root();
    let digest = || {
        let read = |division: Division| division.describe().map(|_| division.digest);
        with(&fixture, never, read).unwrap()
    };
    let mut seen = vec![digest()];
    task(&root, &TASK.replace("first value changes", "first changes"));
    seen.push(digest());
    fixture.write("full", &TEAM.replace("lead-1", "lead-2"));
    seen.push(digest());
    fs::write(root.join("src/c.mjs"), "other\n").unwrap();
    commit(&root);
    seen.push(digest());
    assert_eq!(seen[3], digest());
    let count = seen.len();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), count);
    assert!(files(&fixture, "").is_empty());
}

#[test]
fn a_team_without_the_two_roles_is_refused() {
    for role in ["architect", "qa"] {
        let fixture = repo();
        let rows = TEAM.lines().filter(|row| !row.starts_with(role));
        let team = rows.map(|row| format!("{row}\n")).collect::<String>();
        fixture.write("full", &team);
        assert!(error(&fixture, never).contains(&format!("Função em falta: {role}")));
    }
}

#[test]
fn the_map_lists_public_functions_without_their_code() {
    let rust = "pub fn a() {}\n    pub(super) fn b<T>(x: T) {}\nfn c() {}\npub struct D;\npub type E = fn (u8);\npub const fn f() {}\n";
    assert_eq!(public_functions(Profile::Rust, rust), "a, b, f");
    let node = "export function a() {}\nexport const b = () => {};\nfunction c() {}\nexport default async function d_1() {}\nexport default 1;\n";
    assert_eq!(public_functions(Profile::Node, node), "a, b, d_1");
    let sized = |size: usize| {
        let name = format!("src/{}.mjs", "a".repeat(size - "src/.mjs 1 bytes\n".len()));
        map(Profile::Node, &Files::from([(name.into(), "x".into())]))
    };
    assert_eq!(sized(MAX_MAP).unwrap().len(), MAX_MAP);
    assert!(sized(MAX_MAP + 1).is_err());
}

#[test]
fn a_rust_test_is_told_the_binary_names() {
    let named = |manifest: &str| {
        let files = Files::from([("Cargo.toml".into(), manifest.into())]);
        binaries(&files)
    };
    let package = "[package]\nname = \"tool\"\n\n[lib]\nname = \"base\"\n";
    assert_eq!(named(package), "Cargo binary: \"tool\"\n");
    let two = "[[bin]]\nname = \"a\"\n\n[[bin]]\nname = \"b\"\n";
    let both = format!("{package}{two}");
    assert_eq!(named(&both), "Cargo binary: \"a\", \"b\"\n");
    assert_eq!(binaries(&Files::new()), "");
}

#[test]
fn the_tests_of_the_parts_are_left_out_when_they_do_not_fit() {
    assert!(examples(&"x".repeat(MAX_MAP)).ends_with('x'));
    assert_eq!(examples(&"x".repeat(MAX_MAP + 1)), "");
}

#[test]
fn the_whole_test_gets_the_map_when_the_sources_do_not_fit() {
    let fixture = repo();
    let root = fixture.root();
    for name in ["a", "b"] {
        fs::write(root.join(format!("src/{name}.mjs")), "x".repeat(20000)).unwrap();
    }
    commit(&root);
    let context = with(&fixture, never, |division| {
        let plan = Plan::parse(&division.assemble(&format!("APPROVE\n{PARTS}")).unwrap())?;
        Ok(division.edited(&plan))
    });
    assert!(context.unwrap().starts_with("src/a.mjs 20000 bytes\n"));
}

#[test]
fn a_long_reply_is_refused() {
    let fixture = repo();
    let accepted = |extra: usize| {
        with(&fixture, never, |division| {
            let size = division.heading.len() + 1;
            let reply = format!("APPROVE\n{}", "x".repeat(MAX_PLAN as usize - size + extra));
            Ok(division.assemble(&reply).is_some())
        })
        .unwrap()
    };
    assert!(accepted(0) && !accepted(1));
}

#[test]
fn the_summary_counts_the_division_and_the_whole_test() {
    let text = summary(Path::new("chain.plan"), 3);
    assert!(text.starts_with("Plano: chain.plan\nparts=3 calls=5\n"));
}
