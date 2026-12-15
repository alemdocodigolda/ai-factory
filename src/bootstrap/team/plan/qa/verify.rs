use super::{Files, Plan, Record, project, require, reviewed, scope};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    io::{self, Error},
    path::Path,
    process::ExitCode,
};

pub(super) fn start(args: &[OsString]) -> ExitCode {
    let [
        project,
        root,
        plan,
        id,
        approve,
        review,
        case,
        path,
        confirm,
        hash,
    ] = args
    else {
        return ExitCode::from(2);
    };
    if [project, plan, approve, case, confirm].map(|s| s.to_str().unwrap_or_default())
        != [
            "--project",
            "--plan",
            "--approve",
            "--case",
            "--approve-case",
        ]
    {
        return ExitCode::from(2);
    }
    let [id, review, hash] = [id, review, hash].map(|s| s.to_str().unwrap_or_default());
    match verify(Path::new(root), id, review, Path::new(path), hash) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(_) => {
            eprintln!("Verificação recusada. Confirme o plano, a revisão e a ficha do teste.");
            ExitCode::FAILURE
        }
    }
}

fn verify(root: &Path, id: &str, review: &str, path: &Path, hash: &str) -> io::Result<bool> {
    let record = Record::open(root, id)?;
    let test = reviewed(&record.path, &record.digest, review)?;
    let sheet = project::regular(path)?;
    let body = approved(&sheet, review, hash)?;
    let plan = record.validate(root)?;
    let report = assess(&plan, body, &test, |files, line| {
        record.profile.acceptance(files, &test, line)
    })?;
    plan.inputs.verify(root)?;
    println!("review_sha256={review}\ncase_sha256={hash}");
    for (id, status) in &report {
        println!("{id}={status}");
    }
    Ok(report.values().all(|status| *status == "verified"))
}

fn approved<'a>(sheet: &'a str, review: &str, hash: &str) -> io::Result<&'a str> {
    require(project::sha256(sheet.as_bytes())? == hash, "Ficha alterada")?;
    let header = format!("review_sha256={review}");
    require(sheet.lines().next() == Some(&header), "Revisão diferente")?;
    Ok(&sheet[header.len()..])
}

fn criterion(id: &str) -> bool {
    matches!(id.as_bytes(), [b'C', b'A', b'-', b'0'..=b'9', b'0'..=b'9'])
}

// The issue digest in the reviewed plan binds the complete criterion list.
// Never derive the denominator from the proposed test or its annotations.
fn criteria(goal: &str) -> BTreeSet<&str> {
    let mut ids = BTreeSet::new();
    let mut section = false;
    for line in goal.lines().map(str::trim) {
        if line.starts_with("## ") {
            section = line == "## Acceptance";
            continue;
        }
        let bullet = line.strip_prefix("- ");
        let id = bullet
            .unwrap_or(line)
            .split_whitespace()
            .next()
            .unwrap_or_default();
        if (id.starts_with("CA-") || (section && bullet.is_some()))
            && (!criterion(id) || !ids.insert(id))
        {
            ids.insert("unknown");
        }
    }
    if ids.is_empty() {
        ids.insert("unknown");
    }
    ids
}

fn next<'a>(lines: &mut &'a str, prefix: &str) -> io::Result<&'a str> {
    let (line, rest) = lines
        .split_once('\n')
        .ok_or(Error::other("Ficha incompleta"))?;
    *lines = rest;
    line.strip_prefix(prefix)
        .filter(|s| !s.trim().is_empty())
        .ok_or(Error::other("Campo inválido"))
}

fn variant<'a>(mut text: &'a str, test: &str) -> io::Result<(usize, &'a str)> {
    next(&mut text, "input=")?;
    let line = next(&mut text, "assertion=")?
        .parse::<usize>()
        .map_err(Error::other)?;
    require(
        line.checked_sub(1)
            .and_then(|i| test.lines().nth(i))
            .is_some_and(|s| !s.trim().is_empty()),
        "Linha inválida",
    )?;
    next(&mut text, "expected=")?;
    Ok((line, text))
}

type Report<'a> = BTreeMap<&'a str, &'static str>;

fn assess<'a>(
    plan: &'a Plan,
    body: &'a str,
    test: &str,
    mut probe: impl FnMut(Files, Option<usize>) -> io::Result<bool>,
) -> io::Result<Report<'a>> {
    let mut report: Report = criteria(&plan.inputs.issue.goal)
        .into_iter()
        .map(|id| (id, "unverified"))
        .collect();
    let mut sections = body.split("\nCASE ");
    let reference = sections.next().unwrap().trim_matches('\n');
    let good = if reference.is_empty() {
        plan.inputs.base.clone()
    } else {
        scope::candidate(&plan.inputs.base, &plan.selected, reference)?
    };
    let cases = variants(plan, &good, sections, test, &mut report)?;
    if !cases.is_empty() {
        let passed = matches!(probe(good, None), Ok(true));
        for (id, (line, bad)) in cases {
            let status = match passed.then(|| probe(bad, Some(line))) {
                Some(Ok(false)) => "verified",
                Some(Ok(true)) => "insufficient",
                _ => "inconclusive",
            };
            report.insert(id, status);
        }
    }
    Ok(report)
}

