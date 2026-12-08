//! En sida per konto och räkenskapsår, `konto-<nummer>.html`: saldot vid
//! årets början och slut, rörelsen per månad och källraderna för varje
//! månad. Rapporterna länkar hit, med månaden som `#m<åååå-mm>`.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use bok_store::bok_core::AccountNumber;
use bok_store::FiscalYear;

use crate::html::{amount, amount_or_blank, esc, Frame, Tab};
use crate::pages::{count, money, UP};
use crate::{year_dir, Insyn, Result};

/// Adressen till kontots sida i ett år, från en sida i samma årskatalog.
pub(crate) fn href(account: u16) -> String {
    format!("konto-{account}.html")
}

/// Adressen till kontots sida i ett annat år, från en sida i en årskatalog.
pub(crate) fn href_in(year: &FiscalYear, account: u16) -> String {
    format!("{UP}{}/konto-{account}.html", year_dir(year))
}

/// Konton som har en sida för året: de som har ett saldo eller en post.
pub(crate) fn accounts_with_pages(i: &Insyn, y: &FiscalYear) -> Result<BTreeSet<u16>> {
    Ok(i.store
        .trial_balance(y.id)?
        .iter()
        .map(|r| r.account.value())
        .collect())
}

pub(crate) fn account(i: &Insyn, y: &FiscalYear, number: u16) -> Result<Option<String>> {
    let Ok(account) = AccountNumber::new(i64::from(number)) else {
        return Ok(None);
    };
    // Kontot har varken saldo eller poster i året: ingen sida.
    let Some(ledger) = i.store.ledger(y.id, Some(account))?.into_iter().next() else {
        return Ok(None);
    };
    let periods = i.store.periods(y.id)?;
    let previous = i.previous_year(y).copied();
    let prev_closing = match previous {
        Some(p) => i
            .store
            .trial_balance(p.id)?
            .into_iter()
            .find(|r| r.account == account)
            .map(|r| r.closing),
        None => None,
    };

    let debit: i64 = ledger.entries.iter().map(|e| e.debit.ore()).sum();
    let credit: i64 = ledger.entries.iter().map(|e| e.credit.ore()).sum();
    let mut b = String::new();
    writeln!(
        b,
        "<h1>{} {} <span class=\"tyst\">{}</span></h1>",
        number,
        esc(&ledger.name),
        esc(&y.label())
    )?;
    writeln!(
        b,
        "<p class=\"ingress\">Kontots saldo och {} under räkenskapsåret {} – {}, per månad. \
         Debet är positivt. Varje månad visar sina poster under rubriken, och verifikationsnumret \
         leder till underlag och signatur.</p>",
        count(ledger.entries.len(), "post", "poster"),
        y.start,
        y.end
    )?;
    b.push_str("<dl class=\"fakta\">\n");
    if let (Some(p), Some(c)) = (previous, prev_closing) {
        writeln!(
            b,
            "<dt>Utgående balans {}</dt><dd><a href=\"{}\">{}</a></dd>",
            esc(&p.label()),
            href_in(&p, number),
            amount(c)
        )?;
    }
    writeln!(
        b,
        "<dt>Ingående balans {}</dt><dd>{}</dd>\n<dt>Debet under året</dt><dd>{}</dd>\n\
         <dt>Kredit under året</dt><dd>{}</dd>\n<dt>Utgående balans {}</dt><dd><strong>{}</strong></dd>",
        y.start,
        amount(ledger.opening),
        amount(money(debit)),
        amount(money(credit)),
        y.end,
        amount(ledger.closing)
    )?;
    if let (Some(_), Some(c)) = (previous, prev_closing) {
        if account.value() < 3000 && c != ledger.opening {
            b.push_str(
                "<dt>Kontinuitet</dt><dd><span class=\"avvikelse\">Ingående balans skiljer sig från \
                 föregående års utgående balans</span></dd>\n",
            );
        }
    }
    b.push_str("</dl>\n");

    // Rörelsen per månad.
    b.push_str(
        "<h2>Per månad</h2>\n<div class=\"rull\"><table class=\"bok\">\n<thead><tr><th scope=\"col\">Månad</th>\
         <th scope=\"col\" class=\"num\">Ingående</th><th scope=\"col\" class=\"num\">Debet</th>\
         <th scope=\"col\" class=\"num\">Kredit</th><th scope=\"col\" class=\"num\">Utgående</th></tr></thead>\n<tbody>\n",
    );
    let mut running = ledger.opening.ore();
    let mut months = Vec::new();
    for p in &periods {
        let entries: Vec<_> = ledger
            .entries
            .iter()
            .filter(|e| p.contains(e.date))
            .collect();
        let d: i64 = entries.iter().map(|e| e.debit.ore()).sum();
        let c: i64 = entries.iter().map(|e| e.credit.ore()).sum();
        let start = running;
        running += d - c;
        let label = p.label();
        writeln!(
            b,
            "<tr><td><a href=\"#m{label}\">{label}</a></td><td class=\"num\">{}</td><td class=\"num\">{}</td>\
             <td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            amount(money(start)),
            amount_or_blank(money(d)),
            amount_or_blank(money(c)),
            amount(money(running))
        )?;
        months.push((p, entries, start, d, c, running));
    }
    writeln!(
        b,
        "<tr class=\"summa\"><td>Året</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td>\
         <td class=\"num\">{}</td></tr>\n</tbody></table></div>",
        amount(ledger.opening),
        amount(money(debit)),
        amount(money(credit)),
        amount(ledger.closing)
    )?;
    // Poster utanför årets perioder ska inte finnas; syns de ändå räknas de
    // med i året men inte i någon månad.
    if running != ledger.closing.ore() {
        b.push_str(
            "<p class=\"notis varning\">Månaderna går inte ihop med årets utgående balans: någon post \
             ligger utanför årets perioder.</p>\n",
        );
    }

    // Källraderna per månad.
    for (p, entries, start, d, c, end) in months {
        let label = p.label();
        writeln!(
            b,
            "<section class=\"kontoblad\" id=\"m{label}\">\n<h2>{label}</h2>\n\
             <p>Ingående {}; debet {}; kredit {}; utgående <strong>{}</strong>. <span class=\"tyst\">Perioden är {}.</span></p>",
            amount(money(start)),
            amount(money(d)),
            amount(money(c)),
            amount(money(end)),
            esc(&p.status.to_string())
        )?;
        if entries.is_empty() {
            b.push_str("<p class=\"tyst\">Inga poster.</p>\n</section>\n");
            continue;
        }
        writeln!(
            b,
            "<details><summary>{}</summary>",
            count(entries.len(), "post", "poster")
        )?;
        b.push_str(
            "<div class=\"rull\"><table class=\"bok\">\n<thead><tr><th scope=\"col\">Datum</th><th scope=\"col\">Ver</th>\
             <th scope=\"col\">Text</th><th scope=\"col\" class=\"num\">Debet</th><th scope=\"col\" class=\"num\">Kredit</th>\
             <th scope=\"col\" class=\"num\">Saldo</th></tr></thead>\n<tbody>\n",
        );
        for e in entries {
            let corrected = if e.corrected_by.is_empty() {
                String::new()
            } else {
                format!(
                    "<br><span class=\"rattad\">Rättad genom {}</span>",
                    i.correction_links(UP, &e.corrected_by, y.id)
                )
            };
            writeln!(
                b,
                "<tr><td class=\"dag\">{}</td><td><a href=\"v-{r}.html\">{r}</a></td><td>{}{corrected}</td>\
                 <td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                e.date,
                esc(&e.text),
                amount_or_blank(e.debit),
                amount_or_blank(e.credit),
                amount(e.balance),
                r = e.reference
            )?;
        }
        b.push_str("</tbody></table></div>\n</details>\n</section>\n");
    }

    Ok(Some(i.page(
        &Frame::in_year(format!("Konto {number} {}", y.label()), Tab::Ledger, y),
        &b,
    )))
}
