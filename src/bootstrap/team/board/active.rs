use super::{
    history::timestamp,
    period::{DAY, Period},
    report::{Attempt, Board},
    view::Label,
};
use crate::bootstrap::{
    project,
    team::{evidence::read_report, stages::usage::number},
    utc_ms,
};
use std::{collections::BTreeMap, path::Path};

const MINUTE: u64 = 60_000;

struct Entry<'a> {
    run: &'a str,
    hash: &'a str,
    minutes: u64,
}

// The UTC start identifies one intervention. A correction cannot move it to a new run.
fn entries(text: &str) -> Option<BTreeMap<u64, Entry<'_>>> {
    let mut rows = BTreeMap::<u64, Entry>::new();
    for row in text.lines() {
        let fields = row.split('\t').collect::<Vec<_>>();
        let [kind, run, hash, start, duration] = fields.as_slice() else {
            return None;
        };
        let start = timestamp(start)?;
        let minutes = number(duration)?;
        match (*kind, rows.get(&start)) {
            ("active", None) => (),
            ("correct", Some(old)) if old.run == *run && old.hash == *hash => (),
            _ => return None,
        }
        rows.insert(start, Entry { run, hash, minutes });
    }
    Some(rows)
}

fn finish(start: u64, minutes: u64, previous_end: u64, now: u64) -> Option<u64> {
    let elapsed = minutes.checked_mul(MINUTE)?;
    if start < previous_end || elapsed > DAY - start % DAY {
        return None;
    }
    let end = start + elapsed;
    (end <= now).then_some(end)
}

fn sessions(root: &Path, text: &str) -> Option<BTreeMap<String, Vec<(u64, u64)>>> {
    let now = utc_ms()?;
    let mut result = BTreeMap::new();
    let mut end = 0;
    for (start, entry) in entries(text)? {
        end = finish(start, entry.minutes, end, now)?;
        let (report, _) = read_report(root, entry.run).ok()?;
        if project::sha256(report.as_bytes()).ok()? != entry.hash {
            return None;
        }
        result
            .entry(entry.run.to_owned())
            .or_insert_with(Vec::new)
            .push((start, entry.minutes));
    }
    Some(result)
}

pub(super) fn attach(root: &Path, board: &mut Board) {
    let Some(text) = super::project_record(root, "active.tsv") else {
        return;
    };
    let Some(mut rows) = sessions(root, &text) else {
        return;
    };
    for run in board.tasks.iter_mut().flatten() {
        if let Some(times) = rows.remove(&run.id) {
            run.active = times;
        }
    }
}

pub(super) fn history(run: &Attempt, t: Label) -> String {
    run.active
        .iter()
        .map(|&(start, minutes)| {
            let date = super::history::view::utc(start);
            format!(
                "<span>{} · {minutes} min · {date}</span>",
                t("Tempo ativo", "Active time")
            )
        })
        .collect()
}

#[derive(Default)]
pub(super) struct Total {
    pub tasks: usize,
    pub covered: usize,
    pub minutes: u64,
}

impl Total {
    fn average(&self) -> Option<f64> {
        (self.tasks > 0 && self.tasks == self.covered)
            .then(|| self.minutes as f64 / self.tasks as f64)
    }

    fn panel(&self, period: Period, name: &str, t: Label) -> String {
        let result = match self.average() {
            Some(avg) => format!(
                "{} {} · {} min / {}",
                format!("{avg:.2}").replace('.', t(",", ".")),
                t("min/tarefa", "min/task"),
                self.minutes,
                self.tasks
            ),
            None => t("Indisponível", "Unavailable").into(),
        };
        format!(
            "<div><b>{result}</b><p>{name} · {} UTC</p><p>{} · {}/{} {}</p></div>",
            period.dates(),
            t("Cobertura", "Coverage"),
            self.covered,
            self.tasks,
            t("tarefas", "tasks")
        )
    }

    pub fn html(&self, before: &Self, period: Period, t: Label) -> String {
        let delta = match (self.average(), before.average()) {
            (Some(current), Some(previous)) => format!(
                "{} {} {}",
                t("Variação", "Change"),
                format!("{:+.2}", current - previous).replace('.', t(",", ".")),
                t("min/tarefa", "min/task")
            ),
            _ => t("Variação indisponível", "Change unavailable").into(),
        };
        format!(
            r#"<h3>{}</h3><p>{}</p><p>{delta}</p><div class="series">{}{}</div>"#,
            t("Tempo ativo de revisão", "Active review time"),
            t(
                "Só minutos registados no período para tarefas aprovadas pela primeira vez nesse período. Inclui novas tentativas e exclui a espera.",
                "Only minutes recorded in the period for tasks first approved in that period. Includes retries and excludes waiting."
            ),
            self.panel(period, t("Período atual", "Current period"), t),
            before.panel(
                period.previous(),
                t("Período anterior", "Previous period"),
                t
            )
        )
    }
}

pub(super) fn minutes(runs: &[Attempt], period: Period) -> Option<u64> {
    let mut minutes = 0;
    let mut measured = false;
    for run in runs {
        if run.active.is_empty()
            && run
                .start
                .is_none_or(|(_, ms)| period.range().contains(&(ms / DAY)))
        {
            return None;
        }
        for &(start, value) in &run.active {
            if period.range().contains(&(start / DAY)) {
                minutes += value;
                measured = true;
            }
        }
    }
    measured.then_some(minutes)
}

#[test]
fn active_time_can_end_at_the_current_instant() {
    assert_eq!(finish(DAY, 1, 0, DAY + MINUTE), Some(DAY + MINUTE));
    assert_eq!(finish(DAY, 1, 0, DAY + MINUTE - 1), None);
}
