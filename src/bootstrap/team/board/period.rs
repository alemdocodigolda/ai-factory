use super::{approvals::Approvals, report::Board, view::Label};
use std::ops::Range;

pub(super) const DAY: u64 = 86_400_000;
const LENGTHS: [u64; 2] = [7, 30];

// UTC days since the epoch. The end of each range is exclusive.
#[derive(Clone, Copy)]
pub(super) struct Period {
    pub days: u64,
    end: u64,
}

impl Period {
    fn new(days: u64, now: u64) -> Self {
        Self {
            days,
            end: now / DAY,
        }
    }

    pub fn range(self) -> Range<u64> {
        self.end - self.days..self.end
    }

    pub fn previous(self) -> Self {
        Self {
            end: self.range().start,
            ..self
        }
    }

    pub fn dates(self) -> String {
        let range = self.range();
        format!("{} – {}", date(range.start), date(range.end - 1))
    }
}

pub(super) fn date(day: u64) -> String {
    format!(r#"<time data-day="{}"></time>"#, day * DAY)
}

pub(super) fn overview(board: &Board, t: Label, now: Option<u64>) -> String {
    let Some(now) = now.filter(|ms| ms / DAY >= 2 * LENGTHS[1]) else {
        return t("Período indisponível", "Period unavailable").into();
    };
    let approvals = Approvals::collect(board, now);
    let mut options = String::new();
    let mut panels = String::new();
    for days in LENGTHS {
        let period = Period::new(days, now);
        options += &format!(
            r#"<option value="{days}">{days} {}</option>"#,
            t("dias", "days")
        );
        let hidden = if days == LENGTHS[0] { "" } else { " hidden" };
        let active = approvals.active(board, period).html(
            &approvals.active(board, period.previous()),
            period,
            t,
        );
        panels += &format!(
            r#"<section data-period="{days}" style="--days:{days}"{hidden}>{}{active}</section>"#,
            approvals.html(period, t)
        );
    }
    format!(
        r#"<div class="period"><div class="row"><h2>{}</h2><label>{} <select id="period">{options}</select></label></div>
        <p>{}</p>{panels}<p>{}</p></div>"#,
        t("Resultados", "Results"),
        t("Dias completos em UTC", "Complete days in UTC"),
        t(
            "Cada tarefa conta na primeira aprovação humana registada. Hoje e as decisões pendentes ficam de fora.",
            "Each task counts on its first recorded human approval. Today and pending decisions are excluded."
        ),
        t(
            "Ainda sem indicadores de aprovação à primeira proposta, custo e regressões.",
            "First-proposal approval, cost and regression metrics are unavailable."
        )
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_cover_full_utc_days_across_midnight_and_clock_changes() {
        // Lisbon switched to summer time on 31 March 2024 and back on 27 October.
        for midnight in [1711929600000, 1730073600000] {
            for days in LENGTHS {
                for (offset, end) in [(0, midnight), (DAY - 1, midnight), (DAY, midnight + DAY)] {
                    let p = Period::new(days, midnight + offset);
                    assert_eq!(p.range(), end / DAY - days..end / DAY);
                    assert_eq!(p.previous().range(), end / DAY - 2 * days..end / DAY - days);
                    assert!(!p.range().contains(&(end / DAY)));
                    assert_eq!(
                        p.dates(),
                        format!(
                            r#"<time data-day="{}"></time> – <time data-day="{}"></time>"#,
                            end - days * DAY,
                            end - DAY
                        )
                    );
                }
            }
        }
        let board = Board::default();
        for now in [None, Some(60 * DAY - 1)] {
            assert_eq!(overview(&board, |_, en| en, now), "Period unavailable");
        }
        assert!(overview(&board, |_, en| en, Some(60 * DAY)).contains("No usable decisions"));
    }
}
