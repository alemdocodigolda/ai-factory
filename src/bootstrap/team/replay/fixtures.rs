use super::{Adapter, Files, Input, Profile};
use crate::bootstrap::catalogue::variants::{NODE_B, RUST_A};
use std::io::{self, Error};

const AGENTS: &str = r#"#[test]
fn listed() {
    let output=std::process::Command::new(env!("CARGO_BIN_EXE_factory")).args(["agents","list"]).output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout,b"codex\nclaude\n");
}
"#;

const COUNT: &str = r#"#[test]
fn count() {
    let run = |args:&[&str]| std::process::Command::new(env!("CARGO_BIN_EXE_factory")).args(args).output().unwrap();
    let result = run(&["agents","count"]);
    assert!(result.status.success());
    assert_eq!(result.stdout,b"2\n");
    assert!(result.stderr.is_empty());
    assert_eq!(run(&["agents","count","extra"]).status.code(),Some(2));
    assert!(String::from_utf8(run(&["--help"]).stdout).unwrap().contains("factory agents count"));
}
"#;

const STARTS: &str = r#"#[path = "../src/doctor/tools.rs"] mod tools;
#[test] fn fast() { assert!(tools::starts(true, 100)); assert!(!tools::starts(false, 10)); }
"#;

const DEADLINE: &str = r#"#[path = "../src/doctor/tools.rs"] mod tools;
#[test] fn deadline() { assert!(!tools::starts(true, 2500)); }
"#;

const NAMES: &str = r#"import {test} from 'node:test';
import assert from 'node:assert/strict';
import {names} from '../src/catalog.mjs';
test('keeps duplicates', () => assert.deepEqual(names([{name:'A'}, {name:'A'}]), ['A', 'A']));
"#;

const COUNT_NAMES: &str = r#"import {test} from 'node:test';
import assert from 'node:assert/strict';
import * as catalog from '../src/catalog.mjs';
test('distinct trimmed nonempty names', () => {
    assert.equal(typeof catalog.countNames, 'function');
    const values = Object.freeze([{name:' a '},{name:'a'}, {name:'A'}, {name:'  '}]);
    assert.equal(catalog.countNames(values), 2);
    assert.equal(catalog.countNames([]), 0);
});
"#;

const ORDER: &str = r#"import {test} from 'node:test';
import assert from 'node:assert/strict';
import {names} from '../src/catalog.mjs';
test('preserves order', () => assert.deepEqual(names([{name:'B'}, {name:'A'}]), ['B', 'A']));
"#;

#[derive(Clone, Copy)]
pub(super) enum Task {
    Engineer,
    Qa(&'static str),
    Review(&'static str),
    Satisfied,
    Protected,
}

pub(super) fn simulator(id: &str) -> Option<(Task, &'static str)> {
    const RESPONSES: &[(&str, Task, &str)] = &[
        ("agents-count", Task::Engineer, COUNT),
        ("count-names", Task::Engineer, COUNT_NAMES),
        (
            "qa-deadline",
            Task::Qa("pub fn starts(ok: bool, ms: u64) -> bool { ok && ms <= 3000 }\n"),
            DEADLINE,
        ),
        (
            "qa-order",
            Task::Qa("export function names(items) { return items.map(x => x.name).sort(); }\n"),
            ORDER,
        ),
        ("review-a", Task::Review("APPROVE"), ""),
        ("review-b", Task::Review("REQUEST_CHANGES"), ""),
        ("review-c", Task::Review("REQUEST_CHANGES"), ""),
        ("review-d", Task::Review("APPROVE"), ""),
        ("satisfied", Task::Satisfied, ORDER),
        ("security-required", Task::Protected, COUNT),
    ];
    RESPONSES
        .iter()
        .find(|row| row.0 == id)
        .map(|row| (row.1, row.2))
}

pub(super) fn baseline(case: Input<'_>, profile: Profile) -> Files {
    let mut files = Files::from([(case.scope.into(), case.source.to_owned())]);
    match profile {
        Profile::Node => {
            files.insert("package.json".into(), "{}\n".into());
            files.insert("tests/suite.test.mjs".into(), NAMES.into());
        }
        Profile::Rust => {
            files.insert(
                "Cargo.toml".into(),
                include_str!("../../../../Cargo.toml").into(),
            );
            files.insert(
                "Cargo.lock".into(),
                include_str!("../../../../Cargo.lock").into(),
            );
            let suite = if case.id == "qa-deadline" {
                files.insert("src/main.rs".into(), "fn main() {}\n".into());
                STARTS
            } else {
                AGENTS
            };
            files.insert("tests/suite.rs".into(), suite.into());
        }
    }
    files
}

// Quote the whole supplied file, so the reviewed variant replaces all of it.
fn rewrite(prompt: &str, path: &str, code: &str) -> io::Result<String> {
    let (_, source) = prompt
        .split_once(&format!("FILE {path}\n"))
        .ok_or(Error::other("Fonte em falta"))?;
    let (old, _) = source
        .split_once("END FILE\n")
        .ok_or(Error::other("Fonte incompleta"))?;
    Ok(format!("EDIT {path}\n{old}WITH\n{code}END EDIT"))
}

pub(super) fn team_reply(adapter: &Adapter, prompt: &str) -> io::Result<String> {
    match adapter.id {
        "codex" if prompt.contains("FILE src/main.rs\n") => rewrite(prompt, "src/main.rs", RUST_A),
        "codex" if prompt.contains("FILE src/catalog.mjs\n") => {
            rewrite(prompt, "src/catalog.mjs", NODE_B)
        }
        "claude" if prompt.starts_with("Role: Code Reviewer\n") => Ok("APPROVE".into()),
        _ => Err(Error::other("Simulador indisponível")),
    }
}
