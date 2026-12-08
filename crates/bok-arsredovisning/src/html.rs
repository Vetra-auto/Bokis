//! Årsredovisningen som HTML: en fristående sida som går att skriva ut till
//! PDF, samma innehåll som fragment för insynen, och samma innehåll med
//! inline-XBRL-taggar för Bolagsverket (se [`crate::ixbrl`]).
//!
//! Det finns en renderare. Varje belopp och varje text som har ett begrepp i
//! taxonomin går genom en [`Tagger`]: i HTML-läge skrivs bara det synliga,
//! i iXBRL-läge lindas samma synliga text in i `ix:nonFraction` eller
//! `ix:nonNumeric`. HTML-versionen och iXBRL-versionen kan därför inte visa
//! olika siffror eller texter.
//!
//! Sidan har inget JavaScript och inga externa resurser. All text från
//! texterna och kontoplanen escapas. Varje del börjar på en ny sida vid
//! utskrift. Markeringen är välformad XML (till exempel `<br/>`) och håller
//! sig till XHTML 1.1, som inline-XBRL kräver: `div` i stället för `section`
//! och inga tomma attribut. Arelle har prövat det (2026-12-07).

use std::fmt::Write as _;

use chrono::{Datelike, NaiveDate};

use crate::amounts::kr_text;
use crate::asset_posts;
use crate::concepts::{self, Concept};
use crate::equity;
use crate::equity_changes::ChangeKind;
use crate::figures::YearFigures;
use crate::layout::{
    ASSETS, CASH, CLIENT_FUNDS, EQUITY_AND_LIABILITIES, INCOME_STATEMENT, LIABILITIES, Show,
    TANGIBLE, TOTAL_ASSETS, TOTAL_EQUITY_AND_LIABILITIES,
};
use crate::notes::{NoteBody, paragraphs};
use crate::report::AnnualReport;

/// Escapar text för HTML och XML.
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

/// Kontexten för år nummer `i` (0 är det aktuella): perioden.
pub fn period_ctx(i: usize) -> String {
    format!("period{i}")
}

/// Kontexten för år nummer `i`: balansdagen.
pub fn balance_ctx(i: usize) -> String {
    format!("balans{i}")
}

/// Kontexten för belopp vid årets ingång: föregående balansdag om året
/// följer direkt på det, annars dagen före årets första dag (`ingang`).
pub fn opening_ctx(r: &AnnualReport) -> String {
    match r.prior() {
        Some(p) if p.end.succ_opt() == Some(r.current().start) => balance_ctx(1),
        _ => "ingang".into(),
    }
}

/// Intygandet att resultat- och balansräkningen har fastställts
/// (`FaststallelseType` i se-comp-base 2020-12-01, ordagrant).
pub const ADOPTED: &str =
    "Jag intygar att resultaträkningen och balansräkningen har fastställts på årsstämma";
/// Årsstämman godkände förslaget till vinstdisposition.
pub const APPROVED_PROFIT: &str =
    "Årsstämman beslöt att godkänna styrelsens förslag till vinstdisposition.";
/// Årsstämman godkände förslaget till behandling av ansamlad förlust.
pub const APPROVED_LOSS: &str =
    "Årsstämman beslöt att godkänna styrelsens förslag till behandling av ansamlad förlust.";
/// Årsstämman godkände inte förslaget till vinstdisposition.
pub const REJECTED_PROFIT: &str =
    "Årsstämman beslöt att inte godkänna styrelsens förslag till vinstdisposition.";
/// Årsstämman godkände inte förslaget till behandling av ansamlad förlust.
pub const REJECTED_LOSS: &str =
    "Årsstämman beslöt att inte godkänna styrelsens förslag till behandling av ansamlad förlust.";
/// Intygandet att de elektroniska handlingarna överensstämmer med originalen
/// (`IntygandeOriginalInnehallType` i se-comp-base 2020-12-01, ordagrant).
pub const ORIGINAL_CONTENT: &str = "Jag intygar att innehållet i dessa elektroniska handlingar \
    överensstämmer med originalen och att originalen undertecknats av samtliga personer som \
    enligt lag ska underteckna dessa.";

/// Begreppen och de fasta texter som fastställelseintyget använder.
pub const FIXED_TEXTS: [(&str, &str); 6] = [
    ("se-comp-base:FaststallelseResultatBalansrakning", ADOPTED),
    (
        "se-comp-base:ArsstammaResultatDispositionGodkannaStyrelsensForslag",
        APPROVED_PROFIT,
    ),
    (
        "se-comp-base:ArsstammaResultatDispositionGodkannaStyrelsensForslag",
        APPROVED_LOSS,
    ),
    (
        "se-comp-base:ArsstammaResultatDispositionInteGodkannaStyrelsensForslag",
        REJECTED_PROFIT,
    ),
    (
        "se-comp-base:ArsstammaResultatDispositionInteGodkannaStyrelsensForslag",
        REJECTED_LOSS,
    ),
    ("se-comp-base:IntygandeOriginalInnehall", ORIGINAL_CONTENT),
];

