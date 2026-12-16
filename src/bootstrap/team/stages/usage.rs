use super::Member;
use crate::bootstrap::Propose;
use std::{
    fs::File,
    io::{self, Write},
    path::PathBuf,
};

// One adapter attempt per worker. Record the evidence before checking the
// answer, so a failed process or a refused proposal cannot erase known usage.
pub(in crate::bootstrap::team) struct Call<'a> {
    pub member: &'a Member,
    pub(super) started: &'a mut bool,
    pub(super) file: Option<&'a mut File>,
    pub(super) selection: Option<&'a mut super::super::selection::Approval>,
}

impl Call<'_> {
    pub fn ask(
        mut self,
        simulate: Option<Propose>,
        prompt: &str,
        report: Option<&mut File>,
    ) -> io::Result<String> {
        let member = self.member;
        let selected = self
            .selection
            .take()
            .map(|approval| approval.authorize(member))
            .transpose()?;
        // Run decisions (including Security) record their own refusals.
        let proposal = report.is_none() || member.role.id == "engineer";
        if let Some(file) = report {
            writeln!(file, "dispatch={}", member.role.id)?;
            if let Some(permit) = &member.permit {
                return permit.invoke(self, prompt, file);
            }
        }
        if let Some((receipt, path, model)) = selected {
            let (answer, reported) = self.invoke(path, prompt, model);
            return super::super::replay::trial::Permit::response(
                proposal.then_some(member.role.id),
                receipt,
                answer,
                model,
                reported,
            );
        }
        let adapter = member.adapter;
        if let Some(simulate) = simulate {
            return self.complete(simulate(adapter, prompt), &[]);
        }
        self.invoke(adapter.path(), prompt, None).0
    }

    pub fn invoke(
        self,
        program: Option<PathBuf>,
        prompt: &str,
        model: Option<&str>,
    ) -> (io::Result<String>, Option<&'static str>) {
        let exact = self.member.permit.as_ref().is_some_and(|p| p.guided);
        let reply = program
            .ok_or(io::Error::from(io::ErrorKind::NotFound))
            .and_then(|path| {
                self.member
                    .adapter
                    .team_reply(path, prompt, model, exact, self.started)
            });
        match reply {
            Ok(reply) => {
                let facts = reply
                    .fields
                    .lines()
                    .filter_map(|s| s.split_once('='))
                    .collect::<Vec<_>>();
                let reported = self.member.adapter.trial_model(reported_model(&facts));
                (self.complete(reply.answer, &facts), reported)
            }
            Err(error) => (self.complete(Err(error), &[]), None),
        }
    }

    fn complete(self, answer: io::Result<String>, facts: &[(&str, &str)]) -> io::Result<String> {
        let Some(file) = self.file else { return answer };
        let adapter = self.member.adapter;
        let counts = tokens(adapter.id, facts);
        let model = reported_model(facts);
        // Neither current protocol supplies a verified monetary charge.
        writeln!(
            file,
            "worker\t{}\t{}\t{}\t{model}\t{}\t-\t-",
            self.member.role.id,
            adapter.id,
            adapter.provider,
            counts.join("\t")
        )?;
        answer
    }
}

fn reported_model<'a>(facts: &[(&str, &'a str)]) -> &'a str {
    facts
        .iter()
        .find(|f| f.0 == "model_id")
        .map_or("-", |f| f.1)
}

// Input is an adapter's separate usage fields for this invocation. Keep
// duplicate keys until validation. Never sum multiple events or account totals.
fn count(facts: &[(&str, &str)], key: &str) -> Option<u64> {
    let mut values = facts.iter().filter(|(k, _)| *k == key);
    let value = values.next()?.1;
    if values.next().is_some() {
        return None;
    }
    number(value)
}

pub(in super::super) fn number(value: &str) -> Option<u64> {
    value
        .bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| value.parse().ok())
        .flatten()
}

pub(in super::super) fn micros(value: &str, currency: &str) -> Option<u64> {
    if currency.len() != 3 || !currency.bytes().all(|c| c.is_ascii_uppercase()) {
        return None;
    }
    let (units, part) = value.split_once('.').unwrap_or((value, ""));
    if part.len() > 6 || units.is_empty() {
        return None;
    }
    number(&format!("{units}{part:0<6}"))
}

