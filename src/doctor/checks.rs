use std::{
    env,
    os::unix::fs::PermissionsExt,
    process::{Command, Stdio},
};

pub fn executable(name: &str) -> Option<std::path::PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|path| {
            path.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

pub fn collision() -> bool {
    let Some(path) = executable("factory") else {
        return false;
    };
    path.canonicalize().ok() != env::current_exe().ok()
}

pub fn read(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    let value = String::from_utf8(output.stdout).ok()?;
    (output.status.success() && !value.trim().is_empty()).then(|| value.trim().to_owned())
}

pub fn git_setting(key: &str) -> Option<bool> {
    let result = Command::new("git")
        .args(["config", "--get", key])
        .output()
        .ok()?;
    match result.status.code()? {
        0 => Some(!result.stdout.iter().all(u8::is_ascii_whitespace)),
        1 => Some(false),
        _ => None,
    }
}

pub fn github() -> bool {
    Command::new("gh")
        .args(["auth", "status", "--hostname", "github.com"])
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

pub fn pressure(value: Option<&str>, en: bool) -> Option<&'static str> {
    match value? {
        "1" => Some("normal"),
        "2" => Some(if en { "warning" } else { "aviso" }),
        "4" => Some(if en { "critical" } else { "crítica" }),
        _ => None,
    }
}

pub fn metal() -> Option<String> {
    let display = read("/usr/sbin/system_profiler", &["SPDisplaysDataType"])?;
    display.lines().find_map(|line| {
        let (key, value) = line.trim().split_once(':')?;
        matches!(key, "Metal" | "Metal Support").then(|| value.trim().to_owned())
    })
}

pub fn free_space() -> Option<u64> {
    read("/bin/df", &["-Pk", "."])?
        .lines()
        .last()?
        .split_whitespace()
        .nth(3)?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_require_success_and_nonempty_output() {
        assert_eq!(read("/bin/echo", &[" ok "]).as_deref(), Some("ok"));
        assert_eq!(read("/bin/echo", &[" "]), None);
        assert_eq!(read("/bin/sh", &["-c", "echo invalid; exit 1"]), None);
    }

    #[test]
    fn denied_and_invalid_readings_are_unknown() {
        assert_eq!(pressure(None, true), None);
        assert_eq!(pressure(Some("9"), false), None);
        assert_eq!(pressure(Some("1"), true), Some("normal"));
        assert_eq!(pressure(Some("2"), false), Some("aviso"));
        assert_eq!(pressure(Some("4"), true), Some("critical"));
    }
}
