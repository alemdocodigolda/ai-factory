use super::{
    approvals,
    period::{self, DAY, Period},
    report::{Attempt, Board, State},
    view::{Label, choice_labels},
};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct FirstProposals<'a> {
    by_day: BTreeMap<u64, Vec<(&'a Attempt, &'static str)>>,
    unanswered: usize,
    absent: usize,
    gaps: usize,
}

fn number(value: f64, t: Label) -> String {
    format!("{value:.1}")
        .trim_end_matches(".0")
        .replace('.', t(",", "."))
}

pub(super) fn ratio(approved: usize, total: usize, t: Label) -> (Option<f64>, String) {
    if total == 0 {
        return (None, t("Sem decisões", "No decisions").into());
    }
    let percent = 100.0 * approved as f64 / total as f64;
    (
        Some(percent),
        format!("{approved}/{total} · {}%", number(percent, t)),
    )
}

impl<'a> FirstProposals<'a> {
    pub fn collect(board: &'a Board, now: u64) -> Self {
        let mut result = Self::default();
        for runs in board.decision_histories() {
            if result.observe(runs, now).is_err() {
                result.gaps += 1;
            }
        }
        result
    }

    fn observe(&mut self, runs: &'a [Attempt], now: u64) -> Result<(), ()> {
        // Board order is newest first. Undated attempts come last, so they
        // block selecting a dated retry before any decision or period filter.
        let first = runs
            .iter()
            .rev()
            .find(|r| r.orphaned_decision || matches!(r.state, State::Review | State::Unknown));
        let Some(run) = first else {
            self.absent += 1;
            return Ok(());
        };
        run.start.ok_or(())?;
        if let Some((choice, ms)) = approvals::decision(run, now)? {
            self.by_day.entry(ms / DAY).or_default().push((run, choice));
        } else {
            self.unanswered += 1;
        }
        Ok(())
    }

    fn approvals(entries: &[(&Attempt, &str)]) -> usize {
        entries.iter().filter(|(_, c)| *c == "approve").count()
    }

    pub(super) fn summary(&self, period: Period, t: Label) -> String {
        let mut total = 0;
        let mut approved = 0;
        for (_, entries) in self.by_day.range(period.range()) {
            total += entries.len();
            approved += Self::approvals(entries);
        }
        let value = ratio(approved, total, t).1;
        format!(
            "<b>{value}</b><p>{} · {} · {} · {}</p><p>{}</p>",
            t("Sem decisão", "Without a decision"),
            self.unanswered,
            t("Histórico por verificar", "Unverified history"),
            self.gaps,
            t(
                "Exclusões do projeto. Consulta as decisões na Visão geral.",
                "Project exclusions. Inspect decisions in Overview."
            )
        )
    }

    fn series(&self, period: Period, title: &str, t: Label) -> (Option<f64>, String) {
        let mut daily = String::new();
        let (mut approved, mut total) = (0, 0);
        for day in period.range() {
            let entries = self.by_day.get(&day).map_or(&[][..], Vec::as_slice);
            let accepted = Self::approvals(entries);
            approved += accepted;
            total += entries.len();
            daily += &format!(
                "<p data-first-day><b>{}</b> · {}</p>",
                period::date(day),
                ratio(accepted, entries.len(), t).1
            );
            for (run, choice) in entries {
                daily += &format!(
                    "<div>{} {}</div>",
                    choice_labels(choice, t).1,
                    approvals::link(run)
                );
            }
        }
        let (value, label) = ratio(approved, total, t);
        let detail = t("Valores diários e decisões", "Daily values and decisions");
        (
            value,
            format!(
                r#"<div><strong>{label}</strong> {title} · {} UTC<details class="evidence"><summary>{detail}</summary>{daily}</details></div>"#,
                period.dates()
            ),
        )
    }

    pub fn html(&self, period: Period, t: Label) -> String {
        let (current, recent) = self.series(period, t("Período atual", "Current period"), t);
        let (previous, earlier) = self.series(
            period.previous(),
            t("Período anterior", "Previous period"),
            t,
        );
        let change = match current.zip(previous) {
            Some((a, b)) if self.gaps == 0 => {
                let sign = if a > b { "+" } else { "" };
                format!(
                    "{sign}{} {}",
                    number(a - b, t),
                    t("pontos percentuais", "percentage points")
                )
            }
            _ => t("Variação indisponível", "Change unavailable").into(),
        };
        format!(
            r#"<div class="first-pass"><h3>{}</h3><p>{}</p><p><b>{change}</b></p>
            <div class="series">{recent}{earlier}</div>
            <p><b>{}</b> · {} · {} / {} · {} / {} · {}</p></div>"#,
            t("Aprovação da primeira proposta", "First-proposal approval"),
            t(
                "Só conta a decisão humana sobre a primeira proposta de cada tarefa, mesmo se o âmbito mudar.",
                "Only the human decision on the first proposal for each task counts, even if the scope changes."
            ),
            t("Exclusões no projeto", "Excluded across the project"),
            t("Sem decisão", "Without a decision"),
            self.unanswered,
            t("Sem proposta", "Without a proposal"),
            self.absent,
            t("Histórico por verificar", "Unverified history"),
            self.gaps
        )
    }
}
