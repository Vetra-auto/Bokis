//! Det regelverket behöver veta om bokföringen. Den läses bara.

use std::collections::BTreeSet;

use bok_store::Store;
use chrono::NaiveDate;

use crate::Result;

/// Rutor för försäljning, som ett mått på beskattningsunderlaget.
const SALES_BOXES: [&str; 11] = [
    "05", "06", "07", "08", "35", "36", "38", "39", "40", "41", "42",
];

pub trait BookFacts {
    fn org_number(&self) -> Result<String>;
    /// Räkenskapsåren som första och sista dag, äldst först.
    fn years(&self) -> Result<Vec<(NaiveDate, NaiveDate)>>;
    /// Momsrutorna som har belopp i perioden.
    fn vat_boxes(&self, from: NaiveDate, to: NaiveDate) -> Result<BTreeSet<String>>;
    /// Försäljningen i perioden, i öre.
    fn sales(&self, from: NaiveDate, to: NaiveDate) -> Result<i64>;
    /// Perioderna vars momsdeklaration är registrerad som lämnad.
    fn declared_vat(&self) -> Result<Vec<(NaiveDate, NaiveDate)>>;
}

impl BookFacts for Store {
    fn org_number(&self) -> Result<String> {
        Ok(self.company()?.org_number)
    }

    fn years(&self) -> Result<Vec<(NaiveDate, NaiveDate)>> {
        Ok(self
            .fiscal_years()?
            .into_iter()
            .map(|y| (y.start, y.end))
            .collect())
    }

    fn vat_boxes(&self, from: NaiveDate, to: NaiveDate) -> Result<BTreeSet<String>> {
        // Det exakta beloppet: ett köp på 60 öre blir 0 i deklarationens
        // hela kronor men är fortfarande ett köp.
        Ok(self
            .vat_report(from, to)?
            .boxes
            .into_iter()
            .filter(|b| !b.exact.is_zero())
            .map(|b| b.code)
            .collect())
    }

    fn sales(&self, from: NaiveDate, to: NaiveDate) -> Result<i64> {
        Ok(self
            .vat_report(from, to)?
            .boxes
            .iter()
            .filter(|b| SALES_BOXES.contains(&b.code.as_str()))
            .map(|b| b.exact.ore())
            .sum())
    }

    fn declared_vat(&self) -> Result<Vec<(NaiveDate, NaiveDate)>> {
        Ok(self
            .vat_declarations()?
            .into_iter()
            .map(|d| (d.from, d.to))
            .collect())
    }
}
