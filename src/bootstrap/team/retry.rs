use super::{Mode, Run, evidence::require, plan, stages, stops};
use crate::bootstrap::validate::Failure;
use std::{
    io::{self, Error, Write},
    path::Path,
};

const MAX_REPLY: usize = 32768;
const UNMET: &str = "The project builds and its tests pass, but the goal is not met yet. Check every condition in it again.";

/// What the engineer of a failed attempt needs to correct its own reply.
#[derive(Default)]
pub(super) struct Refusal {
    run: String,
    reply: String,
    reason: String,
}

impl Refusal {
    pub(super) fn context(&self) -> String {
        let mut text = format!(
            "Your previous reply was refused. Correct it against the original files above and return every edit again.\nReason: {}\n",
            self.reason
        );
        if self.reply.len() <= MAX_REPLY {
            text.push_str(&format!(
                "PREVIOUS REPLY\n{}\nEND PREVIOUS REPLY\n",
                self.reply
            ));
        }
        text
    }

    pub(super) fn describe(&self, report: &mut impl Write) -> io::Result<()> {
        writeln!(report, "retry_of={}", self.run)
    }
}

// Only a cause the engineer can correct leaves a reason. Anything else stops for good.
impl Run<'_> {
    fn refuse(&self, reason: String) {
        self.refusal.borrow_mut().reason = reason;
    }

    pub(super) fn replied(&self, reply: &str) {
        self.refusal.borrow_mut().reply = reply.into();
    }

    pub(super) fn unusable(&self, error: Error) -> Error {
        let cause = error.to_string();
        let stop = stops::invalid(error);
        if stops::describe(&stop).reason.code() == stops::INVALID.code() {
            self.refuse(format!("The reply could not be applied. {cause}."));
        }
        stop
    }

    pub(super) fn failed(&self, error: Error) -> Error {
        if let Some(detail) = Failure::detail(&error) {
            self.refuse(detail.into());
        }
        error
    }

    pub(super) fn met(&self, satisfied: bool) -> io::Result<()> {
        if !satisfied {
            self.refuse(UNMET.into());
        }
        require(satisfied, "Critérios da proposta não cumpridos")
    }

    pub(super) fn reviewed(&self, answer: &str) {
        if let Some(reason) = stops::review_reason(answer) {
            self.refuse(format!("The reviewer requested changes{reason}"));
        }
    }

    pub(super) fn keep(&self, dir: &Path) -> io::Result<()> {
        let mut refusal = self.refusal.borrow_mut();
        if refusal.reason.is_empty() {
            return Ok(());
        }
        refusal.run = stages::id(dir)?.into();
        plan::save_private(&dir.join("failure.txt"), &format!("{}\n", refusal.reason))
    }

    /// Run once and, when the operator allowed it, correct one refused reply in a new attempt.
    pub(super) fn attempt(mut self, plan: Option<&str>, mode: Mode) -> io::Result<()> {
        let first = self.start(plan, mode.protected, None);
        let refusal = self.refusal.take();
        let Err(error) = first else { return Ok(()) };
        if !mode.retry || refusal.reason.is_empty() {
            return Err(error);
        }
        eprintln!(
            "Primeira tentativa recusada. {} Segunda e última tentativa.",
            stops::describe(&error)
        );
        self.previous = Some(refusal);
        self.start(plan, mode.protected, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_at_the_limit_is_sent_back_and_a_longer_one_is_not() {
        let included = |size: usize| {
            let refusal = Refusal {
                reply: "y".repeat(size),
                ..Refusal::default()
            };
            refusal.context().contains("PREVIOUS REPLY\nyyy")
        };
        assert!(included(MAX_REPLY));
        assert!(!included(MAX_REPLY + 1));
    }
}
