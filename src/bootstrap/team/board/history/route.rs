use super::super::{
    inbox::{Gate, Kind},
    queue,
    report::{Acceptance, Attempt, Board},
    view::{Label, presentation},
};
use super::{
    Entry, Timeline, clock,
    view::{interval, stage},
};
use crate::bootstrap::team::{
    Profile,
    evidence::{field, profile, read_local},
    plan::qa,
    project::sha256,
    stages::reader::Stage,
};
use std::{collections::BTreeMap, path::Path};

pub(super) struct Preparation {
    key: String,
    issue: i32,
    review: Option<String>,
    vacant: bool,
    answer: Option<super::super::answer::Answer>,
}

fn acceptance(profile: Profile) -> &'static str {
    match profile {
        Profile::Rust => "acceptance.rs",
        Profile::Node => "acceptance.test.mjs",
    }
}

pub(super) fn review(
    root: &Path,
    id: &str,
    plan: &str,
    profile: Profile,
) -> Option<(String, String)> {
    let name = acceptance(profile);
    let (case, _) = read_local(root, id, name).ok()?;
    let (manifest, _) = read_local(root, id, "review.txt").ok()?;
    if qa::manifest(plan, &case).ok()? != manifest {
        return None;
    }
    Some((sha256(manifest.as_bytes()).ok()?, case))
}

impl Entry {
    pub(super) fn preparation(&self, root: &Path) -> Option<Preparation> {
        let digest = self.events.output.as_deref()?;
        let (text, _) = read_local(root, &self.id, "plan.txt").ok()?;
        let (key, issue) = self.plan_key(&text, digest)?;
        let profile = profile(&text).ok()?;
        let dir = crate::bootstrap::team::evidence::run_dir(root, &self.id).ok()?;
        let vacant = qa::Plan::vacant(&dir.join(acceptance(profile))).is_ok();
        let review = review(root, &self.id, digest, profile).map(|(hash, _)| hash);
        Some(Preparation {
            key,
            issue,
            review,
            vacant,
            answer: super::super::answer::recorded(root, &self.id, digest),
        })
    }

    fn gate(&self, kind: Kind) -> Option<Gate> {
        Some(Gate {
            id: self.id.clone(),
            version: self.events.output.clone()?,
            ready: Some(self.events.stamps.last()?.1),
            kind,
        })
    }

    fn plan_key(&self, text: &str, digest: &str) -> Option<(String, i32)> {
        let (key, issue) = super::task_key(text, &self.id);
        let issue = issue?;
        if clock::task_id(&key).ok()? != self.events.task || sha256(text.as_bytes()).ok()? != digest
        {
            return None;
        }
        field(text, "criterion")
            .ok()
            .filter(|s| !s.trim().is_empty())?;
        Some((key, issue))
    }

    pub(super) fn confirms(&self, plan: &str, review: &str) -> bool {
        self.produced("plan", plan)
            && self.prepared.as_ref().and_then(|p| p.review.as_deref()) == Some(review)
    }

    fn follows(&self, plan: &Entry) -> bool {
        self.record.plan.as_deref() == Some(&plan.id)
            && self.events.task == plan.events.task
            && plan.finish() < self.start().0
    }

    fn next(&self, row: &Stage, last: bool, t: Label) -> &'static str {
        match row.outcome {
            "incomplete" => t("Verificar os registos", "Check evidence"),
            "failed" => t("Verificar a causa da paragem", "Check the stop reason"),
            "skipped" => t("Sem execução", "Not run"),
            _ if !last => t("Consultar a etapa seguinte", "Inspect the next stage"),
            _ => t(
                "Consultar o resultado da tentativa",
                "Inspect the attempt result",
            ),
        }
    }

    fn steps(&self, t: Label) -> String {
        let reference = self
            .record
            .plan
            .as_deref()
            .filter(|_| self.phase == "qa" || self.approval.is_some())
            .unwrap_or(&self.id);
        let mut stamps = self.events.stamps[1..].iter();
        let mut output = String::new();
        for (i, row) in self.record.rows.iter().enumerate() {
            let dates = interval(&mut stamps, row);
            let adapter = if row.adapter == "-" {
                String::new()
            } else {
                format!(" · {}", row.adapter)
            };
            let next = self.next(row, i + 1 == self.record.rows.len(), t);
            output += &format!(
                r#"<details class="step"><summary>{}{adapter}</summary><p>{} · <code>{reference}</code></p><p>{dates}</p><p>{next}</p></details>"#,
                stage(row, t),
                t("Entrada", "Input")
            );
        }
        if let Some(stop) = self.record.stop {
            output += &format!("<p>{}</p>", stop.label(t));
        }
        output
    }
}

impl Timeline {
    pub(in super::super) fn add_plans(&self, queue: &mut BTreeMap<String, queue::Entry>) {
        for plan in self
            .entries
            .iter()
            .filter_map(|entry| entry.prepared.as_ref())
        {
            queue.entry(plan.key.clone()).or_insert(queue::Entry {
                issue: plan.issue,
                title: None,
            });
        }
    }

    fn plan_result(&self, plan: &Entry, t: Label) -> String {
        let started = self
            .entries
            .iter()
            .any(|e| e.phase == "qa" && e.follows(plan));
        let next = if self.gaps.contains(&plan.id) {
            t("Verificar os registos", "Check evidence")
        } else if started {
            t("Consultar as tentativas de QA", "Inspect QA attempts")
        } else {
            t("Rever o âmbito do plano", "Review plan scope")
        };
        format!("<p>{next}</p>")
    }

