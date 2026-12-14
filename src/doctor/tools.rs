use super::checks;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const SYSTEM: &[&str] = &[
    "git", "gh", "brew", "rustc", "cargo", "python3", "node", "go", "uv",
];
const ENGINES: &[&str] = &["ollama", "mlx_lm.generate", "omlx", "lms", "llama-server"];
const DISCOVERY_ONLY: &[&str] = &["opencode", "droid", "aider", "cline", "openhands"];

fn node_starts(path: &Path) -> bool {
    let deadline = Instant::now() + Duration::from_secs(2);
    let Ok(mut child) = Command::new(path)
        .arg("--version")
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };

    loop {
        let status = child.try_wait();
        // A zero duration is still on the deadline. None means it has passed.
        let remaining = deadline.checked_duration_since(Instant::now());
        match (status, remaining) {
            (Ok(Some(exit)), time_left) => return exit.success() && time_left.is_some(),
            (Ok(None), Some(wait)) => std::thread::sleep(wait.min(Duration::from_millis(10))),
            _ => break,
        }
    }

    let _ = child.kill();
    let _ = child.wait();
    false
}

pub fn report(tr: fn(&'static str, &'static str) -> &'static str) {
    for name in SYSTEM
        .iter()
        .chain(ENGINES)
        .copied()
        .chain(crate::bootstrap::agent_ids())
        .chain(DISCOVERY_ONLY.iter().copied())
    {
        let state = match checks::executable(name) {
            None => tr("ausente", "missing"),
            Some(path) if name == "node" => {
                if node_starts(&path) {
                    tr("operacional", "operational")
                } else {
                    tr("falhou ao iniciar", "failed to start")
                }
            }
            Some(_) => tr("encontrado", "found"),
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
