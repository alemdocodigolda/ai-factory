use super::super::{description, read_input, valid};
use super::{
    CASES, Input,
    catalogue::{self, answers::Answer},
    confirm, decide, receipt, require, sha256,
};
use std::{
    io::{self, Error},
    path::Path,
};

fn fields<'a, const N: usize>(text: &'a str, keys: [&str; N]) -> io::Result<[&'a str; N]> {
    let mut lines = text.lines();
    let mut values = [""; N];
    for (slot, key) in values.iter_mut().zip(keys) {
        let value = lines
            .next()
            .and_then(|line| line.strip_prefix(&format!("{key}=")))
            .ok_or(Error::other("Campo em falta"))?;
        require(description(value), "Campo inválido")?;
        *slot = value;
    }
    require(lines.next().is_none(), "Campo inesperado")?;
    Ok(values)
}

fn name_ok(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn separate<'a>(content: &str, hidden: impl Iterator<Item = &'a str>) -> io::Result<()> {
    for value in hidden {
        require(!content.contains(value), "Conteúdo reservado")?;
    }
    Ok(())
}

pub(super) fn sanitise(id: &str, body: &str, content: &str) -> io::Result<()> {
    let private = body
        .split('\t')
        .filter_map(|field| field.split_once('='))
        .filter(|(k, _)| {
            matches!(
                *k,
                "expected" | "observed" | "project_sha256" | "run" | "report_sha256"
            )
        })
        .map(|(_, v)| v);
    separate(
        content,
        private.chain([id, "PRIVATE", "SECRET", ".factory/"]),
    )
}

fn revision(id: &str, version: &str) -> io::Result<u16> {
    require(
        name_ok(id) && !CASES.iter().any(|c| c.id == id),
        "Identificador inválido",
    )?;
    let version = version.parse::<u16>().map_err(Error::other)?;
    require(version != 0, "Versão inválida")?;
    Ok(version)
}

fn references(input: &str, criterion: &str, correct: &str, faulty: &str) -> io::Result<()> {
    require(valid("criterion", criterion), "Critério inválido")?;
    require(correct != faulty, "Referências iguais")?;
    separate(input, [correct, faulty, criterion].into_iter())
}

struct Draft<'a> {
    case: Input<'a>,
    correct: &'a str,
    faulty: &'a str,
    receipt: String,
}

fn validate<'a>(
    input: &'a str,
    key: &'a str,
    expected: Option<&str>,
    feedback_id: &str,
    body: &str,
) -> io::Result<Draft<'a>> {
    let [scope, goal, source] = fields(input, ["scope", "goal", "source"])?;
    let [
        id,
        version,
        origin,
        role,
        profile,
        criterion,
        steps,
        result,
        evidence,
        correct,
        faulty,
    ] = fields(
        key,
        [
            "id",
            "version",
            "origin",
            "role",
            "profile",
            "criterion",
            "steps",
            "result",
            "evidence",
            "correct",
            "faulty",
        ],
    )?;
    require(
        (origin, role, profile) == ("synthetic", "qa", "Node"),
        "Caso incompatível",
    )?;
    references(input, criterion, correct, faulty)?;
    // Compare private literals with authored text, not fixed metadata such as version 1.
    let authored = [id, goal, source, steps, result, evidence, correct, faulty].join("\0");
    sanitise(feedback_id, body, &authored)?;
    let case = Input {
        id,
        version: revision(id, version)?,
        origin,
        role,
        profile,
        scope,
        goal,
        source,
    };
    let actual = verify_answer(case, expected, steps, result, evidence)?;
    Ok(Draft {
        case,
        correct,
        faulty,
        receipt: receipt(feedback_id, case, &actual, &format!("{input}\0{key}"))?,
    })
}

fn verify_answer(
    case: Input<'_>,
    expected: Option<&str>,
    steps: &str,
    result: &str,
    evidence: &str,
) -> io::Result<String> {
    let actual = sha256(catalogue::canonical_input(case).as_bytes())?;
    let answer = Answer {
        id: case.id,
        sha256: expected.unwrap_or(&actual),
        steps,
        result,
        evidence,
    };
    catalogue::verify(case, answer, &actual).map_err(Error::other)?;
    Ok(actual)
}

fn read(dir: &Path, name: &str) -> io::Result<(String, String)> {
    require(name_ok(name), "Nome inválido")?;
    let input = read_input(dir, &dir.join(format!("{name}.input")))?;
    let key = read_input(dir, &dir.join(format!("{name}.key")))?;
    Ok((input, key))
}

pub(super) fn qualify(
    dir: &Path,
    id: &str,
    body: &str,
    name: &str,
    args: &[&str],
) -> io::Result<String> {
    let (input, key) = read(dir, name)?;
    let draft = validate(&input, &key, None, id, body)?;
    super::approved(dir, id, "accepted_offline", &draft.receipt)?;
    let test = read_input(dir, &dir.join(format!("{name}.test")))?;
    let suite = read_input(dir, &dir.join(format!("{name}.suite")))?;
    super::qualify::draft(
        draft.case,
        draft.correct,
        draft.faulty,
        &test,
        &suite,
        &draft.receipt,
        args,
    )
}

pub(super) fn prepare(
    dir: &Path,
    id: &str,
    body: &str,
    name: &str,
    options: &[&str],
) -> io::Result<String> {
    let (input, key) = read(dir, name)?;
    match options {
        [] => Ok(validate(&input, &key, None, id, body)?.receipt),
        ["--accept", hash, proof] => {
            let result = validate(&input, &key, Some(hash), id, body)?.receipt;
            confirm(&result, proof)?;
            decide(dir, id, &format!("decision=accepted_offline\n{result}"))
        }
        _ => Err(Error::other("Confirmação inválida")),
    }
}