/// Vem som avger årsredovisningen: domänmedlemmen i
/// `se-gen-base:FinansiellRapportList` och meningen på försättsbladet.
/// Styrelsen och den verkställande direktören när någon som skriver under är
/// verkställande direktör (ÅRL 2 kap. 7 §), likvidatorn när någon är
/// likvidator, annars styrelsen.
pub fn issuer(r: &AnnualReport) -> (&'static str, &'static str) {
    let has = |role: &str| {
        r.input
            .text
            .signing
            .signers
            .iter()
            .any(|s| s.role.trim().eq_ignore_ascii_case(role))
    };
    if has("Likvidator") {
        (
            "se-mem-base:FinansiellRapportLikvidatornAvgerArsredovisningMember",
            "Likvidatorn avger följande årsredovisning.",
        )
    } else if has("Verkställande direktör") {
        (
            "se-mem-base:FinansiellRapportStyrelsenVerkstallandeDirektorenAvgerArsredovisningMember",
            "Styrelsen och verkställande direktören avger följande årsredovisning.",
        )
    } else {
        (
            "se-mem-base:FinansiellRapportStyrelsenAvgerArsredovisningMember",
            "Styrelsen avger följande årsredovisning.",
        )
    }
}

/// Årsredovisningens värdelistor (Extensible Enumerations 1.0): begrepp och
/// domänmedlem. Handlingen är upprättad på svenska, i svenska kronor och i
/// normalform (hela kronor, K2 punkt 3.9), av ett aktiebolag med säte i
/// Sverige, och avges av den som [`issuer`] anger.
pub fn enumerations(r: &AnnualReport) -> [(&'static str, &'static str); 5] {
    [
        (
            "se-cd-base:SprakHandlingUpprattadList",
            "se-mem-base:SprakSvenskaMember",
        ),
        (
            "se-cd-base:LandForetagetsSateList",
            "se-mem-base:LandSverigeMember",
        ),
        (
            "se-cd-base:RedovisningsvalutaHandlingList",
            "se-mem-base:ValutaSvenskaKronorMember",
        ),
        (
            "se-cd-base:BeloppsformatList",
            "se-mem-base:BeloppsformatNormalformMember",
        ),
        ("se-gen-base:FinansiellRapportList", issuer(r).0),
    ]
}

/// En text skriven som taxonomins tillåtna värde när den bara skiljer sig i
/// stora och små bokstäver, till exempel "styrelseledamot".
fn allowed_spelling(name: &str, text: &str) -> String {
    let t = text.trim();
    crate::taxonomy::Taxonomy::shared()
        .allowed_values(name)
        .and_then(|list| list.iter().find(|v| v.to_lowercase() == t.to_lowercase()))
        .cloned()
        .unwrap_or_else(|| t.to_string())
}

/// Skriver det synliga, med iXBRL-taggar när `ixbrl` är sant.
#[derive(Debug, Clone, Copy)]
pub struct Tagger {
    /// Taggar iXBRL eller skriver ren HTML.
    pub ixbrl: bool,
}

