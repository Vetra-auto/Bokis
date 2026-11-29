//! Årsredovisningen som HTML: en fristående sida som går att skriva ut till
//! PDF, och samma innehåll som fragment för insynen.
//!
//! Sidan har inget JavaScript och inga externa resurser. All text från
//! texterna och kontoplanen escapas. Varje del börjar på en ny sida vid
//! utskrift.

use std::fmt::Write as _;

use chrono::{Datelike, NaiveDate};

use crate::amounts::kr_text;
use crate::equity;
use crate::figures::YearFigures;
use crate::layout::{
    ASSETS, EQUITY_AND_LIABILITIES, INCOME_STATEMENT, LIABILITIES, Show, TANGIBLE, TOTAL_ASSETS,
    TOTAL_EQUITY_AND_LIABILITIES,
};
use crate::notes::{NoteBody, paragraphs};
use crate::report::AnnualReport;

/// Escapar text för HTML.
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Stilmallen, inbäddad i den fristående sidan.
pub const CSS: &str = "body{font-family:Georgia,'Times New Roman',serif;max-width:46rem;margin:2rem auto;\
padding:0 1rem;color:#111;line-height:1.45}h1{font-size:1.7rem;margin-bottom:.2rem}\
h2{font-size:1.3rem;margin-top:2.2rem;border-bottom:1px solid #999}h3{font-size:1.08rem;margin-top:1.4rem}\
h4{font-size:1rem;margin:1rem 0 .3rem}table{border-collapse:collapse;width:100%;margin:.4rem 0 1rem}\
td,th{padding:.15rem .4rem;vertical-align:top}th{text-align:left;font-weight:normal;font-style:italic}\
td.b,th.b{text-align:right;white-space:nowrap;width:8.5rem}td.n{width:3rem;text-align:center}\
tr.rubrik td{font-weight:bold;padding-top:.7rem}tr.summa td{border-top:1px solid #555}\
tr.total td{font-weight:bold;border-top:1px solid #111}tr.huvud td{font-weight:bold;font-size:1.05rem;padding-top:1rem}\
.utkast{border:2px solid #b00;color:#b00;padding:.5rem .8rem;margin:1rem 0}\
.forsatt{margin:4rem 0 3rem}.underskrift{display:inline-block;width:45%;margin:2.5rem 4% 0 0;\
border-top:1px solid #111;padding-top:.2rem}.del{break-before:page}\
@media print{body{margin:0;max-width:none}.utkast{display:none}}";

/// En period som rubrik i tabellerna: årtalet, eller "2025/26" för ett år
/// som spänner över två kalenderår.
pub fn year_label(y: &YearFigures) -> String {
    if y.start.year() == y.end.year() {
        y.end.year().to_string()
    } else {
        format!("{}/{:02}", y.start.year(), y.end.year() % 100)
    }
}

fn date_or_blank(d: Option<NaiveDate>) -> String {
    d.map_or_else(|| "____________".to_string(), |d| d.to_string())
}

fn paras(text: &str) -> String {
    paragraphs(text)
        .iter()
        .map(|p| format!("<p>{}</p>\n", esc(p)))
        .collect()
}

/// En rad i en tabell med två belopp.
fn row(
    class: &str,
    title: &str,
    note: Option<u32>,
    now: Option<i64>,
    then: Option<Option<i64>>,
) -> String {
    let cell = |v: Option<i64>| v.map(kr_text).unwrap_or_default();
    let mut s = format!(
        "<tr class=\"{class}\"><td>{}</td><td class=\"n\">{}</td><td class=\"b\">{}</td>",
        esc(title),
        note.map(|n| n.to_string()).unwrap_or_default(),
        cell(now)
    );
    if let Some(t) = then {
        let _ = write!(s, "<td class=\"b\">{}</td>", cell(t));
    }
    s.push_str("</tr>\n");
    s
}

fn table_head(r: &AnnualReport, now: &str, then: Option<String>) -> String {
    let mut s = format!(
        "<table><tr><th>Belopp i kr</th><th class=\"n\">Not</th><th class=\"b\">{}</th>",
        esc(now)
    );
    if let Some(t) = then {
        let _ = write!(s, "<th class=\"b\">{}</th>", esc(&t));
    }
    let _ = r;
    s.push_str("</tr>\n");
    s
}

