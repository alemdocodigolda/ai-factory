use super::{Files, bounded, editable, restore};
use std::{
    collections::BTreeMap,
    io::{self, Error},
    path::Path,
};

const END: &str = "END EDIT";
const WITH: &str = "WITH";

struct Edit<'a> {
    path: &'a Path,
    old: String,
    new: String,
}

fn joined(lines: &[&str]) -> String {
    lines.iter().map(|line| format!("{line}\n")).collect()
}

fn parse<'a>(lines: &[&'a str], selected: &Files) -> io::Result<Edit<'a>> {
    let (header, body) = lines
        .split_first()
        .ok_or(Error::other("Bloco incompleto"))?;
    let name = header
        .strip_prefix("EDIT ")
        .ok_or(Error::other("Cabeçalho inválido"))?;
    let path = editable(name, selected)?;
    // A quoted line equal to a marker is ambiguous, so it is refused.
    let mut parts = body.split(|line| *line == WITH);
    let (Some(old), Some(new), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(Error::other("Trecho ambíguo"));
    };
    if old.iter().all(|line| line.trim().is_empty()) || old == new {
        return Err(Error::other("Trecho vazio ou sem alterações"));
    }
    Ok(Edit {
        path,
        old: joined(old),
        new: joined(new),
    })
}

// Match whole lines of the original text. A missing or repeated quote is never guessed.
fn locate(source: &str, old: &str) -> io::Result<usize> {
    let text = format!("\n{source}");
    let quote = format!("\n{old}");
    match (text.find(&quote), text.rfind(&quote)) {
        (Some(first), Some(last)) if first == last => Ok(first),
        _ => Err(Error::other("Trecho ausente ou repetido")),
    }
}

fn apply(source: &str, edits: &[Edit]) -> io::Result<String> {
    let mut places = edits
        .iter()
        .map(|edit| Ok((locate(source, &edit.old)?, edit)))
        .collect::<io::Result<Vec<_>>>()?;
    places.sort_by_key(|(start, _)| *start);
    let mut code = String::new();
    let mut end = 0;
    for (start, edit) in places {
        let kept = source
            .get(end..start)
            .ok_or(Error::other("Trechos sobrepostos"))?;
        code.push_str(kept);
        code.push_str(&edit.new);
        end = start + edit.old.len();
    }
    code.push_str(&source[end..]);
    Ok(code)
}

fn grouped<'a>(answer: &'a str, selected: &Files) -> io::Result<BTreeMap<&'a Path, Vec<Edit<'a>>>> {
    let lines = answer.lines().collect::<Vec<_>>();
    let body = lines
        .strip_suffix(&[END])
        .ok_or(Error::other("Proposta incompleta"))?;
    let mut changes: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for block in body.split(|line| *line == END) {
        let edit = parse(block, selected)?;
        changes.entry(edit.path).or_default().push(edit);
    }
    Ok(changes)
}

fn rewrite(source: &str, original: &str, edits: &[Edit]) -> io::Result<String> {
    let text = format!("{}\n", original.strip_suffix('\n').unwrap_or(original));
    let code = apply(&text, edits)?;
    if code.trim().is_empty() {
        return Err(Error::other("Ficheiro vazio"));
    }
    restore(source, original, &code)
}

/// Apply an engineer's reply. Every line outside the quoted ones stays as it was.
pub fn edits(base: &Files, selected: &Files, answer: &str) -> io::Result<Files> {
    bounded(answer)?;
    let mut files = base.clone();
    for (path, edits) in grouped(answer, selected)? {
        files.insert(path.into(), rewrite(&base[path], &selected[path], &edits)?);
    }
    if files == *base {
        return Err(Error::other("Proposta sem alterações"));
    }
    Ok(files)
}
