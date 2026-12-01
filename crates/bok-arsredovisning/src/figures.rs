//! Ett räkenskapsårs siffror: resultat- och balansräkningens poster i öre
//! och i hela kronor.
//!
//! Posterna räknas ur INK2R (se `bok_deklaration::ink2r`), som redan har
//! kontokopplingen och tecknen, och eget kapital ur kontona (se
//! [`crate::equity`]). Kronorna fördelas med [`crate::amounts`], så att
//! summorna går jämnt ut, och balansräkningens Årets resultat får samma
//! belopp som resultaträkningens.

use chrono::NaiveDate;

use bok_deklaration::catalog::{Catalog, FormKind, Sign};
use bok_deklaration::ink2r::{self, Ink2R};
use bok_deklaration::{AccountBalance, AccountMap};

use crate::ReportError;
use crate::amounts::{allocate, allocate_with_fixed, round_kr};
use crate::equity::{EquityMap, YEAR_RESULT};
use crate::layout::{ASSETS, INCOME_STATEMENT, LIABILITIES, PostDef};

/// Ett års siffror. Alla listor följer uppställningens ordning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YearFigures {
    /// Räkenskapsårets första dag.
    pub start: NaiveDate,
    /// Räkenskapsårets sista dag (balansdagen).
    pub end: NaiveDate,
    /// Resultaträkningens poster i öre, intäkter positiva och kostnader negativa.
    pub income_ore: Vec<i64>,
    /// Samma i hela kronor.
    pub income_kr: Vec<i64>,
    /// Tillgångarna i öre.
    pub assets_ore: Vec<i64>,
    /// Samma i hela kronor.
    pub assets_kr: Vec<i64>,
    /// Eget kapital per post i öre.
    pub equity_ore: Vec<i64>,
    /// Samma i hela kronor.
    pub equity_kr: Vec<i64>,
    /// Eget kapital per post vid årets början, i hela kronor.
    pub opening_equity_kr: Vec<i64>,
    /// Obeskattade reserver, avsättningar och skulder i öre.
    pub liabilities_ore: Vec<i64>,
    /// Samma i hela kronor.
    pub liabilities_kr: Vec<i64>,
    /// Redovisningsmedel (BAS 199x) i hela kronor; ingår i posten Kassa och
    /// bank men har ett eget begrepp i taxonomin.
    pub client_funds_kr: i64,
    /// Årets resultat i öre ur resultatkontona.
    pub result_ore: i64,
    /// Eget kapital enligt INK2R (2.27 och 2.28) i öre, för kontrollen.
    pub ink2r_equity_ore: i64,
    /// Summan av tillgångarna enligt INK2R i öre.
    pub ink2r_assets_ore: i64,
    /// Summan av eget kapital och skulder enligt INK2R i öre.
    pub ink2r_equity_and_liabilities_ore: i64,
    /// Varningar från INK2R-beräkningen.
    pub warnings: Vec<String>,
}

/// Summan av INK2R-fälten för en post, med fältets tecken för
/// resultaträkningen (minus för kostnader).
fn post_ore(catalog: &Catalog, ink2r: &Ink2R, post: &PostDef) -> i64 {
    ink2r
        .values
        .values()
        .filter_map(|v| {
            let field = catalog.field(FormKind::Ink2R, &v.code)?;
            post.1
                .contains(&field.number.as_str())
                .then(|| match field.sign {
                    Sign::Minus => -v.ore,
                    Sign::Plus | Sign::None => v.ore,
                })
        })
        .sum()
}

