mod usage;
use super::super::{
    evidence::{read_local, run_dir, validate_id},
    stages::reader::{self, Record},
    stops::{self, Reason},
};
use super::{
    report::State,
    view::{self, Label},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Default)]
struct Sample {
    known: usize,
    sum: u128,
}

impl Sample {
    fn add(&mut self, value: Option<u64>) {
        if let Some(n) = value {
            self.known += 1;
            self.sum += u128::from(n);
        }
    }

    fn duration(&self, label: String, count: usize) -> String {
        let n = self.known as u128;
        let (sum, mean) = match (self.sum + n / 2).checked_div(n) {
            Some(ms) => (format!("{} ms", self.sum), format!("{ms} ms")),
            None => ("—".to_owned(), "—".to_owned()),
        };
        format!(
            "<tr><th>{label}</th><td>{}/{}</td><td>{sum}</td><td>{mean}</td></tr>",
            self.known, count
        )
    }
}

#[derive(Default)]
pub(super) struct Summary {
    pub(super) history: super::history::Timeline,
    pub(super) progress: Option<super::progress::Progress>,
    states: Vec<State>,
    traces: usize,
    stops: Vec<Reason>,
    timings: BTreeMap<(&'static str, &'static str), (Sample, usize)>,
    usage: usage::Totals,
    partial: bool,
}

// A surviving history file can reveal a missing QA trace. Count each pair once.
fn qa_id<'a>(name: &'a str, plan: &str) -> Option<&'a str> {
    let stem = name.strip_suffix(".tsv")?;
    stem.strip_prefix("qa-")
        .or_else(|| stem.strip_prefix("history-").filter(|id| *id != plan))
}

fn qa_ids(dir: &Path, plan: &str) -> Option<BTreeSet<String>> {
    let mut ids = BTreeSet::new();
    for entry in fs::read_dir(dir).ok()? {
        let name = entry.ok()?.file_name();
        let Some(id) = qa_id(name.to_str()?, plan) else {
            continue;
        };
        validate_id(id).ok()?;
        ids.insert(id.to_owned());
        if ids.len() > 128 {
            return None;
        }
    }
    Some(ids)
}

impl Summary {
    pub(super) fn run(&mut self, root: &Path, id: &str, state: State, text: &str) {
        self.states.push(state);
        if state == State::Failed {
            self.stops.push(stops::recorded_reason(text));
        }
        if let Ok(record) = reader::read(root, id) {
            self.traces += 1;
            self.collect(root, "run", id, id, record, Some(text));
        } else {
            self.history.gap(id);
        }
    }

    // Plans live alongside runs. Only visit a plan's QA history in the project view.
    pub(super) fn preparation(&mut self, root: &Path, id: &str) -> bool {
        let Ok(dir) = run_dir(root, id) else {
            return false;
        };
        if dir.join("report.txt").symlink_metadata().is_ok() {
            return false;
        }
        let Ok((text, _)) = read_local(root, id, "stages-v1.tsv") else {
            return false;
        };
        let Ok(record) = reader::parse(&text, "plan", id) else {
            return false;
        };
        self.collect(root, "plan", id, id, record, None);
        let Some(ids) = qa_ids(&dir, id) else {
            self.history.gap(id);
            self.partial = true;
            return true;
        };
        for qa in ids {
            let trace = read_local(root, id, &format!("qa-{qa}.tsv"))
                .and_then(|(text, _)| reader::parse(&text, "qa", &qa));
            match trace {
                Ok(record) if record.plan.as_deref() == Some(id) => {
                    self.collect(root, "qa", id, &qa, record, None);
                }
                _ => {
                    self.partial = true;
                    self.history.gap(id);
                }
            }
        }
        true
    }

