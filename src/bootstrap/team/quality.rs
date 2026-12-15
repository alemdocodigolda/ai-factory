mod rust;

use super::{
    Files, Profile, Run,
    evidence::{field, require},
    project,
};
use std::io::{self, Error, Write};

#[derive(Default, Debug)]
pub(super) struct Summary {
    pub functions: usize,
    pub coverage: f64,
    pub crap: f64,
    pub duplicates: usize,
    pub killed: usize,
    pub survived: usize,
    pub uncovered: usize,
}

impl Summary {
    fn executed(&self) -> io::Result<usize> {
        self.killed
            .checked_add(self.survived)
            .ok_or(Error::other("Contagem inválida"))
    }

    fn scores(&self) -> io::Result<()> {
        require(self.functions > 0, "Sem funções medidas")?;
        require((0.0..=100.0).contains(&self.coverage), "Cobertura inválida")?;
        require(self.crap.is_finite() && self.crap >= 1.0, "CRAP inválido")
    }

    fn read(report: &str) -> io::Result<Self> {
        fn number<T: std::str::FromStr>(report: &str, key: &str) -> io::Result<T> {
            field(report, key)?
                .parse()
                .map_err(|_| Error::other("Métrica inválida"))
        }
        Ok(Self {
            functions: number(report, "quality_functions")?,
            coverage: number(report, "quality_coverage")?,
            crap: number(report, "quality_crap_max")?,
            duplicates: number(report, "quality_duplicates")?,
            killed: number(report, "quality_killed")?,
            survived: number(report, "quality_survived")?,
            uncovered: number(report, "quality_uncovered")?,
        })
    }

    fn consistent(&self, report: &str) -> io::Result<()> {
        self.scores()?;
        require(
            self.executed()?.to_string() == field(report, "quality_executed")?,
            "Contagens inconsistentes",
        )?;
        require(
            self.verdict() == field(report, "quality")?,
            "Veredito inconsistente",
        )
    }

    pub(super) fn verdict(&self) -> &'static str {
        if self.crap >= 10.0 {
            return "failed";
        }
        if self.duplicates > 0 || self.survived > 0 || self.uncovered > 0 {
            return "review";
        }
        if self.killed == 0 || self.coverage == 0.0 {
            return "unavailable";
        }
        "passed"
    }

    fn save(&self, out: &mut impl Write) -> io::Result<()> {
        writeln!(
            out,
            "quality_functions={}\nquality_coverage={}\nquality_crap_max={}\nquality_duplicates={}",
            self.functions, self.coverage, self.crap, self.duplicates
        )?;
        writeln!(
            out,
            "quality_executed={}\nquality_killed={}\nquality_survived={}\nquality_uncovered={}",
            self.executed()?,
            self.killed,
            self.survived,
            self.uncovered
        )?;
        writeln!(out, "quality={}", self.verdict())
    }
}

pub(super) fn bound(report: &str) -> io::Result<Summary> {
    for (proof, key) in [
        ("quality_base_sha256", "base_sha256"),
        ("quality_candidate_sha256", "candidate_sha256"),
        ("quality_test_sha256", "acceptance_sha256"),
    ] {
        let hash = field(report, key)?;
        require(
            hash.len() == 64
                && hash.bytes().all(|b| b.is_ascii_hexdigit())
                && field(report, proof)? == hash,
            "Qualidade de outra proposta",
        )?;
    }
    let summary = Summary::read(report)?;
    summary.consistent(report)?;
    Ok(summary)
}

pub(super) fn approved(report: &str) -> io::Result<()> {
    require(
        bound(report)?.verdict() == "passed",
        "Qualidade por resolver",
    )
}

impl Run<'_> {
    pub(super) fn quality(
        &self,
        files: &Files,
        passed: usize,
        out: &mut impl Write,
    ) -> io::Result<()> {
        if self.profile != Profile::Rust {
            return writeln!(out, "quality=unsupported");
        }
        writeln!(
            out,
            "quality_base_sha256={}\nquality_candidate_sha256={}\nquality_test_sha256={}",
            project::digest(&self.base)?,
            project::digest(files)?,
            project::sha256(self.test.as_bytes())?
        )?;
        match rust::measure(self, files, passed) {
            Ok(summary) => summary.save(out),
            Err(_) => writeln!(out, "quality=unavailable"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_needs_a_complete_matching_verdict() {
        let digest = "a".repeat(64);
        let keys = [
            "base_sha256",
            "candidate_sha256",
            "acceptance_sha256",
            "quality_base_sha256",
            "quality_candidate_sha256",
            "quality_test_sha256",
        ];
        let binding: String = keys.iter().map(|k| format!("{k}={digest}\n")).collect();
        let ok = || Summary {
            functions: 1,
            coverage: 100.,
            crap: 9.9999,
            killed: 2,
            ..Summary::default()
        };
        for (result, expected) in [
            (ok(), "passed"),
            (
                Summary {
                    crap: 1.0,
                    killed: 1,
                    ..ok()
                },
                "passed",
            ),
            (Summary { crap: 10., ..ok() }, "failed"),
            (
                Summary {
                    duplicates: 1,
                    ..ok()
                },
                "review",
            ),
            (
                Summary {
                    uncovered: 1,
                    ..ok()
                },
                "review",
            ),
            (
                Summary {
                    survived: 1,
                    ..ok()
                },
                "review",
            ),
            (Summary { killed: 0, ..ok() }, "unavailable"),
            (
                Summary {
                    coverage: 0.,
                    ..ok()
                },
                "unavailable",
            ),
        ] {
            let mut out = Vec::new();
            result.save(&mut out).unwrap();
            let report = format!("{binding}{}", String::from_utf8(out).unwrap());
            assert_eq!(bound(&report).unwrap().verdict(), expected);
            assert_eq!(approved(&report).is_ok(), expected == "passed");
            assert!(bound(&report.replace("quality_executed=", "quality_executed=100")).is_err());
            assert!(
                bound(&report.replace("quality_base_sha256=", "quality_base_sha256=b")).is_err()
            );
            assert!(bound(&report.replace(&digest, "short")).is_err());
            assert!(bound(&report.replace(&digest, &"Z".repeat(64))).is_err());
        }
    }
}
