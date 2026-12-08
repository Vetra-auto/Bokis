//! Avsättning till periodiseringsfond som förslag (IL 30 kap.).
//!
//! Ett aktiebolag får avsätta högst 25 procent av överskottet, räknat utan
//! avdraget för själva avsättningen (IL 30 kap. 5 §). Underlaget är därför
//! deklarationens överskott (INK2S 4.15) plus det som redan är bokfört som
//! avsättning, och taket avrundas nedåt till hela kronor.
//!
//! Avsättningen bokförs debet 8811 Avsättning till periodiseringsfond och
//! kredit årets fondkonto, i BAS kontot som heter "Periodiseringsfond 2026"
//! för ett räkenskapsår som slutar 2026. Deklarationen läser avsättningen ur
//! kontona (8811 i INK2R 3.22, fonden i 2.29), så bolagsskatten som
//! föreslås efter att avsättningen är bokförd räknas på överskottet efter
//! avsättningen. Föreslå därför avsättningen före skatten.
//!
//! Fonden ska återföras senast det sjätte beskattningsåret efter avsättningen
//! (IL 30 kap. 7 §). Schablonintäkten på fonder vid årets ingång (INK2S 4.6a,
//! IL 30 kap. 6 a §) anges för hand till deklarationen; finns fonder vid
//! ingången och saldot saknas säger förslaget det.
//!
//! Prövat mot Accounted (erp-mafia/accounted, `periodiseringsfond-service.ts`,
//! 2026-12-07): samma underlag, samma tak avrundat nedåt till hela kronor och
//! samma fondkonto enligt BAS. Accounted räknar också schablonintäkten själv.

use chrono::Datelike;

use bok_core::voucher::Line;
use bok_core::{AccountNumber, Money};
use bok_deklaration::{Declaration, ManualValue};
use bok_store::{Actor, FiscalYear, Provenance, Store};

use crate::proposal::{Proposed, propose};
use crate::tax::checked_declaration;
use crate::{ClosingError, Result};

/// Andelen av underlaget som får avsättas, i procent (IL 30 kap. 5 §,
/// juridiska personer).
pub const MAX_PERCENT: i64 = 25;

/// Utfallet av beräkningen.
#[derive(Debug, Clone)]
pub struct ReserveOutcome {
    /// Förslaget, eller `None` om rätt avsättning redan är bokförd.
    pub proposed: Option<Proposed>,
    /// Deklarationen som underlaget kommer från.
    pub declaration: Declaration,
    /// Underlaget i kronor: överskottet utan avdraget för avsättningen.
    pub base: i64,
    /// Den största tillåtna avsättningen.
    pub max: Money,
    /// Avsättningen som förslaget leder till.
    pub amount: Money,
    /// Redan bokförd avsättning på kostnadskontot.
    pub booked: Money,
    /// Fondkontot.
    pub fund_account: AccountNumber,
}

/// Största tillåtna avsättning för ett underlag i hela kronor: 25 procent,
/// avrundat nedåt. Ett underskott ger ingenting.
pub fn max_allocation(base: i64) -> Money {
    Money::from_ore(base.max(0) * MAX_PERCENT / 100 * 100)
}

