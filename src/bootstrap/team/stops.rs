use super::{
    evidence::{field, read_report},
    roles::ROLES,
};
use std::{
    ffi::OsString,
    fmt,
    io::{self, Error, ErrorKind, Write},
    path::Path,
    process::ExitCode,
};

#[derive(Debug, Clone, Copy)]
pub(super) struct Reason(&'static str, &'static str, &'static str);

const UNKNOWN: Reason = Reason("unknown", "Causa desconhecida.", "Unknown cause.");
const UNAVAILABLE: Reason = Reason(
    "provider_unavailable",
    "Cliente indisponível.",
    "Provider client unavailable.",
);
const SIGN_IN: Reason = Reason(
    "provider_unavailable",
    "A sessão do Claude expirou ou não existe. Use claude auth login no Terminal.",
    "The Claude sign-in expired or is missing. Use claude auth login in a terminal.",
);
const LIMIT: Reason = Reason(
    "provider_unavailable",
    "O limite de utilização do Claude foi atingido.",
    "The Claude usage limit was reached.",
);
const TIMEOUT: Reason = Reason("timeout", "Tempo esgotado.", "Time limit reached.");
pub(super) const INVALID: Reason = Reason(
    "invalid_response",
    "Resposta inválida.",
    "Invalid response.",
);
pub(super) const SCOPE: Reason = Reason("scope_refused", "Âmbito recusado.", "Scope refused.");
pub(super) const REPOSITORY: Reason = Reason(
    "scope_refused",
    "Repositório fora da configuração da factory.",
    "Repository outside the factory setup.",
);
pub(super) const CARGO: Reason = Reason(
    "scope_refused",
    "Há um .cargo/config.toml no projeto ou acima dele, que as verificações isoladas não aceitam.",
    "The project or a folder above it has .cargo/config.toml, which the isolated checks do not accept.",
);
pub(super) const APPROVAL: Reason = Reason(
    "approval_refused",
    "Aprovação recusada ou desatualizada.",
    "Approval refused or stale.",
);
pub(super) const CHECKS: Reason = Reason(
    "checks_failed",
    "Verificações sem sucesso.",
    "Checks failed.",
);
const REVIEW: Reason = Reason(
    "review_refused",
    "O revisor pediu alterações.",
    "Reviewer requested changes.",
);

#[derive(Debug, Clone, Copy)]
pub(super) struct Stop {
    pub(super) stage: &'static str,
    pub(super) reason: Reason,
}

impl fmt::Display for Stop {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Reason(code, pt, en) = self.reason;
        write!(out, "{} {code} | PT {pt} | EN {en}", self.stage)
    }
}
impl std::error::Error for Stop {}

impl Reason {
    pub(super) fn code(self) -> &'static str {
        self.0
    }

    pub(super) fn label(self, t: fn(&'static str, &'static str) -> &'static str) -> &'static str {
        t(self.1, self.2)
    }
    pub(super) fn error(self) -> Error {
        Error::other(Stop {
            stage: "preflight",
            reason: self,
        })
    }
}

pub(super) fn signal(code: &str) -> &'static str {
    match code {
        "checks_failed" => "checks_failed",
        "review_refused" => "changes_requested",
        "scope_refused" | "approval_refused" => "refused",
        _ => "failed",
    }
}

pub(in crate::bootstrap) fn failure_signal(error: &Error) -> &'static str {
    signal(describe(error).reason.code())
}

pub(in crate::bootstrap) fn failed_checks(stage: &'static str) -> Error {
    Error::other(Stop {
        stage,
        reason: CHECKS,
    })
}

pub(in crate::bootstrap) fn pilot_error(stage: &'static str, error: Error) -> Error {
    match error.kind() {
        ErrorKind::InvalidData => failed_checks(stage),
        _ => error,
    }
}

pub(in crate::bootstrap) fn record_pilot(file: &mut impl Write, error: &Error) -> io::Result<()> {
    if classified(error).is_some() {
        record(file, error)?;
    }
    Ok(())
}

pub(super) fn provider(error: Error) -> Error {
    match error.kind() {
        ErrorKind::NotFound | ErrorKind::PermissionDenied => UNAVAILABLE.error(),
        ErrorKind::NotConnected => SIGN_IN.error(),
        ErrorKind::QuotaExceeded => LIMIT.error(),
        ErrorKind::InvalidData => INVALID.error(),
        _ => error,
    }
}

