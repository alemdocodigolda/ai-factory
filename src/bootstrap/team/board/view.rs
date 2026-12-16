use super::{
    decision::Response,
    inbox::Gate,
    progress,
    receipt::Delivery,
    report::{Acceptance, Attempt, Board, Quality, State},
};

pub(super) type Label = fn(&'static str, &'static str) -> &'static str;

#[derive(Clone, Copy, PartialEq)]
enum Position {
    Starting,
    Running,
    Decision,
    Stopped,
    Inspect,
    Decided(&'static str),
    Done,
}

fn position(run: &Attempt) -> Position {
    match (run.state, run.review.as_ref().map(|r| &r.response)) {
        (State::Pending, _) => Position::Starting,
        (State::Running, _) => Position::Running,
        (State::Failed, _) => Position::Stopped,
        (State::Done, _) => Position::Done,
        (State::Review, Some(Response::Recorded(choice, _))) => Position::Decided(choice),
        (State::Review, Some(Response::Delivered)) => Position::Done,
        (State::Review, Some(Response::Pending(_))) => Position::Decision,
        (State::Review | State::Unknown, _) => Position::Inspect,
    }
}

fn column(pos: Position) -> usize {
    match pos {
        Position::Starting => 0,
        Position::Running => 1,
        Position::Decision | Position::Stopped | Position::Inspect => 2,
        Position::Decided(_) | Position::Done => 3,
    }
}

pub(super) fn description(state: State, t: Label) -> (&'static str, &'static str, &'static str) {
    match state {
        State::Pending => (
            "pending",
            t("A iniciar", "Starting"),
            t(
                "Aguarda a primeira verificação.",
                "Wait for the first check.",
            ),
        ),
        State::Running => (
            "running",
            t("Em execução", "In progress"),
            t(
                "Acompanha o último passo registado.",
                "Follow the latest recorded step.",
            ),
        ),
        State::Unknown => (
            "unknown",
            t("Registo incompleto", "Incomplete record"),
            t(
                "Confirma o relatório local antes de decidir.",
                "Check the local report before deciding.",
            ),
        ),
        State::Failed => (
            "failed",
            t("Execução interrompida", "Run stopped"),
            t(
                "Confirma o último passo antes de repetir a tarefa.",
                "Check the last step before retrying.",
            ),
        ),
        State::Review => (
            "review",
            t("Revisão humana", "Human review"),
            t(
                "Revê a alteração e os testes antes de decidir na CLI.",
                "Inspect the change and tests before deciding in the CLI.",
            ),
        ),
        State::Done => (
            "done",
            t("Objetivo já cumprido", "Already satisfied"),
            t(
                "O teste passou na base. Não foi necessária uma proposta.",
                "The base passed the test. No proposal was needed.",
            ),
        ),
    }
}

pub(super) fn stage(id: &str, t: Label) -> &'static str {
    match id {
        "base" => t("Base", "Baseline"),
        "candidate" => t("Proposta", "Candidate"),
        "-" => "—",
        _ => role(id, t),
    }
}

pub(super) fn role(id: &str, t: Label) -> &'static str {
    match id {
        "product" => t("Produto", "Product"),
        "architect" => t("Arquitetura", "Architecture"),
        "engineer" => t("Engenharia", "Engineering"),
        "qa" => "QA",
        "security" => t("Segurança", "Security"),
        "reviewer" => t("Revisão", "Review"),
        "release" => t("Entrega", "Release"),
        _ => t("Agente", "Agent"),
    }
}

fn time(run: &Attempt) -> String {
    let Some(ms) = run.elapsed else {
        return "—".into();
    };
    let seconds = ms / 1000;
    match seconds {
        0 => format!("{ms} ms"),
        60.. => format!("{}m {}s", seconds / 60, seconds % 60),
        _ => format!("{seconds}s"),
    }
}

fn tests(n: Option<usize>) -> String {
    n.map_or_else(|| "—".into(), |v| v.to_string())
}

pub(super) fn choice_labels(choice: &str, t: Label) -> (&'static str, &'static str) {
    match choice {
        "approve" => (t("Aprovar", "Approve"), t("Aprovada", "Approved")),
        "decline" => (t("Recusar", "Decline"), t("Recusada", "Declined")),
        _ => (
            t("Pedir alterações", "Request changes"),
            t("Alterações pedidas", "Changes requested"),
        ),
    }
}

fn review_events(run: &Attempt, latest: bool, t: Label) -> String {
    let Some(review) = &run.review else {
        return String::new();
    };
    let date = |ms: Option<u64>| {
        ms.map(super::history::view::utc)
            .unwrap_or_else(|| t("Data indisponível", "Date unavailable").into())
    };
    let mut events = format!(
        "<span>{} · {}</span>",
        t("Proposta pronta", "Proposal ready"),
        date(review.ready)
    );
    if let Response::Recorded(choice, ms) = review.response {
        events.push_str(&format!(
            r#"<span id="decision-{}" tabindex="-1">{} · {}</span>"#,
            run.id,
            choice_labels(choice, t).1,
            date(ms)
        ));
    }
    if !latest && let Some(delivery) = &review.delivery {
        events.push_str(&delivery_event(delivery, t));
    }
    events
}

