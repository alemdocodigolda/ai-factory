use super::{
    super::{
        approvals,
        first::{self, FirstProposals},
        period::{self, DAY, Period},
        project_record,
        receipt::Delivery,
        report::Board,
        view::Label,
    },
    BTreeMap, Entry, Path, Timeline, timestamp,
};
use crate::bootstrap::team::{
    evidence::{read_local, read_report, valid_digest},
    project::sha256,
};

struct Case {
    task: String,
    ms: u64,
    outcome: Option<bool>,
    draft: Option<String>,
}

#[derive(Default)]
pub(super) struct Evidence {
    cases: BTreeMap<(String, String), Case>,
    pub(super) unverified: usize,
    undated_pushes: usize,
}

fn measure(role: &str, t: Label) -> &'static str {
    match role {
        "product" => t(
            "Requisitos aceites sem esclarecimento",
            "Requirements accepted without clarification",
        ),
        "architect" => t(
            "Planos validados sem alterações",
            "Plans validated without changes",
        ),
        "engineer" => t("Primeiras propostas aprovadas", "First proposals approved"),
        "qa" => t(
            "Defeitos conhecidos detetados por QA",
            "Known defects detected by QA",
        ),
        "security" => t(
            "Alertas revistos e confirmados",
            "Reviewed alerts confirmed",
        ),
        "reviewer" => t(
            "Defeitos conhecidos detetados antes da aprovação",
            "Known defects detected before approval",
        ),
        _ => t(
            "Entregas autorizadas com PR em rascunho confirmado",
            "Authorised deliveries with a confirmed draft",
        ),
    }
}

impl Entry {
    fn trace(&self, root: &Path) -> Option<String> {
        let dir = if self.phase == "qa" {
            self.record.plan.as_ref()?
        } else {
            &self.id
        };
        let (text, _) = read_local(root, dir, &format!("history-{}.tsv", self.id)).ok()?;
        sha256(text.as_bytes()).ok()
    }

    fn outcome(&self, role: &str, value: &str) -> Option<Case> {
        if !matches!(
            role,
            "product" | "architect" | "qa" | "security" | "reviewer"
        ) {
            return None;
        }
        let (_, events) = self
            .timed()
            .find(|(row, _)| row.role == role && row.outcome == "ok")?;
        let outcome = match value {
            "yes" => Some(true),
            "no" => Some(false),
            "unknown" => None,
            _ => return None,
        };
        Some(Case {
            task: self.events.task.clone(),
            ms: events[0].1,
            outcome,
            draft: None,
        })
    }
}

impl Timeline {
    pub(in super::super) fn outcomes(&mut self, root: &Path, board: &Board) {
        let rows = project_record(root, "outcomes.tsv").unwrap_or_default();
        let mut history = BTreeMap::new();
        let mut failures = BTreeMap::new();
        for row in rows.lines() {
            let fields = row.split('\t').collect::<Vec<_>>();
            match fields.as_slice() {
                ["reviewed", role, case, id, hash, value] if valid_digest(case) => {
                    let hit = history.entry(*id).or_insert_with(|| {
                        let entry = self.entries.iter().find(|e| e.id == *id)?;
                        Some((entry, entry.trace(root)?))
                    });
                    let item = hit
                        .as_ref()
                        .filter(|(_, digest)| digest == hash)
                        .and_then(|(e, _)| e.outcome(role, value));
                    self.outcomes.add(role, case, item)
                }
                ["delivery", id, hash, date, "no-draft"] => {
                    failures
                        .entry(*id)
                        .and_modify(|old| {
                            if *old != Some((*hash, *date)) {
                                *old = None
                            }
                        })
                        .or_insert(Some((*hash, *date)));
                }
                _ => self.outcomes.unverified += 1,
            }
        }
        self.outcomes.deliveries(root, board, failures)
    }
}

