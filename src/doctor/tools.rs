use super::checks;
const SYSTEM: &[&str] = &[
    "git", "gh", "brew", "rustc", "cargo", "python3", "node", "go", "uv",
];
const ENGINES: &[&str] = &["ollama", "mlx_lm.generate", "omlx", "lms", "llama-server"];
const DISCOVERY_ONLY: &[&str] = &["opencode", "droid", "aider", "cline", "openhands"];

pub fn report(tr: fn(&'static str, &'static str) -> &'static str) {
    for name in SYSTEM
        .iter()
        .chain(ENGINES)
        .copied()
        .chain(crate::bootstrap::agent_ids())
        .chain(DISCOVERY_ONLY.iter().copied())
    {
        let state = if checks::executable(name).is_some() {
            tr("encontrado", "found")
        } else {
            tr("ausente", "missing")
        };
        println!("{name}: {state}");
    }
    if checks::collision() {
        println!(
            "{}",
            tr(
                "factory já existe no PATH. Use ./target/debug/ai-factory para evitar substituições.",
                "factory is on PATH. Use ./target/debug/ai-factory to avoid overwriting it."
            )
        );
    }
}
