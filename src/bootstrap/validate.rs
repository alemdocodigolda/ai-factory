use super::process::{Temp, capture, output};
use super::task::Task;
use std::{
    fmt,
    fs::{self, File},
    io::{self, Error},
    path::Path,
    process::{Command, ExitStatus},
    time::Duration,
};

const PROFILE: &str = r#"
(version 1)
(deny default)
(allow process-exec process-fork sysctl-read file-read-metadata mach-lookup)
(allow signal (target children))
(allow file-read* (literal (param "RUNTIME")) (subpath (param "SOURCE")) (subpath (param "BUILD"))
    (subpath "/usr") (subpath "/bin") (subpath "/sbin") (subpath "/System")
    (subpath "/Library/Developer") (subpath "/Applications/Xcode.app")
    (subpath "/opt/homebrew/Cellar") (subpath "/opt/homebrew/opt") (subpath "/opt/homebrew/bin")
    (subpath "/private/etc") (subpath "/private/var/db") (subpath "/dev") (literal "/"))
(allow file-write* (subpath (param "BUILD")) (literal "/dev/null"))
"#;

pub(super) fn isolated(source: &Path, build: &Path) -> Command {
    with_runtime(source, build, Path::new("/usr/bin/sandbox-exec"))
}

pub(super) fn with_runtime(source: &Path, build: &Path, runtime: &Path) -> Command {
    let mut cmd = Command::new("/usr/bin/sandbox-exec");
    cmd.env_clear()
        .env("PATH", "/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin")
        .env("HOME", build)
        .env("TMPDIR", build)
        .env("CARGO_HOME", build.join("cargo"))
        .env("CARGO_TARGET_DIR", build.join("target"))
        .current_dir(source)
        .arg("-D")
        .arg(format!("SOURCE={}", source.display()))
        .arg("-D")
        .arg(format!("BUILD={}", build.display()))
        .arg("-D")
        .arg(format!("RUNTIME={}", runtime.display()))
        .args(["-p", PROFILE]);
    cmd
}

pub(super) fn tests(success: bool, output: &str) -> io::Result<usize> {
    if !success {
        return Err(Error::other("Testes isolados falharam"));
    }
    let mut count = 0;
    for line in output.lines().filter(|l| l.starts_with("test result:")) {
        let Some(rest) = line.strip_prefix("test result: ok. ") else {
            return Err(Error::other("Testes falharam"));
        };
        let (passed, results) = rest
            .split_once(" passed; ")
            .ok_or(Error::other("Resumo desconhecido"))?;
        if !results.starts_with("0 failed; 0 ignored; 0 measured; 0 filtered out;") {
            return Err(Error::other("Testes incompletos"));
        }
        count += passed.parse::<usize>().map_err(Error::other)?;
    }
    if count == 0 {
        return Err(Error::other("Nenhum teste executado"));
    }
    Ok(count)
}

/// A failed suite. The detail names compiler errors or tests and never quotes source.
#[derive(Debug)]
pub struct Failure {
    summary: &'static str,
    detail: String,
}

impl fmt::Display for Failure {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(self.summary)
    }
}
impl std::error::Error for Failure {}

impl Failure {
    pub fn error(summary: &'static str, detail: String) -> Error {
        Error::new(io::ErrorKind::InvalidData, Self { summary, detail })
    }

    pub fn detail(error: &Error) -> Option<&str> {
        let failure = error.get_ref()?.downcast_ref::<Self>()?;
        Some(&failure.detail)
    }
}

const MAX_DETAIL_LINES: usize = 20;
const MAX_DETAIL_CHARS: usize = 300;

/// Keep a few short lines, or the general cause when none applies.
pub(super) fn listed<'a>(lines: impl Iterator<Item = &'a str>, otherwise: &str) -> String {
    let kept = lines
        .take(MAX_DETAIL_LINES)
        .map(|line| line.chars().take(MAX_DETAIL_CHARS).collect())
        .collect::<Vec<String>>();
    if kept.is_empty() {
        return otherwise.into();
    }
    kept.join("\n")
}

// Cargo's short format gives one line per error, without the source around it.
fn compiler_errors(stderr: &str) -> String {
    let found = stderr.lines().filter(|line| {
        (line.starts_with("src/") || line.starts_with("tests/")) && line.contains(": error")
    });
    listed(found, "The project no longer compiles.")
}

fn suite_errors(stdout: &str, stderr: &str) -> String {
    let failed = stdout
        .lines()
        .filter(|line| line.starts_with("test ") && line.ends_with(" ... FAILED"));
    listed(failed, &compiler_errors(stderr))
}

#[derive(Debug, PartialEq)]
pub struct ResultSet {
    pub passed: usize,
    pub satisfied: bool,
}

pub fn check(source: &Path, task: Task) -> io::Result<ResultSet> {
    let build = Temp::new()?;
    let passed = suite(source, &build.path)?;
    let satisfied = probe(source, &build.path, task)?;
    Ok(ResultSet { passed, satisfied })
}

fn probe(source: &Path, build: &Path, task: Task) -> io::Result<bool> {
    let args: &[&str] = match task {
        Task::Version => &["version"],
        Task::RegisterClaude => &["agents", "list"],
    };
    let (exit, out) = capture(
        isolated(source, build)
            .arg(build.join("target/debug/factory"))
            .args(args),
        b"",
        Duration::from_secs(5),
    )?;
    match task {
        Task::Version => version(exit.code(), &out),
        Task::RegisterClaude => registration(exit.code(), &out),
    }
    .map_err(invalid_result)
}

