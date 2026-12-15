use super::{BTreeMap, Label, Path, Record, Sample, read_local, table};
use crate::bootstrap::AGENTS;

#[derive(Default)]
pub(super) struct Totals(BTreeMap<&'static str, Provider>);
#[derive(Default)]
struct Provider {
    calls: usize,
    tokens: [Sample; 4],
    cost: BTreeMap<String, Sample>,
}

fn number(value: &str) -> Option<u64> {
    value
        .bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| value.parse().ok())
        .flatten()
}

fn micros(value: &str) -> Option<u64> {
    let (units, part) = value.split_once('.').unwrap_or((value, ""));
    if part.len() > 6 || units.is_empty() {
        return None;
    }
    number(&format!("{units}{part:0<6}"))
}

fn amount(n: u128) -> String {
    let cents = format!("{:06}", n % 1_000_000);
    let fraction = cents.trim_end_matches('0').len().max(2);
    format!("{}.{}", n / 1_000_000, &cents[..fraction])
}

fn values<'a>(
    text: &'a str,
    header: &str,
    role: &str,
    adapter: &str,
    provider: &str,
) -> Option<[&'a str; 6]> {
    let mut lines = text.lines();
    if !text.ends_with('\n') || lines.next()? != header {
        return None;
    }
    let mut rows = lines
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .filter(|row| row.get(1) == Some(&role));
    let row = rows.next()?;
    let ["worker", _, client, dest, _, fields @ ..] = row.as_slice() else {
        return None;
    };
    if rows.next().is_some() || (*client, *dest) != (adapter, provider) {
        return None;
    }
    fields.try_into().ok()
}

impl Provider {
    fn add(&mut self, adapter: &str, fields: [&str; 6]) {
        let [input, output, read, created, price, currency] = fields;
        self.calls += 1;
        let input = number(input);
        let read = number(read).filter(|n| adapter != "codex" || input.is_none_or(|i| *n <= i));
        let created = number(created).filter(|_| adapter == "claude");
        for (sample, n) in self
            .tokens
            .iter_mut()
            .zip([input, number(output), read, created])
        {
            sample.add(n);
        }
        if currency.len() == 3
            && currency.bytes().all(|b| b.is_ascii_uppercase())
            && let Some(n) = micros(price)
        {
            self.cost
                .entry(currency.to_owned())
                .or_default()
                .add(Some(n));
        }
    }

    fn row(&self, provider: &str) -> String {
        let total = self.calls;
        let unknown = format!("— (0/{total})");
        let counts: String = self
            .tokens
            .iter()
            .map(|s| {
                let value = if s.known == 0 {
                    unknown.clone()
                } else {
                    format!("{} ({}/{total})", s.sum, s.known)
                };
                format!("<td>{value}</td>")
            })
            .collect();
        let money = if self.cost.is_empty() {
            unknown
        } else {
            self.cost
                .iter()
                .map(|(currency, cost)| {
                    format!("{} {currency} ({}/{total})", amount(cost.sum), cost.known)
                })
                .collect::<Vec<_>>()
                .join(" · ")
        };
        format!("<tr><th>{provider}</th>{counts}<td>{money}</td></tr>")
    }
}

impl Totals {
    pub(super) fn collect(
        &mut self,
        root: &Path,
        phase: &str,
        dir: &str,
        id: &str,
        record: &Record,
    ) {
        let plan = record.plan.as_deref().unwrap_or("-");
        let header = format!("v1\t{phase}\t{id}\t{plan}");
        let text = read_local(root, dir, &format!("usage-{id}.tsv"))
            .map(|v| v.0)
            .unwrap_or_default();
        for stage in &record.rows {
            let Some(agent) = AGENTS.iter().find(|a| a.id == stage.adapter) else {
                continue;
            };
            let fields =
                values(&text, &header, stage.role, agent.id, agent.provider).unwrap_or(["-"; 6]);
            self.0
                .entry(agent.provider)
                .or_default()
                .add(agent.id, fields);
        }
    }
    pub(super) fn html(&self, t: Label) -> String {
        if self.0.is_empty() {
            return String::new();
        }
        let rows: String = self.0.iter().map(|(name, data)| data.row(name)).collect();
        let labels = [
            t("Fornecedor", "Provider"),
            t("Entrada", "Input"),
            t("Saída", "Output"),
            t("Cache lida", "Cache read"),
            t("Cache criada", "Cache created"),
            t("Custo", "Cost"),
        ];
        let caption = t(
            "Tokens e custo comunicado · amostras / chamadas com registo",
            "Tokens and reported cost · samples / recorded calls",
        );
        format!("<h3>{caption}</h3>{}", table(&labels, &rows))
    }
}
