//! Överavskrivningar: hur mycket mer än planen som får dras av i
//! deklarationen genom räkenskapsenlig avskrivning (IL 18 kap. 13–17 §§).
//!
//! Avdraget måste motsvara avskrivningen i bokslutet (IL 18 kap. 14 §).
//! Det som dras av utöver planen bokförs därför som en bokslutsdisposition
//! (BAS 8853 mot 2153 Ackumulerade överavskrivningar). Det skattemässiga
//! värdet är då inventariernas bokförda värde: anskaffningsvärdet minus
//! avskrivningarna enligt plan och minus de ackumulerade
//! överavskrivningarna.
//!
//! Det skattemässiga värdet vid årets slut får inte vara lägre än det
//! lägsta av två värden:
//!
//! - **30-regeln** (13 §): avskrivningsunderlaget minus 30 procent av det.
//!   Underlaget är värdet vid årets ingång plus anskaffningsvärdet för
//!   inventarier som skaffats under året och finns kvar vid årets slut,
//!   minus ersättningen för inventarier som skaffats före året och avyttrats
//!   under det (15 §).
//! - **20-regeln** (17 §): anskaffningsvärdet för inventarierna som finns kvar,
//!   minus 20 procent per år sedan anskaffningen.
//!
//! När räkenskapsåret är kortare eller längre än tolv månader jämkas
//! avdraget i motsvarande mån (13 § sista stycket). Bokis räknar bara hela
//! månader och jämkar också 20-regeln, vilket ger ett lika stort eller
//! mindre avdrag än lagen medger, aldrig ett större. Ett år som börjar den
//! 27 april och slutar den 31 december räknas alltså som åtta månader.
//!
//! Avdragen avrundas nedåt till hela kronor. Biblioteket räknar fram det
//! största tillåtna beloppet; hur mycket som bokförs avgörs vid bokslutet.

use chrono::{Months, NaiveDate};

use bok_core::Money;

use crate::asset::Asset;
use crate::disposal::DisposalKind;
use crate::plan::Plan;

/// Procentsatsen i 30-regeln.
pub const MAIN_RULE_PERCENT: i64 = 30;

/// Antalet månader som 20-regeln skriver av över: fem år.
pub const COMPLEMENT_RULE_MONTHS: i64 = 60;

/// Antalet hela månader från `start` till och med `end`. Ett år från den
/// 1 januari till den 31 december har tolv; en påbörjad månad räknas inte.
pub fn full_months(start: NaiveDate, end: NaiveDate) -> u32 {
    let mut months = 0u32;
    while let Some(next) = start.checked_add_months(Months::new(months + 1)) {
        if next.pred_opt().is_none_or(|last| last > end) {
            break;
        }
        months += 1;
    }
    months
}

/// Ett räkenskapsår (beskattningsår): första och sista dagen.
pub type TaxYear = (NaiveDate, NaiveDate);

/// Underlaget och gränserna för ett räkenskapsår.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExcessLimit {
    /// Hela månader i räkenskapsåret.
    pub months: u32,
    /// Det skattemässiga värdet vid årets ingång: värdet i förra årets
    /// balansräkning, alltså efter överavskrivningarna.
    pub opening_value: Money,
    /// Anskaffningsvärdet för inventarier som skaffats under året och finns
    /// kvar vid årets slut.
    pub additions: Money,
    /// Ersättningen för inventarier som skaffats före året och sålts under
    /// det.
    pub proceeds: Money,
    /// Avskrivningsunderlaget enligt 30-regeln, aldrig under noll.
    pub base: Money,
    /// Lägsta skattemässiga värde enligt 30-regeln.
    pub floor_main: Money,
    /// Lägsta skattemässiga värde enligt 20-regeln.
    pub floor_complement: Money,
    /// Bokfört värde vid årets slut enligt plan, före överavskrivningar.
    pub plan_value: Money,
    /// Den största ackumulerade överavskrivningen som är tillåten vid årets
    /// slut: planens värde minus det lägsta av de två golven.
    pub max_accumulated: Money,
}

