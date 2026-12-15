// Run on a trusted host with Rust and Node. The Factory copy contains Rust files only.
#[path = "../src/bootstrap/process.rs"]
mod process;
#[path = "../tests/catalogue/variants.rs"]
mod variants;

use process::{Temp, capture};
use std::{fs, process::Command, time::Duration};

fn run(command: &mut Command, expected: i32) -> String {
    let (status, out) = capture(command, b"", Duration::from_secs(30)).unwrap();
    assert_eq!(status.code(), Some(expected), "{out}");
    out
}

#[test]
fn the_count_check_detects_acceptance_of_extra_arguments() {
    let dir = Temp::new().unwrap();
    let source = dir.path.join("main.rs");
    let binary = dir.path.join("factory");
    let check = dir.path.join("check");
    run(
        Command::new("rustc")
            .env("CARGO_BIN_EXE_factory", &binary)
            .args([
                "--edition",
                "2024",
                "--test",
                "docs/examples/count.rs",
                "-o",
            ])
            .arg(&check),
        0,
    );
    for (sample, exit, expected) in [
        (variants::RUST_A, 0, "1 passed"),
        (variants::RUST_B, 101, "1 failed"),
    ] {
        fs::write(&source, sample).unwrap();
        run(Command::new("rustc").arg(&source).arg("-o").arg(&binary), 0);
        let report = run(Command::new(&check).arg("--nocapture"), exit);
        assert!(report.contains(expected));
    }
    assert_eq!(
        run(Command::new(&binary).args(["agents", "count", "extra"]), 0),
        "2\n"
    );
}

#[test]
fn the_names_check_detects_case_folding() {
    let dir = Temp::new().unwrap();
    fs::create_dir(dir.path.join("src")).unwrap();
    fs::create_dir(dir.path.join("tests")).unwrap();
    fs::copy(
        "docs/examples/count.test.mjs",
        dir.path.join("tests/count.test.mjs"),
    )
    .unwrap();
    let test = || {
        let mut node = Command::new("node");
        node.env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .current_dir(&dir.path)
            .args(["--test", "--test-reporter=tap", "tests/count.test.mjs"]);
        node
    };
    fs::write(dir.path.join("src/catalog.mjs"), variants::NODE_B).unwrap();
    assert!(run(&mut test(), 0).contains("# pass 1"));
    fs::write(dir.path.join("src/catalog.mjs"), variants::NODE_A).unwrap();
    let failure = run(&mut test(), 1);
    assert!(
        failure.contains("actual: 1") && failure.contains("expected: 2"),
        "{failure}"
    );
}
