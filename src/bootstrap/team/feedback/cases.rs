mod draft;
use super::super::replay::qualify;
use super::{bounded, check_previous, open_regular, read_log, require, sha256};
use crate::bootstrap::catalogue::{
    self,
    answers::KEY,
    inputs::{CASES, Input},
};
use std::{
    ffi::OsString,
    fs::File,
    io::{self, Error, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

fn receipt(id: &str, case: Input<'_>, actual: &str, content: &str) -> io::Result<String> {
    let identity = format!(
        "case={}\nversion={}\ninput_sha256={actual}",
        case.id, case.version
    );
    let proof = sha256(format!("{id}\0{identity}\0{content}").as_bytes())?;
    Ok(format!("{identity}\nreview_sha256={proof}"))
}

fn candidate(id: &str, case: Input<'_>) -> io::Result<(String, String)> {
    let answer = KEY
        .iter()
        .find(|k| k.id == case.id)
        .ok_or(Error::other("Resposta em falta"))?;
    let actual = sha256(catalogue::canonical_input(case).as_bytes())?;
    catalogue::verify(case, *answer, &actual).map_err(Error::other)?;
    let review = format!("{}\n{}\n{}", answer.steps, answer.result, answer.evidence);
    Ok((receipt(id, case, &actual, &review)?, review))
}

fn matches(id: &str, origin: &str) -> io::Result<String> {
    let mut found = Vec::new();
    for &case in CASES.iter().filter(|case| case.origin == origin) {
        let (receipt, review) = candidate(id, case)?;
        found.push(format!("{receipt}\n{review}"));
    }
    require(!found.is_empty(), "Caso não encontrado")?;
    Ok(found.join("\n\n"))
}

fn same_decision(path: &Path, record: &str) -> io::Result<()> {
    let file = open_regular(path, File::options().read(true))?;
    require(file.metadata()?.mode() & 0o077 == 0, "Decisão não privada")?;
    require(bounded(&file, 4096)? == record, "Decisão em conflito")
}

fn decide(dir: &Path, id: &str, decision: &str) -> io::Result<String> {
    let path = dir.join(format!("case-{id}.txt"));
    let record = format!("feedback_id={id}\n{decision}\n");
    match File::options()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&path)
    {
        Ok(mut file) => file.write_all(record.as_bytes())?,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            same_decision(&path, &record)?;
        }
        Err(e) => return Err(e),
    }
    Ok(decision.into())
}

fn confirm(receipt: &str, proof: &str) -> io::Result<()> {
    require(
        receipt.ends_with(&format!("\nreview_sha256={proof}")),
        "Confirmação inválida",
    )
}

fn link(dir: &Path, id: &str, name: &str, version: &str, proof: &str) -> io::Result<String> {
    let case = CASES
        .iter()
        .find(|case| case.id == name && case.version.to_string() == version)
        .ok_or(Error::other("Caso em falta"))?;
    let (receipt, _) = candidate(id, *case)?;
    confirm(&receipt, proof)?;
    decide(dir, id, &format!("decision=linked\n{receipt}"))
}

fn approved(dir: &Path, id: &str, decision: &str, receipt: &str) -> io::Result<()> {
    same_decision(
        &dir.join(format!("case-{id}.txt")),
        &format!("feedback_id={id}\ndecision={decision}\n{receipt}\n"),
    )
}

fn qualify(dir: &Path, id: &str, body: &str, name: &str, args: &[&str]) -> io::Result<String> {
    if let Some(&case) = CASES.iter().find(|c| c.id == name) {
        let (receipt, _) = candidate(id, case)?;
        approved(dir, id, "linked", &receipt)?;
        qualify::linked(case, &receipt, args)
    } else {
        draft::qualify(dir, id, body, name, args)
    }
}

fn observation(dir: &Path, scope: &str, id: &str) -> io::Result<String> {
    let file = open_regular(&dir.join("feedback.tsv"), File::options().read(true))?;
    let log = read_log(&file, scope)?;
    check_previous(&log, id).map(str::to_owned)
}

pub(in super::super) fn qualified(
    root: &Path,
    row: &str,
    guidance: &str,
) -> io::Result<&'static str> {
    let fields = row.split('\t').collect::<Vec<_>>();
    let [name, run, report, id, attempt] = fields.as_slice() else {
        return Err(Error::other("Referência inválida"));
    };
    let case = CASES
        .iter()
        .find(|c| c.id == *name && c.role == "qa")
        .ok_or(Error::other("Caso de QA em falta"))?;
    let (dir, scope) = super::select(root, run, report)?;
    let body = observation(&dir, &scope, id)?;
    draft::sanitise(id, &body, guidance)?;
    let result = qualify(&dir, id, &body, name, &["--reuse", attempt])?;
    require(
        super::field(&result, "qualified")? == "true",
        "Qualificação em falta",
    )?;
    Ok(case.id)
}

pub(super) fn review(dir: &Path, scope: &str, id: &str, args: &[OsString]) -> io::Result<String> {
    let body = observation(dir, scope, id)?;
    let args = args
        .iter()
        .map(|arg| arg.to_str().unwrap_or_default())
        .collect::<Vec<_>>();
    action(dir, id, &body, &args)
}

fn action(dir: &Path, id: &str, body: &str, args: &[&str]) -> io::Result<String> {
    match args {
        ["--match", origin] => matches(id, origin),
        ["--link", name, version, proof] => link(dir, id, name, version, proof),
        ["--decline"] => decide(dir, id, "decision=declined"),
        ["--draft", name, options @ ..] => draft::prepare(dir, id, body, name, options),
        ["--qualify", name, options @ ..] => qualify(dir, id, body, name, options),
        _ => Err(Error::other("Pedido inválido")),
    }
}
