use super::{
    history::{timestamp, view::utc},
    integration::{self, Integration},
    period::{DAY, Period},
    report::Board,
    view::Label,
};
use crate::bootstrap::team::evidence::valid_digest;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    path::Path,
};

const LIMIT: u64 = 30 * DAY;

#[derive(Default)]
pub(super) struct Observation {
    dates: Vec<u64>,
    checked: Option<u64>,
    disputed: bool,
}

type Change<'a> = (&'a str, &'a str, u64);

#[derive(Eq, PartialEq, Ord, PartialOrd)]
struct Entry<'a> {
    change: Change<'a>,
    defect: String,
    ms: u64,
}

fn entry(line: &str, now: u64) -> Option<(bool, Entry<'_>)> {
    let fields = line.split('\t').collect::<Vec<_>>();
    let [kind, id, sha, start, key, time] = fields.as_slice() else {
        return None;
    };
    let merged = timestamp(start)?;
    let ms = timestamp(time)?;
    if !(merged..=now).contains(&ms) {
        return None;
    }
    match (*kind, *key) {
        ("checked" | "superseded", "-") => (),
        ("confirmed" | "superseded", key) if valid_digest(key) && ms <= merged + LIMIT => (),
        _ => return None,
    }
    Some((
        *kind == "superseded",
        Entry {
            change: (id, sha, merged),
            defect: key.to_ascii_lowercase(),
            ms,
        },
    ))
}

fn active(text: &str, now: u64) -> impl Iterator<Item = Entry<'_>> {
    let mut rows = BTreeSet::new();
    let mut removed = BTreeSet::new();
    for (withdrawn, row) in text.lines().filter_map(|line| entry(line, now)) {
        if withdrawn {
            removed.insert(row);
        } else {
            rows.insert(row);
        }
    }
    rows.into_iter().filter(move |r| !removed.contains(r))
}

// Resolve conflicting assignments across the project even on a single-run
// board. Only a verified integration can display the resulting evidence.
fn observations<'a>(
    text: &'a str,
    integrations: &str,
    now: u64,
) -> BTreeMap<Change<'a>, Observation> {
    let mut changes = BTreeMap::<Change, Observation>::new();
    let mut defects = BTreeMap::<String, BTreeMap<Change, u64>>::new();
    for event in active(text, now) {
        let (id, sha, merged) = event.change;
        let Some([_, _, _, _, commit, time]) = integration::record(integrations, id) else {
            continue;
        };
        if sha != commit || timestamp(time) != Some(merged) {
            continue;
        }
        if event.defect == "-" {
            let change = changes.entry(event.change).or_default();
            change.checked = change.checked.max(Some(event.ms));
        } else {
            let dates = defects.entry(event.defect).or_default();
            let first = dates.entry(event.change).or_insert(event.ms);
            *first = (*first).min(event.ms);
        }
    }
    for matches in defects.values() {
        for (key, date) in matches {
            let change = changes.entry(*key).or_default();
            if matches.len() == 1 {
                change.dates.push(*date)
            } else {
                change.disputed = true
            }
        }
    }
    changes
}

pub(super) fn attach(root: &Path, board: &mut Board, now: u64) {
    let Some(text) = super::project_record(root, "defects.tsv") else {
        return;
    };
    let Some(merges) = super::project_record(root, "integrations.tsv") else {
        return;
    };
    let mut changes = observations(&text, &merges, now);
    for run in board.tasks.iter_mut().flatten() {
        if let Some(merge) = run.review.as_mut().and_then(|r| r.integration.as_mut())
            && let Some(mut found) =
                changes.remove(&(run.id.as_str(), merge.sha.as_str(), merge.ms))
        {
            found.dates.sort_unstable();
            merge.observation = found;
        }
    }
}

impl Observation {
    pub fn history(&self, id: &str, merged: u64, t: Label) -> String {
        let checked = match self.checked {
            Some(ms) if !self.disputed => {
                format!("{} · {}", t("Seguimento até", "Follow-up through"), utc(ms))
            }
            _ => t("Seguimento por confirmar", "Follow-up unverified").to_string(),
        };
        let mut html = format!(
            r#"<span id="observation-{id}" tabindex="-1">{} · {}<span>{checked}</span>"#,
            t("Fim da observação", "Observation deadline"),
            utc(merged + LIMIT)
        );
        for &date in &self.dates {
            html += &format!(
                "<span data-defect-date>{} · {}</span>",
                t("Defeito confirmado", "Defect confirmed"),
                utc(date)
            );
        }
        html + "</span>"
    }
}

#[derive(Default)]
struct Totals {
    defects: usize,
    affected: usize,
    tasks: usize,
    eligible: usize,
    covered: usize,
    open: usize,
    links: String,
}

