use super::{Profile, Run, Temp, private, project, scope};
use crate::bootstrap::team::{Files, quality, review};
use std::io::{self, Write};

pub(super) struct Candidate {
    pub(super) status: &'static str,
    pub(super) patch: Option<String>,
    proof: String,
}

// Conservative guard for embedded checks and test-only execution. This does not prove equivalence.
fn controls(text: &str) -> Vec<&str> {
    const MARKERS: &[&str] = &[
        "assert",
        "panic!",
        "ensure!",
        "throw",
        "#[test",
        "cfg(",
        "cfg!",
        "test(",
        "test.",
        "node:test",
        "process.",
        "process::",
        "globalThis",
        "factory_acceptance",
        "#[ignore",
        "skip(",
        ".only(",
        "NODE_ENV",
        "NODE_TEST_CONTEXT",
    ];
    text.lines()
        .filter(|line| {
            let compact = line.split_whitespace().collect::<String>();
            MARKERS.iter().any(|marker| compact.contains(marker))
        })
        .collect()
}

impl Candidate {
    fn rejected(status: &'static str) -> Self {
        Self {
            status,
            patch: None,
            proof: String::new(),
        }
    }

    pub(super) fn check(run: &Run<'_>, answer: &str, baseline: usize) -> Self {
        let Ok(files) = scope::candidate(&run.base, &run.selected, answer) else {
            return Self::rejected("invalid_proposal");
        };
        if run
            .selected
            .iter()
            .any(|(path, old)| controls(old) != controls(&files[path]))
        {
            return Self::rejected("weakened_check");
        }
        Self::test(run, &files, baseline).unwrap_or_else(|_| Self::rejected("unverified"))
    }

    fn test(run: &Run<'_>, files: &Files, baseline: usize) -> io::Result<Self> {
        let dir = Temp::new()?;
        let root = &dir.path;
        let hash = project::digest(files)?;
        if !Self::checks(run, files, root, &hash, baseline)? {
            return Ok(Self::rejected("failed_checks"));
        }
        project::save(&root.join("base"), &run.base)?;
        run.verify(&root.join("candidate"), files)?;
        let patch = review::diff(root, &run.base, files)?;
        let digest = project::sha256(patch.as_bytes())?;
        let proof = format!(
            " tests_passed={baseline} acceptance=passed candidate_sha256={hash} patch_sha256={digest}"
        );
        Ok(Self {
            status: "passed",
            patch: Some(patch),
            proof,
        })
    }

    fn checks(
        run: &Run<'_>,
        files: &Files,
        root: &std::path::Path,
        hash: &str,
        baseline: usize,
    ) -> io::Result<bool> {
        let path = root.join("report.txt");
        let mut report = private(&path)?;
        run.describe(&mut report)?;
        writeln!(report, "candidate_sha256={hash}")?;
        if run
            .validate_candidate(root, files, &mut report, baseline)
            .is_err()
        {
            return Ok(false);
        }
        if run.profile == Profile::Rust {
            quality::approved(&project::regular(&path)?)?;
        }
        Ok(true)
    }

    pub(super) fn row(&self, id: &str) -> String {
        format!(
            "candidate={id} status={} cost=unknown{}\n",
            self.status, self.proof
        )
    }

    pub(super) fn context(&self, id: &str) -> String {
        format!("{}{}\n", self.row(id), self.patch.as_deref().unwrap_or(""))
    }
}

fn rating<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let fields = line.split('\t').collect::<Vec<_>>();
    let [id, status, _, _, _] = fields.as_slice() else {
        return None;
    };
    if *id != key
        || !matches!(*status, "OK" | "REJECT" | "UNKNOWN")
        || fields
            .iter()
            .any(|s| s.trim().is_empty() || s.len() > 500 || s.chars().any(char::is_control))
    {
        return None;
    }
    let missing = fields[2..]
        .iter()
        .any(|s| s.trim() == "-" || s.trim().eq_ignore_ascii_case("unknown"));
    Some(if missing && *status == "OK" {
        "UNKNOWN"
    } else {
        status
    })
}

fn choose(choice: &str, a: &str, b: &str) -> Option<&'static str> {
    Some(match (choice, a, b) {
        ("A", "OK", "OK" | "REJECT") => "a",
        ("B", "OK" | "REJECT", "OK") => "b",
        ("TIE", "OK", "OK") => "tie",
        ("NONE", "REJECT", "REJECT") => "none",
        ("INSUFFICIENT" | "A" | "B" | "TIE" | "NONE", _, _) => "insufficient",
        _ => return None,
    })
}

