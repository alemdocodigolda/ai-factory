use super::{selection::*, *};

const ROUTES: &str = "codex@OpenAI,claude@Anthropic";

pub(super) fn args() -> Vec<&'static str> {
    vec![
        "arena",
        "--max-calls",
        "3",
        "--slots",
        "2",
        "--allow",
        ROUTES,
        "--limit",
        ROUTES,
        "--share-diffs",
        "claude@Anthropic",
        "--option",
        "Return one directly",
        "--option",
        "Use a named constant",
        "--project",
        ".",
        "--preset",
        "default",
        "--accept",
        "case.mjs",
        "--file",
        "src/a.mjs",
        "Return one when asked",
    ]
}

pub(super) fn setup() -> Project {
    let p = project();
    fs::write(
        p.0.join("src/a.mjs"),
        "import assert from 'node:assert/strict';\nassert.ok(true);\nexport const value = 0;\n",
    )
    .unwrap();
    let test = p.0.join("case.mjs");
    fs::write(&test,"import test from 'node:test';\nimport assert from 'node:assert/strict';\nimport {value} from '../src/a.mjs';\ntest('PRIVATE_ACCEPTANCE',()=>assert.equal(value,1));\n").unwrap();
    fs::set_permissions(test, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(
        p.0.join("bin/codex"),
        r#"#!/bin/sh
set -eu
input=$(/bin/cat)
case "$input" in
    *"seat=a"*) seat=a; answer="$FIRST";;
    *"seat=b"*) seat=b; answer="$SECOND";;
    *) exit 20;;
esac
echo "$seat" >> "$HOME/calls"
printf '%s' "$input" > "$HOME/input-$seat"
pwd > "$HOME/dir-$seat"
printf '%s' "$answer"
"#,
    )
    .unwrap();
    p
}

#[test]
fn arena_preview_seals_same_base_and_checks_without_starting_clients() {
    let p = setup();
    let args = args();
    let out = result(p.cli().arg("preview").args(&args), 0);
    for marker in [
        "stage=arena",
        "calls=3",
        "mode=parallel",
        "max_concurrency=2",
        "base_sha256=",
        "acceptance_sha256=",
        "profile=Node checks=suite,acceptance quality=unsupported",
        "cost=unknown",
        "scope=src/a.mjs destination=codex@OpenAI",
        "scope=eligible-diffs destination=claude@Anthropic",
        "criteria=result,compatibility,security,cost,maintenance",
    ] {
        assert!(out.contains(marker), "{out}");
    }
    for private in [
        "PRIVATE_ACCEPTANCE",
        "assert.ok",
        "Return one directly",
        "Use a named constant",
    ] {
        assert!(!out.contains(private));
    }
    let hash = value(&out, "selection_sha256=");
    assert_eq!(hash, preview(&p, &args));
    for (pos, value) in [
        (2, "2"),
        (2, "4"),
        (4, "3"),
        (6, "claude@Anthropic"),
        (8, "codex@OpenAI"),
        (10, "codex@OpenAI"),
        (11, "--guess"),
        (13, "--skip"),
        (12, ""),
        (14, "Return one directly"),
        (22, "tests/private.mjs"),
    ] {
        let mut changed = args.clone();
        changed[pos] = value;
        result(p.cli().arg("preview").args(&changed), 1);
        result(&mut command(&p, hash, &changed), 1);
    }
    for (pos, value) in [(4, "1"), (12, "New design"), (23, "Use two instead")] {
        let mut changed = args.clone();
        changed[pos] = value;
        result(&mut command(&p, hash, &changed), 1);
    }
    for file in ["case.mjs", "src/a.mjs", "tests/private.mjs"] {
        let path = p.0.join(file);
        let before = read(&path);
        fs::write(&path, format!("{before}\n")).unwrap();
        result(&mut command(&p, hash, &args), 1);
        fs::write(&path, before).unwrap();
    }
    assert!(!p.0.join("calls").exists() && !p.0.join(".factory").exists());
}

#[test]
fn arena_requires_distinct_bounded_options_and_a_private_case() {
    let p = setup();
    let mut args = args();
    let boundary = "é".repeat(1000);
    let bad = "é".repeat(1001);
    args[12] = &boundary;
    preview(&p, &args);
    for value in ["  ", "a\nb", "Use a named constant ", &bad] {
        args[12] = value;
        result(p.cli().arg("preview").args(&args), 1);
    }
    args[12] = "design";
    for index in [9, 11, 13] {
        let mut copy = args.clone();
        copy[index] = "--not-allowed";
        result(p.cli().arg("preview").args(copy), 1);
    }
    result(p.cli().arg("preview").args(&args[..10]), 1);
    let mut external = args.clone();
    external.pop();
    external.extend(["--issue", "13"]);
    result(p.cli().arg("preview").args(external), 1);
    let test = p.0.join("case.mjs");
    fs::set_permissions(&test, fs::Permissions::from_mode(0o644)).unwrap();
    result(p.cli().arg("preview").args(&args), 1);
    fs::set_permissions(&test, fs::Permissions::from_mode(0o600)).unwrap();
    fs::copy(&test, p.0.join("src/a.mjs")).unwrap();
    result(p.cli().arg("preview").args(&args), 1);
    assert!(!p.0.join("calls").exists() && !p.0.join(".factory").exists());
}
