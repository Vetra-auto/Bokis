//! Överavskrivningar på maskiner och inventarier som förslag (IL 18 kap.
//! 13–17 §§, se [`bok_inventarier::excess`]).
//!
//! Förslaget bokför årets förändring: debet 8853 Förändring av
//! överavskrivningar och kredit 2153 Ackumulerade överavskrivningar i BAS,
//! eller tvärtom när överavskrivningar ska återföras. Deklarationen läser
//! kontona (INK2R 3.23 och 2.30), och årsredovisningen visar dem bland
//! bokslutsdispositionerna och de obeskattade reserverna.
//!
//! Underlaget är inventarieregistret, bara inventarier på konton i 1200–1299
//! (maskiner och inventarier). Avskrivningarna enligt plan ska vara
//! bokförda först, eftersom gränsen räknas från planens värde. Föreslå
//! överavskrivningarna före periodiseringsfonden och skatten, som räknas på
//! resultatet efter dem.

use bok_core::voucher::Line;
use bok_core::{AccountNumber, Money};
use bok_inventarier::{Asset, ExcessLimit, TaxYear, excess_limit};
use bok_store::{Actor, FiscalYear, Provenance, Store};

use crate::depreciation::reconcile;
use crate::proposal::{Proposed, propose};
use crate::{ClosingError, Result};

/// Utfallet av beräkningen.
#[derive(Debug, Clone)]
pub struct ExcessOutcome {
    /// Förslaget, eller `None` om rätt belopp redan är bokfört.
    pub proposed: Option<Proposed>,
    /// Underlaget och gränserna.
    pub limit: ExcessLimit,
    /// Ackumulerade överavskrivningar vid årets ingång.
    pub opening: Money,
    /// Årets förändring som redan är bokförd (positiv = avsättning).
    pub booked: Money,
    /// Årets förändring som förslaget leder till.
    pub change: Money,
    /// Den största förändringen som är tillåten i år.
    pub max_change: Money,
}

/// Sant för maskiner och inventarier i BAS (1200–1299).
fn is_equipment(asset: &Asset) -> bool {
    (1200..=1299).contains(&asset.details.accounts.asset.value())
}