pub(in super::super) fn amount(n: u128) -> String {
    let cents = format!("{:06}", n % 1_000_000);
    let fraction = cents.trim_end_matches('0').len().max(2);
    format!("{}.{}", n / 1_000_000, &cents[..fraction])
}

pub(in super::super) fn counts(
    adapter: &str,
    [input, output, read, created]: [Option<u64>; 4],
) -> [Option<u64>; 4] {
    match adapter {
        "codex" => [
            input,
            output,
            read.filter(|n| input.is_none_or(|total| *n <= total)),
            None,
        ],
        "claude" => [input, output, read, created],
        _ => [None; 4],
    }
}

fn tokens(adapter: &str, facts: &[(&str, &str)]) -> [String; 4] {
    let cache = if adapter == "codex" {
        "cached_input_tokens"
    } else {
        "cache_read_input_tokens"
    };
    counts(
        adapter,
        [
            "input_tokens",
            "output_tokens",
            cache,
            "cache_creation_input_tokens",
        ]
        .map(|key| count(facts, key)),
    )
    .map(|n| n.map_or_else(|| "-".into(), |v| v.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bootstrap::{
        Files,
        process::Temp,
        team::{Trace, dispatch, scope},
    };
    use std::{fs, io::Error, path::Path};

    fn observed(dir: &Path) -> String {
        let id = dir.file_name().unwrap().to_str().unwrap();
        let data = fs::read_to_string(dir.join(format!("usage-{id}.tsv"))).unwrap();
        data.strip_prefix(&format!("v1\trun\t{id}\t-\n"))
            .unwrap()
            .to_owned()
    }

    #[test]
    fn provider_units_and_explicit_zero_survive_missing_invalid_and_duplicate_counts() {
        let codex = [
            ("input_tokens", "25"),
            ("cached_input_tokens", "25"),
            ("output_tokens", "0"),
            ("cache_creation_input_tokens", "8"),
        ];
        assert_eq!(tokens("codex", &codex), ["25", "0", "25", "-"]);
        assert_eq!(tokens("unknown", &codex), ["-"; 4]);
        let partial = [
            ("cache_read_input_tokens", "7"),
            ("cache_creation_input_tokens", "0"),
        ];
        assert_eq!(tokens("claude", &partial), ["-", "-", "7", "0"]);
        assert_eq!(
            tokens("codex", &[("cached_input_tokens", "10")]),
            ["-", "-", "10", "-"]
        );
        let invalid = [
            ("input_tokens", "10"),
            ("cached_input_tokens", "11"),
            ("output_tokens", "1"),
            ("output_tokens", "1"),
        ];
        assert_eq!(tokens("codex", &invalid), ["10", "-", "-", "-"]);
        for value in [
            "",
            "-2",
            "+3",
            " 5",
            "1.5",
            "18446744073709551616",
            "PRIVATE",
        ] {
            assert_eq!(tokens("claude", &[("input_tokens", value)]), ["-"; 4]);
        }
    }

    #[test]
    fn metadata_does_not_change_the_proposal_review_or_number_of_dispatches() {
        let team = scope::team("engineer dev codex\nreviewer judge claude").unwrap();
        let base = Files::from([("src/a.mjs".into(), "before".into())]);
        for known in [false, true] {
            let tmp = Temp::new().unwrap();
            let mut trace = Trace::run(&tmp.path, None).unwrap();
            let mut calls = 0;
            let source = "FILE src/a.mjs\nPRIVATE_SOURCE\nEND FILE";
            let proposal = trace
                .worker(&team[0], |call| {
                    calls += 1;
                    let facts = [
                        ("input_tokens", "92"),
                        ("cached_input_tokens", "40"),
                        ("output_tokens", "4"),
                        ("api_key", "PRIVATE_CREDENTIAL"),
                    ];
                    let reply =
                        call.complete(Ok(source.to_string()), if known { &facts } else { &[] })?;
                    scope::candidate(&base, &base, &reply)
                })
                .unwrap();
            assert_eq!(proposal[Path::new("src/a.mjs")], "PRIVATE_SOURCE\n");
            let mut report = File::create_new(tmp.path.join("report.txt")).unwrap();
            trace
                .worker(&team[1], |call| {
                    calls += 1;
                    let facts = [
                        ("input_tokens", "3"),
                        ("cache_read_input_tokens", "70"),
                        ("cache_creation_input_tokens", "20"),
                        ("output_tokens", "8"),
                        ("total_cost_usd", "0.018"),
                        ("model", "PRIVATE"),
                    ];
                    let reply =
                        call.complete(Ok("APPROVE".into()), if known { &facts } else { &[] })?;
                    dispatch::decision(&team[1], &reply, &tmp.path, &mut report)
                })
                .unwrap();
            assert_eq!(calls, 2);
            assert_eq!(
                fs::read_to_string(tmp.path.join("report.txt")).unwrap(),
                "review=approved\n"
            );
            let (codex, claude) = if known {
                ("92\t4\t40\t-", "3\t8\t70\t20")
            } else {
                ("-\t-\t-\t-", "-\t-\t-\t-")
            };
            assert_eq!(
                observed(&tmp.path),
                format!(
                    "worker\tengineer\tcodex\tOpenAI\t-\t{codex}\t-\t-\nworker\treviewer\tclaude\tAnthropic\t-\t{claude}\t-\t-\n"
                )
            );
        }
    }

    #[test]
    fn a_failed_adapter_keeps_evidenced_counts_without_its_error_or_an_account_total() {
        let team = scope::team("engineer dev claude\nreviewer judge codex").unwrap();
        let tmp = Temp::new().unwrap();
        let mut trace = Trace::run(&tmp.path, None).unwrap();
        let out = trace.worker(&team[0], |call| {
            let answer = call.complete(
                Err(Error::other("PRIVATE_ERROR")),
                &[
                    ("input_tokens", "0"),
                    ("output_tokens", "7"),
                    ("account_total", "999"),
                    ("costUSD", "0.02"),
                    ("raw", "PRIVATE_PAYLOAD"),
                ],
            );
            assert_eq!(answer.as_ref().unwrap_err().to_string(), "PRIVATE_ERROR");
            answer
        });
        let stop = out.unwrap_err().to_string();
        assert!(stop.starts_with("engineer unknown |") && !stop.contains("PRIVATE"));
        assert_eq!(
            observed(&tmp.path),
            "worker\tengineer\tclaude\tAnthropic\t-\t0\t7\t-\t-\t-\t-\n"
        );
        assert!(
            fs::read_to_string(tmp.path.join("stages-v1.tsv"))
                .unwrap()
                .contains("\nend\tfailed\t")
        );
    }

    #[test]
    fn a_recording_failure_stops_a_successful_reply() {
        let team = scope::team("engineer dev codex\nreviewer judge claude").unwrap();
        let tmp = Temp::new().unwrap();
        let mut trace = Trace::run(&tmp.path, None).unwrap();
        trace.usage = File::open(tmp.path.join("stages-v1.tsv")).unwrap();
        assert!(
            trace
                .worker(&team[0], |call| call.complete(Ok("APPROVE".into()), &[]))
                .is_err()
        );
        assert!(
            fs::read_to_string(tmp.path.join("stages-v1.tsv"))
                .unwrap()
                .contains("\nend\tfailed\t")
        );
    }

    #[test]
    fn a_stopped_preflight_or_satisfied_base_is_not_a_provider_call() {
        let team = scope::team("engineer dev codex\nreviewer judge claude").unwrap();
        let tmp = Temp::new().unwrap();
        let mut trace = Trace::run(&tmp.path, None).unwrap();
        trace.satisfied().unwrap();
        assert_eq!(observed(&tmp.path), "");
        let other = Temp::new().unwrap();
        let mut trace = Trace::run(&other.path, None).unwrap();
        assert!(
            trace
                .worker::<()>(&team[0], |_| Err(Error::other("preflight")))
                .is_err()
        );
        assert_eq!(observed(&other.path), "");
    }
}
