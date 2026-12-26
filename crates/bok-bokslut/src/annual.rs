//! Årsredovisningens indata ur lagret: räkenskapsåret och upp till tre
//! föregående år, ingående eget kapital, årets verifikationer mot eget
//! kapital, inventarieregistret, kontonamnen och styrelsens texter.
//!
//! Räkningen och uppställningen finns i `bok-arsredovisning`; här hämtas
//! bara det som behövs ur bokföringen.

use std::collections::BTreeMap;

use bok_arsredovisning::notes::FinancialMovement;
use bok_arsredovisning::{
    AnnualReport, EquityEntry, EquityMap, ReportInput, ReportText, YearFigures,
};
use bok_core::{Money, PeriodStatus};
use bok_deklaration::catalog::Catalog;
use bok_deklaration::{AccountBalance, AccountMap};
use bok_store::{FiscalYear, Store};

use crate::{ClosingError, Result};

/// Ett års siffror ur saldobalansen.
fn figures(store: &Store, year: &FiscalYear) -> Result<YearFigures> {
    let rows = store.trial_balance(year.id)?;
    let balances: Vec<AccountBalance> =
        crate::input::declaration_input(store, year, vec![])?.balances;
    let openings: Vec<AccountBalance> = rows
        .iter()
        .filter(|r| !r.opening.is_zero())
        .map(|r| AccountBalance {
            account: r.account,
            name: r.name.clone(),
            balance: r.opening,
            sru: None,
        })
        .collect();
    let catalog = Catalog::for_year_end(year.end)?;
    YearFigures::compute(
        year.start,
        year.end,
        &catalog,
        &AccountMap::ink2r_bas()?,
        &EquityMap::bas().map_err(|e| ClosingError::Invalid(e.to_string()))?,
        &balances,
        &openings,
    )
    .map_err(|e| ClosingError::Invalid(e.to_string()))
}

/// Styrelsens texter för räkenskapsåret ur historiken.
pub fn text(store: &Store, year: &FiscalYear) -> Result<ReportText> {
    let stored = store.annual_report_text(year.id)?.ok_or_else(|| {
        ClosingError::Invalid(format!(
            "årsredovisningens texter för {} saknas; lägg in dem med `bok arsredovisning text <fil> --year {}`",
            year.label(),
            year.label()
        ))
    })?;
    ReportText::from_json(&stored.text.to_string())
        .map_err(|e| ClosingError::Invalid(e.to_string()))
}

/// Årets verifikationer som rör eget kapital (2080–2099), utom ingående
/// balanser (serie I och rättelser av den), med alla sina rader: kredit positivt.
fn equity_entries(store: &Store, year: &FiscalYear) -> Result<Vec<EquityEntry>> {
    Ok(store
        .journal(year.id)?
        .into_iter()
        .filter(|v| !v.opening)
        .filter(|v| {
            v.lines
                .iter()
                .any(|l| (2080..=2099).contains(&i64::from(l.account)))
        })
        .map(|v| EquityEntry {
            lines: v
                .lines
                .iter()
                .map(|l| (i64::from(l.account), l.credit.ore() - l.debit.ore()))
                .collect(),
        })
        .collect())
}

/// Indata för räkenskapsårets årsredovisning.
pub fn report_input(store: &Store, year: &FiscalYear, text: ReportText) -> Result<ReportInput> {
    let company = store.company()?;
    let mut earlier: Vec<FiscalYear> = store
        .fiscal_years()?
        .into_iter()
        .filter(|y| y.end < year.start)
        .collect();
    earlier.sort_by_key(|y| std::cmp::Reverse(y.end));
    let mut years = vec![figures(store, year)?];
    for y in earlier.iter().take(3) {
        years.push(figures(store, y)?);
    }
    // Det första året: inget tidigare år i bokföringen och ingen ingående balans.
    let first_year = earlier.is_empty()
        && store
            .trial_balance(year.id)?
            .iter()
            .all(|r| r.opening.is_zero());
    let financial_assets = store
        .trial_balance(year.id)?
        .into_iter()
        .filter(|r| (1300..=1399).contains(&r.account.value()))
        .map(|r| FinancialMovement {
            account: r.account,
            name: r.name,
            opening_ore: r.opening.ore(),
            debit_ore: r.debit.ore(),
            credit_ore: r.credit.ore(),
        })
        .collect();
    let account_names: BTreeMap<_, _> = store
        .chart(year.end)?
        .into_iter()
        .map(|a| (a.number, a.name))
        .collect();
    Ok(ReportInput {
        company_name: company.name,
        org_number: company.org_number,
        years,
        assets: store.assets()?,
        account_names,
        text,
        first_year,
        equity_entries: equity_entries(store, year)?,
        financial_assets,
    })
}

/// Årsredovisningen för räkenskapsåret med de inlagda texterna.
pub fn annual_report(store: &Store, year: &FiscalYear) -> Result<AnnualReport> {
    let text = text(store, year)?;
    let mut report = AnnualReport::build(report_input(store, year, text)?);
    report.readiness = readiness(store, year)?;
    Ok(report)
}

/// Vad som återstår i bokföringen innan årsredovisningen skrivs under: året
/// har slutat, alla perioder är stängda, inga förslag väntar och skatten är
/// bokförd när det finns ett överskott. Ett utkast kan skrivas ändå, så det
/// här är upplysningar och inte fel.
pub fn readiness(store: &Store, year: &FiscalYear) -> Result<Vec<String>> {
    let mut out = Vec::new();
    if store.today() <= year.end {
        out.push(format!(
            "Räkenskapsåret slutar {}. Årsredovisningen upprättas och skrivs under efter årets slut.",
            year.end
        ));
    }
    let open: Vec<String> = store
        .periods(year.id)?
        .into_iter()
        .filter(|p| !matches!(p.status, PeriodStatus::Closed | PeriodStatus::Locked))
        .map(|p| p.label())
        .collect();
    if !open.is_empty() {
        out.push(format!(
            "Perioderna {} är inte stängda. Stäng året innan årsredovisningen skrivs under.",
            open.join(", ")
        ));
    }
    let pending = store.undecided_proposals(year.original_start, year.end, "")?;
    if !pending.is_empty() {
        out.push(format!(
            "{} i året väntar på beslut: {}.",
            if pending.len() == 1 {
                "Ett förslag"
            } else {
                "Förslag"
            },
            pending
                .iter()
                .map(|(id, text)| format!("{id} ({text})"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let balances = store.trial_balance(year.id)?;
    let sum = |from: u16, to: u16| -> i64 {
        balances
            .iter()
            .filter(|r| (from..=to).contains(&r.account.value()))
            .map(|r| r.closing.ore())
            .sum()
    };
    let before_tax = -sum(3000, 8899);
    if before_tax > 0 && sum(8910, 8949) == 0 {
        out.push(format!(
            "Resultatet före skatt är {} men ingen skatt är bokförd på 8910–8949. Föreslå den med \
             `bok bokslut skatt`, om den inte är noll efter till exempel ett underskott från \
             förra året.",
            Money::from_ore(before_tax)
        ));
    }
    Ok(out)
}
