use super::super::{
    decision,
    efficiency::{Receipt, Selections},
    inbox::Kind,
    report::Board,
    view::{Label, choice_labels},
};
use super::{BTreeMap, Entry, Path, Timeline, io, require, route};
use crate::bootstrap::{
    AGENTS,
    team::{
        Profile, dispatch, eligibility,
        evidence::{digest, profile, read_local, run_dir},
        plan::qa,
        preview, project,
    },
};
use std::{fs, io::Error, os::unix::fs::MetadataExt};

const INVALID: &str = "Revisão desatualizada";

pub(super) enum Review {
    Pending(Box<Card>),
    Recorded(&'static str),
    Stale,
}

pub(super) struct Card {
    plan: String,
    digest: String,
    version: String,
    criterion: String,
    files: String,
    test: Option<String>,
    routes: String,
    selection: Option<Receipt>,
    actions: BTreeMap<&'static str, String>,
}

fn filename(entry: &Entry) -> String {
    match entry.phase {
        "plan" => "decision-plan.txt".into(),
        _ => format!("decision-qa-{}.txt", entry.id),
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn selection(
    receipts: &Selections,
    root: &Path,
    entry: &Entry,
    plan: &str,
    header: &str,
    text: &str,
    profile: Profile,
) -> io::Result<Option<Receipt>> {
    let revision = decision::issue_revision(text).ok_or(Error::other(INVALID))?;
    let fingerprint = if entry.phase == "qa" {
        format!("{header}{}", project::sha256(text.as_bytes())?)
    } else {
        header.into()
    };
    let context = preview::context(
        &root.canonicalize()?,
        revision,
        entry.phase,
        profile,
        &fingerprint,
    )?;
    let trace = format!("v1\t{}\t{}\t{plan}", entry.phase, entry.id);
    receipts.for_trace(root, &trace, &context, profile)
}

fn routes(entry: &Entry) -> io::Result<String> {
    let mut routes = Vec::new();
    for row in &entry.record.rows {
        let destination = AGENTS
            .iter()
            .find(|a| a.id == row.adapter)
            .and_then(eligibility::destination)
            .ok_or(Error::other(INVALID))?;
        routes.push(format!("{} · {destination}", row.role));
    }
    Ok(routes.join(" / "))
}

fn scope(root: &Path, text: &str, profile: Profile) -> io::Result<(String, String, String)> {
    let base = profile.snapshot(root)?;
    require(
        project::digest(&base)? == digest(text, "base_sha256")?,
        INVALID,
    )?;
    digest(text, "goal_sha256")?;
    let (header, body) = text
        .split_once("\ncriterion=")
        .ok_or(Error::other(INVALID))?;
    let (criterion, files) =
        qa::scope(&format!("criterion={body}"), &base).map(|(c, fields)| (c.to_owned(), fields))?;
    require(
        dispatch::approved_note(&format!("APPROVE\n{criterion}")).is_some(),
        INVALID,
    )?;
    let names = files
        .keys()
        .map(|p| p.to_string_lossy())
        .collect::<Vec<_>>()
        .join("\n");
    Ok((format!("{header}\n"), criterion, names))
}

impl Entry {
    fn plan_text(&self, root: &Path) -> io::Result<(String, String, Profile)> {
        let (text, _) = read_local(root, &self.id, "plan.txt")?;
        let hash = project::sha256(text.as_bytes())?;
        require(self.produced("plan", &hash), INVALID)?;
        let profile = profile(&text)?;
        Ok((text, hash, profile))
    }

    fn reviewed_test(
        &self,
        root: &Path,
        id: &str,
        hash: &str,
        profile: Profile,
    ) -> io::Result<(String, Option<String>)> {
        let version = self.events.output.clone().ok_or(Error::other(INVALID))?;
        if self.phase == "plan" {
            return Ok((version, None));
        }
        let (digest, test) = route::review(root, id, hash, profile).ok_or(Error::other(INVALID))?;
        require(digest == version, INVALID)?;
        qa::validate_source(&test)?;
        Ok((version, Some(test)))
    }

    fn actions(
        &self,
        root: &Path,
        plan: &str,
        binding: &str,
    ) -> io::Result<BTreeMap<&'static str, String>> {
        let mut actions = BTreeMap::new();
        for choice in decision::CHOICES {
            let proof = decision::proof(root, plan, choice, binding)?;
            actions.insert(
                choice,
                format!("{} {} {choice} {proof}", self.id, self.phase),
            );
        }
        Ok(actions)
    }
}

impl Card {
    fn read(root: &Path, entry: &Entry, plan: &Entry, receipts: &Selections) -> io::Result<Self> {
        let id = &plan.id;
        let (text, hash, profile) = plan.plan_text(root)?;
        let (header, criterion, files) = scope(root, &text, profile)?;
        let (version, test) = entry.reviewed_test(root, id, &hash, profile)?;
        let routes = routes(entry)?;
        let selection = selection(receipts, root, entry, id, &header, &text, profile)?;
        let receipt = selection.as_ref().map(|s| s.digest.as_str()).unwrap_or("-");
        let binding = format!(
            "{} {} {hash} {version} {receipt}\n{routes}",
            entry.phase, entry.id
        );
        let actions = entry.actions(root, id, &binding)?;
        Ok(Self {
            plan: id.clone(),
            digest: hash,
            version,
            criterion,
            files,
            test,
            routes,
            selection,
            actions,
        })
    }

    fn line(&self, payload: &str) -> String {
        format!("{payload} {} {}\n", self.digest, self.version)
    }

    fn status(self, root: &Path, name: &str) -> io::Result<Review> {
        let path = run_dir(root, &self.plan)?.join(name);
        let meta = match fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Ok(Review::Pending(Box::new(self)));
            }
            Err(e) => return Err(e),
        };
        require(meta.mode() & 0o077 == 0, INVALID)?;
        let (text, _) = read_local(root, &self.plan, name)?;
        let (choice, _) = self
            .actions
            .iter()
            .find(|(_, value)| self.line(value) == text)
            .ok_or(Error::other(INVALID))?;
        Ok(Review::Recorded(choice))
    }