fn income_statement(r: &AnnualReport, out: &mut String) {
    let y = r.current();
    let p = r.prior();
    let _ = writeln!(out, "<section class=\"del\"><h2>Resultaträkning</h2>");
    out.push_str(&table_head(
        r,
        &format!("{} – {}", y.start, y.end),
        p.map(|p| format!("{} – {}", p.start, p.end)),
    ));
    let mut i = 0;
    let mut running_now = 0;
    let mut running_then = 0;
    let shown: Vec<bool> = INCOME_STATEMENT
        .iter()
        .map(|g| {
            let range = i..i + g.posts.len();
            i += g.posts.len();
            range
                .into_iter()
                .any(|k| y.income_ore[k] != 0 || p.is_some_and(|p| p.income_ore[k] != 0))
        })
        .collect();
    let mut k = 0;
    for (gi, g) in INCOME_STATEMENT.iter().enumerate() {
        let mut sum_now = 0;
        let mut sum_then = 0;
        if shown[gi] {
            out.push_str(&row("rubrik", g.heading, None, None, p.map(|_| None)));
        }
        for (title, _) in g.posts {
            let now = y.income_kr[k];
            let then = p.map(|p| p.income_kr[k]);
            let visible = y.income_ore[k] != 0 || p.is_some_and(|p| p.income_ore[k] != 0);
            if visible {
                out.push_str(&row("", title, None, Some(now), then.map(Some)));
            }
            sum_now += now;
            sum_then += then.unwrap_or(0);
            k += 1;
        }
        if shown[gi]
            && let Some(sum) = g.sum
        {
            out.push_str(&row(
                "summa",
                sum,
                None,
                Some(sum_now),
                p.map(|_| Some(sum_then)),
            ));
        }
        running_now += sum_now;
        running_then += sum_then;
        if let Some(t) = g.total {
            let visible = match t.show {
                Show::Always => true,
                Show::WithGroup => shown[gi],
                Show::WithNextGroup => shown.get(gi + 1).copied().unwrap_or(false),
            };
            if visible {
                out.push_str(&row(
                    "total",
                    t.title,
                    None,
                    Some(running_now),
                    p.map(|_| Some(running_then)),
                ));
            }
        }
    }
    out.push_str("</table></section>\n");
}

