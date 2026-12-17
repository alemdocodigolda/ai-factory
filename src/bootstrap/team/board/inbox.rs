use super::{
    decision::Response,
    history::timestamp,
    queue,
    report::{Attempt, Board, issue_key},
    view::Label,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub(super) enum Kind {
    Scope,
    Test,
    Proposal,
    Question(String),
}

pub(super) struct Gate {
    pub id: String,
    pub version: String,
    pub ready: Option<u64>,
    pub kind: Kind,
}

impl Gate {
    fn proposal(run: &mut Attempt, current: bool) -> Option<Self> {
        let review = run.review.as_mut()?;
        if !matches!(review.response, Response::Pending(_)) {
            return None;
        }
        if !current {
            review.response = Response::Superseded;
            return None;
        }
        Some(Self {
            id: run.id.clone(),
            version: review.patch.clone(),
            ready: review.ready,
            kind: Kind::Proposal,
        })
    }

    pub(super) fn action(&self, t: Label) -> &'static str {
        match self.kind {
            Kind::Scope => t("Rever o âmbito do plano", "Review plan scope"),
            Kind::Test => t("Rever o teste gerado", "Review generated test"),
            Kind::Proposal => t("Rever a proposta", "Review proposal"),
            Kind::Question(_) => t("Esclarecer requisito", "Clarify requirement"),
        }
    }

    fn copy(&self, t: Label) -> (&'static str, &'static str, String, &'static str) {
        match &self.kind {
            Kind::Scope => (
                "scope",
                t("Plano", "Plan"),
                t(
                    "O plano está pronto para revisão.",
                    "The plan is ready for review.",
                )
                .into(),
                t(
                    "Avançar na CLI partilha o código selecionado com QA para gerar um teste.",
                    "Continuing in the CLI shares selected code with QA to generate a test.",
                ),
            ),
            Kind::Test => (
                "test",
                "QA",
                t(
                    "O teste aguarda revisão antes de ser executado.",
                    "The test needs review before it runs.",
                )
                .into(),
                t(
                    "Avançar na CLI executa os testes e pode enviar código aos agentes.",
                    "Continuing in the CLI runs checks and may send code to workers.",
                ),
            ),
            Kind::Proposal => (
                "proposal",
                t("Execução", "Run"),
                t(
                    "A proposta passou nas verificações locais.",
                    "The proposal passed local checks.",
                )
                .into(),
                t(
                    "A decisão fica local. Publicar no GitHub exige autorização separada.",
                    "The decision stays local. Publishing to GitHub needs separate approval.",
                ),
            ),
            Kind::Question(text) => (
                "question",
                t("Requisitos", "Requirements"),
                text.replace('&', "&amp;"),
                t(
                    "Confirma o requisito com a equipa antes de rever o plano.",
                    "Check the requirement with the team before reviewing the plan.",
                ),
            ),
        }
    }

    pub(super) fn detail(&self, t: Label) -> String {
        let (_, stage, reason, effect) = self.copy(t);
        format!(
            r#"<div class="request" id="gate-{}"><b>{stage} · {}</b><p>{reason} {effect}</p><code>{} · SHA-256 {}</code></div>"#,
            self.id,
            self.action(t),
            self.id,
            self.version
        )
    }

    pub(super) fn item(&self, title: &str, t: Label) -> String {
        let (kind, stage, reason, effect) = self.copy(t);
        let wait = match self.ready {
            Some(ms) => format!(r#"<time data-wait="{ms}">{ms} ms UTC</time>"#),
            None => t("Espera desconhecida", "Wait unknown").to_owned(),
        };
        format!(
            r#"<div class="request" data-gate="{kind}">
        <div><small>{stage}</small><h3>{}</h3><b>{title}</b></div>
        <div><b>{reason}</b><p>{effect}</p><code>{} · SHA-256 {}</code></div>
        <div>{wait}<button aria-haspopup="dialog" aria-controls="gate-{}">{} <span aria-hidden="true">↗</span></button></div></div>"#,
            self.action(t),
            self.id,
            self.version,
            self.id,
            t("Ver em Produção", "View in Production")
        )
    }
}

impl Board {
    pub(super) fn proposals(&mut self, current: &BTreeSet<&str>) -> BTreeSet<String> {
        let mut undated = BTreeSet::new();
        for group in &mut self.tasks {
            let run = &mut group[0];
            if run.start.is_none() {
                undated.insert(run.key.clone());
            }
            if let Some(gate) = Gate::proposal(
                run,
                run.start.is_none() || current.contains(run.id.as_str()),
            ) {
                self.gates.insert(run.key.clone(), gate);
            }
        }
        undated
    }
}

fn question(row: &str) -> Option<(String, &str, &str, Option<u64>, String)> {
    let fields = row.split('\t').collect::<Vec<_>>();
    let [repo, number, plan, sha, date, text] = fields.as_slice() else {
        return None;
    };
    let (key, _) = issue_key(repo, number)?;
    let ready = if *date == "-" {
        None
    } else {
        Some(timestamp(date)?)
    };
    Some((key, plan, sha, ready, queue::title(text)?))
}

pub(super) fn questions(root: &Path, gates: &mut BTreeMap<String, Gate>) {
    let Some(text) = super::project_record(root, "questions.tsv") else {
        return;
    };
    let mut seen = BTreeSet::new();
    for (key, id, version, ready, text) in text.lines().filter_map(question) {
        let Some(gate) = gates.get_mut(&key) else {
            continue;
        };
        if gate.id != id
            || gate.version != version
            || !matches!(gate.kind, Kind::Scope | Kind::Question(_))
        {
            continue;
        }
        if !seen.insert(key.clone()) {
            gates.remove(&key);
        } else {
            gate.ready = ready;
            gate.kind = Kind::Question(text);
        }
    }
}