/// Ett belopp i hela kronor med mellanslag mellan tusentalen, för
/// `ixt:numspacecomma` (taggens innehåll; utanför taggen används hårt
/// mellanslag).
fn kr_plain(kr: u64) -> String {
    let digits = kr.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

impl Tagger {
    /// Ett belopp i kronor. `displayed` är det som visas (kostnader
    /// negativa); taggen får faktavärdet enligt begreppets saldotyp, med
    /// `sign="-"` när det är negativt, och minustecknet står utanför taggen.
    pub fn amount(self, displayed: i64, tag: Option<(Concept, &str)>) -> String {
        match tag {
            Some((c, ctx)) => self.amount_as(displayed, c.name, c.negate, ctx),
            None => kr_text(displayed),
        }
    }

    /// Ett belopp i kronor med ett begrepp vars namn räknas fram (till
    /// exempel anläggningsnoternas). `negate` som i [`Concept`].
    pub fn amount_as(self, displayed: i64, name: &str, negate: bool, ctx: &str) -> String {
        if !self.ixbrl {
            return kr_text(displayed);
        }
        let fact = if negate { -displayed } else { displayed };
        format!(
            "{}<ix:nonFraction name=\"{name}\" contextRef=\"{ctx}\" unitRef=\"SEK\" decimals=\"INF\" \
             scale=\"0\" format=\"ixt:numspacecomma\"{}>{}</ix:nonFraction>",
            if displayed < 0 { "\u{2212}" } else { "" },
            if fact < 0 { " sign=\"-\"" } else { "" },
            kr_plain(displayed.unsigned_abs())
        )
    }

    /// Ett heltal i procent (soliditet): faktavärdet är andelen (85 % = 0,85).
    pub fn percent(self, percent: i64, name: &str, ctx: &str) -> String {
        if !self.ixbrl {
            return kr_text(percent);
        }
        format!(
            "{}<ix:nonFraction name=\"{name}\" contextRef=\"{ctx}\" unitRef=\"procent\" \
             decimals=\"INF\" scale=\"-2\" format=\"ixt:numcomma\"{}>{}</ix:nonFraction>",
            if percent < 0 { "\u{2212}" } else { "" },
            if percent < 0 { " sign=\"-\"" } else { "" },
            percent.unsigned_abs()
        )
    }

    /// Ett antal med decimalkomma, till exempel medelantalet anställda.
    pub fn count(self, text: &str, name: &str, ctx: &str) -> String {
        if !self.ixbrl {
            return esc(text);
        }
        format!(
            "<ix:nonFraction name=\"{name}\" contextRef=\"{ctx}\" unitRef=\"antal\" \
             decimals=\"INF\" scale=\"0\" format=\"ixt:numcomma\">{}</ix:nonFraction>",
            esc(text)
        )
    }

    /// En text (redan escapad markering).
    pub fn text(self, name: &str, ctx: &str, inner: &str) -> String {
        if !self.ixbrl {
            return inner.to_string();
        }
        format!("<ix:nonNumeric name=\"{name}\" contextRef=\"{ctx}\">{inner}</ix:nonNumeric>")
    }

    /// En text som är del av en tuple, med sin plats i tuplen.
    pub fn member(self, name: &str, ctx: &str, order: u32, inner: &str) -> String {
        if !self.ixbrl {
            return inner.to_string();
        }
        format!(
            "<ix:nonNumeric name=\"{name}\" contextRef=\"{ctx}\" order=\"{order}\">{inner}</ix:nonNumeric>"
        )
    }

    /// Ett datum.
    pub fn date(self, name: &str, ctx: &str, d: NaiveDate) -> String {
        self.text(name, ctx, &d.to_string())
    }

    /// En tuple runt innehållet.
    pub fn tuple(self, name: &str, inner: &str) -> String {
        if !self.ixbrl {
            return inner.to_string();
        }
        format!("<ix:tuple name=\"{name}\">{inner}</ix:tuple>")
    }
}

/// En rad i en tabell med ett eller två belopp (redan skrivna).
fn row(
    class: &str,
    title: &str,
    note: Option<u32>,
    now: Option<String>,
    then: Option<Option<String>>,
) -> String {
    let mut s = format!(
        "{}<td>{}</td><td class=\"n\">{}</td><td class=\"b\">{}</td>",
        tr_open(class),
        esc(title),
        note.map(|n| n.to_string()).unwrap_or_default(),
        now.unwrap_or_default()
    );
    if let Some(t) = then {
        let _ = write!(s, "<td class=\"b\">{}</td>", t.unwrap_or_default());
    }
    s.push_str("</tr>\n");
    s
}

fn table_head(now: &str, then: Option<String>) -> String {
    let mut s = format!(
        "<table><tr><th>Belopp i kr</th><th class=\"n\">Not</th><th class=\"b\">{}</th>",
        esc(now)
    );
    if let Some(t) = then {
        let _ = write!(s, "<th class=\"b\">{}</th>", esc(&t));
    }
    s.push_str("</tr>\n");
    s
}

fn income_statement(r: &AnnualReport, t: Tagger, out: &mut String) {
    let y = r.current();
    let p = r.prior();
    let (now_ctx, then_ctx) = (period_ctx(0), period_ctx(1));
    let cell =
        |v: i64, title: &str, ctx: &str| t.amount(v, concepts::income(title).map(|c| (c, ctx)));
    let _ = writeln!(out, "<div class=\"del\"><h2>Resultaträkning</h2>");
    out.push_str(&table_head(
        &format!("{} – {}", y.start, y.end),
        p.map(|p| format!("{} – {}", p.start, p.end)),
    ));
    let mut i = 0;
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
    let (mut k, mut running_now, mut running_then) = (0, 0, 0);
    for (gi, g) in INCOME_STATEMENT.iter().enumerate() {
        let (mut sum_now, mut sum_then) = (0, 0);
        if shown[gi] {
            out.push_str(&row("rubrik", g.heading, None, None, p.map(|_| None)));
        }
        for (title, _) in g.posts {
            let now = y.income_kr[k];
            let then = p.map(|p| p.income_kr[k]);
            if y.income_ore[k] != 0 || p.is_some_and(|p| p.income_ore[k] != 0) {
                out.push_str(&row(
                    "",
                    title,
                    None,
                    Some(cell(now, title, &now_ctx)),
                    then.map(|v| Some(cell(v, title, &then_ctx))),
                ));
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
                Some(cell(sum_now, sum, &now_ctx)),
                p.map(|_| Some(cell(sum_then, sum, &then_ctx))),
            ));
        }
        running_now += sum_now;
        running_then += sum_then;
        if let Some(total) = g.total {
            let visible = match total.show {
                Show::Always => true,
                Show::WithGroup => shown[gi],
                Show::WithNextGroup => shown.get(gi + 1).copied().unwrap_or(false),
            };
            if visible {
                out.push_str(&row(
                    "total",
                    total.title,
                    None,
                    Some(cell(running_now, total.title, &now_ctx)),
                    p.map(|_| Some(cell(running_then, total.title, &then_ctx))),
                ));
            }
        }
    }
    out.push_str("</table></div>\n");
}