fn balance_sheet(r: &AnnualReport, out: &mut String) {
    let y = r.current();
    let p = r.prior();
    let _ = writeln!(out, "<section class=\"del\"><h2>Balansräkning</h2>");
    out.push_str(&table_head(
        r,
        &y.end.to_string(),
        p.map(|p| p.end.to_string()),
    ));
    let then_none = p.map(|_| None);
    out.push_str(&row("huvud", "TILLGÅNGAR", None, None, then_none));
    let mut k = 0;
    for g in &ASSETS {
        let range = k..k + g.posts.len();
        let visible: Vec<bool> = range
            .clone()
            .map(|i| {
                y.assets_ore[i] != 0
                    || p.is_some_and(|p| p.assets_ore[i] != 0)
                    || (g.posts[i - k].0 == TANGIBLE && r.asset_note.is_some())
            })
            .collect();
        if visible.iter().any(|v| *v) {
            if let Some(h) = g.heading {
                out.push_str(&row("rubrik", h, None, None, then_none));
            }
            for (j, (title, _)) in g.posts.iter().enumerate() {
                if visible[j] {
                    let note = (*title == TANGIBLE).then_some(r.asset_note).flatten();
                    out.push_str(&row(
                        "",
                        title,
                        note,
                        Some(y.assets_kr[k + j]),
                        p.map(|p| Some(p.assets_kr[k + j])),
                    ));
                }
            }
            if let Some(sum) = g.sum {
                let s_now: i64 = y.assets_kr[range.clone()].iter().sum();
                let s_then = p.map(|p| Some(p.assets_kr[range.clone()].iter().sum()));
                out.push_str(&row("summa", sum, None, Some(s_now), s_then));
            }
        }
        k += g.posts.len();
    }
    out.push_str(&row(
        "total",
        TOTAL_ASSETS,
        None,
        Some(y.total_assets_kr()),
        p.map(|p| Some(p.total_assets_kr())),
    ));
    out.push_str(&row("huvud", EQUITY_AND_LIABILITIES, None, None, then_none));
    out.push_str(&row("rubrik", "Eget kapital", None, None, then_none));
    let names: Vec<&str> = equity::posts().collect();
    let split = equity::RESTRICTED.len();
    for (heading, sum, range) in [
        ("Bundet eget kapital", "Summa bundet eget kapital", 0..split),
        (
            "Fritt eget kapital",
            "Summa fritt eget kapital",
            split..names.len(),
        ),
    ] {
        out.push_str(&row("", heading, None, None, then_none));
        for i in range.clone() {
            let visible = y.equity_ore[i] != 0
                || p.is_some_and(|p| p.equity_ore[i] != 0)
                || i == equity::YEAR_RESULT;
            if visible {
                out.push_str(&row(
                    "",
                    names[i],
                    None,
                    Some(y.equity_kr[i]),
                    p.map(|p| Some(p.equity_kr[i])),
                ));
            }
        }
        out.push_str(&row(
            "summa",
            sum,
            None,
            Some(y.equity_kr[range.clone()].iter().sum()),
            p.map(|p| Some(p.equity_kr[range.clone()].iter().sum())),
        ));
    }
    out.push_str(&row(
        "summa",
        "Summa eget kapital",
        None,
        Some(y.total_equity_kr()),
        p.map(|p| Some(p.total_equity_kr())),
    ));
    for (i, (title, _)) in LIABILITIES.iter().enumerate() {
        if y.liabilities_ore[i] != 0 || p.is_some_and(|p| p.liabilities_ore[i] != 0) {
            out.push_str(&row(
                "rubrik",
                title,
                None,
                Some(y.liabilities_kr[i]),
                p.map(|p| Some(p.liabilities_kr[i])),
            ));
        }
    }
    out.push_str(&row(
        "total",
        TOTAL_EQUITY_AND_LIABILITIES,
        None,
        Some(y.total_equity_and_liabilities_kr()),
        p.map(|p| Some(p.total_equity_and_liabilities_kr())),
    ));
    out.push_str("</table></section>\n");
}

