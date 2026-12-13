#[test]
fn claude_is_registered_even_when_not_installed() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_factory"))
        .env("PATH", "/nonexistent")
        .args(["agents", "list"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let listing = String::from_utf8(output.stdout).unwrap();
    assert!(listing.contains("claude: ausente (Anthropic)"));
}