/// Fondkontot för räkenskapsåret: det enda kontot i kontoplanen som heter
/// "Periodiseringsfond <år>", där året är året då räkenskapsåret slutar.
pub fn fund_account_for(store: &Store, year: &FiscalYear) -> Result<AccountNumber> {
    let wanted = format!("periodiseringsfond {}", year.end.year());
    let found: Vec<AccountNumber> = store
        .chart(year.end)?
        .into_iter()
        .filter(|a| a.name.trim().to_lowercase() == wanted)
        .map(|a| a.number)
        .collect();
    match found.as_slice() {
        [one] => Ok(*one),
        [] => Err(ClosingError::Invalid(format!(
            "inget konto heter \"Periodiseringsfond {}\"; ange fondkontot",
            year.end.year()
        ))),
        many => Err(ClosingError::Invalid(format!(
            "flera konton heter \"Periodiseringsfond {}\" ({}); ange fondkontot",
            year.end.year(),
            many.iter()
                .map(|a| a.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

/// Föreslår avsättningen för räkenskapsåret: `amount`, eller taket om inget
/// belopp anges. Förslaget bokför skillnaden mot det som redan är avsatt.
#[allow(clippy::too_many_arguments)]
pub fn propose_reserve(
    store: &mut Store,
    actor: &Actor,
    year: &FiscalYear,
    manual: Vec<(String, ManualValue)>,
    amount: Option<Money>,
    expense: AccountNumber,
    fund: Option<AccountNumber>,
    provenance: Provenance,
) -> Result<ReserveOutcome> {
    let fund_account = match fund {
        Some(f) => f,
        None => fund_account_for(store, year)?,
    };
    if !expense.is_result_account() || !fund_account.is_balance_account() {
        return Err(ClosingError::Invalid(format!(
            "avsättningen bokförs på ett resultatkonto mot ett balanskonto, inte {expense} och {fund_account}"
        )));
    }
    // Skatten räknas på resultatet efter avsättningen, så ett skatteförslag
    // som väntar blir fel; det läggs om efteråt.
    store.require_decided(year, "bokslut:periodiseringsfond:", "Periodiseringsfonden")?;
    let has_schablon = manual.iter().any(|(k, _)| k.trim() == "4.6a");
    let declaration = checked_declaration(store, year, manual)?;
    // Fonder vid årets ingång ger en schablonintäkt (IL 30 kap. 6 a §) som
    // anges för hand; utan den blir överskottet och taket för låga.
    let opening_funds: i64 = store
        .trial_balance(year.id)?
        .iter()
        .filter(|r| (2110..=2139).contains(&r.account.value()))
        .map(|r| -r.opening.ore())
        .sum();
    let booked = store.account_balance(expense, year.end)?;
    // Överskottet är räknat efter den bokförda avsättningen; lägg tillbaka den.
    let base = declaration.tax.surplus + booked.ore() / 100;
    let max = max_allocation(base);
    let target = amount.unwrap_or(max);
    if target.is_negative() {
        return Err(ClosingError::Invalid(format!(
            "en avsättning kan inte vara negativ, inte {target}"
        )));
    }
    if target.ore() > max.ore() {
        return Err(ClosingError::Invalid(format!(
            "{target} är mer än taket {max}: 25 % av {} kr (IL 30 kap. 5 §)",
            bok_deklaration::summary::grouped(base)
        )));
    }
    let difference = Money::from_ore(target.ore() - booked.ore());
    let outcome = |proposed| ReserveOutcome {
        proposed,
        declaration: declaration.clone(),
        base,
        max,
        amount: target,
        booked,
        fund_account,
    };
    if difference.is_zero() {
        return Ok(outcome(None));
    }
    let text = format!(
        "Avsättning {}, högst 25 % av {} kr",
        year.label(),
        bok_deklaration::summary::grouped(base)
    );
    let lines = vec![
        Line::from_signed(expense, difference).with_text(text.clone()),
        Line::from_signed(fund_account, -difference).with_text(text),
    ];
    let id = propose(
        store,
        actor,
        "periodiseringsfond",
        year.end,
        format!("Avsättning till periodiseringsfond {}", year.label()),
        lines,
        provenance,
    )?;
    let mut notes = Vec::new();
    if opening_funds > 0 && !has_schablon {
        notes.push(format!(
            "Periodiseringsfonder vid årets ingång {}: ange schablonintäkten (INK2S 4.6a, \
             IL 30 kap. 6 a §) med --falt 4.6a=BELOPP, annars blir underlaget för lågt.",
            Money::from_ore(opening_funds)
        ));
    }
    if !booked.is_zero() {
        notes.push(format!(
            "Redan avsatt {booked}; förslaget bokför skillnaden {difference}."
        ));
    }
    notes.push(
        "Föreslå bolagsskatten efter att avsättningen är bokförd (bok bokslut skatt); är skatten \
         redan bokförd rättar ett nytt skatteförslag skillnaden."
            .into(),
    );
    Ok(outcome(Some(Proposed { id, notes })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quarter_of_the_base_rounded_down_to_whole_kronor() {
        assert_eq!(max_allocation(100_000), Money::from_ore(2_500_000));
        assert_eq!(max_allocation(100_003), Money::from_ore(2_500_000));
        assert_eq!(max_allocation(3), Money::ZERO);
        assert_eq!(max_allocation(0), Money::ZERO);
        assert_eq!(max_allocation(-40_000), Money::ZERO);
    }
}