fn management_report(r: &AnnualReport, out: &mut String) {
    let t = &r.input.text;
    let y = r.current();
    out.push_str("<section><h2>Förvaltningsberättelse</h2>\n<h3>Verksamheten</h3>\n");
    out.push_str("<h4>Allmänt om verksamheten</h4>\n");
    out.push_str(&paras(&t.business));
    let _ = writeln!(
        out,
        "<p>Bolaget har sitt säte i {}.</p>",
        esc(t.seat.trim())
    );
    if r.input.first_year {
        let _ = writeln!(
            out,
            "<p>Räkenskapsåret är bolagets första och omfattar perioden {} – {}.</p>",
            y.start, y.end
        );
    }
    if let Some(e) = &t.events {
        out.push_str("<h4>Väsentliga händelser under räkenskapsåret</h4>\n");
        out.push_str(&paras(e));
    }

    out.push_str("<h3>Flerårsöversikt</h3>\n<table><tr><th>Belopp i kr</th>");
    let years = r.multi_year();
    for yr in years {
        let _ = write!(out, "<th class=\"b\">{}</th>", esc(&year_label(yr)));
    }
    out.push_str("</tr>\n");
    let line = |out: &mut String, title: &str, f: &dyn Fn(&YearFigures) -> String| {
        let _ = write!(out, "<tr><td>{}</td>", esc(title));
        for yr in years {
            let _ = write!(out, "<td class=\"b\">{}</td>", f(yr));
        }
        out.push_str("</tr>\n");
    };
    line(out, "Nettoomsättning", &|y| kr_text(y.net_sales_kr()));
    line(out, "Resultat efter finansiella poster", &|y| {
        kr_text(y.result_after_financial_kr())
    });
    line(out, "Soliditet (%)", &|y| {
        y.solidity_percent()
            .map(kr_text)
            .unwrap_or_else(|| "–".into())
    });
    out.push_str(
        "</table>\n<p>Soliditet: justerat eget kapital (eget kapital och 79,4 % av \
        obeskattade reserver) i procent av balansomslutningen.</p>\n",
    );
    if let Some(c) = &t.multi_year_comment {
        out.push_str(&paras(c));
    }

    if !r.equity_changes.is_empty() {
        out.push_str("<h3>Förändringar i eget kapital</h3>\n<table><tr><th>Belopp i kr</th>");
        for c in &r.equity_changes {
            let _ = write!(out, "<th class=\"b\">{}</th>", esc(c.post));
        }
        out.push_str("<th class=\"b\">Totalt</th></tr>\n");
        type Pick = fn(&crate::report::EquityChange) -> i64;
        let rows: [(&str, Pick, &str); 4] = [
            ("Belopp vid årets ingång", |c| c.opening, ""),
            ("Övriga förändringar under året", |c| c.other, ""),
            ("Årets resultat", |c| c.result, ""),
            ("Belopp vid årets utgång", |c| c.closing, "summa"),
        ];
        for (title, f, class) in rows {
            let _ = write!(out, "<tr class=\"{class}\"><td>{}</td>", esc(title));
            let mut total = 0;
            for c in &r.equity_changes {
                let v = f(c);
                total += v;
                let _ = write!(out, "<td class=\"b\">{}</td>", kr_text(v));
            }
            let _ = writeln!(out, "<td class=\"b\">{}</td></tr>", kr_text(total));
        }
        out.push_str("</table>\n<p>Övriga förändringar är till exempel aktiekapital vid bildandet, \
            nyemission, aktieägartillskott, utdelning och föregående års resultatdisposition.</p>\n");
    }

    out.push_str("<h3>Resultatdisposition</h3>\n<p>Till årsstämmans förfogande står följande medel (kr):</p>\n<table>\n");
    let names: Vec<&str> = equity::posts().collect();
    for (name, kr) in names
        .iter()
        .zip(&y.equity_kr)
        .skip(equity::RESTRICTED.len())
    {
        if *kr != 0 {
            let _ = writeln!(
                out,
                "<tr><td>{}</td><td class=\"b\">{}</td></tr>",
                esc(name),
                kr_text(*kr)
            );
        }
    }
    let _ = writeln!(
        out,
        "<tr class=\"summa\"><td>Summa</td><td class=\"b\">{}</td></tr></table>",
        kr_text(r.free_equity_kr)
    );
    out.push_str("<p>Styrelsen föreslår att medlen disponeras så att</p>\n<table>\n");
    if r.dividend_kr > 0 {
        let _ = writeln!(
            out,
            "<tr><td>till aktieägarna utdelas</td><td class=\"b\">{}</td></tr>",
            kr_text(r.dividend_kr)
        );
    }
    let _ = writeln!(
        out,
        "<tr><td>i ny räkning balanseras</td><td class=\"b\">{}</td></tr>\n\
         <tr class=\"summa\"><td>Summa</td><td class=\"b\">{}</td></tr></table>",
        kr_text(r.carried_forward_kr),
        kr_text(r.free_equity_kr)
    );
    if let Some(s) = &t.dividend_statement {
        out.push_str(&paras(s));
    }
    out.push_str(
        "<p>Bolagets resultat och ställning i övrigt framgår av följande resultat- och \
        balansräkning med noter.</p>\n</section>\n",
    );
}