fn variants<'a>(
    plan: &Plan,
    good: &Files,
    sections: impl Iterator<Item = &'a str>,
    test: &str,
    report: &mut Report<'a>,
) -> io::Result<BTreeMap<&'a str, (usize, Files)>> {
    let mut cases = BTreeMap::new();
    for mut block in sections {
        let id = next(&mut block, "")?;
        if !criterion(id) || !report.contains_key(id) {
            report.insert("unknown", "unverified");
            continue;
        }
        let (line, change) = variant(block, test)?;
        let bad = scope::candidate(good, &plan.selected, change.trim_end_matches('\n'))?;
        require(cases.insert(id, (line, bad)).is_none(), "Caso repetido")?;
    }
    Ok(cases)
}

#[cfg(test)]
mod tests {
    use super::super::tests::inputs;
    use super::*;

    fn plan() -> Plan {
        let mut data = inputs();
        data.issue.goal =
            "Count\n## Acceptance\n- CA-01 · Trim spaces\n- CA-02 · Omit empty".into();
        Plan::parse(data, "criterion=Count\nfile=src/a.mjs\n", String::new()).unwrap()
    }

    const MAP: &str =
        "\nCASE CA-01\ninput= a \nassertion=1\nexpected=1\nFILE src/a.mjs\nbad\nEND FILE";
    const TEST: &str = "assert.one()\nassert.two()";

    #[test]
    fn criterion_names_are_independent_of_the_case_sheet() {
        let goal = "Goal\n- Exclude empty\n## Acceptance\n- CA-01 · Trim\n- CA-02 · Count\n## Scope\n- Preserve";
        assert_eq!(criteria(goal), BTreeSet::from(["CA-01", "CA-02"]));
        assert_eq!(criteria("CA-01 · plain"), BTreeSet::from(["CA-01"]));
        for other in ["- Other", "- CA-02 · duplicated", "CA-X · unknown"] {
            let extended = goal.replace("## Scope", &format!("{other}\n## Scope"));
            assert!(criteria(&extended).contains("unknown"));
        }
        assert_eq!(criteria("No IDs"), BTreeSet::from(["unknown"]));
    }

    #[test]
    fn reference_and_variants_use_the_same_test_and_their_own_assertions() {
        let plan = plan();
        let other = MAP
            .replace("CA-01", "CA-02")
            .replace("assertion=1", "assertion=2")
            .replace("bad", "other");
        let body = format!("\nFILE src/a.mjs\ngood\nEND FILE{MAP}{other}");
        let mut seen = Vec::new();
        let result = assess(&plan, &body, TEST, |files, line| {
            seen.push((files[Path::new("src/a.mjs")].clone(), line));
            Ok(line.is_none())
        })
        .unwrap();
        assert_eq!(
            seen,
            [
                ("good\n".into(), None),
                ("bad\n".into(), Some(1)),
                ("other\n".into(), Some(2))
            ]
        );
        assert_eq!(
            result,
            BTreeMap::from([("CA-01", "verified"), ("CA-02", "verified")])
        );
    }

    #[test]
    fn insufficient_or_inconclusive_results_never_become_proof() {
        let plan = plan();
        let weak = assess(&plan, MAP, TEST, |_, _| Ok(true)).unwrap();
        assert_eq!(weak["CA-01"], "insufficient");
        assert_eq!(weak["CA-02"], "unverified");
        let broken = assess(&plan, MAP, TEST, |_, line| {
            assert!(line.is_none());
            Ok(false)
        })
        .unwrap();
        assert_eq!(broken["CA-01"], "inconclusive");
        let failed = assess(&plan, MAP, TEST, |_, line| {
            require(line.is_none(), "Unrelated failure")?;
            Ok(true)
        })
        .unwrap();
        assert_eq!(failed["CA-01"], "inconclusive");
    }

    #[test]
    fn unknown_criteria_and_invalid_sheets_never_run_a_probe() {
        let plan = plan();
        let never = |_: Files, _| -> io::Result<bool> { panic!("unexpected probe") };
        for id in ["CA-99", "PRIVATE"] {
            let body = MAP.replace("CA-01", id);
            let report = assess(&plan, &body, TEST, never).unwrap();
            assert_eq!(report["unknown"], "unverified");
            assert!(!report.contains_key(id));
        }
        for bad in [
            MAP.repeat(2),
            MAP.replace("input= a ", "input="),
            MAP.replace("expected=1", "expected= "),
            MAP.replace("assertion=1", "assertion=0"),
            MAP.replace("assertion=1", "assertion=3"),
            MAP.replace("src/a", "src/b"),
        ] {
            assert!(assess(&plan, &bad, TEST, never).is_err());
        }
        assert!(variant("input=x\nassertion=1\nexpected=y\nfoo", "\n").is_err());
    }
}
