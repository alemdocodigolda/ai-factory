use super::super::feedback::recurring::{Outcome, Suggestion, Suggestions};
use super::{
    report::Attempt,
    view::{self, Label},
};
use std::{cmp::Reverse, path::Path, time::SystemTime};

#[derive(Default)]
pub(super) struct Progress {
    reports: usize,
    suggestions: Suggestions,
}

fn result(o: &Outcome, t: Label) -> (&'static str, &'static str) {
    match o.human {
        "approve" => ("good", t("Aprovação humana", "Approved by operator")),
        "changes" => (
            "hold",
            t("Operador pediu alterações", "Operator requested changes"),
        ),
        "decline" => ("hold", t("Recusa humana", "Declined by operator")),
        _ => signal(o.signal, t),
    }
}

fn signal(value: &str, t: Label) -> (&'static str, &'static str) {
    match value {
        "checks_failed" => ("stop", t("Falha na verificação", "Check failed")),
        "changes_requested" => (
            "hold",
            t("Revisor pediu alterações", "Reviewer requested changes"),
        ),
        "refused" => ("hold", t("Recusa de controlo", "Control refusal")),
        "already_satisfied" => ("good", t("Objetivo já cumprido", "Already satisfied")),
        "review_required" => ("review", t("Proposta pronta", "Proposal ready")),
        _ => ("stop", t("Outra falha", "Other failure")),
    }
}

pub(super) fn history(run: &Attempt, t: Label, events: String) -> String {
    let Some(o) = &run.outcome else {
        return events;
    };
    let (tone, label) = result(o, t);
    let label = if events.is_empty() { label } else { &events };
    format!(
        r#"<span class="outcome {tone}" data-signal="{}" data-human="{}">{label}</span>"#,
        o.signal, o.human
    )
}

type Verified<'a> = (&'a Attempt, &'a Outcome);