impl Evidence {
    fn deliveries(
        &mut self,
        root: &Path,
        board: &Board,
        mut failures: BTreeMap<&str, Option<(&str, &str)>>,
    ) {
        for run in board.tasks.iter().flatten() {
            let failure = failures.remove(run.id.as_str());
            let receipt = run.review.as_ref().and_then(|r| r.delivery.as_ref());
            let event = match receipt {
                Some(Delivery::Draft { number, ms, url }) => Some(Case {
                    task: run.key.clone(),
                    ms: *ms,
                    outcome: Some(true),
                    draft: Some(super::super::view::draft_link(url, *number)),
                }),
                _ if failure.is_some() => failure
                    .flatten()
                    .and_then(|(hash, date)| no_draft(root, run, hash, date)),
                Some(Delivery::Pushed) => {
                    self.undated_pushes += 1;
                    continue;
                }
                None => continue,
            };
            self.add("release", &run.id, event);
        }
        self.unverified += failures.len();
    }
}

fn no_draft(
    root: &Path,
    run: &super::super::report::Attempt,
    hash: &str,
    date: &str,
) -> Option<Case> {
    let review = run.review.as_ref()?;
    let ms = timestamp(date).filter(|date| Some(*date) >= review.ready)?;
    let decision = approvals::decision(run, ms).ok()?;
    if decision.is_some_and(|(choice, _)| choice != "approve") {
        return None;
    }
    let (text, _) = read_report(root, &run.id).ok()?;
    if sha256(text.as_bytes()).ok()? != hash {
        return None;
    }
    Some(Case {
        task: run.key.clone(),
        ms,
        outcome: Some(false),
        draft: None,
    })
}

impl Evidence {
    fn add(&mut self, role: &str, key: &str, item: Option<Case>) {
        let Some(item) = item else {
            self.unverified += 1;
            return;
        };
        self.cases
            .entry((role.into(), key.into()))
            .and_modify(|old| {
                if old.task != item.task || old.outcome != item.outcome {
                    old.outcome = None
                }
                old.ms = old.ms.min(item.ms);
            })
            .or_insert(item);
    }

    fn counts(&self, role: &str, period: Period) -> (usize, usize, usize, String) {
        let mut eligible = 0;
        let mut missing = if role == "release" {
            self.undated_pushes
        } else {
            0
        };
        let mut successes = 0;
        let mut links = String::new();
        for ((key, _), case) in &self.cases {
            if key != role || !period.range().contains(&(case.ms / DAY)) {
                continue;
            }
            eligible += 1;
            match case.outcome {
                Some(true) => successes += 1,
                Some(false) => (),
                None => missing += 1,
            }
            if let Some(link) = &case.draft {
                links += &format!(" · {link}")
            }
        }
        (successes, eligible, missing, links)
    }

    fn summary(&self, role: &str, period: Period, t: Label) -> String {
        let (successes, eligible, missing, links) = self.counts(role, period);
        let score = if eligible == 0 {
            t("Indisponível", "Unavailable").to_owned()
        } else if missing > 0 || self.unverified > 0 {
            format!(
                "{} · {successes}/{eligible}",
                t("Indisponível", "Unavailable")
            )
        } else {
            first::ratio(successes, eligible, t).1
        };
        let source = if role == "release" {
            t(
                "Recibo do PR ou confirmação revista de falha. Uma recomendação não prova a entrega.",
                "PR receipt or reviewed failure. A recommendation cannot confirm a draft.",
            )
        } else {
            t(
                "Observações revistas por caso. Sem observação, a amostra é desconhecida.",
                "Reviewed observations per case. Without observations the sample is unknown.",
            )
        };
        let missing = if eligible == 0 && missing == 0 {
            "—".to_owned()
        } else {
            missing.to_string()
        };
        format!(
            "<b>{score}</b>{links}<p>{} · {missing}</p><p>{source}</p>",
            t("Em falta", "Missing")
        )
    }

    pub(super) fn panels(
        &self,
        role: &str,
        now: u64,
        first: &FirstProposals<'_>,
        t: Label,
    ) -> String {
        let mut out = String::new();
        for days in period::LENGTHS {
            let period = Period::new(days, now);
            let result = if role == "engineer" {
                first.summary(period, t)
            } else {
                self.summary(role, period, t)
            };
            let hidden = if days == period::LENGTHS[0] {
                ""
            } else {
                " hidden"
            };
            out += &format!(
                r#"<div data-role-result="{role}" data-days="{days}"{hidden}><strong>{}</strong><p>{} UTC</p>{result}</div>"#,
                measure(role, t),
                period.dates()
            );
        }
        out
    }
}