impl ExcessLimit {
    /// Det lägsta skattemässiga värdet som är tillåtet vid årets slut.
    pub fn floor(&self) -> Money {
        self.floor_main.min(self.floor_complement)
    }

    /// "30-regeln" eller "20-regeln", den som ger det största avdraget.
    pub fn rule(&self) -> &'static str {
        if self.floor_complement < self.floor_main {
            "20-regeln"
        } else {
            "30-regeln"
        }
    }
}

/// Sant om inventariet fanns kvar i företaget vid utgången av `at`.
fn held_at(asset: &Asset, at: NaiveDate) -> bool {
    asset.details.acquired <= at
        && match &asset.disposal {
            None => true,
            Some(d) if d.is_void() => false,
            Some(d) => d.date > at,
        }
}

/// Planens bokförda värde för inventarierna som fanns kvar vid `at`.
fn plan_value_at(assets: &[Asset], at: NaiveDate) -> i64 {
    assets
        .iter()
        .filter(|a| held_at(a, at))
        .map(|a| a.details.cost.ore() - Plan::of(&a.details).accumulated_through(at).ore())
        .sum()
}

/// Hela månader som 20-regeln har skrivit av ett inventarium som skaffades
/// `acquired`, till och med året som slutar `end`. Varje räkenskapsår från
/// det som anskaffningen ligger i räknas med sina hela månader; ligger
/// anskaffningen före det första kända året räknas åren före som tolv
/// månader vardera.
fn complement_months(acquired: NaiveDate, years: &[TaxYear], end: NaiveDate) -> i64 {
    let mut months: i64 = years
        .iter()
        .filter(|(_, e)| *e <= end && *e >= acquired)
        .map(|(s, e)| i64::from(full_months(*s, *e)))
        .sum();
    if let Some(first) = years.iter().map(|(s, _)| *s).min() {
        let mut start = first;
        while acquired < start {
            let Some(earlier) = start.checked_sub_months(Months::new(12)) else {
                break;
            };
            start = earlier;
            months += 12;
        }
    }
    months
}