    fn test_used(&self, entry: &Entry, plan: &Entry) -> Option<bool> {
        let hash = plan.prepared.as_ref()?.review.as_deref()?;
        let same = |e: &&Entry| e.follows(plan) && e.produced("qa", hash);
        if self.gaps.contains(&plan.id)
            || !entry.produced("qa", hash)
            || self.entries.iter().filter(same).count() != 1
        {
            return None;
        }
        Some(
            self.entries
                .iter()
                .any(|e| self.selected(e) == Some(&entry.id)),
        )
    }

    fn qa_result(&self, entry: &Entry, plan: &Entry, t: Label) -> &'static str {
        match self.test_used(entry, plan) {
            Some(true) => t("Teste utilizado", "Test used"),
            Some(false) => t("Rever o teste gerado", "Review the generated test"),
            None => t("Verificar os registos", "Check evidence"),
        }
    }

    fn next_gate(&self, plan: &Entry) -> Option<Gate> {
        if self.gaps.contains(&plan.id) {
            return None;
        }
        let last = self
            .entries
            .iter()
            .rev()
            .find(|e| e.phase == "qa" && e.record.plan.as_deref() == Some(&plan.id));
        let (entry, kind) = match last {
            Some(qa) if qa.follows(plan) && self.test_used(qa, plan) == Some(false) => {
                (qa, Kind::Test)
            }
            None if plan.prepared.as_ref()?.vacant => (plan, Kind::Scope),
            _ => return None,
        };
        entry.gate(kind)
    }

    pub(in super::super) fn pending(&self, root: &Path, board: &mut Board) {
        // Timeline order already excludes conflicting dates. A later plan
        // retires the proposal even when that plan's output has since changed.
        let latest: BTreeMap<_, _> = self
            .entries
            .iter()
            .filter(|e| e.phase != "qa")
            .map(|e| (&e.events.task, e))
            .collect();
        let current = latest.values().map(|e| e.id.as_str()).collect();
        let undated = board.proposals(&current);
        for plan in latest.values() {
            let Some(p) = &plan.prepared else { continue };
            if !undated.contains(&p.key)
                && let Some(gate) = self.next_gate(plan)
            {
                board.gates.insert(p.key.clone(), gate);
            }
        }
        if board.gates.values().any(|g| matches!(g.kind, Kind::Scope)) {
            super::super::inbox::questions(root, &mut board.gates);
        }
    }

    fn run_result(&self, entry: &Entry, run: &Attempt, t: Label) -> String {
        if run.outcome.is_none() {
            return format!("<p>{}</p>", t("Verificar os registos", "Check evidence"));
        }
        let mut result = String::new();
        if entry.record.plan.is_some() {
            let selected = self.selected(entry);
            result += &format!(
                "<p>{} · {}</p>",
                t("Teste selecionado", "Selected test"),
                selected.unwrap_or(t("Desconhecido", "Unknown"))
            );
            if selected.is_some() {
                let outcome = match run.acceptance {
                    Some(Acceptance::Base(true) | Acceptance::Proposal(true)) => {
                        t("Critério cumprido", "Criterion passed")
                    }
                    Some(_) => t("Critério não cumprido", "Criterion failed"),
                    None => t("Critério sem resultado", "Criterion unknown"),
                };
                result += &format!("<p>{outcome}</p>");
            }
        }
        result += &format!("<p>{}</p>", presentation(run, t).1);
        result
    }

    pub(in super::super) fn paths(
        &self,
        tasks: &[Vec<Attempt>],
        t: Label,
    ) -> BTreeMap<String, String> {
        let runs: BTreeMap<_, _> = tasks.iter().flatten().map(|r| (r.id.as_str(), r)).collect();
        let mut paths = BTreeMap::<String, String>::new();
        let plans: BTreeMap<_, _> = self
            .entries
            .iter()
            .filter_map(|e| Some((e.id.as_str(), (e, e.prepared.as_ref()?))))
            .collect();
        for entry in &self.entries {
            let item = match entry.phase {
                "plan" => entry.prepared.as_ref().map(|p| {
                    (
                        p.key.as_str(),
                        t("Plano", "Plan"),
                        p.answer.as_ref().map(|a| a.detail(t)).unwrap_or_default()
                            + &self.plan_result(entry, t),
                    )
                }),
                "qa" => plans
                    .get(entry.record.plan.as_deref().unwrap_or(""))
                    .filter(|(p, _)| entry.follows(p))
                    .map(|(p, plan)| {
                        let hint = if entry.events.output.is_some() {
                            format!("<p>{}</p>", self.qa_result(entry, p, t))
                        } else {
                            String::new()
                        };
                        (plan.key.as_str(), "QA", hint)
                    }),
                _ => runs.get(entry.id.as_str()).map(|r| {
                    (
                        r.key.as_str(),
                        t("Execução", "Run"),
                        self.run_result(entry, r, t),
                    )
                }),
            };
            if let Some((key, label, result)) = item {
                let steps = entry.steps(t);
                let id = &entry.id;
                let result = self
                    .reviews
                    .get(id)
                    .map(|r| r.html(entry, t))
                    .unwrap_or(result);
                let path = paths.entry(key.to_owned()).or_insert_with(|| {
                    format!("<h3>{}</h3>", t("Percurso da tarefa", "Task path"))
                });
                *path += &format!(
                    r#"<div class="path" data-path-id="{id}"><b>{label}</b> <code>{id}</code>{steps}{result}</div>"#
                );
            }
        }
        paths
    }
}