// A reviewer may add one plain line that says why.
pub(super) fn review_reason(answer: &str) -> Option<String> {
    let rest = answer.strip_prefix("REQUEST_CHANGES")?;
    if rest.is_empty() {
        return Some(" without a reason.".into());
    }
    let note = super::dispatch::plain_note(rest.strip_prefix('\n')?)?;
    Some(format!(": {note}"))
}

pub(super) fn refusal(answer: &str, role: &str) -> Error {
    match (answer, role) {
        (_, "reviewer") if review_reason(answer).is_some() => REVIEW.error(),
        ("REQUEST_CHANGES", _) => APPROVAL.error(),
        _ => INVALID.error(),
    }
}

pub(super) fn invalid(error: Error) -> Error {
    if classified(&error).is_some() {
        error
    } else {
        INVALID.error()
    }
}

fn classified(error: &Error) -> Option<Stop> {
    error.get_ref()?.downcast_ref::<Stop>().copied()
}

pub(super) fn unavailable(error: &Error) -> bool {
    classified(error).is_some_and(|stop| stop.reason.0 == UNAVAILABLE.0)
}

pub(super) fn describe(error: &Error) -> Stop {
    classified(error).unwrap_or(Stop {
        stage: "unknown",
        reason: if error.kind() == ErrorKind::TimedOut {
            TIMEOUT
        } else {
            UNKNOWN
        },
    })
}

pub(super) fn finish(file: &mut impl Write, stage: &'static str, error: Error) -> Error {
    let mut stop = describe(&error);
    stop.stage = stage;
    if matches!(stage, "base" | "candidate") && stop.reason.0 == "unknown" {
        stop.reason = CHECKS;
    }
    match writeln!(file, "stop\t{}", stop.reason.0) {
        Ok(()) => Error::other(stop),
        Err(io) => io,
    }
}

pub(super) fn record(file: &mut impl Write, error: &Error) -> io::Result<()> {
    let stop = describe(error);
    writeln!(
        file,
        "stop_stage={}\nstop_reason={}",
        stop.stage, stop.reason.0
    )
}

pub(super) fn recorded(text: &str) -> Option<Stop> {
    let raw = field(text, "stop_stage").ok()?;
    let stage = ROLES
        .iter()
        .map(|r| r.id)
        .chain(["base", "candidate", "preflight"])
        .find(|s| *s == raw)?;
    let code = field(text, "stop_reason").ok()?;
    let reason = reason(code).filter(|r| r.0 != UNKNOWN.0)?;
    Some(Stop { stage, reason })
}

pub(super) fn recorded_reason(text: &str) -> Reason {
    recorded(text).map_or(UNKNOWN, |s| s.reason)
}

pub(super) fn reason(code: &str) -> Option<Reason> {
    [
        UNKNOWN,
        UNAVAILABLE,
        TIMEOUT,
        INVALID,
        SCOPE,
        APPROVAL,
        CHECKS,
        REVIEW,
    ]
    .into_iter()
    .find(|r| r.0 == code)
}

fn summary(text: &str) -> String {
    let state = field(text, "state").unwrap_or_default();
    if text.ends_with(&format!("state={state}\n")) {
        match state {
            "review_required" | "already_satisfied" => return state.to_owned(),
            "failed" => {
                if let Some(stop) = recorded(text) {
                    if stop.stage == "base" {
                        return format!(
                            "{stop}\nPT O projeto original falhou antes de qualquer alteração. Nenhum agente foi chamado. | EN The original project failed before any change. No agent was called."
                        );
                    }
                    return stop.to_string();
                }
            }
            _ => {}
        }
    }
    Stop {
        stage: "unknown",
        reason: UNKNOWN,
    }
    .to_string()
}

pub fn explain(args: &[OsString]) -> ExitCode {
    let [project, root, run, id] = args else {
        return ExitCode::from(2);
    };
    if project != "--project" || run != "--run" {
        return ExitCode::from(2);
    }
    let Ok((text, _)) = read_report(Path::new(root), id.to_str().unwrap_or_default()) else {
        eprintln!("{}", summary(""));
        return ExitCode::FAILURE;
    };
    println!("{}", summary(&text));
    ExitCode::SUCCESS
}
