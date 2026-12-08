//! Deklarationens indata ur lagret: företaget, räkenskapsåret, utgående
//! saldon från saldobalansen och kontoplanens SRU-koder vid årets slut.

use std::collections::HashMap;

use bok_deklaration::{AccountBalance, Declaration, Input, ManualValue};
use bok_store::{FiscalYear, Store};

use crate::Result;

/// Indata för räkenskapsåret, med uppgifter som anges för hand.
pub fn declaration_input(
    store: &Store,
    year: &FiscalYear,
    manual: Vec<(String, ManualValue)>,
) -> Result<Input> {
    let company = store.company()?;
    let sru: HashMap<_, _> = store
        .chart(year.end)?
        .into_iter()
        .map(|a| (a.number, a.sru))
        .collect();
    let balances = store
        .trial_balance(year.id)?
        .into_iter()
        .filter(|r| !r.closing.is_zero())
        .map(|r| AccountBalance {
            account: r.account,
            sru: sru.get(&r.account).cloned().flatten(),
            name: r.name,
            balance: r.closing,
        })
        .collect();
    Ok(Input {
        company_name: company.name,
        org_number: company.org_number,
        year_start: year.start,
        year_end: year.end,
        balances,
        manual,
    })
}

/// Deklarationen för räkenskapsåret med påminnelser om uppgifter som inte
/// går att räkna ur årets bokföring och som saknas bland uppgifterna för hand:
///
/// - underlaget för särskild löneskatt på pensionskostnader (INK2 1.4) när
///   kontona 7410–7469 har kostnader,
/// - underskott från föregående år (INK2S 4.14a) när det föregående årets
///   bokföring ger ett underskott,
/// - schablonintäkten på periodiseringsfonder (INK2S 4.6a) när det finns
///   fonder vid årets ingång.
pub fn declaration(
    store: &Store,
    year: &FiscalYear,
    manual: Vec<(String, ManualValue)>,
) -> Result<Declaration> {
    let given = |field: &str| manual.iter().any(|(k, _)| k.trim() == field);
    let reminders = {
        let mut out = Vec::new();
        let tb = store.trial_balance(year.id)?;
        let pension: i64 = tb
            .iter()
            .filter(|r| (7410..=7469).contains(&r.account.value()))
            .map(|r| r.closing.ore() - r.opening.ore())
            .sum();
        if pension != 0 && !given("1.4") {
            out.push(format!(
                "Pensionskostnaderna på 7410–7469 är {} kr. Underlaget för särskild löneskatt \
                 anges i INK2 1.4 (--falt 1.4=BELOPP), och löneskatten på det bokförs som kostnad.",
                bok_deklaration::summary::grouped(pension / 100)
            ));
        }
        let previous = store
            .fiscal_years()?
            .into_iter()
            .filter(|y| y.end < year.start)
            .max_by_key(|y| y.end);
        if let Some(p) = previous
            && !given("4.14a")
            && let Ok(input) = declaration_input(store, &p, Vec::new())
            && let Ok(d) = Declaration::compute_bas(&input)
            && d.adjustments.total < 0
        {
            out.push(format!(
                "Föregående år, {}, gav enligt bokföringen ett underskott på {} kr. Ett underskott \
                 som inte är utnyttjat dras av i INK2S 4.14a (--falt 4.14a=BELOPP), tillsammans \
                 med tidigare års.",
                p.label(),
                bok_deklaration::summary::grouped(-d.adjustments.total)
            ));
        }
        let opening_funds: i64 = tb
            .iter()
            .filter(|r| (2110..=2139).contains(&r.account.value()))
            .map(|r| -r.opening.ore())
            .sum();
        if opening_funds > 0 && !given("4.6a") {
            out.push(format!(
                "Periodiseringsfonder vid årets ingång {} kr ger en schablonintäkt (IL 30 kap. 6 a §) \
                 som anges i INK2S 4.6a (--falt 4.6a=BELOPP).",
                bok_deklaration::summary::grouped(opening_funds / 100)
            ));
        }
        out
    };
    let input = declaration_input(store, year, manual)?;
    let mut d = Declaration::compute_bas(&input)?;
    d.warnings.extend(reminders);
    Ok(d)
}