    fn html(&self, stage: &str, t: Label) -> String {
        let test = self
            .test
            .as_ref()
            .map(|code| {
                format!(
                    r#"<p>{} · SHA-256 <code>{}</code></p><pre tabindex="0"><code>{}</code></pre>"#,
                    t("Revisão do teste", "Test review"),
                    self.version,
                    escape(code)
                )
            })
            .unwrap_or_default();
        let selection = match &self.selection {
            Some(Receipt { key, limit, .. }) => format!(
                "{} · {limit}<br>{} <code>{key}</code>",
                t("Limite de chamadas", "Call limit"),
                t("Seleção", "Selection")
            ),
            None => t(
                "Seleção e limite de chamadas desconhecidos",
                "Selection and call limit unknown",
            )
            .into(),
        };
        let buttons: String = decision::CHOICES.iter().map(|choice| {
            let label = choice_labels(choice, t).0;
            format!(r#"<details data-review="{}" hidden><summary>{label} · {stage}</summary></details>"#, self.actions[choice])
        }).collect();
        format!(
            r#"<div class="decision"><h3>{stage} · {}</h3>
        <p>{} · {}<code>{}</code></p>
        <p><b>{}</b></p><pre>{}</pre>
        <p><b>{}</b></p><pre>{}</pre>
        {test}<p>{} · {}</p><p>{selection}</p>
        <p>{}</p>{buttons}</div>"#,
            t("Revisão local", "Local review"),
            t("Plano", "Plan"),
            self.plan,
            self.digest,
            t("Critério", "Criterion"),
            escape(&self.criterion),
            t("Ficheiros permitidos", "Permitted files"),
            escape(&self.files),
            t("Destinos registados", "Recorded destinations"),
            self.routes,
            t(
                "Esta decisão fica no projeto. Para avançar, revê o âmbito e autoriza a etapa no terminal. Não há envios nem execução de testes.",
                "This decision stays in the project. To proceed, review scope and approve the stage in the terminal. Nothing is sent or run."
            )
        )
    }
}

impl Review {
    pub(super) fn html(&self, entry: &Entry, t: Label) -> String {
        let stage = if entry.phase == "plan" {
            t("Plano", "Plan")
        } else {
            "QA"
        };
        match self {
            Self::Pending(card) => card.html(stage, t),
            Self::Recorded(choice) => format!(
                "<p><b>{stage} · {}</b> · {}</p>",
                choice_labels(choice, t).1,
                t(
                    "Decisão local. Qualquer execução exige aprovação separada no terminal.",
                    "Local decision. Any execution requires separate terminal approval."
                )
            ),
            Self::Stale => format!(
                "<p>{}</p>",
                t(
                    "Provas inválidas ou desatualizadas. Revê uma nova tentativa.",
                    "Invalid or stale evidence. Review a new attempt."
                )
            ),
        }
    }
}

impl Timeline {
    pub(in super::super) fn reviews(&mut self, root: &Path, board: &mut Board, interactive: bool) {
        let receipts = std::cell::OnceCell::new();
        let current = board
            .gates
            .values()
            .filter(|g| matches!(g.kind, Kind::Scope | Kind::Test))
            .map(|g| g.id.clone())
            .collect::<std::collections::BTreeSet<_>>();
        let plans = self
            .entries
            .iter()
            .filter(|e| e.prepared.is_some())
            .map(|e| (e.id.as_str(), e))
            .collect::<BTreeMap<_, _>>();
        for entry in self.entries.iter().filter(|e| e.events.output.is_some()) {
            let Some(plan) = plans.get(entry.record.plan.as_deref().unwrap_or("")) else {
                continue;
            };
            let file = filename(entry);
            let pending = interactive && current.contains(&entry.id);
            if !pending
                && root
                    .join(".factory")
                    .join(&plan.id)
                    .join(&file)
                    .symlink_metadata()
                    .is_err()
            {
                continue;
            }
            let status = receipts
                .get_or_init(|| Selections::read(root))
                .as_ref()
                .map_err(|_| Error::other(INVALID))
                .and_then(|index| Card::read(root, entry, plan, index))
                .and_then(|card| card.status(root, &file))
                .unwrap_or(Review::Stale);
            if pending || !matches!(status, Review::Pending(_)) {
                self.reviews.insert(entry.id.clone(), status);
            }
        }
        board.gates.retain(|_, g| {
            !current.contains(g.id.as_str())
                || !matches!(self.reviews.get(&g.id), Some(Review::Recorded(_)))
        });
    }

    pub(in super::super) fn confirm(&self, root: &Path, id: &str, payload: &str) -> io::Result<()> {
        let Some(Review::Pending(card)) = self.reviews.get(id) else {
            return Err(Error::other(INVALID));
        };
        require(card.actions.values().any(|token| token == payload), INVALID)?;
        let entry = self
            .entries
            .iter()
            .find(|e| e.id == id)
            .ok_or(Error::other(INVALID))?;
        let path = run_dir(root, &card.plan)?.join(filename(entry));
        decision::write_once(&path, &card.line(payload))
    }
}
