//! Årsredovisningens indata ur lagret: räkenskapsåret och upp till tre
//! föregående år, ingående eget kapital, årets verifikationer mot eget
//! kapital, inventarieregistret, kontonamnen och styrelsens texter.
//!
//! Räkningen och uppställningen finns i `bok-arsredovisning`; här hämtas
//! bara det som behövs ur bokföringen.

use std::collections::BTreeMap;

use bok_arsredovisning::{
    AnnualReport, EquityEntry, EquityMap, ReportInput, ReportText, YearFigures,
};
use bok_deklaration::catalog::Catalog;
use bok_deklaration::{AccountBalance, AccountMap};
use bok_store::bok_core::Series;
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
/// balanser (serie I), med alla sina rader: kredit positivt.
fn equity_entries(store: &Store, year: &FiscalYear) -> Result<Vec<EquityEntry>> {
    Ok(store
        .journal(year.id)?
        .into_iter()
        .filter(|v| v.reference.series != Series::I)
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
    })
}

/// Årsredovisningen för räkenskapsåret med de inlagda texterna.
pub fn annual_report(store: &Store, year: &FiscalYear) -> Result<AnnualReport> {
    let text = text(store, year)?;
    Ok(AnnualReport::build(report_input(store, year, text)?))
}