fn balance_sheet(r: &AnnualReport, t: Tagger, out: &mut String) {
    let y = r.current();
    let p = r.prior();
    let (now_ctx, then_ctx) = (balance_ctx(0), balance_ctx(1));
    let cell =
        |v: i64, title: &str, ctx: &str| t.amount(v, concepts::balance(title).map(|c| (c, ctx)));
    let line = |class: &str, title: &str, note: Option<u32>, now: i64, then: Option<i64>| {
        row(
            class,
            title,
            note,
            Some(cell(now, title, &now_ctx)),
            p.map(|_| then.map(|v| cell(v, title, &then_ctx))),
        )
    };
    let _ = writeln!(out, "<div class=\"del\"><h2>Balansräkning</h2>");
    out.push_str(&table_head(
        &y.end.to_string(),
        p.map(|p| p.end.to_string()),
    ));
    let then_none = p.map(|_| None);
    out.push_str(&row("huvud", "TILLGÅNGAR", None, None, then_none.clone()));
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
                out.push_str(&row("rubrik", h, None, None, then_none.clone()));
            }
            for (j, (title, _)) in g.posts.iter().enumerate() {
                if !visible[j] {
                    continue;
                }
                let note = (*title == TANGIBLE).then_some(r.asset_note).flatten();
                if *title == CASH {
                    // Taxonomin skiljer kassa och bank (191x–198x) från
                    // redovisningsmedel (199x); posten delas när det finns sådana.
                    out.push_str(&line(
                        "",
                        title,
                        note,
                        y.assets_kr[k + j] - y.client_funds_kr,
                        p.map(|p| p.assets_kr[k + j] - p.client_funds_kr),
                    ));
                    if y.client_funds_kr != 0 || p.is_some_and(|p| p.client_funds_kr != 0) {
                        out.push_str(&line(
                            "",
                            CLIENT_FUNDS,
                            None,
                            y.client_funds_kr,
                            p.map(|p| p.client_funds_kr),
                        ));
                    }
                    continue;
                }
                out.push_str(&line(
                    "",
                    title,
                    note,
                    y.assets_kr[k + j],
                    p.map(|p| p.assets_kr[k + j]),
                ));
            }
            if let Some(sum) = g.sum {
                let s_now: i64 = y.assets_kr[range.clone()].iter().sum();
                let s_then = p.map(|p| p.assets_kr[range.clone()].iter().sum());
                out.push_str(&line("summa", sum, None, s_now, s_then));
            }
        }
        k += g.posts.len();
    }
    out.push_str(&line(
        "total",
        TOTAL_ASSETS,
        None,
        y.total_assets_kr(),
        p.map(|p| p.total_assets_kr()),
    ));
    out.push_str(&row(
        "huvud",
        EQUITY_AND_LIABILITIES,
        None,
        None,
        then_none.clone(),
    ));
    out.push_str(&row(
        "rubrik",
        "Eget kapital",
        None,
        None,
        then_none.clone(),
    ));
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
        out.push_str(&row("", heading, None, None, then_none.clone()));
        for i in range.clone() {
            if y.equity_ore[i] != 0
                || p.is_some_and(|p| p.equity_ore[i] != 0)
                || i == equity::YEAR_RESULT
            {
                out.push_str(&line(
                    "",
                    names[i],
                    None,
                    y.equity_kr[i],
                    p.map(|p| p.equity_kr[i]),
                ));
            }
        }
        out.push_str(&line(
            "summa",
            sum,
            None,
            y.equity_kr[range.clone()].iter().sum(),
            p.map(|p| p.equity_kr[range.clone()].iter().sum()),
        ));
    }
    out.push_str(&line(
        "summa",
        "Summa eget kapital",
        None,
        y.total_equity_kr(),
        p.map(|p| p.total_equity_kr()),
    ));
    for (i, (title, _)) in LIABILITIES.iter().enumerate() {
        if y.liabilities_ore[i] != 0 || p.is_some_and(|p| p.liabilities_ore[i] != 0) {
            out.push_str(&line(
                "rubrik",
                title,
                None,
                y.liabilities_kr[i],
                p.map(|p| p.liabilities_kr[i]),
            ));
        }
    }
    out.push_str(&line(
        "total",
        TOTAL_EQUITY_AND_LIABILITIES,
        None,
        y.total_equity_and_liabilities_kr(),
        p.map(|p| p.total_equity_and_liabilities_kr()),
    ));
    out.push_str("</table></div>\n");
}

