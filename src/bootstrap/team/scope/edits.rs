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
    // A new file replaces nothing.
    old: Option<String>,
    new: String,
}

fn joined(lines: &[&str]) -> String {
    lines.iter().map(|line| format!("{line}\n")).collect()
}

fn parse<'a>(lines: &[&'a str], selected: &Files) -> io::Result<Edit<'a>> {
    let (header, body) = lines
        .split_first()
        .ok_or(Error::other("Bloco incompleto"))?;
    if let Some(name) = header.strip_prefix("CREATE ") {
        return Ok(Edit {
            path: editable(name, selected)?,
            old: None,
            new: joined(body),
        });
    }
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
        old: Some(joined(old)),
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

fn place<'a>(source: &str, edit: &'a Edit) -> io::Result<(usize, &'a str, &'a str)> {
    let old = edit
        .old
        .as_deref()
        .ok_or(Error::other("O ficheiro já existe"))?;
    Ok((locate(source, old)?, old, &edit.new))
}

fn apply(source: &str, edits: &[Edit]) -> io::Result<String> {
    let mut places = edits
        .iter()
        .map(|edit| place(source, edit))
        .collect::<io::Result<Vec<_>>>()?;
    places.sort_by_key(|(start, ..)| *start);
    let mut code = String::new();
    let mut end = 0;
    for (start, old, new) in places {
        let kept = source
            .get(end..start)
            .ok_or(Error::other("Trechos sobrepostos"))?;
        code.push_str(kept);
        code.push_str(new);
        end = start + old.len();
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
    finish(source, original, &apply(&text, edits)?)
}

fn write(edits: &[Edit]) -> io::Result<String> {
    let [Edit { old: None, new, .. }] = edits else {
        return Err(Error::other("O ficheiro novo pede um só bloco CREATE"));
    };
    finish("", "", new)
}

fn finish(source: &str, original: &str, code: &str) -> io::Result<String> {
    if code.trim().is_empty() {
        return Err(Error::other("Ficheiro vazio"));
    }
    restore(source, original, code)
}

/// Apply an engineer's reply. Every line outside the quoted ones stays as it was.
pub fn edits(base: &Files, selected: &Files, answer: &str) -> io::Result<Files> {
    bounded(answer)?;
    let mut files = base.clone();
    for (path, edits) in grouped(answer, selected)? {
        let code = match base.get(path) {
            Some(source) => rewrite(source, &selected[path], &edits)?,
            None => write(&edits)?,
        };
        files.insert(path.into(), code);
    }
    if files == *base {
        return Err(Error::other("Proposta sem alterações"));
    }
    Ok(files)
}