fn notes(r: &AnnualReport, out: &mut String) {
    out.push_str("<section class=\"del\"><h2>Noter</h2>\n");
    for n in &r.notes {
        let _ = writeln!(out, "<h3>Not {} {}</h3>", n.number, esc(&n.title));
        match &n.body {
            NoteBody::Text(ps) => {
                for p in ps {
                    let _ = writeln!(out, "<p>{}</p>", esc(p));
                }
            }
            NoteBody::Assets(rows) => {
                for a in rows {
                    let _ = writeln!(
                        out,
                        "<h4>{} ({})</h4>\n<table><tr><th>Belopp i kr</th><th class=\"b\">{}</th></tr>",
                        esc(&a.name),
                        a.account,
                        r.current().end
                    );
                    for (class, title, v) in [
                        ("", "Ingående anskaffningsvärden", a.opening_cost),
                        ("", "Inköp", a.purchases),
                        ("", "Avyttringar och utrangeringar", -a.disposals),
                        ("summa", "Utgående anskaffningsvärden", a.closing_cost()),
                        ("", "Ingående avskrivningar", a.opening_depreciation),
                        (
                            "",
                            "Återförda avskrivningar på avyttringar och utrangeringar",
                            a.disposed_depreciation,
                        ),
                        ("", "Årets avskrivningar", a.year_depreciation),
                        ("summa", "Utgående avskrivningar", a.closing_depreciation()),
                        ("total", "Redovisat värde", a.book_value()),
                    ] {
                        let _ = writeln!(
                            out,
                            "<tr class=\"{class}\"><td>{}</td><td class=\"b\">{}</td></tr>",
                            esc(title),
                            kr_text(v)
                        );
                    }
                    out.push_str("</table>\n");
                }
            }
        }
    }
    out.push_str("</section>\n");
}

fn signatures(r: &AnnualReport, out: &mut String) {
    let s = &r.input.text.signing;
    let _ = writeln!(
        out,
        "<section><h2>Underskrifter</h2>\n<p>{} den {}</p>",
        esc(s.place.trim()),
        date_or_blank(s.date)
    );
    for p in &s.signers {
        let _ = writeln!(
            out,
            "<div class=\"underskrift\">{}<br>{}</div>",
            esc(&p.name),
            esc(&p.role)
        );
    }
    out.push_str("</section>\n");
    if let Some(a) = &r.input.text.adoption {
        let decision = a
            .decision
            .clone()
            .unwrap_or_else(|| "att godkänna styrelsens förslag till resultatdisposition".into());
        let _ = writeln!(
            out,
            "<section><h2>Fastställelseintyg</h2>\n<p>Jag intygar att resultaträkningen och \
             balansräkningen har fastställts på årsstämma den {}. Årsstämman beslutade {}.</p>\n\
             <p>{} den {}</p>\n<div class=\"underskrift\">{}<br>{}</div>\n</section>",
            a.meeting,
            esc(decision.trim().trim_end_matches('.')),
            esc(s.place.trim()),
            date_or_blank(a.date),
            esc(&a.certifier.name),
            esc(&a.certifier.role)
        );
    }
}

/// Årsredovisningen som fragment (utan `<html>`), för insynen.
pub fn body(r: &AnnualReport) -> String {
    let y = r.current();
    let mut out = String::new();
    if !r.is_ok() {
        out.push_str(
            "<div class=\"utkast\"><strong>Utkast.</strong> Kontrollerna har hittat fel:<ul>",
        );
        for c in &r.checks {
            if let Some(p) = &c.problem {
                let _ = write!(out, "<li>{}: {}</li>", esc(&c.name), esc(p));
            }
        }
        out.push_str("</ul></div>\n");
    }
    let _ = writeln!(
        out,
        "<div class=\"forsatt\"><h1>Årsredovisning för {}</h1>\n<p>{}</p>\n\
         <p>Räkenskapsåret {} – {}</p>\n<p>Styrelsen avger följande årsredovisning.</p></div>",
        esc(&r.input.company_name),
        esc(&r.input.org_number),
        y.start,
        y.end
    );
    management_report(r, &mut out);
    income_statement(r, &mut out);
    balance_sheet(r, &mut out);
    notes(r, &mut out);
    signatures(r, &mut out);
    out
}

/// Årsredovisningen som fristående sida.
pub fn page(r: &AnnualReport) -> String {
    let y = r.current();
    format!(
        "<!doctype html>\n<html lang=\"sv\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>Årsredovisning {} {}</title>\n<style>{CSS}</style>\n</head>\n<body>\n{}</body>\n</html>\n",
        esc(&r.input.company_name),
        esc(&year_label(y)),
        body(r)
    )
}
