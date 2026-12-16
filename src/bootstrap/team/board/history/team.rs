use super::super::{
    efficiency, metrics,
    period::{self, DAY, Period},
    report::Board,
    view::{Label, role},
};
use super::{BTreeMap, BTreeSet, Entry, Path, Timeline, field, view::utc};
use crate::bootstrap::{
    AGENTS,
    roles::{ROLES, Role},
    team::{replay::compare::middle, scope::valid_name, stages::reader::Stage},
};

impl Entry {
    pub(super) fn run_names(&mut self, text: &str) {
        let dispatches = text
            .lines()
            .filter_map(|s| s.strip_prefix("dispatch="))
            .collect::<BTreeSet<_>>();
        for row in self
            .record
            .rows
            .iter()
            .filter(|s| dispatches.contains(s.role))
        {
            let Ok(binding) = field(text, row.role) else {
                continue;
            };
            let parts = binding.split_ascii_whitespace().collect::<Vec<_>>();
            if let [name, adapter, provider] = parts.as_slice()
                && *adapter == row.adapter
                && AGENTS
                    .iter()
                    .any(|a| (a.id, a.provider) == (*adapter, *provider))
                && valid_name(name)
            {
                self.names.insert(row.role.into(), (*name).into());
            }
        }
    }
}

struct Observation<'a> {
    entry: &'a Entry,
    row: &'a Stage,
    start: (u64, u64),
}

impl Observation<'_> {
    fn label(&self, t: Label) -> String {
        match (self.entry.phase, self.row.role) {
            ("qa", "qa") => t("Geração de QA", "QA generation").into(),
            ("run", "qa") => t("Revisão de QA", "QA review").into(),
            (phase, id) => {
                let name = if phase == "plan" {
                    t("Planeamento", "Planning")
                } else {
                    t("Execução", "Run")
                };
                format!("{name} · {}", role(id, t))
            }
        }
    }

    fn worker(&self, t: Label) -> String {
        let name = self
            .entry
            .names
            .get(self.row.role)
            .map(String::as_str)
            .unwrap_or(t("Agente desconhecido", "Worker unknown"));
        format!("{name} · {}", self.row.adapter)
    }

    fn state(&self, waiting: &BTreeSet<&str>, t: Label) -> &'static str {
        match self.row.outcome {
            "incomplete" => t(
                "Sem conclusão · atividade desconhecida",
                "Unfinished · activity unknown",
            ),
            "failed" => t("Parou", "Stopped"),
            _ if waiting.contains(self.entry.id.as_str()) => t(
                "Tarefa a aguardar revisão humana",
                "Waiting for human review",
            ),
            _ => t("Concluída", "Completed"),
        }
    }

    fn item(
        &self,
        links: &BTreeMap<String, Option<i32>>,
        waiting: &BTreeSet<&str>,
        t: Label,
    ) -> String {
        let id = &self.entry.id;
        let stage = self.label(t);
        let target = match links.get(id) {
            Some(issue) => {
                let issue = issue.map(|n| format!("#{n} · ")).unwrap_or_default();
                format!(
                    r#"<button aria-controls="stage-{id}-{}">{issue}{stage} · {} ↗</button>"#,
                    self.row.role,
                    t("Ver em Produção", "View in Production")
                )
            }
            None => format!(
                "{stage} · {}",
                t("Ligação por verificar", "Unverified link")
            ),
        };
        format!(
            r#"<li id="worker-{id}-{}" tabindex="-1">{target}<code>{id}</code><b>{}</b> · {}{}</li>"#,
            self.row.role,
            self.worker(t),
            self.state(waiting, t),
            utc(self.start.1)
        )
    }
}

fn median(ms: Vec<u64>) -> String {
    match middle(ms) {
        None => "—".into(),
        Some(0) => "0 ms".into(),
        Some(sum) if sum % 2000 == 0 => format!("{} s", sum / 2000),
        Some(sum) => format!("{}{} ms", sum / 2, if sum % 2 == 1 { ".5" } else { "" }),
    }
}

