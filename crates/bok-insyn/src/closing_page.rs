//! Bokslutsbilagor, `bilagor.html`: varje balanskonto vid räkenskapsårets
//! slut med saldot enligt bokföringen, vad det har stämts av mot, skillnaden
//! och vem som gjorde avstämningen. Källorna är bankens kontoutdrag,
//! inventarieregistret och avstämningar mot externa saldon (`bok avstam`),
//! till exempel skattekontot.

use std::fmt::Write as _;

use bok_store::bok_core::Money;
use bok_store::{EventRow, FiscalYear};

use crate::account_page::href;
use crate::history_pages::event_href;
use crate::html::{amount, esc, time, Frame, Tab};
use crate::pages::{count, money, who, UP};
use crate::{Insyn, Result};

/// En källa som ett konto har stämts av mot.
struct Source {
    what: String,
    date: String,
    external: Money,
    difference: Money,
    by: String,
    note: Option<String>,
}

fn external_reconciliations<'a>(
    events: &'a [EventRow],
    y: &FiscalYear,
) -> Vec<(&'a EventRow, serde_json::Value)> {
    events
        .iter()
        .filter(|e| e.action == "konto.avstamt")
        .filter_map(|e| {
            let v: serde_json::Value = serde_json::from_str(e.new_values.as_deref()?).ok()?;
            let date = chrono::NaiveDate::parse_from_str(v["datum"].as_str()?, "%Y-%m-%d").ok()?;
            y.contains(date).then_some((e, v))
        })
        .collect()
}

