use super::{
    decision::Response,
    period::{self, DAY, Period},
    report::{Attempt, Board, State},
    view::Label,
};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Approvals<'a> {
    known: usize,
    gaps: usize,
    by_day: BTreeMap<u64, Vec<&'a Attempt>>,
}

pub(super) fn decision(run: &Attempt, now: u64) -> Result<Option<(&'static str, u64)>, ()> {
    if run.orphaned_decision {
        return Err(());
    }
    let Some(review) = &run.review else {
        return match run.state {
            State::Unknown | State::Review => Err(()),
            _ => Ok(None),
        };
    };
    match review.response {
        Response::Recorded(choice, Some(ms)) => {
            let start = run.start.map_or(0, |(_, ms)| ms);
            let ready = review.ready.unwrap_or(start);
            if [start, ready, ms, now].is_sorted() {
                Ok(Some((choice, ms)))
            } else {
                Err(())
            }
        }
        Response::Invalid | Response::Recorded(_, None) => Err(()),
        _ => Ok(None),
    }
}

impl<'a> Approvals<'a> {
    pub fn collect(board: &'a Board, now: u64) -> Self {
        let mut result = Self::default();
        for runs in &board.tasks {
            if runs[0].issue.is_some() || runs[0].orphaned_decision {
                result.observe(runs, now);
            }
        }
        result
    }

    fn observe(&mut self, runs: &'a [Attempt], now: u64) {
        let mut decided = false;
        let mut first: Option<(u64, &Attempt)> = None;
        for run in runs {
            let Ok(event) = decision(run, now) else {
                // An undated approval can precede every dated retry.
                self.gaps += 1;
                return;
            };
            let Some((choice, ms)) = event else { continue };
            decided = true;
            if choice == "approve"
                && first.is_none_or(|(date, old)| (ms, &run.id) < (date, &old.id))
            {
                first = Some((ms, run));
            }
        }
        self.known += usize::from(decided);
        if let Some((ms, run)) = first {
            self.by_day.entry(ms / DAY).or_default().push(run);
        }
    }

    pub fn active(&self, board: &Board, period: Period) -> super::active::Total {
        let mut total = super::active::Total::default();
        let approved: std::collections::BTreeSet<_> = self
            .by_day
            .range(period.range())
            .flat_map(|(_, runs)| runs.iter().map(|run| &run.key))
            .collect();
        total.tasks = approved.len();
        if self.gaps > 0 {
            return total;
        }
        for runs in &board.tasks {
            if approved.contains(&runs[0].key)
                && let Some(minutes) = super::active::minutes(runs, period)
            {
                total.covered += 1;
                total.minutes += minutes;
            }
        }
        total
    }

    fn series(&self, period: Period, peak: usize, t: Label) -> (usize, String) {
        let mut bars = String::new();
        let mut links = String::new();
        let mut total = 0;
        for day in period.range() {
            let tasks = self.by_day.get(&day).map_or(&[][..], Vec::as_slice);
            let count = tasks.len();
            total += count;
            let height = 50 * count / peak;
            bars += &format!(
                r#"<div data-value="{count}"><b>{count}</b><i style="height:{height}px"></i>{}</div>"#,
                period::date(day)
            );
            for run in tasks {
                let id = &run.id;
                links += &format!(
                    r#"<button aria-haspopup="dialog" aria-controls="decision-{id}">#{} · {id} ↗</button>"#,
                    run.issue.unwrap()
                );
            }
        }
        if !links.is_empty() {
            links = format!(
                r#"<details class="evidence"><summary>{} · {total}</summary>{links}</details>"#,
                t("Ver decisões", "View decisions")
            );
        }
        (total, format!(r#"<div class="bars">{bars}</div>{links}"#))
    }

    pub fn html(&self, period: Period, t: Label) -> String {
        let previous = period.previous();
        let html = format!(
            r#"<h3>{}</h3><p>{} · {}/{} {}</p>"#,
            t("Tarefas aprovadas por uma pessoa", "Human-approved tasks"),
            t("Cobertura", "Coverage"),
            self.known,
            self.known + self.gaps,
            t(
                "históricos de decisão verificados",
                "verified decision histories"
            )
        );
        if self.known == 0 {
            return format!(
                "{html}<p>{} · {} UTC</p><p>{} · {} UTC</p>",
                t("Sem decisões utilizáveis", "No usable decisions"),
                period.dates(),
                t("Período anterior", "Previous period"),
                previous.dates()
            );
        }
        let peak = self
            .by_day
            .range(previous.range().start..period.range().end)
            .map(|(_, v)| v.len())
            .max()
            .unwrap_or(1);
        let (current, chart) = self.series(period, peak, t);
        let (before, prior) = self.series(previous, peak, t);
        let comparison = if self.gaps == 0 {
            format!(
                "{} <b>{:+}</b>",
                t("Variação", "Change"),
                current as i64 - before as i64
            )
        } else {
            t("Histórico incompleto. Só se mostram os casos verificados. Comparação indisponível.", "Incomplete history. Only verified cases are shown. Comparison unavailable.").into()
        };
        format!(
            r#"{html}<p>{comparison}</p><div class="series">
            <div><strong data-count="{current}">{current}</strong> {} · {} UTC{chart}</div>
            <div><strong data-previous="{before}">{before}</strong> {} · {} UTC{prior}</div></div>"#,
            t("Período atual", "Current period"),
            period.dates(),
            t("Período anterior", "Previous period"),
            previous.dates()
        )
    }
}
