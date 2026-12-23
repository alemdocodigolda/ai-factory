// Run on the host so the real CLI can enter the normal macOS sandbox.
include!("../tests/planning.rs");

fn proposal(p: &Project) -> String {
    let both = "codex@OpenAI,claude@Anthropic";
    let out = p
        .cli()
        .args(["recommend", "planned", "--allow", both, "--limit", both])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(!p.0.join("calls").exists());
    String::from_utf8(out.stdout).unwrap()
}

fn run_stage(p: &Project, estimate: &str, step: &str, cmd: &mut Command) {
    let count = || {
        fs::read_to_string(p.0.join("calls"))
            .unwrap_or_default()
            .lines()
            .count()
    };
    let before = count();
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let observed = count() - before;
    let summary = estimate
        .lines()
        .find(|line| line.starts_with(&format!("{step} entries=")))
        .unwrap();
    assert!(
        summary.ends_with(&format!("max_calls={observed}")),
        "{summary}"
    );
}

#[test]
fn host_planned_limits_match_real_dispatch_and_an_already_satisfied_base_stops() {
    let p = Project::new();
    let forecast = proposal(&p);
    for (name, data) in [
        (
            "Cargo.toml",
            "[package]\nname='limits'\nversion='1.0.0'\nedition='2024'\n[workspace]\n",
        ),
        (
            "Cargo.lock",
            "version = 4\n[[package]]\nname = \"limits\"\nversion = \"1.0.0\"\n",
        ),
        ("src/lib.rs", "pub fn count(x:u8)->u8 { x }\n"),
        (
            "tests/basic.rs",
            "#[test] fn known(){assert_eq!(limits::count(0),0);}",
        ),
        (
            "manual.rs",
            "#[test] fn existing(){assert_eq!(limits::count(2),2);}",
        ),
    ] {
        fs::write(p.0.join(name), data).unwrap();
    }
    run_stage(
        &p,
        &forecast,
        "plan",
        p.plan("rust", FULL).env("CLAUDE", "APPROVE\nsrc/lib.rs"),
    );
    let file = &p.plans()[0];
    let dir = file.parent().unwrap();
    let test = "ACCEPTANCE\n#[test] fn doubles(){assert_eq!(limits::count(2),4);}";
    run_stage(
        &p,
        &forecast,
        "qa",
        p.stage("qa", FULL, dir)
            .env("CODEX", test)
            .args(["--approve", &digest(file)]),
    );
    let review = digest(&dir.join("review.txt"));
    run_stage(
        &p,
        &forecast,
        "run",
        p.stage("run", DEFAULT, dir)
            .env(
                "CODEX",
                "EDIT src/lib.rs\npub fn count(x:u8)->u8 { x }\nWITH\npub fn count(x:u8)->u8 { x * 2 }\nEND EDIT",
            )
            .env("CLAUDE", "APPROVE")
            .args(["--approve", &review]),
    );
    let calls = read(p.0.join("calls"));
    assert_eq!(calls, "codex\nclaude\ncodex\ncodex\nclaude\n");
    let manual = p
        .cli()
        .args([
            "run",
            "--project",
            ".",
            "--preset",
            "default",
            "--accept",
            "manual.rs",
            "--file",
            "src/lib.rs",
            "keep",
        ])
        .output()
        .unwrap();
    assert!(manual.status.success(), "{manual:?}");
    assert!(
        String::from_utf8(manual.stdout)
            .unwrap()
            .contains("already_satisfied")
    );
    assert_eq!(read(p.0.join("calls")), calls);
    assert_eq!(
        read(p.0.join("src/lib.rs")),
        "pub fn count(x:u8)->u8 { x }\n"
    );
}