pub(crate) fn closing_attachments(i: &Insyn, y: &FiscalYear) -> Result<String> {
    let tb = i.store.trial_balance(y.id)?;
    let events = i.events()?;
    let bank = i.store.bank_rows(false)?;
    let register = bok_bokslut::depreciation::reconcile(i.store, y)
        .map_err(|e| crate::InsynError::Other(e.to_string()))?;
    let external = external_reconciliations(events, y);
    let periods = i.store.periods(y.id)?;

    let mut b = String::new();
    writeln!(b, "<h1>Bokslutsbilagor {}</h1>", esc(&y.label()))?;
    writeln!(
        b,
        "<p class=\"ingress\">Varje balanskonto per {} med saldot enligt bokföringen och vad det har \
         stämts av mot: bankens kontoutdrag, inventarieregistret eller ett externt saldo som någon \
         har stämt av med <code>bok avstam</code>. Saldot leder till kontots sida.</p>",
        y.end
    )?;

    // Vem som stängde årets sista period.
    if let Some(last) = periods.last() {
        let object = format!("period:{}", last.id);
        let closed = events.iter().rev().find(|e| {
            e.object.as_deref() == Some(object.as_str())
                && matches!(e.action.as_str(), "period.stangd" | "period.last")
        });
        match closed {
            Some(e) => {
                writeln!(
                b,
                "<p>Årets sista period, {}, är {} av {} {}{}. <a href=\"{UP}{}\">Händelsen</a></p>",
                esc(&last.label()),
                if e.action == "period.last" { "låst" } else { "stängd" },
                who(e),
                time(&e.time),
                if e.signed {
                    " <span class=\"signerad\">signerad</span>"
                } else {
                    ""
                },
                event_href(e)
            )?
            }
            None => writeln!(
                b,
                "<p class=\"notis\">Årets sista period, {}, är {} och inte stängd.</p>",
                esc(&last.label()),
                esc(&last.status.to_string())
            )?,
        }
    }

    // Källorna per konto.
    let accounts: Vec<_> = tb
        .iter()
        .filter(|r| r.account.value() < 3000)
        .filter(|r| !(r.closing.is_zero() && r.debit.is_zero() && r.credit.is_zero()))
        .collect();
    let mut sources: Vec<Vec<Source>> = Vec::new();
    for r in &accounts {
        let n = r.account;
        let mut s = Vec::new();
        // Bankens saldo enligt den senaste raden med saldo till och med årets slut.
        let rows: Vec<_> = bank
            .iter()
            .filter(|row| row.account == n && row.booking_date <= y.end)
            .collect();
        if let Some(last) = rows.iter().rev().find(|row| row.balance.is_some()) {
            let saldo = last.balance.unwrap_or(Money::ZERO);
            let open = rows
                .iter()
                .filter(|row| y.contains(row.booking_date) && row.reconciliation.is_none())
                .count();
            s.push(Source {
                what: format!(
                    "Kontoutdrag {}, saldo efter sista raden",
                    esc(&last.bank_account)
                ),
                date: last.booking_date.to_string(),
                external: saldo,
                difference: money(r.closing.ore() - saldo.ore()),
                by: format!("inläst {}", time(&last.imported_at)),
                note: (open > 0).then(|| {
                    format!(
                        "{} under året är inte avstämda",
                        count(open, "bankrad", "bankrader")
                    )
                }),
            });
        }
        // Inventarieregistret enligt plan.
        if let Some(c) = register.iter().find(|c| c.account == n) {
            s.push(Source {
                what: "Inventarieregistret, enligt plan".into(),
                date: y.end.to_string(),
                external: c.register,
                difference: c.difference(),
                by: "räknat ur registret".into(),
                note: None,
            });
        }
        // Avstämningar mot externa saldon under året, den senaste per datum.
        for (e, v) in external
            .iter()
            .filter(|(_, v)| v["konto"].as_i64() == Some(i64::from(n)))
        {
            s.push(Source {
                what: "Externt saldo".into(),
                date: v["datum"].as_str().unwrap_or("").to_string(),
                external: money(v["externt_ore"].as_i64().unwrap_or(0)),
                difference: money(v["skillnad_ore"].as_i64().unwrap_or(0)),
                by: format!(
                    "{} {}{} <a href=\"{UP}{}\">händelse {}</a>",
                    who(e),
                    time(&e.time),
                    if e.signed {
                        " <span class=\"signerad\">signerad</span>"
                    } else {
                        ""
                    },
                    event_href(e),
                    e.seq
                ),
                note: v["notering"].as_str().map(str::to_string),
            });
        }
        sources.push(s);
    }

    // Sammanställningen.
    b.push_str(
        "<h2>Sammanställning</h2>\n<div class=\"rull\"><table class=\"bok\">\n<thead><tr><th scope=\"col\">Konto</th>\
         <th scope=\"col\">Benämning</th><th scope=\"col\" class=\"num\">Saldo</th><th scope=\"col\">Avstämt mot</th>\
         <th scope=\"col\" class=\"num\">Skillnad</th></tr></thead>\n<tbody>\n",
    );
    let (mut unreconciled, mut differing) = (0, 0);
    for (r, s) in accounts.iter().zip(&sources) {
        let n = r.account.value();
        let against = if s.is_empty() {
            unreconciled += 1;
            "<span class=\"tyst\">Inte avstämt</span>".to_string()
        } else {
            s.iter()
                .map(|x| x.what.split(',').next().unwrap_or("").to_string())
                .collect::<Vec<_>>()
                .join("; ")
        };
        // Skillnaden mot den senaste källan som gäller årets slut, annars den senaste.
        let diff = s
            .iter()
            .rev()
            .find(|x| x.date == y.end.to_string())
            .or(s.last())
            .map(|x| x.difference);
        let diff_cell = match diff {
            Some(d) if d.is_zero() => amount(d),
            Some(d) => {
                differing += 1;
                format!("<span class=\"avvikelse\">{}</span>", amount(d))
            }
            None => String::new(),
        };
        writeln!(
            b,
            "<tr><td class=\"konto\"><a href=\"#b{n}\">{n}</a></td><td>{}</td><td class=\"num\"><a href=\"{}\">{}</a></td>\
             <td>{against}</td><td class=\"num\">{diff_cell}</td></tr>",
            esc(&r.name),
            href(n),
            amount(r.closing)
        )?;
    }
    b.push_str("</tbody></table></div>\n");
    writeln!(
        b,
        "<p>{} har ingen avstämning och {} har en skillnad mot sin källa.</p>",
        capital_count(unreconciled),
        count(differing, "konto", "konton")
    )?;

    // En bilaga per konto.
    for (r, s) in accounts.iter().zip(&sources) {
        let n = r.account.value();
        writeln!(
            b,
            "<section class=\"kontoblad\" id=\"b{n}\">\n<h2>{n} {}</h2>\n<dl class=\"fakta\">\
             <dt>Saldo enligt bokföringen {}</dt><dd><a href=\"{}\">{}</a></dd>\
             <dt>Ingående balans {}</dt><dd>{}</dd></dl>",
            esc(&r.name),
            y.end,
            href(n),
            amount(r.closing),
            y.start,
            amount(r.opening)
        )?;
        if s.is_empty() {
            b.push_str(
                "<p class=\"tyst\">Kontot är inte avstämt mot någon källa utanför bokföringen. \
                 Stäm av det med <code>bok avstam</code> och spara underlaget, till exempel ett \
                 kontoutdrag eller en specifikation.</p>\n</section>\n",
            );
            continue;
        }
        b.push_str(
            "<div class=\"rull\"><table class=\"bok\">\n<thead><tr><th scope=\"col\">Källa</th><th scope=\"col\">Datum</th>\
             <th scope=\"col\" class=\"num\">Saldo enligt källan</th><th scope=\"col\" class=\"num\">Skillnad</th>\
             <th scope=\"col\">Av</th></tr></thead>\n<tbody>\n",
        );
        for x in s {
            let diff = if x.difference.is_zero() {
                amount(x.difference)
            } else {
                format!("<span class=\"avvikelse\">{}</span>", amount(x.difference))
            };
            let note = x
                .note
                .as_deref()
                .map(|t| format!("<br><span class=\"tyst\">{}</span>", esc(t)))
                .unwrap_or_default();
            writeln!(
                b,
                "<tr><td>{}{note}</td><td class=\"dag\">{}</td><td class=\"num\">{}</td><td class=\"num\">{diff}</td><td>{}</td></tr>",
                x.what,
                esc(&x.date),
                amount(x.external),
                x.by
            )?;
        }
        b.push_str("</tbody></table></div>\n</section>\n");
    }
    b.push_str(
        "<p class=\"notis\">Skillnaden är saldot enligt bokföringen vid årets slut minus saldot enligt \
         källan, med debet positivt. En avstämning mot ett externt saldo gäller den dag den avser; \
         bankens saldo är saldot efter den sista inlästa raden till och med årets slut.</p>\n",
    );
    Ok(i.page(
        &Frame::year(
            format!("Bokslutsbilagor {}", y.label()),
            Tab::Closing,
            y,
            "bilagor.html",
        ),
        &b,
    ))
}

fn capital_count(n: usize) -> String {
    crate::pages::capital(&count(n, "konto", "konton"))
}