fn plain(name: &'static str) -> Concept {
    Concept {
        name,
        negate: false,
    }
}

fn management_report(r: &AnnualReport, t: Tagger, out: &mut String) {
    let text = &r.input.text;
    let y = r.current();
    let p0 = period_ctx(0);
    let b0 = balance_ctx(0);
    out.push_str("<div><h2>Förvaltningsberättelse</h2>\n<h3>Verksamheten</h3>\n");
    out.push_str("<h4>Allmänt om verksamheten</h4>\n");
    out.push_str(&format!(
        "<div>{}</div>\n",
        t.text(
            "se-gen-base:AllmantVerksamheten",
            &p0,
            &paras(&text.business)
        )
    ));
    let _ = writeln!(
        out,
        "<p>Bolaget har sitt säte i {}.</p>",
        t.text("se-cd-base:ForetagetsSate", &p0, &esc(text.seat.trim()))
    );
    if r.input.first_year {
        let _ = writeln!(
            out,
            "<p>Räkenskapsåret är bolagets första och omfattar perioden {} – {}.</p>",
            y.start, y.end
        );
    }
    if let Some(e) = &text.events {
        out.push_str("<h4>Väsentliga händelser under räkenskapsåret</h4>\n");
        out.push_str(&format!(
            "<div>{}</div>\n",
            t.text(
                "se-gen-base:VasentligaHandelserRakenskapsaret",
                &p0,
                &paras(e)
            )
        ));
    }

    out.push_str("<h3>Flerårsöversikt</h3>\n<table><tr><th>Belopp i kr</th>");
    let years = r.multi_year();
    for yr in years {
        let _ = write!(out, "<th class=\"b\">{}</th>", esc(&year_label(yr)));
    }
    out.push_str("</tr>\n");
    let line = |out: &mut String, title: &str, f: &dyn Fn(usize, &YearFigures) -> String| {
        let _ = write!(out, "<tr><td>{}</td>", esc(title));
        for (i, yr) in years.iter().enumerate() {
            let _ = write!(out, "<td class=\"b\">{}</td>", f(i, yr));
        }
        out.push_str("</tr>\n");
    };
    line(out, "Nettoomsättning", &|i, y| {
        t.amount(
            y.net_sales_kr(),
            Some((plain("se-gen-base:Nettoomsattning"), &period_ctx(i))),
        )
    });
    line(out, "Resultat efter finansiella poster", &|i, y| {
        t.amount(
            y.result_after_financial_kr(),
            Some((
                plain("se-gen-base:ResultatEfterFinansiellaPoster"),
                &period_ctx(i),
            )),
        )
    });
    line(out, "Soliditet (%)", &|i, y| {
        y.solidity_percent()
            .map(|s| t.percent(s, "se-gen-base:Soliditet", &balance_ctx(i)))
            .unwrap_or_else(|| "–".into())
    });
    out.push_str(
        "</table>\n<p>Soliditet: justerat eget kapital (eget kapital och 79,4 % av \
        obeskattade reserver) i procent av balansomslutningen.</p>\n",
    );
    if let Some(c) = &text.multi_year_comment {
        out.push_str(&format!(
            "<div>{}</div>\n",
            t.text("se-gen-base:KommentarFlerarsoversikt", &p0, &paras(c))
        ));
    }

    if !r.equity_changes.is_empty() {
        let opening = opening_ctx(r);
        out.push_str("<h3>Förändringar i eget kapital</h3>\n<table><tr><th>Belopp i kr</th>");
        for c in &r.equity_changes {
            let _ = write!(out, "<th class=\"b\">{}</th>", esc(c.post));
        }
        out.push_str("<th class=\"b\">Totalt</th></tr>\n");
        let total = |f: fn(&crate::report::EquityChange) -> i64| -> i64 {
            r.equity_changes.iter().map(f).sum()
        };
        let mut tr = |title: &str, class: &str, cells: Vec<String>, last: String| {
            let _ = write!(out, "{}<td>{}</td>", tr_open(class), esc(title));
            for c in cells {
                let _ = write!(out, "<td class=\"b\">{c}</td>");
            }
            let _ = writeln!(out, "<td class=\"b\">{last}</td></tr>");
        };
        let post_concept = |post: &str| concepts::balance(post);
        tr(
            "Belopp vid årets ingång",
            "",
            r.equity_changes
                .iter()
                .map(|c| {
                    t.amount(
                        c.opening,
                        post_concept(c.post).map(|k| (k, opening.as_str())),
                    )
                })
                .collect(),
            t.amount(
                total(|c| c.opening),
                Some((plain("se-gen-base:EgetKapital"), &opening)),
            ),
        );
        let amount_of = |c: &crate::report::EquityChange, k: ChangeKind| -> i64 {
            c.changes
                .iter()
                .filter(|(kind, _)| *kind == k)
                .map(|(_, v)| v)
                .sum()
        };
        for kind in ChangeKind::ALL {
            if !r.equity_changes.iter().any(|c| amount_of(c, kind) != 0) {
                continue;
            }
            tr(
                kind.title(),
                "",
                r.equity_changes
                    .iter()
                    .map(|c| {
                        t.amount(
                            amount_of(c, kind),
                            kind.concept(c.post).map(|n| (plain(n), p0.as_str())),
                        )
                    })
                    .collect(),
                t.amount(
                    r.equity_changes.iter().map(|c| amount_of(c, kind)).sum(),
                    kind.total_concept().map(|n| (plain(n), p0.as_str())),
                ),
            );
        }
        tr(
            "Årets resultat",
            "",
            r.equity_changes
                .iter()
                .map(|c| {
                    let tag = (c.post == "Årets resultat").then(|| {
                        (
                            plain("se-gen-base:ForandringEgetKapitalAretsResultatAretsResultat"),
                            p0.as_str(),
                        )
                    });
                    t.amount(c.result, tag)
                })
                .collect(),
            t.amount(
                total(|c| c.result),
                Some((
                    plain("se-gen-base:ForandringEgetKapitalTotaltAretsResultat"),
                    &p0,
                )),
            ),
        );
        tr(
            "Belopp vid årets utgång",
            "summa",
            r.equity_changes
                .iter()
                .map(|c| t.amount(c.closing, post_concept(c.post).map(|k| (k, b0.as_str()))))
                .collect(),
            t.amount(
                total(|c| c.closing),
                Some((plain("se-gen-base:EgetKapital"), &b0)),
            ),
        );
        out.push_str("</table>\n");
        if r.equity_changes
            .iter()
            .any(|c| amount_of(c, ChangeKind::Other) != 0)
        {
            out.push_str(
                "<p>Övriga förändringar är det som inte har kunnat föras till ett slag ur årets \
                 verifikationer.</p>\n",
            );
        }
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
                t.amount(*kr, concepts::balance(name).map(|c| (c, b0.as_str())))
            );
        }
    }
    let _ = writeln!(
        out,
        "<tr class=\"summa\"><td>Summa</td><td class=\"b\">{}</td></tr></table>",
        t.amount(
            r.free_equity_kr,
            Some((plain("se-gen-base:FrittEgetKapital"), &b0))
        )
    );
    out.push_str("<p>Styrelsen föreslår att medlen disponeras så att</p>\n<table>\n");
    if r.dividend_kr > 0 {
        let _ = writeln!(
            out,
            "<tr><td>till aktieägarna utdelas</td><td class=\"b\">{}</td></tr>",
            t.amount(
                r.dividend_kr,
                Some((plain("se-gen-base:ForslagDispositionUtdelning"), &b0))
            )
        );
    }
    let _ = writeln!(
        out,
        "<tr><td>i ny räkning balanseras</td><td class=\"b\">{}</td></tr>\n\
         <tr class=\"summa\"><td>Summa</td><td class=\"b\">{}</td></tr></table>",
        t.amount(
            r.carried_forward_kr,
            Some((
                plain("se-gen-base:ForslagDispositionBalanserasINyRakning"),
                &b0
            ))
        ),
        t.amount(
            r.free_equity_kr,
            Some((plain("se-gen-base:ForslagDisposition"), &b0))
        )
    );
    if let Some(s) = &text.dividend_statement {
        out.push_str(&format!(
            "<div>{}</div>\n",
            t.text(
                "se-gen-base:StyrelsensYttrandeVinstutdelning",
                &p0,
                &paras(s)
            )
        ));
    }
    out.push_str(
        "<p>Bolagets resultat och ställning i övrigt framgår av följande resultat- och \
        balansräkning med noter.</p>\n</div>\n",
    );
}