/// Gränsen för överavskrivningar vid slutet av räkenskapsåret `year`.
///
/// `assets` är inventarierna som räknas (samma slag, IL 18 kap. 17 §),
/// `years` alla kända räkenskapsår till och med `year`, och
/// `opening_accumulated` de ackumulerade överavskrivningarna vid årets
/// ingång (ett positivt belopp, kredit i bokföringen).
pub fn excess_limit(
    assets: &[Asset],
    years: &[TaxYear],
    year: TaxYear,
    opening_accumulated: Money,
) -> ExcessLimit {
    let (start, end) = year;
    let months = full_months(start, end);
    let before = start.pred_opt().unwrap_or(start);
    let opening_value = plan_value_at(assets, before) - opening_accumulated.ore();
    let additions: i64 = assets
        .iter()
        .filter(|a| a.details.acquired >= start && held_at(a, end))
        .map(|a| a.details.cost.ore())
        .sum();
    let proceeds: i64 = assets
        .iter()
        .filter(|a| a.details.acquired < start)
        .filter_map(|a| a.disposal.as_ref())
        .filter(|d| start <= d.date && d.date <= end)
        .map(|d| match d.kind {
            DisposalKind::Sold { price } => price.ore(),
            DisposalKind::Scrapped | DisposalKind::Void => 0,
        })
        .sum();
    let base = (opening_value + additions - proceeds).max(0);
    // Avdraget avrundas nedåt till hela kronor; golvet blir då högre.
    let main_deduction =
        i128::from(base) * i128::from(MAIN_RULE_PERCENT) * i128::from(months) / (100 * 12);
    let main_deduction = i64::try_from(main_deduction).unwrap_or(base) / 100 * 100;
    let floor_main = base - main_deduction.min(base);
    let floor_complement: i64 = assets
        .iter()
        .filter(|a| held_at(a, end))
        .map(|a| {
            let left =
                (COMPLEMENT_RULE_MONTHS - complement_months(a.details.acquired, years, end)).max(0);
            let cost = i128::from(a.details.cost.ore());
            // Värdet avrundas uppåt till hela kronor, avdraget alltså nedåt.
            let months = i128::from(COMPLEMENT_RULE_MONTHS);
            let value = (cost * i128::from(left) + months - 1) / months;
            let value = i64::try_from(value).unwrap_or(a.details.cost.ore());
            (value + 99) / 100 * 100
        })
        .sum();
    let plan_value = plan_value_at(assets, end);
    let floor = floor_main.min(floor_complement);
    ExcessLimit {
        months,
        opening_value: Money::from_ore(opening_value),
        additions: Money::from_ore(additions),
        proceeds: Money::from_ore(proceeds),
        base: Money::from_ore(base),
        floor_main: Money::from_ore(floor_main),
        floor_complement: Money::from_ore(floor_complement),
        plan_value: Money::from_ore(plan_value),
        max_accumulated: Money::from_ore((plan_value - floor).max(0)),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use chrono::Datelike;

    use crate::disposal::Disposal;
    use crate::testdata::{d, kr, laptop};

    fn asset(id: i64, acquired: NaiveDate, cost: i64, life: u32) -> Asset {
        let mut details = laptop();
        details.acquired = acquired;
        details.depreciation_start = acquired.with_day(1).unwrap();
        details.cost = kr(cost);
        details.life_months = life;
        Asset {
            id,
            details,
            voucher: None,
            disposal: None,
        }
    }

    fn calendar(years: &[i32]) -> Vec<TaxYear> {
        years.iter().map(|y| (d(*y, 1, 1), d(*y, 12, 31))).collect()
    }

    #[test]
    fn whole_months_only() {
        assert_eq!(full_months(d(2026, 1, 1), d(2026, 12, 31)), 12);
        assert_eq!(full_months(d(2026, 4, 27), d(2026, 12, 31)), 8);
        assert_eq!(full_months(d(2026, 5, 1), d(2026, 12, 31)), 8);
        assert_eq!(full_months(d(2026, 7, 1), d(2027, 12, 31)), 18);
        assert_eq!(full_months(d(2026, 12, 15), d(2026, 12, 31)), 0);
    }

    #[test]
    fn the_main_rule_in_the_first_full_year() {
        // 100 000 kr köpt i januari, plan på fem år: planen ger 20 000,
        // 30-regeln 30 000, alltså 10 000 i överavskrivning.
        let assets = [asset(1, d(2026, 1, 10), 100_000, 60)];
        let l = excess_limit(
            &assets,
            &calendar(&[2026]),
            (d(2026, 1, 1), d(2026, 12, 31)),
            Money::ZERO,
        );
        assert_eq!(l.base, kr(100_000));
        assert_eq!(l.floor_main, kr(70_000));
        assert_eq!(l.floor_complement, kr(80_000));
        assert_eq!(l.plan_value, kr(80_000));
        assert_eq!(l.max_accumulated, kr(10_000));
        assert_eq!(l.rule(), "30-regeln");
    }

    #[test]
    fn the_second_year_starts_from_last_years_tax_value() {
        // Efter 10 000 i överavskrivning är värdet 70 000 vid ingången.
        // 30-regeln: 70 000 − 21 000 = 49 000. 20-regeln: 60 000. Planen:
        // 60 000. Högst 11 000 ackumulerat, alltså 1 000 till i år.
        let assets = [asset(1, d(2026, 1, 10), 100_000, 60)];
        let l = excess_limit(
            &assets,
            &calendar(&[2026, 2027]),
            (d(2027, 1, 1), d(2027, 12, 31)),
            kr(10_000),
        );
        assert_eq!(l.opening_value, kr(70_000));
        assert_eq!(l.floor_main, kr(49_000));
        assert_eq!(l.floor_complement, kr(60_000));
        assert_eq!(l.plan_value, kr(60_000));
        assert_eq!(l.max_accumulated, kr(11_000));
    }

    #[test]
    fn the_complement_rule_wins_when_the_assets_are_old() {
        // Fjärde året: 30-regeln ur 34 300 ger 24 010; 20-regeln ger 20 000.
        let assets = [asset(1, d(2026, 1, 10), 100_000, 120)];
        let years = calendar(&[2026, 2027, 2028, 2029]);
        // Planen på tio år ger 60 000 vid slutet av 2029; värdet vid
        // ingången 34 300 betyder 35 700 i ackumulerade överavskrivningar.
        let l = excess_limit(
            &assets,
            &years,
            (d(2029, 1, 1), d(2029, 12, 31)),
            kr(35_700),
        );
        assert_eq!(l.opening_value, kr(34_300));
        assert_eq!(l.floor_main, kr(24_010));
        assert_eq!(l.floor_complement, kr(20_000));
        assert_eq!(l.rule(), "20-regeln");
        assert_eq!(l.max_accumulated, kr(40_000));
    }

    #[test]
    fn a_short_first_year_gives_a_smaller_deduction() {
        // Åtta hela månader: 30 % · 8/12 = 20 %, och 20-regeln 8/60.
        let assets = [asset(1, d(2026, 6, 1), 60_000, 60)];
        let year = (d(2026, 4, 27), d(2026, 12, 31));
        let l = excess_limit(&assets, &[year], year, Money::ZERO);
        assert_eq!(l.months, 8);
        assert_eq!(l.floor_main, kr(48_000));
        assert_eq!(l.floor_complement, kr(52_000));
        // Planen: 7 månader av 60 = 7 000.
        assert_eq!(l.plan_value, kr(53_000));
        assert_eq!(l.max_accumulated, kr(5_000));
    }

    #[test]
    fn a_sale_reduces_the_base_by_the_price() {
        let mut sold = asset(2, d(2025, 3, 1), 40_000, 60);
        sold.disposal = Some(Disposal {
            date: d(2026, 9, 1),
            kind: DisposalKind::Sold { price: kr(25_000) },
            note: None,
        });
        let kept = asset(1, d(2025, 3, 1), 60_000, 60);
        let assets = [kept, sold];
        let years = calendar(&[2025, 2026]);
        // Planen vid slutet av 2025: 10 månader av 60 på båda, alltså
        // 50 000 + 33 333,33 kvar; inga överavskrivningar.
        let l = excess_limit(
            &assets,
            &years,
            (d(2026, 1, 1), d(2026, 12, 31)),
            Money::ZERO,
        );
        assert_eq!(l.proceeds, kr(25_000));
        assert_eq!(l.base.ore(), l.opening_value.ore() - kr(25_000).ore());
        // Bara det kvarvarande inventariet räknas i 20-regeln: 60 000 · 36/60.
        assert_eq!(l.floor_complement, kr(36_000));
    }

    #[test]
    fn nothing_is_allowed_when_the_plan_is_already_faster() {
        let assets = [asset(1, d(2026, 1, 10), 30_000, 12)];
        let l = excess_limit(
            &assets,
            &calendar(&[2026]),
            (d(2026, 1, 1), d(2026, 12, 31)),
            Money::ZERO,
        );
        assert_eq!(l.plan_value, Money::ZERO);
        assert_eq!(l.max_accumulated, Money::ZERO);
    }

    #[test]
    fn assets_from_before_the_first_known_year_count_whole_years() {
        let assets = [asset(1, d(2023, 6, 1), 50_000, 120)];
        // 2023, 2024 och 2025 räknas som tolv månader vardera, 2026 är känt:
        // 48 månader, 12 kvar: 10 000.
        let l = excess_limit(
            &assets,
            &calendar(&[2026]),
            (d(2026, 1, 1), d(2026, 12, 31)),
            Money::ZERO,
        );
        assert_eq!(l.floor_complement, kr(10_000));
    }
}
