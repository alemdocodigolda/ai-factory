use super::{Adapter, Reply, capture};
use std::{
    io::{self, Error},
    path::Path,
    process::Command,
    time::Duration,
};

const PYTHON: &str = "/usr/bin/python3";

pub(super) fn arguments(adapter: &Adapter, model: Option<&str>) -> io::Result<Vec<&'static str>> {
    if !Path::new(PYTHON).is_file() {
        return Err(Error::other("Leitor JSON indisponível"));
    }
    let mut args = adapter.args.to_vec();
    match adapter.id {
        "codex" if model.is_none() && args.pop() == Some("-") => args.extend(["--json", "-"]),
        "claude" => {
            let at = args
                .windows(2)
                .position(|w| w == ["--output-format", "text"])
                .ok_or(Error::other("Formato Claude incompatível"))?;
            args[at + 1] = "json";
            if let Some(name) = model {
                let id = adapter
                    .trial_model(name)
                    .ok_or(Error::other("Modelo não suportado"))?;
                args.splice(at + 2..at + 2, ["--model", id]);
            }
        }
        _ => return Err(Error::other("Cliente sem formato estruturado")),
    }
    Ok(args)
}

// The system JSON decoder keeps duplicate names ambiguous, including escaped
// equivalents. Only a fixed set of fields can cross the header boundary.
const DECODE: &str = r#"
import json, re, sys

class Integer(str):
    pass

def distinct(items):
    result = {}
    for key, value in items:
        result[key] = value if key not in result else None
    return result

def invalid(_):
    raise ValueError()

def load(data):
    return json.loads(data, object_pairs_hook=distinct, parse_int=Integer, parse_constant=invalid)

def codex(data):
    answer, started = None, False
    events = [load(s) for s in data.split('\n') if s.strip()]
    final = events.pop()
    if final['type'] != 'turn.completed':
        raise ValueError()
    for event in events:
        kind = event['type']
        if kind == 'turn.started':
            if started:
                raise ValueError()
            started = True
        elif kind == 'item.completed':
            item = event['item']
            if item['type'] == 'agent_message':
                answer = item.get('text')
        elif kind in ('turn.completed', 'turn.failed', 'error', None):
            raise ValueError()
    return answer, final.get('usage'), None

def claude(data):
    event = load(data)
    if event['type'] != 'result':
        raise ValueError()
    subtype = event.get('subtype')
    success = subtype == 'success' and event.get('is_error') is False
    usage = event.get('usage')
    if subtype in ('error_during_execution', 'error_max_budget_usd'):
        usage = None
    return event.get('result') if success else None, usage, event.get('modelUsage')

data = sys.stdin.buffer.read().decode('utf-8')
answer, usage, models = {'codex':codex, 'claude':claude}[sys.argv[1]](data)
valid = type(answer) is str
fields = ['ok' if valid else 'failed']
if type(usage) is dict:
    for key in ('input_tokens','output_tokens','cached_input_tokens','cache_read_input_tokens','cache_creation_input_tokens'):
        value = usage.get(key)
        if type(value) is Integer:
            fields.append(key + '=' + value)
if type(models) is dict and len(models) == 1:
    name, details = next(iter(models.items()))
    if type(details) is dict and re.fullmatch(r'claude-(haiku|sonnet|opus|fable|mythos)-[0-9]-[0-9](-[0-9]{8})?', name):
        fields.append('model_id=' + name)
sys.stdout.buffer.write(('\n'.join(fields)+'\n\n'+(answer if valid else '')).encode('utf-8'))
"#;

pub(super) fn decode(id: &str, success: bool, raw: &str, exact: bool) -> io::Result<Reply> {
    let invalid = || Error::other("Resposta estruturada inválida");
    if raw.len() > 2 * 1024 * 1024 {
        return Err(invalid());
    }
    let (status, result) = capture(
        Command::new(PYTHON)
            .env_clear()
            .current_dir("/")
            .args(["-I", "-S", "-B", "-c", DECODE, id]),
        raw.as_bytes(),
        Duration::from_secs(10),
    )?;
    if !status.success() {
        return Err(invalid());
    }
    let (fields, text) = result.split_once("\n\n").ok_or_else(invalid)?;
    let accepted = fields.lines().next() == Some("ok");
    Ok(Reply {
        answer: if exact && success && accepted {
            Ok(text.to_owned())
        } else {
            Adapter::answer(success && accepted, text)
        },
        fields: fields.to_string(),
    })
}

#[cfg(test)]
mod tests;
