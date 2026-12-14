use super::checks;
use std::ffi::{CString, c_char, c_int};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const SYSTEM: &[&str] = &[
    "git", "gh", "brew", "rustc", "cargo", "python3", "node", "go", "uv",
];
const ENGINES: &[&str] = &["ollama", "mlx_lm.generate", "omlx", "lms", "llama-server"];
const DISCOVERY_ONLY: &[&str] = &["opencode", "droid", "aider", "cline", "openhands"];

const SIGKILL: c_int = 9;

unsafe extern "C" {
    fn execve(path: *const c_char, argv: *const *const c_char, envp: *const *const c_char)
    -> c_int;
    fn killpg(pgrp: c_int, sig: c_int) -> c_int;
}

fn node_starts(path: &Path) -> io::Result<bool> {
    let deadline = Instant::now() + Duration::from_secs(2);
    let executable = CString::new(path.as_os_str().as_bytes())?;
    let mut command = Command::new(path);
    command
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);

    // Execute the selected path directly, without a PATH search or shell fallback.
    // SAFETY: The path is allocated before fork and owned by the closure.
    // Both pointer arrays are null-terminated and live through execve.
    // After fork, use only stack storage, async-signal-safe execve and errno.
    unsafe {
        command.pre_exec(move || {
            let path = executable.as_ptr();
            let argv = [path, c"--version".as_ptr(), std::ptr::null()];
            let envp = [std::ptr::null()];
            execve(path, argv.as_ptr(), envp.as_ptr());
            Err(io::Error::last_os_error())
        });
    }

    let mut child = command.spawn()?;
    loop {
        // On error the child's status is unknown. Do not signal its group.
        let status = child.try_wait()?;
        // A zero duration is still on the deadline. None means it has passed.
        let remaining = deadline.checked_duration_since(Instant::now());
        match (status, remaining) {
            (Some(exit), time_left) => return Ok(exit.success() && time_left.is_some()),
            (None, Some(wait)) => std::thread::sleep(wait.min(Duration::from_millis(10))),
            (None, None) => break,
        }
    }

    // SAFETY: process_group(0) made the child leader of its own group.
    // try_wait confirmed it was running, and its unreaped PID cannot be reused.
    unsafe {
        killpg(child.id() as c_int, SIGKILL);
    }
    let _ = child.kill();
    let _ = child.wait();
    Ok(false)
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
                if node_starts(&path).unwrap_or(false) {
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