fn notes(r: &AnnualReport, t: Tagger, out: &mut String) {
    let p0 = period_ctx(0);
    let b0 = balance_ctx(0);
    let opening = opening_ctx(r);
    out.push_str("<div class=\"del\"><h2>Noter</h2>\n");
    for n in &r.notes {
        let _ = writeln!(out, "<h3>Not {} {}</h3>", n.number, esc(&n.title));
        match &n.body {
            NoteBody::Text(ps) => {
                let inner: String = ps.iter().map(|p| format!("<p>{}</p>\n", esc(p))).collect();
                if n.title == "Redovisningsprinciper" {
                    let _ = writeln!(
                        out,
                        "<div>{}</div>",
                        t.text("se-gen-base:RedovisningsVarderingsprinciper", &p0, &inner)
                    );
                } else {
                    out.push_str(&inner);
                }
            }
            NoteBody::Employees(count) => {
                let _ = writeln!(
                    out,
                    "<p>Medelantalet anställda under räkenskapsåret har varit {}.</p>",
                    t.count(count, "se-gen-base:MedelantaletAnstallda", &p0)
                );
            }
            NoteBody::Financial(rows) => {
                for f in rows {
                    let _ = writeln!(
                        out,
                        "<h4>{} ({})</h4>\n<table><tr><th>Belopp i kr</th><th class=\"b\">{}</th></tr>",
                        esc(&f.name),
                        f.account,
                        r.current().end
                    );
                    for (class, title, v) in [
                        ("", "Ingående anskaffningsvärden", f.opening),
                        ("", "Tillkommande tillgångar", f.additions),
                        ("", "Avgående tillgångar", -f.disposals),
                        ("summa", "Utgående anskaffningsvärden", f.closing()),
                        ("total", "Utgående redovisat värde", f.closing()),
                    ] {
                        let _ = writeln!(
                            out,
                            "{}<td>{}</td><td class=\"b\">{}</td></tr>",
                            tr_open(class),
                            title,
                            t.amount(v, None)
                        );
                    }
                    out.push_str("</table>\n");
                }
            }
            NoteBody::Assets(rows) => {
                for a in rows {
                    let accounts: Vec<String> =
                        a.accounts.iter().map(ToString::to_string).collect();
                    let _ = writeln!(
                        out,
                        "<h4>{} ({})</h4>\n<table><tr><th>Belopp i kr</th><th class=\"b\">{}</th></tr>",
                        esc(&a.name),
                        accounts.join(", "),
                        r.current().end
                    );
                    // Anskaffningsvärdena är debetbegrepp, avskrivningarna
                    // kreditbegrepp som visas negativa: deras faktavärden vänds.
                    for (row, ((title, _), v)) in
                        asset_posts::ROWS.iter().zip(a.values()).enumerate()
                    {
                        let (class, ctx) = match row {
                            0 | 4 => ("", opening.as_str()),
                            3 | 7 => ("summa", b0.as_str()),
                            8 => ("total", b0.as_str()),
                            _ => ("", p0.as_str()),
                        };
                        let cell = match a.post.and_then(|p| asset_posts::concept(p, row)) {
                            Some(name) => t.amount_as(v, &name, (4..=7).contains(&row), ctx),
                            None => t.amount(v, None),
                        };
                        let _ = writeln!(
                            out,
                            "{}<td>{}</td><td class=\"b\">{}</td></tr>",
                            tr_open(class),
                            esc(title),
                            cell
                        );
                    }
                    out.push_str("</table>\n");
                }
            }
        }
    }
    out.push_str("</div>\n");
}