fn invalid_result(error: Error) -> Error {
    Error::new(io::ErrorKind::InvalidData, error)
}

fn registration(code: Option<i32>, out: &str) -> io::Result<bool> {
    if code != Some(0) || !out.lines().any(|line| line.starts_with("codex: ")) {
        return Err(Error::other("Catálogo indisponível"));
    }
    Ok(out.lines().any(|line| {
        matches!(
            line,
            "claude: ausente (Anthropic)" | "claude: disponível (Anthropic)"
        )
    }))
}

/// Capture the output and the error stream separately.
fn capture_errors(
    command: &mut Command,
    limit: Duration,
) -> io::Result<(ExitStatus, String, String)> {
    let temp = Temp::new()?;
    let path = temp.path.join("errors");
    let (status, out) = output(command.stderr(File::create_new(&path)?), b"", limit)?;
    let errors = String::from_utf8_lossy(&fs::read(path)?).into_owned();
    Ok((status, out, errors))
}

pub(super) fn suite(source: &Path, build: &Path) -> io::Result<usize> {
    let cargo = || isolated(source, build);
    let short = ["--frozen", "--message-format", "short"];
    let (built, _, errors) = capture_errors(
        cargo()
            .args(["/opt/homebrew/bin/cargo", "build"])
            .args(short),
        Duration::from_secs(90),
    )?;
    if !built.success() {
        return Err(Failure::error(
            "Compilação isolada falhou",
            compiler_errors(&errors),
        ));
    }
    let (status, stdout, errors) = capture_errors(
        cargo()
            .args(["/opt/homebrew/bin/cargo", "test"])
            .args(short),
        Duration::from_secs(300),
    )?;
    if !status.success() {
        return Err(Failure::error(
            "Testes isolados falharam",
            suite_errors(&stdout, &errors),
        ));
    }
    tests(true, &stdout).map_err(invalid_result)
}

fn version(code: Option<i32>, out: &str) -> io::Result<bool> {
    match code {
        Some(2) if out.is_empty() => Ok(false),
        Some(0) if out == concat!("factory ", env!("CARGO_PKG_VERSION"), "\n") => Ok(true),
        _ => Err(Error::other("Resposta de versão inesperada")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_name_the_cause_without_source_or_private_paths() {
        let stderr = "   Compiling a v1.0.0 (/private/tmp/x)\nsrc/a.rs:1:2: warning: unused\nsrc/a.rs:3:5: error[E0308]: mismatched types\nerror: could not compile `a` (/private/tmp/x)\ntests/b.rs:1:1: error: missing";
        let compiler =
            "src/a.rs:3:5: error[E0308]: mismatched types\ntests/b.rs:1:1: error: missing";
        assert_eq!(compiler_errors(stderr), compiler);
        assert_eq!(compiler_errors(""), "The project no longer compiles.");
        let stdout = "test a ... ok\ntest b::c ... FAILED\n---- b::c stdout ----\nPRIVATE\ntest result: FAILED.";
        assert_eq!(suite_errors(stdout, stderr), "test b::c ... FAILED");
        assert_eq!(suite_errors("", stderr), compiler);
        let long = format!("src/a.rs: error {}\n", "é".repeat(400)).repeat(30);
        let short = compiler_errors(&long);
        assert_eq!(short.lines().count(), 20);
        assert!(short.lines().all(|line| line.chars().count() == 300));
    }

    #[test]
    fn rejects_empty_failed_and_partial_suites() {
        let line = "test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.0s";
        assert_eq!(super::tests(true, &format!("{line}\n{line}")).unwrap(), 4);
        assert!(super::tests(false, line).is_err());
        for bad in [
            "".into(),
            line.replace("2 passed", "0 passed"),
            line.replace("0 ignored", "1 ignored"),
            line.replace("ok.", "FAILED."),
            line.replace("0 filtered", "1 filtered"),
        ] {
            assert!(super::tests(true, &bad).is_err())
        }
    }
}

#[cfg(test)]
mod probe_tests {
    use super::*;
    #[test]
    fn checks_status_and_exact_output() {
        let right = concat!("factory ", env!("CARGO_PKG_VERSION"), "\n");
        assert!(version(Some(0), right).unwrap());
        assert!(!version(Some(2), "").unwrap());
        assert!(version(Some(0), "").is_err());
        assert!(version(Some(2), right).is_err());
        assert!(version(None, right).is_err());
    }
    #[test]
    fn invalid_checkout_never_passes() {
        let tmp = Temp::new().unwrap();
        let error = check(&tmp.path, Task::Version).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(error.to_string(), "Compilação isolada falhou");
        assert!(probe(&tmp.path, &tmp.path, Task::Version).is_err());
    }

    #[test]
    fn distinguishes_registration_from_installation() {
        let codex = "codex: ausente (OpenAI)";
        assert!(!registration(Some(0), codex).unwrap());
        for state in ["disponível", "ausente"] {
            let listing = format!("{codex}\nclaude: {state} (Anthropic)");
            assert!(registration(Some(0), &listing).unwrap());
            assert!(registration(Some(1), &listing).is_err());
        }
        assert!(registration(Some(0), "").is_err());
    }
}
