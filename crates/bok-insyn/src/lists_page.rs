//! Verifikationslistor: årets verifikationer per serie och per månad, de
//! som saknar underlag och rättelserna. Grundboken visar allt i
//! registreringsordning; listorna är till för att granska ett urval.

use std::fmt::Write as _;

use bok_store::bok_core::Series;
use bok_store::{FiscalYear, VoucherView};

use crate::html::{amount, esc, Frame, Tab};
use crate::pages::{capital, count, money, UP};
use crate::{Insyn, Result};

const SERIES: [Series; 4] = [Series::A, Series::B, Series::I, Series::R];

/// Verifikationens omslutning: summan av debet.
fn total(v: &VoucherView) -> i64 {
    v.lines.iter().map(|l| l.debit.ore()).sum()
}

fn table_head(b: &mut String, extra: &str) {
    let _ = write!(
        b,
        "<div class=\"rull\"><table class=\"bok\">\n<thead><tr><th scope=\"col\">Ver</th>\
         <th scope=\"col\">Datum</th><th scope=\"col\">Text</th>{extra}\
         <th scope=\"col\" class=\"num\">Belopp</th></tr></thead>\n<tbody>\n"
    );
}

fn row(b: &mut String, v: &VoucherView, extra: &str) {
    let _ = writeln!(
        b,
        "<tr><td><a href=\"v-{r}.html\">{r}</a></td><td class=\"dag\">{}</td><td>{}</td>{extra}\
         <td class=\"num\">{}</td></tr>",
        v.date,
        esc(&v.description),
        amount(money(total(v))),
        r = v.reference
    );
}

fn table_end(b: &mut String, n: usize, sum: i64, columns: usize) {
    let _ = writeln!(
        b,
        "<tr class=\"summa\"><td colspan=\"{columns}\">{}</td><td class=\"num\">{}</td></tr>\n</tbody></table></div>",
        capital(&count(n, "verifikation", "verifikationer")),
        amount(money(sum))
    );
}

