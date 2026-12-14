#[test]
fn counts_registered_agents_without_running_them() {
    let run = |args: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_factory"))
            .env("PATH", "/nonexistent")
            .args(args)
            .output()
            .unwrap()
    };
    let listed = run(&["agents", "list"]);
    assert!(listed.status.success());
    let count = run(&["agents", "count"]);
    assert!(count.status.success());
    assert_eq!(
        String::from_utf8(count.stdout).unwrap(),
        format!(
            "{}\n",
            String::from_utf8(listed.stdout).unwrap().lines().count()
        )
    );
    assert!(count.stderr.is_empty());
    assert_eq!(run(&["agents", "count", "extra"]).status.code(), Some(2));
    assert!(
        String::from_utf8(run(&["--help"]).stdout)
            .unwrap()
            .contains("factory agents count")
    );
}
