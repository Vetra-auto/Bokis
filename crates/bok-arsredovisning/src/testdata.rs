//! Påhittade uppgifter för testerna: ett litet aktiebolag under sitt första,
//! förlängda räkenskapsår.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

use chrono::NaiveDate;

use bok_core::{AccountNumber, Money};
use bok_deklaration::catalog::Catalog;
use bok_deklaration::{AccountBalance, AccountMap};
use bok_inventarier::{Asset, AssetAccounts, NewAsset};

use crate::equity::EquityMap;
use crate::figures::YearFigures;
use crate::report::ReportInput;
use crate::text::ReportText;

pub(crate) fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

pub(crate) fn acc(n: i64) -> AccountNumber {
    AccountNumber::new(n).unwrap()
}

/// En dator för 36 000 kr som skrivs av på tre år från maj 2026.
pub(crate) fn laptop(id: i64) -> Asset {
    Asset {
        id,
        details: NewAsset {
            description: "Bärbar dator".into(),
            acquired: d(2026, 5, 12),
            cost: Money::from_ore(3_600_000),
            life_months: 36,
            depreciation_start: d(2026, 5, 1),
            residual: Money::from_ore(0),
            accounts: AssetAccounts {
                asset: acc(1220),
                accumulated: acc(1229),
                expense: acc(7832),
            },
        },
        voucher: Some("A2 (2026)".into()),
        disposal: None,
    }
}

pub(crate) fn bal(n: i64, ore: i64) -> AccountBalance {
    AccountBalance {
        account: acc(n),
        name: format!("konto {n}"),
        balance: Money::from_ore(ore),
        sru: None,
    }
}

/// Utgående saldon: aktiekapital 25 000, försäljning 200 000 med moms,
/// programvara 30 000,49 med moms, datorn och årets avskrivning.
pub(crate) fn balances() -> Vec<AccountBalance> {
    vec![
        bal(1220, 3_600_000),
        bal(1229, -800_000),
        bal(1930, 19_249_939),
        bal(2081, -2_500_000),
        bal(2611, -5_000_000),
        bal(2641, 1_650_012),
        bal(3001, -20_000_000),
        bal(5420, 3_000_049),
        bal(7832, 800_000),
    ]
}

pub(crate) fn year() -> YearFigures {
    YearFigures::compute(
        d(2026, 4, 27),
        d(2026, 12, 31),
        &Catalog::for_year_end(d(2026, 12, 31)).unwrap(),
        &AccountMap::ink2r_bas().unwrap(),
        &EquityMap::bas().unwrap(),
        &balances(),
        &[],
    )
    .unwrap()
}

pub(crate) fn input() -> ReportInput {
    ReportInput {
        company_name: "Exempelbolaget <AB>".into(),
        org_number: "559000-0005".into(),
        years: vec![year()],
        assets: vec![laptop(1)],
        account_names: BTreeMap::from([(
            acc(1220),
            "Inventarier, verktyg och installationer".into(),
        )]),
        text: ReportText::from_json(crate::text::tests::example()).unwrap(),
        first_year: true,
        // Aktiekapitalet vid bildandet.
        equity_entries: vec![crate::equity_changes::EquityEntry {
            lines: vec![(1930, -2_500_000), (2081, 2_500_000)],
        }],
        financial_assets: Vec::new(),
    }
}
