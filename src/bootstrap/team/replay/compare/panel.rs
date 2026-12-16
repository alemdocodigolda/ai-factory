use super::*;

// Keep attempts, raw receipts and operator-provided identifiers behind the comparison boundary.
pub(in crate::bootstrap::team) struct Study {
    pub role: String,
    pub simulated: bool,
    pub controls: usize,
    pub small: bool,
    pub window: Option<(u64, u64)>,
    pub sides: [Side; 2],
    pub changes: Vec<Change>,
}

pub(in crate::bootstrap::team) struct Change {
    pub case: String,
    pub version: u16,
    pub repetition: u32,
    pub verdict: &'static str,
}

pub(in crate::bootstrap::team) struct Side {
    pub adapter: String,
    pub model: Option<&'static str>,
    pub verified: usize,
    pub unmatched: usize,
    pub durations: Vec<u64>,
    pub costs: BTreeMap<String, (u128, usize)>,
}

fn side(w: Worker, total: usize, rows: Vec<&Trial>) -> Side {
    Side {
        adapter: w.adapter,
        model: w.model,
        verified: rows.iter().filter(|t| t.verified()).count(),
        unmatched: total - rows.len(),
        durations: rows.iter().filter_map(|t| t.elapsed).collect(),
        costs: metrics::totals(&rows)
            .into_iter()
            .map(|(unit, value)| (unit.clone(), value))
            .collect(),
    }
}

fn window(pairs: &[Pair<'_>]) -> Option<(u64, u64)> {
    let mut times = pairs.iter().flat_map(|(_, a, b)| [a.started, b.started]);
    let first = times.next()??;
    let (a, b) = times.try_fold((first, first), |(start, end), at| {
        let at = at?;
        Some((start.min(at), end.max(at)))
    })?;
    Some((a.checked_mul(1000)?, b.checked_mul(1000)?))
}

pub(in crate::bootstrap::team) fn study(role: &str, left: &str, right: &str) -> Result<Study> {
    if !supported(role) {
        return Err("unsupported");
    }
    let mut ids = BTreeSet::new();
    let mut read = |text| input::decode(text, input::Mode::Panel, role, &mut ids, None);
    let (a, wa, source) = read(left)?;
    let (b, wb, other) = read(right)?;
    compatible(&wa, &wb, &source, &other)?;
    let pairs = paired(&a, &b, |_, _, _| {})?;
    let changes = pairs
        .iter()
        .map(|(key, a, b)| Change {
            case: key.case.clone(),
            version: key.version,
            repetition: key.repetition,
            verdict: metrics::change(a, b),
        })
        .collect();
    Ok(Study {
        role: role.into(),
        simulated: source == "simulated",
        controls: ids.len() - a.len() - b.len(),
        small: metrics::small(pairs.len()),
        window: window(&pairs),
        sides: [
            side(wa, a.len(), pairs.iter().map(|p| p.1).collect()),
            side(wb, b.len(), pairs.iter().map(|p| p.2).collect()),
        ],
        changes,
    })
}
