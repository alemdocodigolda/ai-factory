use super::super::{
    Files, ResultSet,
    process::{Temp, capture},
    project, validate,
};
use std::{
    io::{self, Error},
    path::Path,
    time::Duration,
};

/// Cargo also reads the configuration of every folder above, which the isolated checks close.
fn own_configuration(root: &Path) -> io::Result<()> {
    let root = root.canonicalize()?;
    let found = root
        .ancestors()
        .flat_map(|dir| ["config.toml", "config"].map(|name| dir.join(".cargo").join(name)))
        .any(|path| path.symlink_metadata().is_ok());
    if found {
        return Err(super::stops::CARGO.error());
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Profile {
    Rust,
    Node,
}

impl Profile {
    pub(super) fn parse(value: &str) -> Option<Self> {
        match value {
            "rust" => Some(Self::Rust),
            "node" => Some(Self::Node),
            _ => None,
        }
    }

    pub fn from_test(test: &Path) -> Option<Self> {
        match test.extension()?.to_str()? {
            "rs" => Some(Self::Rust),
            "mjs" => Some(Self::Node),
            _ => None,
        }
    }

    pub(super) fn manifests(self) -> &'static [&'static str] {
        match self {
            Self::Rust => &["Cargo.toml", "Cargo.lock"],
            Self::Node => &["package.json"],
        }
    }

    pub(super) fn extension(self) -> &'static str {
        if self == Self::Rust { "rs" } else { "mjs" }
    }

    /// Existing files to send, plus the new paths of this language that may be created.
    pub(super) fn scope(self, base: &Files, files: &[&str], new: &[&str]) -> io::Result<Files> {
        let mut selected = super::scope::select(base, files)?;
        let ext = std::ffi::OsStr::new(self.extension());
        super::evidence::require(
            new.iter()
                .all(|name| Path::new(name).extension() == Some(ext)),
            "Ficheiro novo fora do perfil",
        )?;
        super::scope::create(base, &mut selected, new)?;
        Ok(selected)
    }

    pub fn snapshot(self, root: &Path) -> io::Result<Files> {
        if self == Self::Rust {
            own_configuration(root)?;
        }
        project::collect(root, self.extension(), self.manifests())
    }

    pub fn check(self, source: &Path, test: &str) -> io::Result<ResultSet> {
        self.check_at(source, test, None)
    }

    pub(super) fn check_at(
        self,
        source: &Path,
        test: &str,
        assertion: Option<usize>,
    ) -> io::Result<ResultSet> {
        let build = Temp::new()?;
        let passed = match self {
            Self::Rust => validate::suite(source, &build.path)?,
            Self::Node => node_suite(source, &build.path)?,
        };
        let satisfied = self.acceptance(self.snapshot(source)?, test, assertion)?;
        Ok(ResultSet { passed, satisfied })
    }

    pub(super) fn acceptance(
        self,
        mut files: Files,
        test: &str,
        assertion: Option<usize>,
    ) -> io::Result<bool> {
        let witness = match self {
            Self::Rust => "tests/factory_acceptance.rs",
            Self::Node => "tests/factory_acceptance.test.mjs",
        };
        let probe = Temp::new()?;
        let path = probe.path.join("input");
        if files.insert(witness.into(), test.into()).is_some() {
            return Err(Error::other("Nome de teste reservado"));
        }
        project::save(&path, &files)?;
        let (status, out) = self.probe(&path, witness)?;
        self.verdict(status.code(), &out, witness, assertion)
    }

    fn probe(self, path: &Path, witness: &str) -> io::Result<(std::process::ExitStatus, String)> {
        let build = Temp::new()?;
        match self {
            Self::Node => node(path, &build.path, witness),
            Self::Rust => capture(
                validate::isolated(path, &build.path).args([
                    "/opt/homebrew/bin/cargo",
                    "test",
                    "--frozen",
                    "--test",
                    "factory_acceptance",
                ]),
                b"",
                Duration::from_secs(90),
            ),
        }
    }

    fn verdict(
        self,
        code: Option<i32>,
        out: &str,
        witness: &str,
        assertion: Option<usize>,
    ) -> io::Result<bool> {
        let passed = match self {
            Self::Node => tap(code, out, true)?.1,
            Self::Rust => rust_verdict(code, out)?,
        };
        if !passed && let Some(line) = assertion {
            super::evidence::require(
                self.at_assertion(out, witness, line),
                "A falha não identifica a asserção revista",
            )?;
        }
        Ok(passed)
    }

    fn at_assertion(self, output: &str, witness: &str, line: usize) -> bool {
        let location = format!("{witness}:{line}:");
        match self {
            Self::Rust => output
                .lines()
                .zip(output.lines().skip(1))
                .any(|(panic, detail)| {
                    panic.starts_with("thread '")
                        && panic.contains(&format!("panicked at {location}"))
                        && detail.starts_with("assertion ")
                }),
            Self::Node => {
                output.lines().any(|s| s.trim() == "code: 'ERR_ASSERTION'")
                    && output
                        .split_once("\n  stack: |-\n")
                        .and_then(|(_, stack)| stack.lines().next())
                        .is_some_and(|frame| frame.contains(&format!("/{location}")))
            }
        }
    }
}