fn recent(runs: &mut [Verified<'_>], t: Label) -> String {
    if runs.is_empty() {
        return t("Sem tentativas verificadas", "No verified attempts").into();
    }
    runs.sort_unstable_by_key(|(r, _)| Reverse(r.order()));
    let entries: String = runs
        .iter()
        .take(8)
        .map(|(r, o)| {
            let name = r.issue.map_or_else(
                || r.local.clone().unwrap_or_else(|| r.id.clone()),
                |n| format!("#{n}"),
            );
            let (tone, label) = result(o, t);
            format!(r#"<li class="{tone}"><b>{name}</b><span>{label}</span></li>"#)
        })
        .collect();
    format!(
        r#"{}<ol class="recent">{entries}</ol>"#,
        t(
            "Últimas verificadas · da mais recente para a mais antiga",
            "Latest verified attempts · newest first"
        )
    )
}

fn suggestion(s: &Suggestion, t: Label) -> String {
    let kind = if s.action == "qa_guidance" {
        t("Orientação de QA", "QA guidance")
    } else {
        t("Revisão manual", "Manual review")
    };
    let stage = match s.stage {
        "base" => t("Base", "Baseline"),
        "candidate" => t("Proposta", "Candidate"),
        _ => view::role(s.stage, t),
    };
    let criterion = if s.criterion == "-" {
        String::new()
    } else {
        format!(" · {}", s.criterion)
    };
    format!(
        r#"<li data-action="{}"><b>{kind}</b> · {} · {stage}{criterion}
        <span>{} {} · {} {}</span><p>{}</p></li>"#,
        s.action,
        s.profile,
        s.tasks,
        t("tarefas", "tasks"),
        s.attempts,
        t("tentativas", "attempts"),
        t(s.instruction_pt, s.instruction)
    )
}

fn proposals(items: &[Suggestion], pending: usize, t: Label) -> String {
    let note = if pending > 0 {
        format!(
            r#"<p class="caution">{} · {pending}</p>"#,
            t(
                "Histórico de propostas incompleto · por verificar",
                "Incomplete proposal history · unresolved"
            )
        )
    } else if items.is_empty() {
        t(
            "Sem problemas recorrentes em duas ou mais tarefas.",
            "No recurring problems across two or more tasks.",
        )
        .into()
    } else {
        String::new()
    };
    if items.is_empty() {
        return note;
    }
    let entries: String = items.iter().map(|s| suggestion(s, t)).collect();
    format!(
        r#"{note}<ol class="proposals">{entries}</ol><p>{} <code>factory feedback --project . --improve</code></p>"#,
        t(
            "Consulta as referências na raiz do projeto.",
            "Inspect the evidence at the project root."
        )
    )
}

impl Progress {
    pub(super) fn observe(&mut self, root: &Path, run: &str, text: &str, modified: SystemTime) {
        self.reports += 1;
        self.suggestions.observe(root, run, text, modified);
    }

    pub(super) fn html(self, groups: &[Vec<Attempt>], t: Label, watch: bool) -> String {
        if self.reports == 0 {
            return String::new();
        }
        let mut runs: Vec<_> = groups
            .iter()
            .flatten()
            .filter_map(|r| r.outcome.as_ref().map(|o| (r, o)))
            .collect();
        let verified = runs.len();
        let tasks = groups
            .iter()
            .filter(|g| g.iter().any(|r| r.outcome.is_some()))
            .count();
        let extra = verified - tasks;
        let unresolved = self.reports - verified;
        let checks = runs
            .iter()
            .filter(|(_, o)| o.signal == "checks_failed")
            .count();
        let changes = runs
            .iter()
            .filter(|(_, o)| o.signal == "changes_requested" || o.human == "changes")
            .count();
        let refusals = runs
            .iter()
            .filter(|(_, o)| o.signal == "refused" || o.human == "decline")
            .count();
        let (items, pending) = self.suggestions.finish();
        let count = items.len();
        let indicators: String = [
            (extra, t("Tentativas extra", "Extra attempts")),
            (checks, t("Verificações falhadas", "Failed checks")),
            (changes, t("Alterações pedidas", "Changes requested")),
            (refusals, t("Recusas", "Refusals")),
            (
                count,
                if pending == 0 {
                    t("Propostas de melhoria", "Improvement proposals")
                } else {
                    t("Propostas · dados parciais", "Proposals · partial data")
                },
            ),
        ]
        .into_iter()
        .map(|(value, label)| format!("<span><b>{value}</b>{label}</span>"))
        .collect();
        let pause = if watch {
            t(
                " · Atualização em pausa enquanto consultas os detalhes.",
                " · Refresh paused while you view details.",
            )
        } else {
            ""
        };
        format!(
            r#"<details class="evolution" data-verified="{verified}" data-tasks="{tasks}" data-extra="{extra}" data-checks="{checks}" data-changes="{changes}" data-refusals="{refusals}" data-unresolved="{unresolved}" data-proposals="{count}" data-pending="{pending}">
<summary><span class="progress-label"><b>{}</b><span>{} {verified} · {} {tasks} · {} {unresolved}</span></span>
<span class="indicators">{indicators}</span></summary>
<div class="progress-body"><p>{}{pause}</p><div class="trend">{}</div><h3>{}</h3>{}</div>
</details>"#,
            t("Evolução da Factory", "Factory progress"),
            t("Tentativas verificadas", "Verified attempts"),
            t("Tarefas", "Tasks"),
            t("Por verificar", "Unresolved"),
            t(
                "Uma tentativa extra pode indicar retrabalho. Os pedidos de alterações e as recusas incluem decisões humanas.",
                "An extra attempt can indicate rework. Requests for changes and refusals include human decisions."
            ),
            recent(&mut runs, t),
            t("Propostas por prioridade", "Proposals by priority"),
            proposals(&items, pending, t)
        )
    }
}

pub(super) const STYLE: &str = r#"
.evolution{margin-bottom:12px;background:white;border:1px solid #dce3df;border-radius:12px;font-size:14px}
.evolution summary{cursor:pointer;list-style:none;padding:17px 19px;display:grid;align-items:center;gap:18px;grid-template-columns:auto 1fr auto}
.evolution summary::-webkit-details-marker{display:none}
.evolution summary:focus-visible{outline:3px solid #276ad3;outline-offset:3px;border-radius:12px}
.evolution summary:hover{background:#f9fbfa;border-radius:12px}
.evolution summary:after{content:"";width:8px;height:8px;border:solid #34594e;border-width:0 2px 2px 0;transform:rotate(45deg);margin:0 3px 4px}
.evolution[open] summary:after{transform:rotate(225deg);margin-top:7px}
.progress-label b{font-size:16px;letter-spacing:-.3px}
.progress-label span,.indicators span{display:block;color:#4c655d;font-size:12px}
.progress-label span{margin-top:4px}
.indicators{display:grid;grid-template-columns:repeat(5,1fr);gap:10px;font-variant-numeric:tabular-nums}
.indicators span{padding-left:14px;border-left:1px solid #e1e9e5}
.indicators b{display:block;font-size:22px;line-height:1.2;color:#16342f;margin-bottom:3px}
.indicators span:last-child b{color:#08664c}
.evolution:not([data-pending="0"]) .indicators span:last-child b{color:#894900}
.outcome{font-weight:650;color:var(--tone)}
.progress-body{border-top:1px solid #e1e9e5;padding:16px 19px 20px}
.progress-body>p,.trend{font-size:13px;color:#455f58}
.progress-body h3{margin:18px 0 8px;font-size:15px}
.progress-body .caution{color:#894900}
.trend{margin-top:14px}
.recent,.proposals{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,150px),1fr));gap:8px;margin:9px 0 0}
.recent li,.proposals li{margin:0;padding:10px 12px;border-radius:6px;overflow-wrap:anywhere;background:#f4f7f5}
.good{--tone:#08664c}.review{--tone:#2856ae}.hold{--tone:#925000}.stop{--tone:#a13028}
.recent li{border-left:3px solid var(--tone)}
.recent b,.proposals b{color:#16342f}
.proposals{grid-template-columns:repeat(auto-fit,minmax(min(100%,320px),1fr));margin-bottom:12px;counter-reset:priority}
.proposals li{border:1px solid #dce8e2;padding:14px;counter-increment:priority}
.proposals li b:before{content:counter(priority) " · ";color:#08664c}
.proposals p{margin:8px 0 0}
.progress-body code{overflow-wrap:anywhere;user-select:all}
@media(max-width:1120px){.evolution summary{grid-template-columns:1fr auto;gap:12px}.evolution summary:after{grid-column:2;grid-row:1}.indicators{grid-column:1/-1}.indicators span:first-child{padding-left:0;border:0}}
@media(max-width:650px){.indicators{grid-template-columns:1fr 1fr}.indicators span{padding:0;border:0}.indicators span:last-child{grid-column:1/-1}.indicators b{display:inline-block;margin:0 6px 0 0;font-size:17px}.progress-body,.evolution summary{padding:14px}}
"#;
