use super::super::view::{Label, role};
use super::{Entry, Timeline};
use crate::bootstrap::team::stages::reader::Stage;

pub(in super::super) fn date((seq, ms): (u64, u64)) -> String {
    format!("{} · {seq}", utc(ms))
}

pub(in super::super) fn utc(ms: u64) -> String {
    format!(r#"<time data-utc="{ms}">{ms} ms UTC</time>"#)
}

pub(super) fn stage(row: &Stage, t: Label) -> String {
    let name = match row.name {
        "base" => t("Base", "Baseline"),
        "candidate" => t("Proposta", "Candidate"),
        "workers" => t("Agentes", "Workers"),
        _ => role(row.role, t),
    };
    let (icon, status) = match row.outcome {
        "ok" => ('✓', t("Concluída", "Completed")),
        "failed" => ('×', t("Parou", "Stopped")),
        "skipped" => ('−', t("Ignorada", "Skipped")),
        _ => (
            '…',
            t("Interrompida ou em curso", "Interrupted or in progress"),
        ),
    };
    let elapsed = row
        .elapsed_ms
        .map(|ms| format!(" · {ms} ms"))
        .unwrap_or_default();
    format!(r#"<b aria-hidden="true">{icon}</b> {name} · {status}{elapsed}"#)
}

impl Entry {
    // Events::stages already checked every begin/end or skip against this trace.
    pub(super) fn timed(&self) -> impl Iterator<Item = (&Stage, &[(u64, u64)])> {
        let mut stamps = &self.events.stamps[1..];
        self.record.rows.iter().map(move |row| {
            let (dates, rest) = stamps.split_at(1 + usize::from(row.elapsed_ms.is_some()));
            stamps = rest;
            (row, dates)
        })
    }
}

pub(super) fn interval(stamps: &[(u64, u64)]) -> String {
    stamps
        .iter()
        .copied()
        .map(date)
        .collect::<Vec<_>>()
        .join(" → ")
}

fn stages(entry: &Entry, t: Label) -> String {
    let mut html = String::new();
    for (row, stamps) in entry.timed() {
        let dates = interval(stamps);
        html += &format!(
            r#"<p data-outcome="{}">{}<span>{dates}</span></p>"#,
            row.outcome,
            stage(row, t)
        );
    }
    if let Some(stop) = entry.record.stop {
        html += &format!("<p>{}</p>", stop.label(t));
    }
    html
}

impl Timeline {
    fn row(&self, entry: &Entry, t: Label) -> String {
        let phase = match entry.phase {
            "plan" => t("Plano", "Plan"),
            "qa" => "QA",
            _ => t("Execução", "Run"),
        };
        let stamp = date(entry.start());
        let id = &entry.id;
        let mut link = String::new();
        let mut selected = String::new();
        if let Some(parent) = &entry.record.plan
            && entry.phase != "plan"
        {
            link = format!("{} <code>{parent}</code>", t("Plano", "Plan"));
            if entry.phase == "run" {
                let qa = self.selected(entry);
                selected = format!(r#" data-selected-qa="{}""#, qa.unwrap_or("unknown"));
                link += &format!(
                    "{} <code>{}</code>",
                    t("Teste selecionado", "Selected test"),
                    qa.unwrap_or(t("Desconhecido", "Unknown"))
                );
            }
        }
        let issue = entry.issue.map(|n| format!(" #{n}")).unwrap_or_default();
        let stages = stages(entry, t);
        format!(
            r#"<tr data-history="{id}"{selected}><th scope="row">{phase}{issue}<code>{id}</code><span>{stamp}</span></th><td>{link}</td><td>{stages}</td></tr>"#
        )
    }

    pub(in super::super) fn html(&self, t: Label) -> String {
        if self.entries.is_empty() && self.gaps.is_empty() {
            return String::new();
        }
        let title = t("Histórico do projeto", "Project history");
        let warning = if self.gaps.is_empty() {
            ""
        } else {
            t(
                "<p>Histórico incompleto · faltam dados verificáveis. Consulta os cartões das execuções sem data.</p>",
                "<p>Incomplete history · some evidence is missing or invalid. Check the cards for undated runs.</p>",
            )
        };
        if self.entries.is_empty() {
            return format!(
                r#"<details class="insights timeline"><summary>{title}</summary>{warning}</details>"#
            );
        }
        let rows: String = self.entries.iter().map(|e| self.row(e, t)).collect();
        format!(
            r#"<details class="insights timeline"><summary>{title}</summary>{warning}<div><table><thead><tr><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>{rows}</tbody></table></div></details>"#,
            t(
                "Tentativa · início UTC · sequência",
                "Attempt · UTC start · sequence"
            ),
            t("Origem", "Source"),
            t("Etapas · duração", "Stages · duration")
        )
    }
}