pub(super) fn draft_link(url: &str, number: i32) -> String {
    format!(r#"<a href="{url}" target="_blank" rel="noopener noreferrer">PR #{number}</a>"#)
}

fn delivery_event(delivery: &Delivery, t: Label) -> String {
    match delivery {
        Delivery::Pushed => format!(
            "<span>{}</span>",
            t(
                "Envio confirmado. Confirma o PR no GitHub antes de continuar.",
                "Push confirmed. Check the PR on GitHub before continuing.",
            )
        ),
        Delivery::Draft { url, number, ms } => format!(
            r#"<span class="delivery">{} {} {} · {}</span>"#,
            draft_link(url, *number),
            t("criado em", "created on"),
            super::history::view::utc(*ms),
            t(
                "Rascunho · Integração por confirmar",
                "Draft · Merge unconfirmed"
            )
        ),
    }
}

fn history(runs: &[Attempt], t: Label) -> String {
    runs.iter().map(|run| {
        let (_, title, _) = description(run.state, t);
        let steps = if run.missing_security {
            t("Falta o agente de segurança exigido","Required security worker missing").to_owned()
        } else {
            run.roles.iter().map(|r| role(r, t)).collect::<Vec<_>>().join(" → ")
        };
        let duration = time(run);
        let id = &run.id;
        let feedback = progress::history(run, t, review_events(run, run.id == runs[0].id, t));
        let date = run.start.map(super::history::view::date).unwrap_or_else(|| t("Data indisponível","Date unavailable").into());
        format!(r#"<li id="attempt-{id}" tabindex="-1"><b>{title}</b><time>{duration}</time><code>{id}</code><span>{date}</span><span>{steps}</span>{feedback}</li>"#)
    }).collect()
}

fn results(quality: &Quality, t: Label) -> [String; 3] {
    let pending = match quality {
        Quality::Missing => t("Por avaliar", "Not assessed"),
        Quality::Unsupported => t("Perfil não suportado", "Unsupported profile"),
        Quality::Unavailable => t("Indisponível", "Unavailable"),
        Quality::Measured(q) => {
            return [
                format!(
                    "{} {} · {}% · CRAP {}",
                    t("Funções", "Functions"),
                    q.functions,
                    q.coverage,
                    q.crap
                ),
                format!(
                    "{} {}",
                    t("Pares suspeitos", "Candidate pairs"),
                    q.duplicates
                ),
                format!(
                    "{} {} · {} {} · {} {} · {} {}",
                    t("Executadas", "Executed"),
                    q.killed + q.survived,
                    t("Detetadas", "Killed"),
                    q.killed,
                    t("Sobreviventes", "Survived"),
                    q.survived,
                    t("Sem cobertura", "Uncovered"),
                    q.uncovered
                ),
            ];
        }
    };
    std::array::from_fn(|_| pending.to_owned())
}

fn human_review(run: &Attempt, t: Label) -> String {
    let Some(review) = &run.review else {
        return String::new();
    };
    let id = &run.id;
    let action = match &review.response {
        Response::Delivered | Response::Superseded => return String::new(),
        Response::Pending(options) => {
            let commands:String = options.iter().map(|(choice, token)| {
                let label = choice_labels(choice,t).0;
                format!("<details><summary>{label}</summary><code>factory decide --project . --run {id} --gate review --choice {choice} --confirm {token}</code></details>")
            }).collect();
            let instruction = t(
                "Depois de rever, confirma uma única opção no terminal, na raiz do projeto.",
                "After review, confirm one option in a terminal at the project root.",
            );
            format!("<p>{instruction}</p>{commands}")
        }
        Response::Recorded(choice, _) => {
            let result = choice_labels(choice, t).1;
            format!(
                "<p><b>{} · {result}</b></p>",
                t("Decisão humana", "Human decision")
            )
        }
        Response::Invalid => t(
            "Decisão inválida ou desatualizada. Inicia uma nova execução.",
            "Invalid or stale decision. Start a new run.",
        )
        .into(),
    };
    format!(
        r#"<div class="decision"><h3>{} · {id}</h3>
        <p>{}</p><p>{} <code>.factory/{id}/</code></p>
        <p>Git <code>{}</code></p><p>candidate/ · SHA-256 <code>{}</code></p>
        <p>change.patch · SHA-256 <code>{}</code></p>
        <p>{}</p>{action}</div>"#,
        t("Revisão da proposta", "Proposal review"),
        t(
            "Recomendação do revisor · aprovar.",
            "Reviewer recommendation · approve."
        ),
        t(
            "Abre report.txt e change.patch como texto. Compara base/ com candidate/ sem executar ficheiros. Pasta da revisão",
            "Read report.txt and change.patch as text. Compare base/ with candidate/ without running files. Review directory"
        ),
        review.revision,
        review.candidate,
        review.patch,
        t(
            "A decisão fica local, sem custos ou envio. Aprovar permite pedir a entrega em separado, que envia código e metadados para o GitHub. Recusar ou pedir alterações bloqueia esta proposta. Para rever outra, inicia uma nova execução.",
            "The decision stays local with no cost or data sharing. Approval allows a separate delivery request that sends code and metadata to GitHub. Declining or requesting changes blocks this proposal. Start a new run for another review."
        )
    )
}

fn acceptance(result: Option<Acceptance>, t: Label) -> (&'static str, String) {
    let (label, passed) = match result {
        Some(Acceptance::Base(passed)) => (
            t("Teste de aceitação na base", "Baseline acceptance test"),
            passed,
        ),
        Some(Acceptance::Proposal(passed)) => (
            t("Teste de aceitação na proposta", "Proposal acceptance test"),
            passed,
        ),
        None => {
            return (
                t("Teste de aceitação", "Acceptance test"),
                t("Sem resultado", "No result").to_owned(),
            );
        }
    };
    let value = if passed {
        t("Passou", "Passed")
    } else {
        t("Falhou", "Failed")
    };
    (label, value.to_owned())
}

fn delivery_hint(delivery: &Delivery, t: Label) -> (&'static str, &'static str) {
    match delivery {
        Delivery::Pushed => (
            t("Envio confirmado", "Push confirmed"),
            t(
                "A criação do PR está por confirmar.",
                "Draft creation is unconfirmed.",
            ),
        ),
        Delivery::Draft { .. } => (
            t("PR em rascunho", "Draft PR"),
            t(
                "Consulta o pedido de integração no GitHub.",
                "View the pull request on GitHub.",
            ),
        ),
    }
}

pub(super) fn presentation(run: &Attempt, t: Label) -> (&'static str, &'static str, &'static str) {
    let (state, label, next) = description(run.state, t);
    if let Some(delivery) = run
        .review
        .as_ref()
        .and_then(|review| review.delivery.as_ref())
    {
        let (title, hint) = delivery_hint(delivery, t);
        return (state, title, hint);
    }
    let (title, hint) = match position(run) {
        Position::Decided("approve") => (
            choice_labels("approve", t).1,
            t(
                "Decisão local registada. A entrega e a integração continuam por confirmar. Verifica o GitHub antes de repetir o envio.",
                "Local decision recorded. Delivery and merge remain unconfirmed. Check GitHub before repeating delivery.",
            ),
        ),
        Position::Decided(choice) => (
            choice_labels(choice, t).1,
            t(
                "Decisão local registada. A entrega e a integração continuam por confirmar.",
                "Local decision recorded. Delivery and merge remain unconfirmed.",
            ),
        ),
        Position::Inspect if run.review.is_some() => (
            t("Verificar decisão", "Check decision"),
            t("Confirma o registo local.", "Check the local record."),
        ),
        Position::Inspect if run.state == State::Review => (
            t("Apenas revisão manual", "Manual review only"),
            t(
                "Verifica a alteração e os testes. Esta execução não permite registar uma decisão na CLI.",
                "Check the change and tests. This run cannot record a decision in the CLI.",
            ),
        ),
        Position::Starting if matches!(run.acceptance, Some(Acceptance::Base(false))) => (
            label,
            t(
                "O teste falhou na base. Aguarda o início do trabalho.",
                "The baseline failed the test. Wait for work to start.",
            ),
        ),
        _ => (label, next),
    };
    (state, title, hint)
}

fn details(
    runs: &[Attempt],
    t: Label,
    title: &str,
    next: &str,
    path: &str,
    gate: Option<&Gate>,
) -> String {
    let run = &runs[0];
    let delivery = run
        .review
        .as_ref()
        .and_then(|r| r.delivery.as_ref())
        .map(|event| delivery_event(event, t))
        .unwrap_or_default();
    let labels = [
        (t("Testes na base", "Base tests"), tests(run.base)),
        (
            t("Testes na proposta", "Proposal tests"),
            tests(run.candidate),
        ),
        acceptance(run.acceptance, t),
        (t("Duração", "Duration"), time(run)),
    ];
    let stats: String = labels
        .iter()
        .map(|(key, value)| format!("<div><dt>{key}</dt><dd>{value}</dd></div>"))
        .collect();
    let quality: String = ["Crapper", "Dryer", "Mutator"]
        .iter()
        .zip(results(&run.quality, t))
        .map(|(name, result)| format!("<div><dt>{name}</dt><dd>{result}</dd></div>"))
        .collect();
    format!(
        r#"<dialog aria-label="{title}"><form method="dialog"><button aria-label="{}">×</button></form>
    <small>{}</small><h2>{title}</h2>{}<p class="next">{next}</p>{delivery}{}
    <h3>{}</h3><dl>{stats}</dl><h3>{}</h3><dl>{quality}</dl>
    <h3>{}</h3><ol>{}</ol>{path}</dialog>"#,
        t("Fechar", "Close"),
        t("Detalhes da tarefa", "Task details"),
        gate.map(|g| g.detail(t)).unwrap_or_default(),
        human_review(run, t),
        t("Última execução", "Latest run"),
        t("Qualidade", "Quality"),
        t("Histórico de tentativas", "Attempt history"),
        history(runs, t)
    )
}

fn issue_title(number: i32, title: Option<&str>, t: Label) -> String {
    let task = format!("{} #{number}", t("Tarefa", "Task"));
    let Some(title) = title else { return task };
    let escaped = title
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;");
    format!("{task} · {escaped}")
}

fn queued_card(title: &str, path: Option<&String>, gate: Option<&Gate>, t: Label) -> String {
    let (label, hint, more) = match path {
        Some(steps) => (
            t("Preparação", "Preparation"),
            t(
                "Consultar etapas antes da execução",
                "Inspect stages before running",
            ),
            steps.as_str(),
        ),
        None => (
            t("Na fila", "Queued"),
            t("Sem tentativa registada", "No attempt recorded"),
            t(
                "A fila é local. Inicia o trabalho na CLI quando estiver autorizado.",
                "The queue is local. Start work in the CLI when authorised.",
            ),
        ),
    };
    let hint = gate.map_or(hint, |g| g.action(t));
    let detail = gate
        .map(|g| g.detail(t))
        .unwrap_or_else(|| format!(r#"<p class="next">{hint}</p>"#));
    format!(
        r#"<article data-state="queued" data-attempts="0">
    <button class="card" aria-haspopup="dialog">
      <small>{label}</small><strong>{title}</strong><span class="stage">{hint}</span>
      <span class="more">{} <span aria-hidden="true">↗</span></span>
    </button>
    <dialog aria-label="{title}"><form method="dialog"><button aria-label="{}">×</button></form>
    <small>{label}</small><h2>{title}</h2>{detail}{more}</dialog>
    </article>"#,
        t("Ver detalhes", "View details"),
        t("Fechar", "Close"),
    )
}

fn card(runs: &[Attempt], title: &str, path: &str, gate: Option<&Gate>, t: Label) -> String {
    let run = &runs[0];
    let (state, label, next) = presentation(run, t);
    let label = gate.map_or(label, |g| g.action(t));
    let passed = tests(run.candidate.or(run.base));
    let attempt = runs.len();
    let profile = run.profile;
    let hint = match (run.roles.last(), run.adapter) {
        (Some(id), Some(agent)) => format!("{} · {agent}", role(id, t)),
        (Some(id), None) => role(id, t).to_owned(),
        _ => t("Sem agente registado", "No agent recorded").to_owned(),
    };
    format!(
        r#"<article data-state="{state}" data-attempts="{attempt}">
    <button class="card" aria-haspopup="dialog">
      <span class="row"><small>{profile}</small><span class="tries">{} {attempt}</span></span>
      <strong>{title}</strong><span class="status">{label}</span>
      <span class="stage">{hint}</span>
      <span class="row metrics"><span>{} <b>{passed}</b></span><span>{}</span></span>
      <span class="more">{} <span aria-hidden="true">↗</span></span>
    </button>{}</article>"#,
        t("Tentativa", "Attempt"),
        t("Testes", "Tests"),
        time(run),
        t("Ver detalhes", "View details"),
        details(runs, t, title, next, path, gate)
    )
}

#[derive(Default)]
struct Layout {
    cards: Vec<(Position, String)>,
    inbox: String,
    links: std::collections::BTreeMap<String, Option<i32>>,
}

impl Layout {
    fn add(&mut self, pos: Position, title: &str, card: String, gate: Option<&Gate>, t: Label) {
        let pos = if let Some(gate) = gate {
            self.inbox += &gate.item(title, t);
            Position::Decision
        } else {
            pos
        };
        self.cards.push((pos, card));
    }

    fn build(board: &Board, metrics: &super::metrics::Summary, t: Label) -> Self {
        let mut layout = Self::default();
        let paths = metrics.history.paths(&board.tasks, &mut layout.links, t);
        for runs in &board.tasks {
            let run = &runs[0];
            let title = match run.issue {
                Some(number) => issue_title(number, run.title.as_deref(), t),
                None => run.id.clone(),
            };
            let gate = board.gates.get(&run.key);
            let path = paths.get(&run.key).map(String::as_str).unwrap_or("");
            layout.add(
                position(run),
                &title,
                card(runs, &title, path, gate, t),
                gate,
                t,
            );
        }
        for (key, entry) in &board.queued {
            let title = issue_title(entry.issue, entry.title.as_deref(), t);
            let gate = board.gates.get(key);
            layout.add(
                Position::Starting,
                &title,
                queued_card(&title, paths.get(key), gate, t),
                gate,
                t,
            );
        }
        layout
    }

    fn lanes(&self, t: Label) -> String {
        let headings = [
            t("Por fazer", "To do"),
            t("Em execução", "In progress"),
            t("Precisa de ti", "Needs you"),
            if self
                .cards
                .iter()
                .any(|(pos, _)| matches!(pos, Position::Decided(_)))
            {
                t("Com decisão ou concluído", "Decided or done")
            } else {
                t("Concluído", "Done")
            },
        ];
        headings.iter().enumerate().map(|(i,name)| {
            let items = self.cards.iter().filter(|(pos,_)| column(*pos)==i);
            let count = items.clone().count();
            let content: String = items.map(|(_,html)| html.as_str()).collect();
            format!(r#"<section><h2><i></i>{name} <span>{count}</span></h2>{content}<p class="empty">{}</p></section>"#, t("Sem tarefas","No tasks"))
        }).collect()
    }
}

pub(super) fn render(
    board: Board,
    english: bool,
    watch: bool,
    metrics: super::metrics::Summary,
) -> String {
    let t: Label = if english { |_, en| en } else { |pt, _| pt };
    let lang = t("pt-PT", "en");
    let mode = if watch {
        t("Atualização automática", "Auto refresh")
    } else {
        t("Instantâneo local", "Local snapshot")
    };
    let title = t("Quadro de tarefas", "Task board");
    let layout = Layout::build(&board, &metrics, t);
    let count = |pos| layout.cards.iter().filter(|(p, _)| *p == pos).count();
    let pending = count(Position::Decision);
    let stopped = count(Position::Stopped);
    let inspect = count(Position::Inspect);
    let attention = pending + stopped + inspect;
    let total = layout.cards.len();
    let summary = if total == 0 {
        t(
            "Sem registos disponíveis. Verifica o projeto ou inicia uma tarefa na CLI.",
            "No records available. Check the project or start a task in the CLI.",
        )
        .to_owned()
    } else {
        format!(
            "{} {} · {} {}",
            total,
            t("no quadro", "on the board"),
            attention,
            t(
                "a pedir atenção",
                if attention == 1 {
                    "needs attention"
                } else {
                    "need attention"
                }
            )
        )
    };
    let insights = metrics.html(board.tasks.len(), t);
    let now = crate::bootstrap::utc_ms();
    let (history, results, tabs, team, learning) = if let Some(progress) = &metrics.progress {
        (
            metrics.history.html(t),
            super::period::overview(&board, t, now),
            format!(
                r#"<button role="tab" id="team-tab" aria-controls="team" aria-selected="false" tabindex="-1">{}</button>
<button role="tab" id="learning-tab" aria-controls="learning" aria-selected="false" tabindex="-1">{}</button>"#,
                t("Equipa", "Team"),
                t("Aprendizagem", "Learning")
            ),
            metrics.history.team(&board, &layout.links, t, now),
            metrics.history.learning(&board, &progress.suggestions, t),
        )
    } else {
        Default::default()
    };
    let progress = metrics
        .progress
        .map(|p| p.html(&board.tasks, t, watch))
        .unwrap_or_default();
    format!(
        r##"<!doctype html>
<html lang="{lang}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; form-action 'none'; base-uri 'none'">
<title>{title} · AI Factory</title><style>{STYLE}{}</style></head>
<body data-watch="{watch}"><header><div class="wrap"><b><svg width="30" height="30" viewBox="0 0 30 30" aria-hidden="true"><rect width="30" height="30" rx="8" fill="#16342f"/><path d="M7 22V12l6 4v-5l6 4V7h4v15z" fill="#9cf1ca"/></svg> AI Factory</b><span>{mode}</span></div></header>
<main class="wrap">
<div role="tablist" aria-label="{}">
<button role="tab" id="production-tab" aria-controls="production" aria-selected="true">{}</button>
<button role="tab" id="overview-tab" aria-controls="overview" aria-selected="false" tabindex="-1">{} <b>{pending}</b></button>
{tabs}</div>
<div class="top"><div><h1>{title}</h1><p>{summary}</p>
<p class="counts"><span>{} <b>{pending}</b></span><span>{} <b>{stopped}</b></span><span>{} <b>{inspect}</b></span></p>
</div><button id="focus" aria-pressed="false">{} <b>{attention}</b></button></div>
<div id="overview" role="tabpanel" aria-labelledby="overview-tab" hidden>{results}<h2 class="production">{}</h2>{}<p class="empty">{}</p></div>
{learning}{team}<div id="production" role="tabpanel" aria-labelledby="production-tab">{progress}{insights}{history}<h2 class="production">{}</h2><div class="lanes">{}</div></div><footer>{}</footer></main>
<script>{SCRIPT}</script></body></html>"##,
        progress::STYLE,
        t("Vistas", "Views"),
        t("Produção", "Production"),
        t("Visão geral", "Overview"),
        t("Decisões pendentes", "Pending decisions"),
        t("Interrompidas", "Stopped"),
        t("Verificar registos", "Check evidence"),
        t("Só o que precisa de mim", "Only what needs me"),
        t("Decisões pendentes", "Pending decisions"),
        layout.inbox,
        t("Sem decisões pendentes.", "No pending decisions."),
        t("Produção", "Production"),
        layout.lanes(t),
        t(
            "Só leitura · Último estado local. As decisões e integrações posteriores no GitHub podem não aparecer aqui.",
            "Read only · Last local state. Later decisions and GitHub merges may not appear here."
        )
    )
}

const SCRIPT: &str = r#"
for (const time of document.querySelectorAll('time[data-utc]')) {
  time.dateTime = new Date(Number(time.dataset.utc)).toISOString()
  time.textContent = time.dateTime.replace('T',' ').replace('Z',' UTC')
}
for (const time of document.querySelectorAll('time[data-day]')) {
  const date = new Date(Number(time.dataset.day)).toISOString().slice(0,10)
  time.dateTime = time.title = date
  time.setAttribute('aria-label', date)
  time.textContent = time.closest('.bars') ? date.slice(8) : date
}
for (const item of document.querySelectorAll('article')) {
  item.querySelector('.card').onclick = () => item.querySelector('dialog').showModal()
}
const focusButton = document.querySelector('#focus')
const tabs = [...document.querySelectorAll('[role=tab]')]
const periods = document.querySelectorAll('.period select')
function applyView() {
  const days = location.hash.includes('-30-') ? '30' : '7'
  for (const select of periods) select.value = days
  for (const panel of document.querySelectorAll('[data-role-result]')) panel.hidden = panel.dataset.days !== days
  for (const panel of document.querySelectorAll('[data-period]')) panel.hidden = panel.dataset.period !== days
  const current = tabs.find(tab => location.hash.startsWith('#' + tab.getAttribute('aria-controls'))) ?? tabs[0]
  const active = location.hash.endsWith('focus-only')
  document.body.classList.toggle('focus',active)
  focusButton.hidden = current !== tabs[0]
  focusButton.setAttribute('aria-pressed',String(active))
  for (const tab of tabs) {
    const selected = tab === current
    document.getElementById(tab.getAttribute('aria-controls')).hidden = !selected
    tab.setAttribute('aria-selected',String(selected))
    tab.tabIndex = selected ? 0 : -1
  }
}
function selectTab(id, focus = document.body.classList.contains('focus'), days = periods[0]?.value) {
  location.hash = id + (days === '30' ? '-30' : '') + (focus ? '-focus-only' : '-view')
  applyView()
}
for (const select of periods) select.onchange = () => selectTab(select.closest('[role=tabpanel]').id, undefined, select.value)
for (const tab of tabs) {
  tab.onclick = () => selectTab(tab.getAttribute('aria-controls'))
  tab.onkeydown = event => {
    if (!['ArrowRight','ArrowLeft','Home','End'].includes(event.key)) return
    event.preventDefault()
    const offset = event.key === 'ArrowRight' ? 1 : -1
    const to = event.key === 'Home' ? 0 : event.key === 'End' ? tabs.length-1 : (tabs.indexOf(tab)+offset+tabs.length)%tabs.length
    tabs[to].click()
    tabs[to].focus()
  }
}
for (const button of document.querySelectorAll('[role=tabpanel]:not(#production) button[aria-controls]')) {
  button.onclick = () => {
    const target = document.getElementById(button.getAttribute('aria-controls'))
    const origin = button.closest('[role=tabpanel]').id
    const focus = document.body.classList.contains('focus')
    const back = () => {
      selectTab(origin,focus)
      button.focus()
    }
    if (target.closest('#team')) {
      selectTab('team',focus)
      target.closest('details').open = true
      target.focus()
      target.onkeydown = event => {
        if (event.key === 'Escape') back()
      }
      return
    }
    const dialog = target.closest('dialog')
    selectTab('production', button.closest('[data-gate]') && focus)
    dialog.closest('article').querySelector('.card').focus()
    if (origin !== 'overview') {
      if (target.matches('summary')) target.closest('details').open = true
      dialog.addEventListener('close',back,{once:true})
    }
    dialog.showModal()
    if (target.matches('[tabindex],summary')) {
      target.focus()
      target.scrollIntoView({block:'center'})
    }
  }
}
for (const time of document.querySelectorAll('[data-wait]')) {
  const start = Number(time.dataset.wait)
  const minutes = Math.floor((Date.now() - start) / 60000)
  const en = document.documentElement.lang === 'en'
  time.dateTime = new Date(start).toISOString()
  time.title = time.dateTime
  const days = Math.floor(minutes / 1440)
  const elapsed = days ? days+' d' : minutes >= 60 ? Math.floor(minutes/60)+' h' : minutes ? minutes+' min' : '< 1 min'
  time.textContent = minutes < 0 ? (en ? 'Wait unknown' : 'Espera desconhecida') : (en ? 'Wait · ' : 'Em espera há ')+elapsed
}
focusButton.onclick = () => selectTab('production', !document.body.classList.contains('focus'))
window.onhashchange = applyView
applyView()
if (document.body.dataset.watch === 'true') {
  setInterval(() => {
    if (!document.hidden && !document.querySelector('dialog[open],#team:not([hidden]) details[open],#learning:not([hidden]) details[open],.evolution[open],.timeline[open],#overview:not([hidden]) [data-period]:not([hidden]) .evidence[open]')) location.reload()
  }, 5000)
}
"#;

const STYLE: &str = r#"
*{box-sizing:border-box}
:root{color:#152f2b;background:#f6f7f5;font:15px/1.5 -apple-system,BlinkMacSystemFont,"Segoe UI",sans-serif}
body,h1,h2,h3,p,dl,dd,ol{margin:0}
.wrap{width:min(94%,1512px);margin:auto}
header{background:#fff;border-bottom:1px solid #dfe5e1}
header div,header b,.top,.row,h2,.more{display:flex;align-items:center;gap:10px}
header div,.top,.row,.more{justify-content:space-between}
header div{height:68px}
header b{font-size:19px;letter-spacing:-.7px}
header span,.tries,footer,.top p,.empty,.stage,li span,code{color:#536660;font-size:13px}
header span:before{content:"";display:inline-block;width:7px;height:7px;border-radius:100%;margin-right:8px;background:#578378}
body[data-watch=true] header span:before{background:#128364;box-shadow:0 0 0 4px #d6f4e3}
.top{margin:36px 0 28px;flex-wrap:wrap}
h1{font-size:clamp(24px,3vw,34px);line-height:1.2;letter-spacing:-1.3px}
.top p{margin-top:7px}
.counts{display:flex;flex-wrap:wrap;gap:4px 16px}
.counts b{color:#152f2b;margin-left:3px}
button{color:inherit;cursor:pointer;background:#fff;border:1px solid #dce3df;font:inherit;border-radius:11px}
button:focus-visible,.delivery a:focus-visible{outline:3px solid #276ad3;outline-offset:3px}
#focus{padding:9px 13px;font-size:13px;font-weight:600}
#focus b,h2 span{border-radius:8px;padding:2px 8px;font-size:12px}
#focus b{background:#fff0d4;color:#8d4900;margin-left:6px}
#focus[aria-pressed=true]{background:#173830;color:#fff}
.lanes{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:16px}
.production{font-size:20px;letter-spacing:-.4px;margin:26px 0 12px}
.lanes section{--c:#52665e;--bg:#e1e7e3;border-top:3px solid var(--c);padding:16px 12px 24px;background:#edf0ed;border-radius:10px;min-height:44vh}
.lanes section:nth-child(2){--c:#2856ae;--bg:#e1ebfe}
.lanes section:nth-child(3){--c:#925000;--bg:#ffedd2}
.lanes section:nth-child(4){--c:#08664c;--bg:#d6f2e7}
.focus .lanes{display:block}
.focus .lanes section:not(:nth-child(3)){display:none}
.focus .lanes section:nth-child(3){display:grid;grid-template-columns:repeat(auto-fill,minmax(min(100%,290px),1fr));gap:12px;align-content:start}
.focus h2,.focus .empty{grid-column:1/-1}
h2{font-size:15px;font-weight:650;margin:0 4px 14px}
h2 i{width:9px;height:9px;border-radius:50%;background:var(--c)}
h2 span,small{background:var(--bg);color:var(--c)}
h2 span{margin-left:auto}
.empty{text-align:center;border:1px dashed #bdc9c4;border-radius:12px;padding:26px 8px}
article~.empty,.request~.empty{display:none}
.period{background:white;border:1px solid #dce3df;border-radius:12px;padding:18px;font-size:14px}
.period .row{flex-wrap:wrap}
.period h2{font-size:20px;margin:0}
.period h3{margin:18px 0 0;font-size:17px}
.period select{padding:8px 10px;font:inherit;color:inherit;background:white;border:1px solid #bdc9c4;border-radius:8px}
.period p{color:#455f58;margin-top:8px}
.period p:last-child{font-size:13px}
.series{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:16px;margin:12px 0}
.series>div{background:#f6f7f5;border-radius:8px;padding:12px;font-size:13px}
.series strong{font-size:26px;margin-right:8px;color:#075c47}
.series>div+div strong{color:#455f58}
.bars{display:grid;grid-template-columns:repeat(var(--days),minmax(0,1fr));gap:8px 2px;margin-top:10px;font-size:12px;text-align:center;font-variant-numeric:tabular-nums}
.bars>div{display:flex;flex-direction:column;justify-content:end;align-items:center}
.bars i{background:#087156;width:min(95%,38px);border-radius:3px 3px 0 0}
.series>div+div i{background:#78928a}
.bars time{width:100%;border-top:1px solid #bdc9c4;color:#536660}
.evidence summary{cursor:pointer;font-weight:600;margin:12px 0 4px}
.evidence button{margin:4px 6px 0 0;padding:7px 10px}
[id^=decision-]:focus{outline:2px solid #087156;outline-offset:3px}
@media(max-width:1350px){[data-period="30"] .bars{grid-template-columns:repeat(15,minmax(0,1fr))}}
@media(max-width:820px){.series{grid-template-columns:1fr}}
@media(max-width:440px){[data-period="30"] .bars{grid-template-columns:repeat(10,minmax(0,1fr))}}
#learning>p,#team>p{font-size:14px;color:#455f58}
.roster{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,290px),1fr));gap:12px;margin:16px 0 24px;align-items:start}
[data-role]{background:white;padding:16px;border:1px solid #dce3df;border-radius:12px;overflow-wrap:anywhere;font-size:14px;color:#455f58}
[data-role] strong{font-size:17px;color:#152f2b}
[data-role] span,[data-role] time{display:block;font-size:13px}
[data-role] strong+span{margin:2px 0 12px}
[data-role] summary{cursor:pointer}
[data-role] summary b{color:#075c47}
[data-role] ul{list-style:none;padding:0;margin:0}
[data-role] time{float:none}
[data-role] li{padding-left:0;margin-bottom:0;border-top:1px solid #dce3df;margin-top:12px;padding-top:12px}
[data-role] button{padding:7px 10px;background:#16342f;color:white;font-weight:600;text-align:left}
[data-role] code{margin:7px 0}
[data-role-result]{background:#edf5f1;color:#16342f;padding:12px;border-radius:10px;margin:12px 0;font-size:14px}
[data-role-result] time{display:inline}
[data-role-result] p{margin:6px 0 0}
.durations{overflow-x:auto}
.durations table{width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums;margin:12px 0}
.durations th,.durations td{padding:9px 5px;text-align:right;border-bottom:1px solid #e3e7e5}
.durations th:first-child{text-align:left}
#learning [data-role-pairs]{margin:8px 0;padding:12px 16px;background:#fff;border:1px solid #d5e0d8;border-radius:12px;overflow-wrap:anywhere;font-size:14px}
#learning [data-role-pairs] h4{margin:0 0 8px;font-size:16px}
#learning [data-role-pairs] ol{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,320px),1fr));gap:16px}
#learning [data-role-pairs] details{margin-bottom:0}
#learning [data-role-pairs] span{width:100%}
#learning [data-follow-up]{margin:24px 0;padding:16px;background:#edf3ee;border:1px solid #d5e0d8;border-radius:12px;overflow-wrap:anywhere}
#learning [data-follow-up] p{font-size:14px;margin:6px 0}
#learning [data-follow-up]>ol{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,320px),1fr));gap:16px;margin:8px 0 16px}
#learning [data-follow-up]>ol>li{align-content:start;margin:0}
#learning [data-follow-up] span{width:100%}
#learning [data-follow-up="inconclusive"] h3{color:#80470b}
#learning details{margin:12px 0;padding:16px;background:white;border-radius:12px;border:1px solid #dce3df;overflow-wrap:anywhere}
#learning summary{cursor:pointer}
#learning span{display:block;color:#455f58;font-size:14px}
#learning li{display:flex;align-items:center;gap:8px;flex-wrap:wrap;border-top:1px solid #dce3df;margin:10px 0 0;padding:10px 0 0}
#learning button{font-size:14px;padding:6px 12px;color:#075c47}
[id^=attempt-]:focus,[id^=worker-]:focus,[id^=stage-]:focus{outline:2px solid #087156;outline-offset:3px}
[role=tablist]{display:flex;flex-wrap:wrap;gap:0 clamp(5px,2vw,22px);border-bottom:1px solid #dce3df}
[role=tab]{padding:15px 4px 12px;border:0;border-bottom:3px solid transparent;color:#536660;background:none;border-radius:0;font-weight:600}
[role=tab][aria-selected=true]{border-bottom-color:#087156;color:#075c47}
[role=tab] b{padding:2px 7px;background:#ffedd2;color:#854605;font-size:12px;border-radius:6px;margin-left:4px}
.request{--bg:#ffedd2;--c:#854605;background:white;border:1px solid #dce3df;border-radius:12px;padding:18px;margin:12px 0;overflow-wrap:anywhere;font-size:14px}
[data-gate]{display:grid;grid-template-columns:1fr 1.65fr auto;gap:12px 28px;align-items:center}
.request h3{margin:8px 0 2px;font-size:18px}
.request h3+b,.request p,.request time{color:#455f58;font-weight:400}
.request time{display:block;font-size:13px;margin-bottom:8px}
.request code{font-size:12px;margin-top:8px}
[data-gate] button{padding:8px 12px;background:#16342f;color:white;font-weight:600}
[data-gate] button:hover{background:#08664c}
[data-gate] button span{margin-left:6px}
@media(max-width:820px){[data-gate]{grid-template-columns:1fr}}
article{margin-bottom:12px}
article[data-state=failed]{--c:#a13028;--bg:#ffebe8}
.card{display:block;width:100%;padding:17px;text-align:left;box-shadow:0 2px 4px #162d2010}
.card:hover{border-color:var(--c);box-shadow:0 4px 12px #16342f10}
.card strong{display:block;font-size:17px;overflow-wrap:anywhere;letter-spacing:-.4px;margin:15px 0 6px}
small,.status,.more{font-weight:600;font-size:12px}
small{padding:3px 8px;border-radius:6px;letter-spacing:.3px}
.status,.more{color:var(--c)}
.stage{display:block;margin:4px 0 15px}
.metrics{border-top:1px solid #e6e9e6;padding-top:12px;font-size:13px;font-variant-numeric:tabular-nums}
.more{margin-top:13px}
.more span{font-size:16px}
.insights{margin:0 0 22px;background:#fff;border:1px solid #dce3df;border-radius:12px;padding:14px 18px;font-size:14px}
.insights summary{cursor:pointer;font-weight:600}
.insights p{margin:10px 0 0;color:#455f58}
.insights div{overflow-x:auto}
.insights table{font-variant-numeric:tabular-nums;width:100%;border-collapse:collapse;white-space:nowrap}
.insights th,.insights td{border-bottom:1px solid #e3e7e5;padding:8px;text-align:right}
.insights th:first-child{text-align:left;padding-left:0}
.timeline :is(td,th){text-align:left;vertical-align:top}
.timeline p{margin:0 0 7px}
.timeline span{display:block;color:#536660;font-size:12px;font-weight:400;font-variant-numeric:tabular-nums;text-wrap:balance}
.timeline time{display:inline-block}
.timeline code{margin:2px 0 5px}
.timeline td:last-child{white-space:normal;min-width:228px}
.timeline [data-outcome]{position:relative;padding-left:25px;font-weight:600;color:#52665e;--bg:#edf0ed;text-wrap:balance}
.timeline [data-outcome=ok]{color:#08664c;--bg:#d6f2e7}
.timeline [data-outcome=failed]{color:#a13028;--bg:#ffebe8}
.timeline [data-outcome=incomplete]{color:#925000;--bg:#ffedd2}
.timeline [data-outcome] b{position:absolute;left:0;top:1px;width:18px;line-height:18px;text-align:center;border-radius:50%;background:var(--bg)}
.timeline td p:last-child{margin-bottom:0}
li time[data-utc]{float:none}
footer{padding:20px 0 32px}
dialog{border:none;margin:0 0 0 auto;max-height:100%;height:100%;width:min(480px,100%);max-width:100%;padding:32px;color:inherit;background:white}
.path{font-size:14px;line-height:1.45;margin:16px 0;overflow-wrap:anywhere}
.path code{font-size:12px}
.path p{margin:6px 0}
.step{padding:10px 12px;border:1px solid #dfe5e1;border-radius:8px;margin:6px 0}
.step summary{cursor:pointer;font-weight:600}
.step summary:focus-visible{outline:3px solid #276ad3;outline-offset:3px}
.step p{font-size:13px;color:#425a52}
dialog::backdrop{background:#0b211f61}
dialog button{float:right;font-size:24px;width:38px;height:38px}
dialog h2{margin:14px 0 22px;font-size:22px;overflow-wrap:anywhere}
.next{padding:16px;border-radius:12px;background:var(--bg);color:var(--c)}
h3{margin:24px 0 10px;font-size:15px}
dl>div{display:flex;justify-content:space-between;padding:8px 0;border-bottom:1px solid #e3e7e5;font-size:14px}
dd{font-weight:600}
ol{list-style:none;padding:0}
li{border-left:2px solid var(--c);padding-left:12px;margin:16px 0}
li time{float:right;font-size:13px}
code,li span{display:block;margin-top:3px}
.delivery{display:block;color:#36564b;font-size:14px;line-height:1.55;overflow-wrap:anywhere}
.delivery a{font-weight:700;color:#075c47;text-underline-offset:3px}
.delivery time{font-size:13px}
.decision p{margin:10px 0;font-size:14px}
.decision code{overflow-wrap:anywhere;user-select:all}
.decision details{padding:10px;border:1px solid #dfe5e1;border-radius:8px;margin:6px 0}
.decision summary{font-weight:600;cursor:pointer}
@media(max-width:1000px){.lanes{grid-template-columns:repeat(2,minmax(0,1fr))}section{min-height:0}}
@media(max-width:760px){
.timeline{padding:14px}
.timeline thead{position:absolute;clip-path:inset(50%);width:1px;height:1px;overflow:hidden}
.timeline table,.timeline tbody,.timeline tr,.timeline :is(th,td){display:block;white-space:normal;overflow-wrap:anywhere}
.timeline tbody tr{margin-top:12px;border:1px solid #dce5df;border-radius:10px}
.timeline th:first-child{padding:10px 12px;background:#f4f7f5;border-radius:10px 10px 0 0;font-size:15px}
.timeline td,.timeline td:last-child{min-width:0;padding:10px 12px}
.timeline td:last-child{border:0}
.timeline td:empty{display:none}
.timeline td code:last-child{margin-bottom:0}
}
@media(max-width:360px){.timeline [data-outcome] span{margin:3px 0 0 -25px}}
@media(max-width:580px){.lanes{grid-template-columns:1fr}.wrap{width:91%}.top{margin:24px 0 18px}.top button{margin-top:10px}header b{font-size:16px}header span{font-size:12px}dialog{padding:22px}}
"#;
