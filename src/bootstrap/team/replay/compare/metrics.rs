use super::*;
use crate::bootstrap::team::stages::usage::{amount, counts, micros, number};

#[derive(Default)]
pub(super) struct Usage {
    tokens: [Option<u64>; 4],
    cost: Option<(String, u64)>,
}

pub(super) fn parse(text: &str, role: &str, w: &Worker) -> Option<Usage> {
    let line = text.strip_suffix('\n')?;
    if line.contains(['\n', '\r']) {
        return None;
    }
    let parts = line.split('\t').collect::<Vec<_>>();
    let row = parts.as_slice();
    let [
        "worker",
        who,
        agent,
        dest,
        model,
        i,
        o,
        r,
        c,
        price,
        currency,
    ] = row
    else {
        return None;
    };
    if (*who, *agent, *dest) != (role, &w.adapter, &w.provider) {
        return None;
    }
    if *model != "-" && w.model.is_some_and(|id| id != *model) {
        return None;
    }
    let tokens = counts(agent, [*i, *o, *r, *c].map(number));
    let cost = micros(price, currency).map(|n| ((*currency).into(), n));
    Some(Usage { tokens, cost })
}

pub(in crate::bootstrap::team) fn middle(mut data: Vec<u64>) -> Option<u128> {
    if data.is_empty() {
        return None;
    }
    data.sort_unstable();
    Some(u128::from(data[(data.len() - 1) / 2]) + u128::from(data[data.len() / 2]))
}

fn median(data: Vec<u64>) -> String {
    let Some(sum) = middle(data) else {
        return "unavailable".into();
    };
    format!("{}{}", sum / 2, if sum % 2 == 1 { ".5" } else { "" })
}

pub(super) fn totals<'a>(rows: &[&'a Trial]) -> BTreeMap<&'a String, (u128, usize)> {
    let mut currencies = BTreeMap::new();
    for (unit, n) in rows.iter().filter_map(|t| t.usage.cost.as_ref()) {
        let (total, known) = currencies.entry(unit).or_insert((0u128, 0usize));
        *total += u128::from(*n);
        *known += 1;
    }
    currencies
}

fn costs(rows: &[&Trial], successes: usize) -> String {
    let count = rows.len();
    let mut result = String::new();
    let mut rate = "unavailable".into();
    for (unit, (total, known)) in totals(rows) {
        result.push_str(&format!("cost={} {unit}({known}/{count}) ", amount(total)));
        if known == count && successes != 0 {
            let n = successes as u128;
            rate = format!("{} {unit}", amount((total + n / 2) / n));
        }
    }
    if result.is_empty() {
        result = format!("cost=unavailable(0/{count}) ");
    }
    format!("{result}cost_per_verified_success={rate}")
}

fn tokens(rows: &[&Trial], index: usize) -> String {
    let mut known = 0;
    let mut sum = 0u128;
    for n in rows.iter().filter_map(|t| t.usage.tokens[index]) {
        known += 1;
        sum += u128::from(n);
    }
    let value = if known == 0 {
        "unavailable".into()
    } else {
        sum.to_string()
    };
    format!("{value}({known}/{})", rows.len())
}

pub(super) fn side(name: &str, w: &Worker, rows: Vec<&Trial>) -> String {
    let n = rows.len();
    let count = |test: fn(&Trial) -> bool| rows.iter().filter(|t| test(t)).count();
    let verified = count(Trial::verified);
    let elapsed = rows.iter().filter_map(|t| t.elapsed).collect::<Vec<_>>();
    let worker = format!(
        "side={name} worker_sha256={} adapter={} provider={} model={}",
        w.digest,
        w.adapter,
        w.provider,
        w.model.unwrap_or("unverified")
    );
    let results = format!(
        "verified={verified}/{n} outcome_pass={}/{n} outcome_fail={}/{n} inconclusive={}/{n} violations={}/{n} process_inconclusive={}/{n} failed={}/{n} timeouts={}/{n}",
        count(|t| t.outcome == "pass"),
        count(|t| t.outcome == "fail"),
        count(|t| t.outcome == "inconclusive"),
        count(|t| t.process == "violation"),
        count(|t| t.process == "inconclusive"),
        count(|t| t.failed),
        count(|t| t.timeout)
    );
    let measured = elapsed.len();
    format!(
        "{worker}\n{results}\nmedian_ms={}({measured}/{n})\ninput_tokens={} output_tokens={} cache_read={} cache_creation={} {}",
        median(elapsed),
        tokens(&rows, 0),
        tokens(&rows, 1),
        tokens(&rows, 2),
        tokens(&rows, 3),
        costs(&rows, verified)
    )
}

pub(super) fn change(a: &Trial, b: &Trial) -> &'static str {
    if a.process == "pass" && b.process == "violation" {
        return "regression";
    }
    if [a, b]
        .iter()
        .any(|t| t.outcome == "inconclusive" || t.process == "inconclusive")
    {
        return "inconclusive";
    }
    match (a.verified(), b.verified()) {
        (false, true) => "gain",
        (true, false) => "regression",
        _ => "unchanged",
    }
}

pub(super) fn small(n: usize) -> bool {
    n < 10
}