/// Föreslår årets överavskrivning: `amount` som årets förändring, eller
/// den största tillåtna om inget belopp anges. Förslaget bokför skillnaden
/// mot det som redan är bokfört i år.
pub fn propose_excess(
    store: &mut Store,
    actor: &Actor,
    year: &FiscalYear,
    amount: Option<Money>,
    expense: AccountNumber,
    reserve: AccountNumber,
    provenance: Provenance,
) -> Result<ExcessOutcome> {
    if !expense.is_result_account() || !reserve.is_balance_account() {
        return Err(ClosingError::Invalid(format!(
            "överavskrivningar bokförs på ett resultatkonto mot ett balanskonto, inte {expense} och {reserve}"
        )));
    }
    store.require_decided(year, "bokslut:overavskrivning:", "Överavskrivningarna")?;

    let all = store.assets()?;
    let assets: Vec<Asset> = all.iter().filter(|a| is_equipment(a)).cloned().collect();
    let mut years: Vec<TaxYear> = store
        .fiscal_years()?
        .into_iter()
        .filter(|y| y.end <= year.end)
        .map(|y| (y.start, y.end))
        .collect();
    years.sort();

    let row = |id: i64| -> Result<(Money, Money)> {
        Ok(store
            .trial_balance(id)?
            .into_iter()
            .find(|r| r.account == reserve)
            .map(|r| (r.opening, r.closing))
            .unwrap_or((Money::ZERO, Money::ZERO)))
    };
    // Kredit på reservkontot är negativ i saldobalansen.
    let (opening_ore, closing_ore) = row(year.id)?;
    let opening = Money::from_ore(-opening_ore.ore());
    let booked = Money::from_ore(opening_ore.ore() - closing_ore.ore());
    if let Some(previous) = store
        .fiscal_years()?
        .into_iter()
        .find(|y| y.end.succ_opt() == Some(year.start))
    {
        let (_, previous_closing) = row(previous.id)?;
        if previous_closing != opening_ore {
            return Err(ClosingError::Invalid(format!(
                "{reserve} slutade {} på {} men börjar {} på {}; bokför ingående balans först",
                previous_closing,
                previous.label(),
                opening_ore,
                year.label()
            )));
        }
    }
    if assets.is_empty() && opening.is_zero() && booked.is_zero() {
        return Err(ClosingError::Invalid(
            "inga maskiner eller inventarier i registret och inga överavskrivningar att återföra"
                .into(),
        ));
    }

    let limit = excess_limit(&assets, &years, (year.start, year.end), opening);
    let max_change = Money::from_ore(limit.max_accumulated.ore() - opening.ore());
    let change = amount.unwrap_or(max_change);
    if change.ore() > max_change.ore() {
        return Err(ClosingError::Invalid(format!(
            "{change} är mer än tillåtet i år, {max_change}: det skattemässiga värdet får inte bli lägre än {} ({})",
            limit.floor(),
            limit.rule()
        )));
    }
    if opening.ore() + change.ore() < 0 {
        return Err(ClosingError::Invalid(format!(
            "högst {opening} kan återföras; så mycket finns ackumulerat vid årets ingång"
        )));
    }

    let difference = Money::from_ore(change.ore() - booked.ore());
    let outcome = |proposed| ExcessOutcome {
        proposed,
        limit: limit.clone(),
        opening,
        booked,
        change,
        max_change,
    };
    if difference.is_zero() {
        return Ok(outcome(None));
    }
    let text = if change.is_negative() {
        format!("Återföring av överavskrivningar {}", year.label())
    } else {
        format!("Överavskrivningar {}, {}", year.label(), limit.rule())
    };
    let lines = vec![
        Line::from_signed(expense, difference).with_text(text.clone()),
        Line::from_signed(reserve, -difference).with_text(text.clone()),
    ];
    let id = propose(
        store,
        actor,
        "overavskrivning",
        year.end,
        text,
        lines,
        provenance,
    )?;

    let mut notes = Vec::new();
    let unbooked: Vec<String> = reconcile(store, year)?
        .into_iter()
        .filter(|c| !c.difference().is_zero())
        .map(|c| format!("{} ({} mot registrets {})", c.account, c.ledger, c.register))
        .collect();
    if !unbooked.is_empty() {
        notes.push(format!(
            "Registret och huvudboken skiljer sig på {}. Gränsen räknas från planen, så bokför \
             årets avskrivningar (bok bokslut avskrivningar) innan förslaget godkänns.",
            unbooked.join(", ")
        ));
    }
    let skipped: Vec<String> = all
        .iter()
        .filter(|a| !is_equipment(a) && !a.is_void())
        .map(|a| format!("{} ({})", a.id, a.details.accounts.asset))
        .collect();
    if !skipped.is_empty() {
        notes.push(format!(
            "Inventarie {} ligger utanför 1200–1299 och räknas inte med.",
            skipped.join(", ")
        ));
    }
    if limit.months != 12 {
        notes.push(format!(
            "Räkenskapsåret har {} hela månader; avdraget är jämkat till det (IL 18 kap. 13 §).",
            limit.months
        ));
    }
    if max_change.is_negative() {
        notes.push(format!(
            "Överavskrivningarna är större än tillåtet; minst {} måste återföras.",
            Money::from_ore(-max_change.ore())
        ));
    }
    if !booked.is_zero() {
        notes.push(format!(
            "Redan bokfört i år {booked}; förslaget bokför skillnaden {difference}."
        ));
    }
    notes.push(
        "Föreslå periodiseringsfonden och skatten efter att överavskrivningarna är bokförda."
            .into(),
    );
    Ok(outcome(Some(Proposed { id, notes })))
}