    fn collect(
        &mut self,
        root: &Path,
        phase: &'static str,
        dir: &str,
        id: &str,
        record: Record,
        report: Option<&str>,
    ) {
        if phase != "run"
            && let Some(stop) = record.stop
        {
            self.stops.push(stop);
        }
        self.usage.collect(root, phase, dir, id, &record);
        for row in &record.rows {
            if row.outcome == "skipped" {
                continue;
            }
            let label = row.label();
            let (time, started) = self.timings.entry((phase, label)).or_default();
            *started += 1;
            time.add(row.elapsed_ms);
        }
        let run = report.map(|text| (text, self.progress.is_some()));
        self.history.observe(root, phase, dir, id, record, run);
    }

    fn stages(&self, t: Label) -> String {
        if self.timings.is_empty() {
            return String::new();
        }
        let rows: String = self
            .timings
            .iter()
            .map(|(&(phase, role), (v, started))| {
                let phase = match phase {
                    "plan" => t("Planeamento", "Planning"),
                    "qa" => "QA",
                    _ => t("Execução", "Run"),
                };
                let role = match role {
                    "base" => t("Base", "Baseline"),
                    "candidate" => t("Proposta", "Candidate"),
                    _ => view::role(role, t),
                };
                v.duration(format!("{phase} · {role}"), *started)
            })
            .collect();
        table(
            &[
                t("Etapa", "Stage"),
                t("Amostras", "Samples"),
                "Total",
                t("Média", "Mean"),
            ],
            &rows,
        )
    }

    pub(super) fn html(&self, tasks: usize, t: Label) -> String {
        let n = self.states.len();
        let task = if tasks == 1 {
            t("tarefa", "task")
        } else {
            t("tarefas", "tasks")
        };
        let attempt = if n == 1 {
            t("tentativa", "attempt")
        } else {
            t("tentativas", "attempts")
        };
        let counts = summary(self.states.iter().map(|s| view::description(*s, t).1));
        let reasons = summary(self.stops.iter().map(|r| r.label(t)));
        let partial = if self.partial {
            t(" · QA incompleto", " · Partial QA")
        } else {
            ""
        };
        format!(
            r#"<details class="insights"><summary>{} · {tasks} {task} · {n} {attempt}</summary><p>{} {}/{n}{partial}</p><p>{counts}</p><p>{} · {reasons}</p>{}{}</details>"#,
            t("Métricas", "Metrics"),
            t("Registos de execução", "Run traces"),
            self.traces,
            t("Paragens", "Stops"),
            self.stages(t),
            self.usage.html(t)
        )
    }
}

pub(super) fn table(labels: &[&str], rows: &str) -> String {
    let headers: String = labels.iter().map(|h| format!("<th>{h}</th>")).collect();
    format!("<div><table><thead><tr>{headers}</tr></thead><tbody>{rows}</tbody></table></div>")
}

fn summary(items: impl Iterator<Item = &'static str>) -> String {
    let mut totals = BTreeMap::new();
    for label in items {
        *totals.entry(label).or_insert(0usize) += 1;
    }
    if totals.is_empty() {
        return "—".into();
    }
    totals
        .iter()
        .map(|(label, n)| format!("{label} · {n}"))
        .collect::<Vec<_>>()
        .join(" / ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn count_history_and_stages_once_at_the_qa_limit() {
        let project = crate::bootstrap::process::Temp::new().unwrap();
        let dir = &project.path;
        let plan = "factory.PlanRun001";
        fs::write(dir.join(format!("history-{plan}.tsv")), "").unwrap();
        for n in 0..128 {
            for prefix in ["history", "qa"] {
                fs::write(dir.join(format!("{prefix}-factory.{n:010}.tsv")), "").unwrap();
            }
        }
        assert_eq!(qa_ids(dir, plan).unwrap().len(), 128);
        fs::write(dir.join("history-factory.0000000128.tsv"), "").unwrap();
        assert!(qa_ids(dir, plan).is_none());
    }

    #[test]
    fn unavailable_directory_is_never_a_plan() {
        let project = crate::bootstrap::process::Temp::new().unwrap();
        assert!(!Summary::default().preparation(&project.path, "factory.Example123"));
    }
}
