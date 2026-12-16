use super::{
    inbox::Kind,
    report::{Attempt, Board, State},
};
use crate::bootstrap::process;
use std::{collections::BTreeSet, io, process::Command, time::Duration};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Session {
    seen: BTreeSet<(String, String, String)>,
    warned: bool,
}

fn blocker(board: &Board, run: &Attempt) -> Option<&'static str> {
    if run.state != State::Failed || board.gates.contains_key(&run.key) {
        return None;
    }
    if run.missing_security {
        return Some("missing_worker");
    }
    Some(run.outcome.as_ref()?.stop?.reason.code())
}

impl Session {
    pub(super) fn observe(
        &mut self,
        board: &Board,
        english: bool,
        mut notify: impl FnMut(&mut Command) -> io::Result<()>,
    ) {
        for gate in board.gates.values() {
            let kind = match &gate.kind {
                Kind::Scope => "scope".into(),
                Kind::Test => "test".into(),
                Kind::Proposal => "proposal".into(),
                Kind::Question(text, _) => format!("question {text}"),
            };
            self.once(
                (gate.id.clone(), gate.version.clone(), kind),
                english,
                &mut notify,
            );
        }
        for run in board.tasks.iter().filter_map(|group| group.first()) {
            let Some(reason) = blocker(board, run) else {
                continue;
            };
            self.once(
                (run.id.clone(), reason.into(), "stop".into()),
                english,
                &mut notify,
            );
        }
    }

    fn once(
        &mut self,
        key: (String, String, String),
        english: bool,
        notify: &mut impl FnMut(&mut Command) -> io::Result<()>,
    ) {
        if !self.seen.insert(key) {
            return;
        }
        let script = if english {
            r#"display notification "Check the board." with title "AI Factory""#
        } else {
            r#"display notification "Consulta o quadro." with title "AI Factory""#
        };
        let request = notify(
            Command::new("/usr/bin/osascript")
                .env_clear()
                .current_dir("/")
                .args(["-e", script]),
        );
        if request.is_err() && !self.warned {
            self.warned = true;
            eprintln!(
                "{}",
                if english {
                    "Notification unavailable. Watch continues."
                } else {
                    "Aviso indisponível. A atualização continua."
                }
            );
        }
    }
}

pub(super) fn send(command: &mut Command) -> io::Result<()> {
    let (status, _) = process::capture(command, b"", Duration::from_secs(2))?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("Aviso indisponível"))
    }
}