impl YearFigures {
    /// Räknar fram årets siffror. `balances` är utgående saldon (för
    /// resultatkontona årets rörelse) och `openings` de ingående saldona
    /// för eget kapital-kontona.
    pub fn compute(
        start: NaiveDate,
        end: NaiveDate,
        catalog: &Catalog,
        map: &AccountMap,
        equity: &EquityMap,
        balances: &[AccountBalance],
        openings: &[AccountBalance],
    ) -> Result<YearFigures, ReportError> {
        let ink2r =
            ink2r::compute(catalog, map, balances).map_err(|e| ReportError::Data(e.to_string()))?;
        let income_ore: Vec<i64> = INCOME_STATEMENT
            .iter()
            .flat_map(|g| g.posts.iter())
            .map(|p| post_ore(catalog, &ink2r, p))
            .collect();
        let assets_ore: Vec<i64> = ASSETS
            .iter()
            .flat_map(|g| g.posts.iter())
            .map(|p| post_ore(catalog, &ink2r, p))
            .collect();
        let liabilities_ore: Vec<i64> = LIABILITIES
            .iter()
            .map(|p| post_ore(catalog, &ink2r, p))
            .collect();
        let equity_ore = equity.amounts(balances, ink2r.unbooked_result_ore)?;
        let opening_equity = equity.amounts(openings, 0)?;

        let income_kr = allocate(&income_ore);
        let result_kr = income_kr.iter().sum::<i64>();
        let assets_kr = allocate(&assets_ore);
        let mut right: Vec<i64> = equity_ore.clone();
        right.extend(&liabilities_ore);
        let right_kr = allocate_with_fixed(&right, YEAR_RESULT, result_kr);
        let (equity_kr, liabilities_kr) = right_kr.split_at(equity_ore.len());
        let client_funds_ore: i64 = balances
            .iter()
            .filter(|b| (1990..=1999).contains(&i64::from(b.account)))
            .map(|b| b.balance.ore())
            .sum();
        let ink2r_equity_ore = ["7301", "7302"]
            .iter()
            .filter_map(|c| ink2r.values.get(*c))
            .map(|v| v.ore)
            .sum();
        Ok(YearFigures {
            start,
            end,
            income_ore,
            income_kr,
            assets_ore,
            assets_kr,
            equity_ore,
            equity_kr: equity_kr.to_vec(),
            opening_equity_kr: opening_equity.iter().map(|o| round_kr(*o)).collect(),
            liabilities_ore,
            liabilities_kr: liabilities_kr.to_vec(),
            client_funds_kr: round_kr(client_funds_ore),
            result_ore: ink2r.result_ore,
            ink2r_equity_ore,
            ink2r_assets_ore: ink2r.assets_ore,
            ink2r_equity_and_liabilities_ore: ink2r.equity_and_liabilities_ore,
            warnings: ink2r.warnings,
        })
    }

    /// Årets resultat i hela kronor (summan av resultaträkningens poster).
    pub fn result_kr(&self) -> i64 {
        self.income_kr.iter().sum()
    }

    /// Summa tillgångar i hela kronor (balansomslutningen).
    pub fn total_assets_kr(&self) -> i64 {
        self.assets_kr.iter().sum()
    }

    /// Summa eget kapital och skulder i hela kronor.
    pub fn total_equity_and_liabilities_kr(&self) -> i64 {
        self.equity_kr.iter().sum::<i64>() + self.liabilities_kr.iter().sum::<i64>()
    }

    /// Summa eget kapital i hela kronor.
    pub fn total_equity_kr(&self) -> i64 {
        self.equity_kr.iter().sum()
    }

    /// Nettoomsättningen i hela kronor.
    pub fn net_sales_kr(&self) -> i64 {
        self.income_kr[0]
    }

    /// Resultat efter finansiella poster i hela kronor: rörelseintäkter,
    /// rörelsekostnader och finansiella poster.
    pub fn result_after_financial_kr(&self) -> i64 {
        let n: usize = INCOME_STATEMENT[..3].iter().map(|g| g.posts.len()).sum();
        self.income_kr[..n].iter().sum()
    }

    /// Soliditet i procent: justerat eget kapital (eget kapital och
    /// egetkapitalandelen av de obeskattade reserverna) av balansomslutningen
    /// (K2 punkt 5.5). Egetkapitalandelen räknas som reserverna minus
    /// bolagsskatt på 20,6 procent (IL 65 kap. 10 §). `None` utan tillgångar.
    pub fn solidity_percent(&self) -> Option<i64> {
        let total = self.total_assets_kr();
        if total == 0 {
            return None;
        }
        let reserves = self.liabilities_kr[0];
        // Tiondels kronor för att räkna utan flyttal: 79,4 % av reserverna.
        let adjusted_tenths = self.total_equity_kr() * 1000 + reserves * 794;
        let percent_x10 = adjusted_tenths * 100 / (total * 100);
        Some((percent_x10 + if percent_x10 >= 0 { 5 } else { -5 }) / 10)
    }
}
