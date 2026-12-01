//! Sidan med årsredovisningen enligt K2: kontrollerna och hela
//! årsredovisningen som den tas fram med `bok arsredovisning skriv`, ur
//! bokföringen och styrelsens inlagda texter.

use std::fmt::Write as _;

use bok_store::FiscalYear;

use crate::html::{esc, Frame, Tab};
use crate::{Insyn, Result};

pub(crate) fn annual_report(i: &Insyn, y: &FiscalYear) -> Result<String> {
    let mut b = String::new();
    writeln!(b, "<h1>Årsredovisning {}</h1>", esc(&y.label()))?;
    b.push_str(
        "<p class=\"ingress\">Årsredovisningen enligt K2 (BFNAR 2016:10), räknad ur bokföringen \
         med styrelsens texter. Den skrivs ut som fristående sida med \
         <code>bok arsredovisning skriv</code>.</p>\n",
    );
    match bok_bokslut::annual::annual_report(i.store, y) {
        Ok(report) => {
            b.push_str("<h2>Kontroller</h2>\n<ul>\n");
            for c in &report.checks {
                match &c.problem {
                    None => writeln!(b, "<li>{}</li>", esc(&c.name))?,
                    Some(p) => writeln!(
                        b,
                        "<li><strong>Fel:</strong> {} – {}</li>",
                        esc(&c.name),
                        esc(p)
                    )?,
                }
            }
            b.push_str("</ul>\n");
            for w in report.warnings() {
                writeln!(b, "<p class=\"notis varning\">{}</p>", esc(&w))?;
            }
            writeln!(
                b,
                "<div class=\"arsredovisning\">\n{}</div>",
                bok_arsredovisning::html::body(&report)
            )?;
        }
        Err(e) => writeln!(
            b,
            "<p class=\"notis varning\">Årsredovisningen går inte att ta fram: {}</p>",
            esc(&e.to_string())
        )?,
    }
    Ok(i.page(
        &Frame::year(
            format!("Årsredovisning {}", y.label()),
            Tab::AnnualReport,
            y,
            "arsredovisning.html",
        ),
        &b,
    ))
}