impl Totals {
    fn observe(
        &mut self,
        change: &Integration,
        id: &str,
        issue: i32,
        range: &Range<u64>,
        now: u64,
    ) {
        let deadline = change.ms + LIMIT;
        let last = range.end * DAY - 1;
        if change.ms > last || deadline < range.start * DAY {
            return;
        }
        self.eligible += 1;
        self.open += usize::from(deadline >= now);
        let observation = &change.observation;
        let checked = observation.checked >= Some(last.min(deadline)) && !observation.disputed;
        self.covered += usize::from(checked);
        let n = observation
            .dates
            .iter()
            .filter(|ms| range.contains(&(**ms / DAY)))
            .count();
        self.defects += n;
        self.affected += usize::from(n > 0);
        self.links += &format!(
            r#"<button aria-haspopup="dialog" aria-controls="observation-{id}">#{issue} · {id} ↗</button>"#
        );
    }

    fn result(&self, t: Label) -> String {
        if self.defects == 0 && (self.eligible == 0 || self.covered != self.eligible) {
            return t("Seguimento indisponível", "Follow-up unavailable").into();
        }
        let defects = if self.defects == 1 {
            t("defeito", "defect")
        } else {
            t("defeitos", "defects")
        };
        let changes = if self.affected == 1 {
            t("alteração", "change")
        } else {
            t("alterações", "changes")
        };
        let tasks = if self.tasks == 1 {
            t("tarefa", "task")
        } else {
            t("tarefas", "tasks")
        };
        format!(
            "{} {defects} · {} {changes} · {} {tasks}",
            self.defects, self.affected, self.tasks
        )
    }

    fn panel(&self, title: &str, period: Period, t: Label) -> String {
        let mut html = format!(
            "<div><b>{title}</b> · {} UTC<h3>{}</h3>",
            period.dates(),
            self.result(t)
        );
        if self.eligible > 0 {
            html += &format!(
                r#"<p>{} · {}/{}<br>{} · {}<br>{} · {}</p><details class="evidence"><summary>{}</summary>{}</details>"#,
                t("Seguimento", "Follow-up"),
                self.covered,
                self.eligible,
                t("Seguimento em falta", "Missing follow-up"),
                self.eligible - self.covered,
                t("Janelas abertas", "Open windows"),
                self.open,
                t("Ver alterações", "View changes"),
                self.links
            );
        }
        html + "</div>"
    }
}

fn totals(board: &Board, period: Period, now: u64) -> Totals {
    let mut result = Totals::default();
    let range = period.range();
    for runs in &board.tasks {
        let before = result.defects;
        for run in runs {
            if let Some(change) = run.review.as_ref().and_then(|r| r.integration.as_ref()) {
                result.observe(change, &run.id, run.issue.unwrap(), &range, now);
            }
        }
        result.tasks += usize::from(result.defects > before);
    }
    result
}

pub(super) fn html(board: &Board, period: Period, now: u64, t: Label) -> String {
    let previous = period.previous();
    format!(
        r#"<div class="defects"><h3>{}</h3><p>{}</p><div class="series">{}{}</div></div>"#,
        t("Defeitos confirmados", "Confirmed defects"),
        t(
            "Cada defeito conta na primeira confirmação até 30 dias após a integração. O seguimento cobre as alterações em observação no período.",
            "Each defect counts on its first confirmation within 30 days of integration. Follow-up covers changes under observation in the period."
        ),
        totals(board, period, now).panel(t("Período atual", "Current period"), period, t),
        totals(board, previous, now).panel(t("Período anterior", "Previous period"), previous, t)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defects_cover_each_intersection_to_the_last_millisecond() {
        let now = 100 * DAY;
        let check = |start, until| {
            let integration = Integration {
                sha: String::new(),
                branch: String::new(),
                ms: start,
                observation: Observation {
                    checked: Some(until),
                    ..Default::default()
                },
            };
            let mut totals = Totals::default();
            totals.observe(&integration, "factory.Example123", 8, &(93..100), now);
            (totals.eligible, totals.covered, totals.open)
        };
        assert_eq!(check(now, now), (0, 0, 0));
        assert_eq!(check(now - 1, now - 1), (1, 1, 1));
        assert_eq!(check(70 * DAY, now - 1), (1, 1, 1));
        assert_eq!(check(70 * DAY - 1, now - 1), (1, 1, 0));
        assert_eq!(check(70 * DAY, now - 2), (1, 0, 1));
        assert_eq!(check(63 * DAY, 93 * DAY), (1, 1, 0));
        assert_eq!(check(63 * DAY, 93 * DAY - 1), (1, 0, 0));
        assert_eq!(check(63 * DAY - 1, now), (0, 0, 0));
    }
}