fn signatures(r: &AnnualReport, t: Tagger, out: &mut String) {
    let s = &r.input.text.signing;
    let p0 = period_ctx(0);
    let date = match s.completed_on() {
        Some(d) => t.date("se-gen-base:UndertecknandeArsredovisningDatum", &p0, d),
        None => date_or_blank(None),
    };
    let _ = writeln!(
        out,
        "<div><h2>Underskrifter</h2>\n<p>{} den {date}</p>",
        esc(s.place.trim())
    );
    for p in &s.signers {
        let (given, family) = p
            .split_name()
            .unwrap_or_else(|| (p.name.clone(), String::new()));
        let inner = format!(
            "{} {}<br/>{}",
            t.member(
                "se-gen-base:UnderskriftHandlingTilltalsnamn",
                &p0,
                1,
                &esc(&given)
            ),
            t.member(
                "se-gen-base:UnderskriftHandlingEfternamn",
                &p0,
                2,
                &esc(&family)
            ),
            t.member("se-gen-base:UnderskriftHandlingRoll", &p0, 3, &esc(&p.role))
        );
        // Varje företrädares dag, som Bolagsverket kräver (kontroll 1214).
        let inner = match s.date_of(p) {
            Some(d) => format!(
                "{inner}<br/>{}",
                t.member("se-gen-base:UndertecknandeDatum", &p0, 4, &d.to_string())
            ),
            None => format!("{inner}<br/>{}", date_or_blank(None)),
        };
        let _ = writeln!(
            out,
            "<div class=\"underskrift\">{}</div>",
            t.tuple(
                "se-gaap-ext:UnderskriftArsredovisningForetradareTuple",
                &inner
            )
        );
    }
    out.push_str("</div>\n");
}