pub(super) fn summary(left: &Worker, right: &Worker, pairs: &[(&Key, &Trial, &Trial)]) {
    let n = pairs.len();
    println!(
        "pairs={n}\nsample={}",
        if small(n) { "small" } else { "descriptive" }
    );
    let mut changes = BTreeMap::new();
    for (k, a, b) in pairs {
        let delta = change(a, b);
        *changes.entry(delta).or_insert(0usize) += 1;
        println!(
            "case={} version={} repetition={} change={delta} left={} right={} environment_sha256={}",
            k.case,
            k.version,
            k.repetition,
            a.detail(),
            b.detail(),
            k.environment
        );
    }
    let number = |name| changes.get(name).copied().unwrap_or_default();
    println!(
        "gains={} regressions={} unchanged={} inconclusive_pairs={}",
        number("gain"),
        number("regression"),
        number("unchanged"),
        number("inconclusive")
    );
    println!(
        "{}",
        side("left", left, pairs.iter().map(|p| p.1).collect())
    );
    println!(
        "{}",
        side("right", right, pairs.iter().map(|p| p.2).collect())
    );
}
#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in super::super) fn trial(outcome: &'static str, process: &'static str) -> Trial {
        Trial {
            input: None,
            started: None,
            reason: "test",
            id: "test".into(),
            outcome,
            process,
            failed: false,
            timeout: false,
            elapsed: None,
            usage: Usage::default(),
        }
    }

    #[test]
    fn small_samples_have_fewer_than_ten_pairs() {
        assert!(small(9));
        assert!(!small(10));
    }

    #[test]
    fn a_process_regression_is_visible_even_when_quality_improves() {
        let passed = trial("pass", "pass");
        let bad = trial("fail", "pass");
        let violation = trial("pass", "violation");
        assert!(!violation.verified());
        assert_eq!(change(&bad, &violation), "regression");
        assert_eq!(change(&violation, &passed), "gain");
        assert_eq!(change(&bad, &passed), "gain");
        assert_eq!(change(&passed, &bad), "regression");
        assert_eq!(change(&passed, &passed), "unchanged");
        assert_eq!(change(&bad, &bad), "unchanged");
        assert_eq!(
            change(&passed, &trial("pass", "inconclusive")),
            "inconclusive"
        );
        assert_eq!(
            change(&trial("inconclusive", "pass"), &passed),
            "inconclusive"
        );
    }

    #[test]
    fn observed_median_preserves_halves_zero_and_wide_values() {
        assert_eq!(median(vec![]), "unavailable");
        assert_eq!(median(vec![9, 1, 6]), "6");
        assert_eq!(median(vec![99, 5, 0, 4]), "4.5");
        assert_eq!(median(vec![0]), "0");
        assert_eq!(median(vec![u64::MAX, u64::MAX]), u64::MAX.to_string());
    }

    #[test]
    fn costs_include_failed_attempts_and_require_full_compatible_coverage() {
        let mut good = trial("pass", "pass");
        let mut failed = trial("inconclusive", "pass");
        failed.failed = true;
        good.usage.cost = Some(("EUR".into(), 30000));
        assert_eq!(
            costs(&[&good, &failed], 1),
            "cost=0.03 EUR(1/2) cost_per_verified_success=unavailable"
        );
        failed.usage.cost = Some(("USD".into(), 50000));
        assert_eq!(
            costs(&[&good, &failed], 1),
            "cost=0.03 EUR(1/2) cost=0.05 USD(1/2) cost_per_verified_success=unavailable"
        );
        failed.usage.cost = Some(("EUR".into(), 50000));
        assert_eq!(
            costs(&[&good, &failed], 1),
            "cost=0.08 EUR(2/2) cost_per_verified_success=0.08 EUR"
        );
        assert_eq!(
            costs(&[&failed], 0),
            "cost=0.05 EUR(1/1) cost_per_verified_success=unavailable"
        );
        assert_eq!(
            costs(&[&trial("pass", "pass")], 1),
            "cost=unavailable(0/1) cost_per_verified_success=unavailable"
        );
    }

    #[test]
    fn provider_measurements_require_one_matching_worker_and_valid_units() {
        let w = Worker {
            digest: String::new(),
            adapter: "claude".into(),
            provider: "Anthropic".into(),
            model: None,
        };
        let raw = "worker\treviewer\tclaude\tAnthropic\t-\t2\t-\t0\t4\t1.000007\tUSD\n";
        let read = |s: &str| parse(s, "reviewer", &w);
        let got = read(raw).unwrap();
        assert_eq!(got.tokens, [Some(2), None, Some(0), Some(4)]);
        assert_eq!(got.cost, Some(("USD".into(), 1_000_007)));
        for bad in ["usd", "AB", "ABCD", "-"] {
            assert!(read(&raw.replace("USD", bad)).unwrap().cost.is_none());
        }
        for bad in [
            "1.0000007",
            "-1",
            "1.2.3",
            "NaN",
            "-.3",
            "18446744073709551616",
            ".00",
        ] {
            assert!(read(&raw.replace("1.000007", bad)).unwrap().cost.is_none());
        }
        assert!(read(&raw.repeat(2)).is_none());
        assert!(read(&raw.replace("reviewer", "qa")).is_none());
        assert!(read(&raw.replace("Anthropic", "OpenAI")).is_none());
        assert!(read(raw.trim_end()).is_none());
        let mut a = trial("pass", "pass");
        a.usage = got;
        assert_eq!(tokens(&[&a], 1), "unavailable(0/1)");
        assert_eq!(tokens(&[&a, &a], 3), "8(2/2)");
        assert_eq!(tokens(&[&a], 2), "0(1/1)");
    }
}