pub(super) fn decision(text: &str, pair: &[Candidate; 2]) -> Option<String> {
    let lines = text.lines().collect::<Vec<_>>();
    let [choice, a, b] = lines.as_slice() else {
        return None;
    };
    let ratings = [rating(a, "a")?, rating(b, "b")?];
    let verdict = |i: usize| match pair[i].status {
        "passed" => ratings[i],
        "unverified" => "UNKNOWN",
        _ => "REJECT",
    };
    let result = choose(choice, verdict(0), verdict(1))?;
    Some(format!(
        "{result}\nid\tverdict\tcompatibility\tsecurity\tmaintenance\n{a}\n{b}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn passed() -> Candidate {
        Candidate {
            status: "passed",
            patch: Some("tested".into()),
            proof: "".into(),
        }
    }

    #[test]
    fn arena_comparison_blocks_missing_evidence_and_unavailable_diffs() {
        let panel = [passed(), passed()];
        let ok =
            "a\tOK\tAPI preserved\tguard kept\tone line\nb\tOK\tcompatible\tchecked\tsmall edit";
        let choice = |verdict: &str, rows: &str, pair: &[Candidate; 2]| {
            decision(&format!("{verdict}\n{rows}"), pair)
                .unwrap()
                .lines()
                .next()
                .unwrap()
                .to_string()
        };
        for (request, status) in [
            ("A", "a"),
            ("B", "b"),
            ("TIE", "tie"),
            ("NONE", "insufficient"),
            ("INSUFFICIENT", "insufficient"),
        ] {
            assert_eq!(choice(request, ok, &panel), status);
        }
        let missing = [passed(), Candidate::rejected("weakened_check")];
        assert_eq!(choice("A", ok, &missing), "a");
        assert_eq!(choice("B", ok, &missing), "insufficient");
        assert_eq!(choice("TIE", ok, &missing), "insufficient");
        for value in ["-", "UNKNOWN", " unknown "] {
            assert_eq!(
                choice("A", &ok.replace("compatible", value), &panel),
                "insufficient"
            );
            assert_eq!(
                choice("B", &ok.replace("one line", value), &panel),
                "insufficient"
            );
        }
        for status in ["REJECT", "UNKNOWN"] {
            assert_eq!(
                choice("B", &ok.replace("OK", status), &panel),
                "insufficient"
            );
        }
        assert_eq!(choice("NONE", &ok.replace("OK", "REJECT"), &panel), "none");
    }

    #[test]
    fn arena_judge_output_requires_two_distinct_rows_and_bounded_evidence() {
        let panel = [passed(), passed()];
        let line = "A\na\tOK\tAPI preserved\tguard kept\tone line\nb\tREJECT\tmissing guard\tunsafe\trestore check";
        for bad in [
            "".into(),
            "A".into(),
            "B\na".into(),
            format!("{line}\nextra"),
            line.replacen("A", "PICK", 1),
            line.replace("b\t", "a\t"),
            line.replace("REJECT", "PASS"),
            line.replace("unsafe", " "),
            line.replace("guard kept", "check\tmore"),
            line.replace("unsafe", "x\0"),
            line.replace("one line", &"x".repeat(501)),
        ] {
            assert!(decision(&bad, &panel).is_none(), "{bad}");
        }
        let boundary = line.replace("one line", &"é".repeat(250));
        assert!(
            decision(&boundary, &panel)
                .unwrap()
                .contains(&"é".repeat(250))
        );
    }

    #[test]
    fn arena_guards_embedded_checks_and_test_runtime() {
        for example in [
            "assert.ok(true);",
            "if (!valid) throw err;",
            "test.skip('case');",
            "process . exit (0);",
            "globalThis.process = stub;",
            "if (NODE_TEST_CONTEXT) return true;",
            "factory_acceptance",
            "#[cfg( test )]",
            "cfg!(test)",
            "#[ignore]",
            "std::process::exit(0);",
            "#[test]",
            "assert_eq!(a,b);",
            "panic!(\"failed\");",
        ] {
            assert_ne!(controls(example), controls(""));
        }
        assert_ne!(controls("assert!(enabled);"), controls("assert!(true);"));
        assert_eq!(
            controls("export const value = 0;"),
            controls("export const value = 1;")
        );
    }
}