/// Fastställelseintyget (ÅRL 8 kap. 3 §) med taxonomins fasta texter. Samma
/// innehåll i HTML-sidan och i det separata iXBRL-dokumentet.
pub fn certificate(r: &AnnualReport, t: Tagger) -> Option<String> {
    let a = r.input.text.adoption.as_ref()?;
    let s = &r.input.text.signing;
    let i0 = "intyg";
    let p0 = period_ctx(0);
    let mut out = String::from("<div><h2>Fastställelseintyg</h2>\n<p>");
    let _ = write!(
        out,
        "{} den {}.</p>\n<p>",
        t.text(
            "se-comp-base:FaststallelseResultatBalansrakning",
            i0,
            ADOPTED
        ),
        t.date("se-comp-base:Arsstamma", i0, a.meeting)
    );
    let loss = r.free_equity_kr < 0;
    match &a.decision {
        None => out.push_str(&t.text(
            "se-comp-base:ArsstammaResultatDispositionGodkannaStyrelsensForslag",
            i0,
            if loss { APPROVED_LOSS } else { APPROVED_PROFIT },
        )),
        Some(d) => {
            out.push_str(&t.text(
                "se-comp-base:ArsstammaResultatDispositionInteGodkannaStyrelsensForslag",
                i0,
                if loss { REJECTED_LOSS } else { REJECTED_PROFIT },
            ));
            out.push(' ');
            out.push_str(&t.text(
                "se-comp-base:ArsstammaResultatDispositionBeslutstext",
                i0,
                &esc(d.trim()),
            ));
        }
    }
    let (given, family) = a
        .certifier
        .split_name()
        .unwrap_or_else(|| (a.certifier.name.clone(), String::new()));
    let date = match a.date {
        Some(d) => t.date("se-comp-base:UnderskriftFastallelseintygDatum", i0, d),
        None => date_or_blank(None),
    };
    let _ = write!(
        out,
        "</p>\n<p>{}</p>\n",
        t.text(
            "se-comp-base:IntygandeOriginalInnehall",
            i0,
            ORIGINAL_CONTENT
        )
    );
    let _ = write!(
        out,
        "<p>{} den {date}</p>\n<div class=\"underskrift\">{} {}<br/>{}</div>\n</div>\n",
        esc(s.place.trim()),
        t.text(
            "se-comp-base:UnderskriftFaststallelseintygForetradareTilltalsnamn",
            &p0,
            &esc(&given)
        ),
        t.text(
            "se-comp-base:UnderskriftFaststallelseintygForetradareEfternamn",
            &p0,
            &esc(&family)
        ),
        t.text(
            "se-comp-base:UnderskriftFaststallelseintygForetradareForetradarroll",
            &p0,
            &esc(&allowed_spelling(
                "se-comp-base:UnderskriftFaststallelseintygForetradareForetradarroll",
                &a.certifier.role
            ))
        ),
    );
    Some(out)
}

/// Årsredovisningen utan sidhuvud, med taggar när `t.ixbrl` är sant.
pub fn render(r: &AnnualReport, t: Tagger) -> String {
    let y = r.current();
    let p0 = period_ctx(0);
    let mut out = String::new();
    if !r.is_ok() && !t.ixbrl {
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
         <p>Räkenskapsåret {} – {}</p>\n<p>{}</p></div>",
        t.text(
            "se-cd-base:ForetagetsNamn",
            &p0,
            &esc(&r.input.company_name)
        ),
        t.text(
            "se-cd-base:Organisationsnummer",
            &p0,
            &esc(&r.input.org_number)
        ),
        t.date("se-cd-base:RakenskapsarForstaDag", &p0, y.start),
        t.date("se-cd-base:RakenskapsarSistaDag", &p0, y.end),
        issuer(r).1
    );
    management_report(r, t, &mut out);
    income_statement(r, t, &mut out);
    balance_sheet(r, t, &mut out);
    notes(r, t, &mut out);
    signatures(r, t, &mut out);
    out
}

/// Årsredovisningen som fragment (utan `<html>`), för insynen, med
/// fastställelseintyget när stämman har hållits.
pub fn body(r: &AnnualReport) -> String {
    let t = Tagger { ixbrl: false };
    let mut out = render(r, t);
    if let Some(c) = certificate(r, t) {
        out.push_str(&c);
    }
    out
}

/// Årsredovisningen som fristående sida.
pub fn page(r: &AnnualReport) -> String {
    let y = r.current();
    format!(
        "<!doctype html>\n<html lang=\"sv\">\n<head>\n<meta charset=\"utf-8\"/>\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"/>\n\
         <title>Årsredovisning {} {}</title>\n<style>{CSS}</style>\n</head>\n<body>\n{}</body>\n</html>\n",
        esc(&r.input.company_name),
        esc(&year_label(y)),
        body(r)
    )
}

/// `<tr>` med klass, eller utan attribut när klassen är tom: inline-XBRL kräver XHTML 1.1,
/// där ett tomt `class` inte är tillåtet.
fn tr_open(class: &str) -> String {
    if class.is_empty() {
        "<tr>".to_string()
    } else {
        format!("<tr class=\"{class}\">")
    }
}
