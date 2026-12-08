//! Resultat- och balansräkning per konto och månad, `rapporter.html`, med
//! hela året och föregående år bredvid. Varje belopp leder till kontots
//! sida och månad.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use bok_store::FiscalYear;

use crate::html::{esc, Frame, Tab};
use crate::pages::{
    closing, unbooked_result, Balances, CellLink, Statement, ASSETS, EQUITY_AND_LIABILITIES,
    INCOME_STATEMENT,
};
use crate::{year_dir, Insyn, Result};

pub(crate) fn monthly(i: &Insyn, y: &FiscalYear) -> Result<String> {
    let periods = i.store.periods(y.id)?;
    let ledger = i.store.ledger(y.id, None)?;
    let tb = i.store.trial_balance(y.id)?;
    let names = i.account_names(y.end)?;
    let pages: BTreeSet<u16> = tb.iter().map(|r| r.account.value()).collect();
    let previous = i.previous_year(y).copied();
    let prev = match previous {
        Some(p) => Some((p, closing(&i.store.trial_balance(p.id)?))),
        None => None,
    };

    // Rörelsen per konto och period, och saldot vid varje periods slut.
    let mut movement: Vec<Balances> = vec![BTreeMap::new(); periods.len()];
    let mut balance: Vec<Balances> = vec![BTreeMap::new(); periods.len()];
    for a in &ledger {
        let n = a.account.value();
        let mut running = a.opening.ore();
        for (k, p) in periods.iter().enumerate() {
            let m: i64 = a
                .entries
                .iter()
                .filter(|e| p.contains(e.date))
                .map(|e| e.debit.ore() - e.credit.ore())
                .sum();
            running += m;
            if m != 0 {
                movement[k].insert(n, m);
            }
            if running != 0 {
                balance[k].insert(n, running);
            }
        }
    }
    let year_total = closing(&tb);
    let opening_balances: Balances = tb
        .iter()
        .map(|r| (r.account.value(), r.opening.ore()))
        .collect();
    let year_movement: Balances = year_total
        .iter()
        .map(|(k, v)| (*k, v - opening_balances.get(k).copied().unwrap_or(0)))
        .filter(|(_, v)| *v != 0)
        .collect();

    let mut b = String::new();
    writeln!(b, "<h1>Rapporter per månad {}</h1>", esc(&y.label()))?;
    b.push_str(
        "<p class=\"ingress\">Resultaträkningen per månad och balansräkningen vid varje månads slut, \
         konto för konto, med hela året och föregående år bredvid. Ett belopp leder till kontots \
         sida och månadens poster.</p>\n",
    );
    if ledger.is_empty() {
        b.push_str("<p class=\"notis\">Inga poster är bokförda för året.</p>\n");
    } else {
        // Resultaträkningen: årets rörelse per månad.
        let mut columns: Vec<(String, Balances)> = periods
            .iter()
            .zip(&movement)
            .map(|(p, m)| (p.label(), m.clone()))
            .collect();
        let mut links: Vec<CellLink> = periods
            .iter()
            .map(|p| CellLink::ThisYear(Some(p.label())))
            .collect();
        columns.push((format!("Året {}", y.label()), year_movement));
        links.push(CellLink::ThisYear(None));
        if let Some((p, c)) = &prev {
            columns.push((p.label(), c.clone()));
            links.push(CellLink::Year(year_dir(p)));
        }
        b.push_str("<h2>Resultaträkning per månad</h2>\n");
        Statement {
            names: &names,
            unbooked: vec![0; columns.len()],
            columns,
            sign: -1,
            links,
            pages: &pages,
        }
        .render(
            &mut b,
            INCOME_STATEMENT,
            "Belopp i kronor. Intäkter är positiva och kostnader negativa.",
        )?;

        // Balansräkningen vid varje månads slut.
        let mut columns: Vec<(String, Balances)> = periods
            .iter()
            .zip(&balance)
            .map(|(p, m)| (p.end.to_string(), m.clone()))
            .collect();
        let mut links: Vec<CellLink> = periods
            .iter()
            .map(|p| CellLink::ThisYear(Some(p.label())))
            .collect();
        if let Some((p, c)) = &prev {
            columns.push((p.end.to_string(), c.clone()));
            links.push(CellLink::Year(year_dir(p)));
        }
        let unbooked: Vec<i64> = columns.iter().map(|(_, c)| unbooked_result(c)).collect();
        b.push_str("<h2>Balansräkning vid månadens slut</h2>\n");
        Statement {
            names: &names,
            unbooked: vec![0; columns.len()],
            columns: columns.clone(),
            sign: 1,
            links: links.clone(),
            pages: &pages,
        }
        .render(&mut b, ASSETS, "Tillgångar")?;
        Statement {
            names: &names,
            unbooked,
            columns,
            sign: -1,
            links,
            pages: &pages,
        }
        .render(&mut b, EQUITY_AND_LIABILITIES, "Eget kapital och skulder")?;
        b.push_str(
            "<p class=\"notis\">Årets resultat som inte är bokfört mot eget kapital visas under eget \
             kapital vid varje månads slut, så att balansräkningen går jämnt ut under året.</p>\n",
        );
    }
    Ok(i.page(
        &Frame::year(
            format!("Rapporter per månad {}", y.label()),
            Tab::Monthly,
            y,
            "rapporter.html",
        ),
        &b,
    ))
}