fn durations(rows: &[Observation<'_>], period: Period, t: Label) -> String {
    let mut groups = BTreeMap::<_, (usize, Vec<u64>)>::new();
    for row in rows
        .iter()
        .filter(|r| period.range().contains(&(r.start.1 / DAY)))
    {
        let (started, times) = groups.entry(row.label(t)).or_default();
        *started += 1;
        times.extend(row.row.elapsed_ms);
    }
    let body: String = groups
        .into_iter()
        .map(|(name, (count, times))| {
            let n = times.len();
            format!(
                "<tr><th>{name}</th><td>{}</td><td>{n}/{count}</td></tr>",
                median(times)
            )
        })
        .collect();
    let result = if body.is_empty() {
        format!(
            "<p>{}</p>",
            t("Sem etapas no período.", "No stages in this period.")
        )
    } else {
        metrics::table(
            &[
                t("Etapa", "Stage"),
                t("Mediana", "Median"),
                t("Medidas / iniciadas", "Measured / started"),
            ],
            &body,
        )
    };
    format!(
        r#"<div class="durations"><p>{}</p>{result}</div>"#,
        period.dates()
    )
}

fn card(
    r: &Role,
    results: &str,
    rows: &[Observation<'_>],
    links: &BTreeMap<String, Option<i32>>,
    waiting: &BTreeSet<&str>,
    t: Label,
) -> String {
    let mut entries = rows.iter().filter(|o| o.row.role == r.id).peekable();
    let head = match entries.peek() {
        Some(last) => format!(
            "<b>{}</b><span>{}</span>",
            last.worker(t),
            last.state(waiting, t)
        ),
        None => t(
            "Sem observação · disponibilidade desconhecida",
            "No observation · availability unknown",
        )
        .into(),
    };
    let items: String = entries.map(|o| o.item(links, waiting, t)).collect();
    let id = r.id;
    let header = format!(
        r#"<strong>{}</strong><span>{} · {} · {}</span>{head}"#,
        role(id, t),
        t("Modelo", "Template"),
        r.default_name(),
        r.adapter
    );
    if items.is_empty() && results.is_empty() {
        format!(r#"<div data-role="{id}">{header}</div>"#)
    } else {
        format!(
            r#"<details data-role="{id}"><summary>{header}</summary>{results}<ul>{items}</ul></details>"#
        )
    }
}

impl Timeline {
    pub(in super::super) fn preparation_names(&mut self, root: &Path) {
        let mut traces = BTreeMap::new();
        for entry in self.entries.iter_mut().filter(|e| e.phase != "run") {
            if let Some(parent) = &entry.record.plan {
                let header = format!("v1\t{}\t{}\t{parent}", entry.phase, entry.id);
                traces.insert(header, &mut entry.names);
            }
        }
        if !traces.is_empty() {
            efficiency::preparation_names(root, traces);
        }
    }

    pub(in super::super) fn team(
        &self,
        board: &Board,
        links: &BTreeMap<String, Option<i32>>,
        t: Label,
        now: Option<u64>,
    ) -> String {
        let mut rows = Vec::new();
        for entry in &self.entries {
            for (row, stamps) in entry.timed().filter(|(s, _)| s.name == "worker") {
                rows.push(Observation {
                    entry,
                    row,
                    start: stamps[0],
                });
            }
        }
        rows.sort_unstable_by_key(|r| std::cmp::Reverse(r.start.0));
        let waiting = board.gates.values().map(|g| g.id.as_str()).collect();
        let clock = period::clock(now);
        let first = clock.map(|ms| super::super::first::FirstProposals::collect(board, ms));
        let cards: String = ROLES
            .iter()
            .map(|r| {
                let result = clock
                    .zip(first.as_ref())
                    .map(|(ms, first)| self.outcomes.panels(r.id, ms, first, t))
                    .unwrap_or_default();
                card(r, &result, &rows, links, &waiting, t)
            })
            .collect();
        let warning = if self.gaps.is_empty() {
            ""
        } else {
            t(
                "<p>Há registos sem data verificável.</p>",
                "<p>Some records have no verified date.</p>",
            )
        };
        let incomplete = if self.outcomes.unverified > 0 {
            format!(
                "<p>{} · {}</p>",
                t(
                    "Registos de resultados por verificar no projeto",
                    "Outcome records to verify in this project"
                ),
                self.outcomes.unverified
            )
        } else {
            String::new()
        };
        let stats = match clock {
            Some(now) => period::windows(
                t,
                now,
                "team-period",
                t("Duração por etapa", "Time by stage"),
                t(
                    "Contam as etapas iniciadas no período. A mediana usa apenas durações registadas. As etapas ignoradas ficam de fora.",
                    "Counts stage starts in the period. Skipped stages are excluded. Only recorded durations enter the median.",
                ),
                t(
                    "O período altera os resultados por papel e as durações. As médias continuam nas métricas de Produção.",
                    "The period changes role outcomes and durations. Production metrics still show means.",
                ),
                |p| durations(&rows, p, t),
            ),
            None => t("Período indisponível", "Period unavailable").into(),
        };
        format!(
            r#"<div id="team" role="tabpanel" aria-labelledby="team-tab" hidden><h2 class="production">{}</h2><p>{}</p>{warning}{incomplete}<div class="roster">{cards}</div>{stats}</div>"#,
            t("Última atividade registada", "Last recorded activity"),
            t(
                "Abre um papel para ver os resultados do projeto e as etapas por ordem de início. O registo local não confirma atividade em tempo real.",
                "Expand a role to see project outcomes and stages by start order. Local records cannot confirm live activity."
            )
        )
    }
}