pub(crate) fn lists(i: &Insyn, y: &FiscalYear) -> Result<String> {
    let journal = i.store.journal(y.id)?;
    let periods = i.store.periods(y.id)?;
    let mut b = String::new();
    writeln!(b, "<h1>Verifikationslistor {}</h1>", esc(&y.label()))?;
    writeln!(
        b,
        "<p class=\"ingress\">Årets {} sorterade för granskning: per serie, per månad, de som saknar \
         underlag och rättelserna. Beloppet är verifikationens omslutning, summan av debet.</p>",
        count(journal.len(), "verifikation", "verifikationer")
    )?;
    b.push_str(
        "<nav class=\"utskrift-dold\" aria-label=\"Listorna\"><ul class=\"konton\">\
         <li><a href=\"#serier\">Per serie</a></li><li><a href=\"#manader\">Per månad</a></li>\
         <li><a href=\"#utan-underlag\">Utan underlag</a></li><li><a href=\"#rattelser\">Rättelser</a></li>\
         </ul></nav>\n",
    );

    // Per serie: en översikt och sedan listorna.
    b.push_str("<h2 id=\"serier\">Per serie</h2>\n");
    b.push_str(
        "<div class=\"rull\"><table class=\"bok\">\n<thead><tr><th scope=\"col\">Serie</th>\
         <th scope=\"col\">Används för</th><th scope=\"col\" class=\"num\">Antal</th>\
         <th scope=\"col\">Nummer</th><th scope=\"col\" class=\"num\">Omslutning</th></tr></thead>\n<tbody>\n",
    );
    for s in SERIES {
        let vs: Vec<&VoucherView> = journal.iter().filter(|v| v.reference.series == s).collect();
        let numbers = match (
            vs.iter().map(|v| v.reference.number).min(),
            vs.iter().map(|v| v.reference.number).max(),
        ) {
            (Some(lo), Some(hi)) if lo == hi => format!("{s}{lo}"),
            (Some(lo), Some(hi)) => format!("{s}{lo}–{s}{hi}"),
            _ => String::new(),
        };
        // En obruten serie har lika många verifikationer som nummer.
        let gap = match (
            vs.iter().map(|v| v.reference.number).min(),
            vs.iter().map(|v| v.reference.number).max(),
        ) {
            (Some(lo), Some(hi)) if (hi - lo + 1) as usize != vs.len() => {
                " <span class=\"avvikelse\">luckor i serien</span>"
            }
            _ => "",
        };
        writeln!(
            b,
            "<tr><td>{}</td><td>{}</td><td class=\"num\">{}</td><td>{numbers}{gap}</td>\
             <td class=\"num\">{}</td></tr>",
            if vs.is_empty() {
                s.to_string()
            } else {
                format!("<a href=\"#serie-{s}\">{s}</a>")
            },
            capital(s.describe()),
            vs.len(),
            amount(money(vs.iter().map(|v| total(v)).sum()))
        )?;
    }
    b.push_str("</tbody></table></div>\n");
    for s in SERIES {
        let vs: Vec<&VoucherView> = journal.iter().filter(|v| v.reference.series == s).collect();
        if vs.is_empty() {
            continue;
        }
        writeln!(
            b,
            "<section class=\"kontoblad\" id=\"serie-{s}\">\n<h3>Serie {s}, {}</h3>",
            s.describe()
        )?;
        table_head(&mut b, "");
        for v in &vs {
            row(&mut b, v, "");
        }
        table_end(&mut b, vs.len(), vs.iter().map(|v| total(v)).sum(), 3);
        b.push_str("</section>\n");
    }

    // Per månad, efter verifikationens period.
    b.push_str("<h2 id=\"manader\">Per månad</h2>\n");
    b.push_str(
        "<p>Efter perioden verifikationen är bokförd i. En rättelse av en stängd månad står i den \
         månad där den bokfördes.</p>\n",
    );
    for p in &periods {
        let vs: Vec<&VoucherView> = journal.iter().filter(|v| v.period_id == p.id).collect();
        let sum: i64 = vs.iter().map(|v| total(v)).sum();
        writeln!(
            b,
            "<details id=\"m{0}\"><summary>{0}: {1}, omslutning {2} <span class=\"tyst\">({3})</span></summary>",
            p.label(),
            count(vs.len(), "verifikation", "verifikationer"),
            amount(money(sum)),
            esc(&p.status.to_string())
        )?;
        if !vs.is_empty() {
            table_head(&mut b, "");
            for v in &vs {
                row(&mut b, v, "");
            }
            table_end(&mut b, vs.len(), sum, 3);
        }
        b.push_str("</details>\n");
    }

    // Utan underlag.
    let without: Vec<&VoucherView> = journal
        .iter()
        .filter(|v| v.attachments.is_empty())
        .collect();
    b.push_str("<h2 id=\"utan-underlag\">Utan underlag</h2>\n");
    b.push_str(
        "<p>Verifikationer utan länkat underlag. Bokslutsposter (B) och ingående balanser (I) har \
         ofta beräkningen eller föregående års bokslut som underlag, och en rättelse (R) har \
         originalets; för löpande bokföring (A) behöver varje rad förklaras.</p>\n",
    );
    if without.is_empty() {
        b.push_str("<p class=\"notis\">Alla verifikationer har underlag.</p>\n");
    } else {
        table_head(&mut b, "<th scope=\"col\">Serie</th>");
        for v in &without {
            let mark = if v.reference.series == Series::A {
                format!(
                    "<td><span class=\"avvikelse\">{}</span></td>",
                    v.reference.series
                )
            } else {
                format!("<td>{}</td>", v.reference.series)
            };
            row(&mut b, v, &mark);
        }
        table_end(
            &mut b,
            without.len(),
            without.iter().map(|v| total(v)).sum(),
            4,
        );
    }

    // Rättelser: vad som rättats och av vad.
    b.push_str("<h2 id=\"rattelser\">Rättelser</h2>\n");
    let corrections: Vec<&VoucherView> = journal.iter().filter(|v| v.corrects.is_some()).collect();
    let corrected: Vec<&VoucherView> = journal
        .iter()
        .filter(|v| !v.corrected_by.is_empty())
        .collect();
    if corrections.is_empty() && corrected.is_empty() {
        b.push_str("<p class=\"notis\">Inga verifikationer är rättade under året.</p>\n");
    } else {
        b.push_str(
            "<p>Ett fel rättas med en ny verifikation som vänder originalet och, vid behov, bokför \
             rätt rader. Originalet ändras aldrig.</p>\n",
        );
        table_head(&mut b, "<th scope=\"col\">Rättar</th>");
        for v in &corrections {
            let links = v
                .corrects
                .as_ref()
                .map(|c| i.correction_links(UP, std::slice::from_ref(c), y.id))
                .unwrap_or_default();
            row(&mut b, v, &format!("<td>{links}</td>"));
        }
        table_end(
            &mut b,
            corrections.len(),
            corrections.iter().map(|v| total(v)).sum(),
            4,
        );
        let elsewhere: Vec<&&VoucherView> = corrected
            .iter()
            .filter(|v| v.corrected_by.iter().any(|c| c.fiscal_year_id != y.id))
            .collect();
        if !elsewhere.is_empty() {
            b.push_str("<p>Rättade i ett annat räkenskapsår:</p>\n<ul class=\"lankar\">\n");
            for v in elsewhere {
                writeln!(
                    b,
                    "<li><a href=\"v-{r}.html\">{r}</a> {}: rättad genom {}</li>",
                    esc(&v.description),
                    i.correction_links(UP, &v.corrected_by, y.id),
                    r = v.reference
                )?;
            }
            b.push_str("</ul>\n");
        }
    }

    Ok(i.page(
        &Frame::year(
            format!("Verifikationslistor {}", y.label()),
            Tab::Lists,
            y,
            "verifikationer.html",
        ),
        &b,
    ))
}
