use super::super::{
    report::Board,
    view::{Label, stage},
};
use super::{BTreeMap, BTreeSet, Timeline};
use crate::bootstrap::team::{
    feedback::recurring::{Group, Suggestions},
    stops,
};

fn kind(group: &Group, t: Label) -> &'static str {
    match group.kind {
        "positive" => t("Verificação positiva", "Positive check"),
        "challenge" => t("Contestação humana", "Human challenge"),
        "problem" if group.reason != "-" => t("Paragem confirmada", "Confirmed stop"),
        "problem" => t("Problema", "Problem"),
        _ => t("Por verificar", "Unresolved"),
    }
}

fn category_name(code: &str, t: Label) -> &'static str {
    match code {
        "useful_result" => t("Resultado útil", "Useful result"),
        "unnecessary_step" => t("Passo desnecessário", "Unnecessary step"),
        "missed_requirement" => t("Requisito em falta", "Missed requirement"),
        _ => t("Paragem", "Stop"),
    }
}

fn category(group: &Group, t: Label) -> String {
    let name = category_name(&group.category, t);
    match stops::reason(group.reason) {
        Some(reason) if group.category == "stop" => reason.label(t).into(),
        Some(reason) => format!("{name} · {}", reason.label(t)),
        None => name.into(),
    }
}

struct Links<'a> {
    issues: BTreeMap<&'a str, Option<i32>>,
    stages: BTreeMap<(&'a str, &'a str), bool>,
}

impl Links<'_> {
    fn occurrence(&self, run: &str, stage: &str, t: Label) -> String {
        let issue = self.issues[run]
            .map(|n| format!("#{n} · "))
            .unwrap_or_default();
        let (target, extra) = match self.stages.get(&(run, stage)) {
            Some(worker) => {
                let team = if *worker {
                    format!(
                        r#"<button aria-controls="worker-{run}-{stage}">{} ↗</button>"#,
                        t("Equipa", "Team")
                    )
                } else {
                    String::new()
                };
                (format!("stage-{run}-{stage}"), team)
            }
            None => (
                format!("attempt-{run}"),
                t("Etapa por verificar", "Stage unverified").into(),
            ),
        };
        format!(
            r#"<li><code>{issue}{run}</code><button aria-haspopup="dialog" aria-controls="{target}">{} ↗</button>{extra}</li>"#,
            t("Produção", "Production")
        )
    }

    fn group(&self, g: &Group, tasks: usize, attempts: &BTreeSet<String>, t: Label) -> String {
        let stage = stage(g.stage, t);
        let rows: String = attempts
            .iter()
            .map(|run| self.occurrence(run, g.stage, t))
            .collect();
        let criterion = if g.criterion == "-" {
            t("Sem critério", "No criterion")
        } else {
            &g.criterion
        };
        let n = attempts.len();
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
        format!(
            r#"<details data-kind="{}"><summary><b>{} · {}</b><span>{} · {stage} · {} · {tasks} {task} · {n} {attempt}</span></summary><ol>{rows}</ol></details>"#,
            g.kind,
            kind(g, t),
            category(g, t),
            g.profile,
            criterion
        )
    }
}

impl Timeline {
    pub(in super::super) fn completed_stage(
        &self,
        id: &str,
        role: &str,
    ) -> Option<(u64, u64, u64)> {
        let entry = self.entries.iter().find(|e| e.id == id)?;
        if entry.issue.is_none() && entry.prepared.is_none() {
            return None;
        }
        let (_, dates) = entry
            .timed()
            .find(|(row, _)| row.role == role && row.outcome == "ok")?;
        let [(first, start), (last, end)] = dates else {
            return None;
        };
        (start <= end).then_some((*first, *last, *end))
    }

    pub(in super::super) fn learning(
        &self,
        board: &Board,
        suggestions: &Suggestions,
        t: Label,
    ) -> String {
        let issues = board
            .tasks
            .iter()
            .flatten()
            .map(|run| (run.id.as_str(), run.issue))
            .collect();
        let stages = self
            .entries
            .iter()
            .filter(|e| e.phase == "run")
            .flat_map(|entry| {
                entry
                    .timed()
                    .map(|(row, _)| ((entry.id.as_str(), row.label()), row.name == "worker"))
            })
            .collect();
        let links = Links { issues, stages };
        let mut verified = BTreeSet::<&String>::new();
        let mut groups = String::new();
        for (group, tasks, runs) in suggestions.recurring() {
            if group.kind != "unresolved" {
                verified.extend(runs);
            }
            groups += &links.group(group, tasks, runs, t);
        }
        let missing = links.issues.len() - verified.len();
        if groups.is_empty() {
            groups = format!(
                "<p>{}</p>",
                t(
                    "Registo de feedback · Sem observações verificáveis.",
                    "Feedback log · No verifiable observations."
                )
            )
        }
        groups += &board.roles.html(category_name, t);
        if let Some(comparison) = &board.comparison {
            groups += &comparison.html(
                &links.issues,
                |run, qa| {
                    self.entries
                        .iter()
                        .find(|e| e.phase == "run" && e.id == run)
                        .and_then(|entry| self.selected(entry))
                        == Some(qa)
                },
                category_name,
                t,
            );
        }
        format!(
            r#"<div id="learning" role="tabpanel" aria-labelledby="learning-tab" hidden><h2 class="production">{}</h2><p>{}</p><p>{} · {missing}</p>{groups}</div>"#,
            t("Observações do projeto", "Project observations"),
            t(
                "Cada grupo compara o mesmo comportamento em todo o histórico. Uma tentativa pode pertencer a vários grupos. Abre uma ocorrência e usa Esc para voltar.",
                "Each group matches the same behavior across the full history. An attempt can belong to several groups. Open an occurrence and press Esc to return."
            ),
            t(
                "Tentativas sem observações verificadas",
                "Attempts without verified observations"
            )
        )
    }
}