pub(super) fn criterion(fault: Option<io::Result<bool>>) -> &'static str {
    match fault {
        Some(Ok(false)) => "verified",
        Some(Ok(true)) => "insufficient",
        _ => "inconclusive",
    }
}

fn rust_verdict(code: Option<i32>, output: &str) -> io::Result<bool> {
    const RED: &str =
        "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out;";
    match code {
        Some(0) if validate::tests(true, output)? == 1 => Ok(true),
        Some(101) if output.lines().any(|line| line.starts_with(RED)) => Ok(false),
        _ => Err(Error::other("Teste de aceitação Rust inválido")),
    }
}

fn node(
    source: &Path,
    build: &Path,
    pattern: &str,
) -> io::Result<(std::process::ExitStatus, String)> {
    let runtime = crate::doctor::checks::executable("node")
        .ok_or(Error::other("Node indisponível"))?
        .canonicalize()?;
    let mut command = validate::with_runtime(source, build, &runtime);
    // Homebrew Node reads a global OpenSSL file that the sandbox denies.
    command.env("OPENSSL_CONF", "/dev/null");
    command.arg(runtime).args(["--test", "--test-reporter=tap"]);
    command.arg(pattern);
    capture(&mut command, b"", Duration::from_secs(90))
}

fn node_suite(source: &Path, build: &Path) -> io::Result<usize> {
    let (status, out) = node(source, build, "tests/**/*.test.mjs")?;
    if status.code() == Some(1) {
        return Err(validate::Failure::error(
            "Testes Node falharam",
            failed_names(&out),
        ));
    }
    Ok(tap(status.code(), &out, false)?.0)
}

fn failed_names(output: &str) -> String {
    let failed = output
        .lines()
        .map(str::trim_start)
        .filter(|line| line.starts_with("not ok "));
    validate::listed(failed, "The project tests failed.")
}

fn tap_count(output: &str, key: &str) -> io::Result<usize> {
    output
        .lines()
        .rev()
        .find_map(|s| s.strip_prefix(key))
        .ok_or(Error::other("Resumo TAP em falta"))?
        .parse()
        .map_err(Error::other)
}

fn tap(code: Option<i32>, output: &str, probe: bool) -> io::Result<(usize, bool)> {
    // Node reports a file with no registered tests as one synthetic subtest.
    if output
        .lines()
        .any(|line| line.starts_with("# Subtest: tests/") && line.ends_with(".mjs"))
    {
        return Err(Error::other("Ficheiro sem testes Node válidos"));
    }
    let count = |key: &str| tap_count(output, key);
    for key in ["# cancelled ", "# skipped ", "# todo "] {
        if count(key)? != 0 {
            return Err(Error::other("Testes Node incompletos"));
        }
    }
    let results = (
        code,
        count("# tests ")?,
        count("# pass ")?,
        count("# fail ")?,
    );
    verdict(results, probe)
}

