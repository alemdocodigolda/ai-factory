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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Profile {
    Rust,
    Node,
}

impl Profile {
    pub fn from_test(test: &Path) -> Option<Self> {
        match test.extension()?.to_str()? {
            "rs" => Some(Self::Rust),
            "mjs" => Some(Self::Node),
            _ => None,
        }
    }

    pub fn snapshot(self, root: &Path) -> io::Result<Files> {
        match self {
            Self::Rust => project::collect(root, "rs", &["Cargo.toml", "Cargo.lock"]),
            Self::Node => project::collect(root, "mjs", &["package.json"]),
        }
    }

    pub fn check(self, source: &Path, test: &str) -> io::Result<ResultSet> {
        let build = Temp::new()?;
        let passed = match self {
            Self::Rust => validate::suite(source, &build.path)?,
            Self::Node => node(source, &build.path, None)?.0,
        };
        let satisfied = self.acceptance(source, test)?;
        Ok(ResultSet { passed, satisfied })
    }

    fn acceptance(self, source: &Path, test: &str) -> io::Result<bool> {
        let witness = match self {
            Self::Rust => "tests/factory_acceptance.rs",
            Self::Node => "tests/factory_acceptance.test.mjs",
        };
        let probe = Temp::new()?;
        let path = probe.path.join("input");
        let mut files = self.snapshot(source)?;
        if files.insert(witness.into(), test.into()).is_some() {
            return Err(Error::other("Nome de teste reservado"));
        }
        project::save(&path, &files)?;
        self.probe(&path, witness)
    }

    fn probe(self, path: &Path, witness: &str) -> io::Result<bool> {
        let build = Temp::new()?;
        match self {
            Self::Node => Ok(node(path, &build.path, Some(witness))?.1),
            Self::Rust => {
                let (exit, out) = capture(
                    validate::isolated(path, &build.path).args([
                        "/opt/homebrew/bin/cargo",
                        "test",
                        "--frozen",
                        "--test",
                        "factory_acceptance",
                    ]),
                    b"",
                    Duration::from_secs(90),
                )?;
                rust_verdict(exit.code(), &out)
            }
        }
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

fn node(source: &Path, build: &Path, witness: Option<&str>) -> io::Result<(usize, bool)> {
    let runtime = crate::doctor::checks::executable("node")
        .ok_or(Error::other("Node indisponível"))?
        .canonicalize()?;
    let mut command = validate::with_runtime(source, build, &runtime);
    command.arg(runtime).args(["--test", "--test-reporter=tap"]);
    command.arg(witness.unwrap_or("tests/**/*.test.mjs"));
    let (status, out) = capture(&mut command, b"", Duration::from_secs(90))?;
    tap(status.code(), &out, witness.is_some())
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
}