fn verdict(results: (Option<i32>, usize, usize, usize), probe: bool) -> io::Result<(usize, bool)> {
    match results {
        (Some(0), n, passed, 0) if n > 0 && n == passed && (!probe || n == 1) => Ok((n, true)),
        (Some(1), 1, 0, 1) if probe => Ok((0, false)),
        _ => Err(Error::other("Resultados Node inválidos")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cargo_configuration_in_or_above_the_project_is_refused() {
        let temp = Temp::new().unwrap();
        let root = temp.path.join("project");
        project::save(
            &root,
            &[
                "Cargo.toml",
                "Cargo.lock",
                "package.json",
                "src/a.rs",
                "tests/a.rs",
            ]
            .map(|name| (name.into(), String::new()))
            .into(),
        )
        .unwrap();
        assert!(Profile::Rust.snapshot(&root).is_ok());
        for dir in [&root, &temp.path] {
            for name in ["config.toml", "config"] {
                let cargo = dir.join(".cargo");
                std::fs::create_dir(&cargo).unwrap();
                std::fs::write(cargo.join(name), "").unwrap();
                let error = Profile::Rust.snapshot(&root).unwrap_err().to_string();
                assert!(error.contains(".cargo/config.toml"), "{error}");
                assert!(Profile::Node.snapshot(&root).is_ok());
                std::fs::remove_dir_all(cargo).unwrap();
            }
        }
    }

    #[test]
    fn acceptance_must_be_one_real_rust_test() {
        let green = "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;";
        let red = "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out;";
        assert!(rust_verdict(Some(0), green).unwrap());
        assert!(!rust_verdict(Some(101), red).unwrap());
        assert!(rust_verdict(Some(101), "").is_err());
        assert!(rust_verdict(Some(1), red).is_err());
        assert!(rust_verdict(Some(0), &green.replace("1 passed", "2 passed")).is_err());
        assert!(rust_verdict(Some(101), &red.replace("0 ignored", "1 ignored")).is_err());
    }

    #[test]
    fn rejects_empty_incomplete_and_inconsistent_tap() {
        let green = "# Subtest: a\nok 1 - a\n  type: 'test'\n# tests 1\n# pass 1\n# fail 0\n# cancelled 0\n# skipped 0\n# todo 0";
        let red = green
            .replace("ok 1", "not ok 1")
            .replace("pass 1", "pass 0")
            .replace("fail 0", "fail 1");
        assert_eq!(tap(Some(0), green, true).unwrap(), (1, true));
        let named = green.replace("Subtest: a", "Subtest: tests/count words");
        assert_eq!(tap(Some(0), &named, true).unwrap(), (1, true));
        assert_eq!(tap(Some(1), &red, true).unwrap(), (0, false));
        assert!(tap(Some(1), &red, false).is_err());
        assert!(tap(Some(0), &red, true).is_err());
        assert!(tap(None, green, false).is_err());
        let two = green
            .replace("tests 1", "tests 2")
            .replace("pass 1", "pass 2");
        assert_eq!(tap(Some(0), &two, false).unwrap(), (2, true));
        assert!(tap(Some(0), &two, true).is_err());
        for bad in [
            "".to_string(),
            green.replace("tests 1", "tests 2"),
            green
                .replace("tests 1", "tests 0")
                .replace("pass 1", "pass 0"),
            green.replace("cancelled 0", "cancelled 1"),
            green.replace("skipped 0", "skipped 1"),
            green.replace("todo 0", "todo 1"),
            green.replace("Subtest: a", "Subtest: tests/empty.test.mjs"),
        ] {
            assert!(tap(Some(0), &bad, false).is_err(), "{bad}");
        }
    }

    #[test]
    fn failed_node_tests_are_named_without_their_diagnostics() {
        let out = "    not ok 1 - inner\n      error: PRIVATE\nnot ok 1 - outer\nok 2 - fine";
        assert_eq!(failed_names(out), "not ok 1 - inner\nnot ok 1 - outer");
        assert_eq!(failed_names(""), "The project tests failed.");
    }

    #[test]
    fn rust_probe_requires_the_reviewed_assertion_failure() {
        let path = "tests/factory_acceptance.rs";
        let red = "thread 'case' (42) panicked at tests/factory_acceptance.rs:10:2:\nassertion failed: x\ntest result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out;";
        let check = |text: &str| Profile::Rust.verdict(Some(101), text, path, Some(10));
        assert!(!check(red).unwrap());
        for other in [
            red.replace(":10:", ":100:"),
            red.replace("assertion failed", "unrelated panic"),
            red.replace("thread 'case'", "message"),
        ] {
            assert!(check(&other).is_err());
        }
        assert!(!Profile::Rust.verdict(Some(101), red, path, None).unwrap());
    }

    #[test]
    fn node_probe_requires_the_assertion_code_and_first_stack_frame() {
        let path = "tests/factory_acceptance.test.mjs";
        let red = "  code: 'ERR_ASSERTION'\n  stack: |-\n    at (file:///tmp/tests/factory_acceptance.test.mjs:4:8)\n# tests 1\n# pass 0\n# fail 1\n# cancelled 0\n# skipped 0\n# todo 0";
        let check = |text: &str| Profile::Node.verdict(Some(1), text, path, Some(4));
        assert!(!check(red).unwrap());
        assert!(check(&red.replace("ERR_ASSERTION", "ERR_OTHER")).is_err());
        assert!(check(&red.replace("    at", "    function\n    at")).is_err());
        let passed = red.replace("pass 0", "pass 1").replace("fail 1", "fail 0");
        assert!(
            Profile::Node
                .verdict(Some(0), &passed, path, Some(1))
                .unwrap()
        );
        let two = passed
            .replace("tests 1", "tests 2")
            .replace("pass 1", "pass 2");
        assert!(Profile::Node.verdict(Some(0), &two, path, Some(1)).is_err());
    }
}
