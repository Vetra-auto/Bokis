//! Årsredovisningen som XHTML med inline-XBRL för digital inlämning till
//! Bolagsverket, och fastställelseintyget som eget dokument.
//!
//! Innehållet är exakt det som [`crate::html`] visar: samma renderare, med
//! taggarna påslagna. Taggarna följer taxonomin "Årsredovisning för
//! aktiebolag enligt K2-regelverket" (version 2024-09-12, ingångspunkten för
//! resultaträkning och förkortad balansräkning, `risab`) och
//! fastställelseintyget taxonomin "Fastställelseintyg för aktiebolags års-
//! och koncernredovisning" (version 2020-12-01, utan koncern, `rplc`).
//! Konventionerna följer taxonomier.se:s tillämpningsexempel: identifieraren
//! är organisationsnumret med schemat `http://www.bolagsverket.se`, beloppen
//! har `decimals="INF"` och `scale="0"`, ett faktavärde som är negativt
//! enligt begreppets saldotyp får `sign="-"`, och procent har `scale="-2"`.
//!
//! Kontexterna: `period0` (räkenskapsåret) och `balans0` (balansdagen), samma
//! för upp till tre föregående år (`period1`, `balans1` …), och `ingang`
//! (dagen före årets första dag) när föregående år inte finns i bokföringen.
//! Enheterna: `SEK`, `procent` och `antal` (båda `xbrli:pure`).
//!
//! Inlämningen till Bolagsverket ingår inte; den kräver avtal och görs av
//! företaget.

use std::fmt::Write as _;

use chrono::NaiveDate;

use crate::html::{self, CSS, Tagger, balance_ctx, esc, opening_ctx, period_ctx, year_label};
use crate::report::AnnualReport;
use crate::taxonomy::{CERTIFICATE_ENTRY_POINT, ENTRY_POINT, NAMESPACES};

/// Schemat för organisationsnumret i kontexterna.
pub const IDENTIFIER_SCHEME: &str = "http://www.bolagsverket.se";

const XMLNS: &str = "xmlns=\"http://www.w3.org/1999/xhtml\" \
    xmlns:ix=\"http://www.xbrl.org/2013/inlineXBRL\" \
    xmlns:ixt=\"http://www.xbrl.org/inlineXBRL/transformation/2010-04-20\" \
    xmlns:xbrli=\"http://www.xbrl.org/2003/instance\" \
    xmlns:link=\"http://www.xbrl.org/2003/linkbase\" \
    xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
    xmlns:iso4217=\"http://www.xbrl.org/2003/iso4217\"";

fn context(id: &str, org: &str, period: &str) -> String {
    format!(
        "<xbrli:context id=\"{id}\"><xbrli:entity><xbrli:identifier scheme=\"{IDENTIFIER_SCHEME}\">{}</xbrli:identifier>\
         </xbrli:entity><xbrli:period>{period}</xbrli:period></xbrli:context>\n",
        esc(org)
    )
}

fn duration(start: NaiveDate, end: NaiveDate) -> String {
    format!("<xbrli:startDate>{start}</xbrli:startDate><xbrli:endDate>{end}</xbrli:endDate>")
}

fn instant(d: NaiveDate) -> String {
    format!("<xbrli:instant>{d}</xbrli:instant>")
}

const UNITS: &str = "<xbrli:unit id=\"SEK\"><xbrli:measure>iso4217:SEK</xbrli:measure></xbrli:unit>\n\
    <xbrli:unit id=\"procent\"><xbrli:measure>xbrli:pure</xbrli:measure></xbrli:unit>\n\
    <xbrli:unit id=\"antal\"><xbrli:measure>xbrli:pure</xbrli:measure></xbrli:unit>\n";

fn document(title: &str, schema: &str, resources: &str, body: &str) -> String {
    let mut ns = String::from(XMLNS);
    for (prefix, uri) in NAMESPACES {
        let _ = write!(ns, " xmlns:{prefix}=\"{uri}\"");
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<html {ns} xml:lang=\"sv\">\n<head>\n\
         <meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\"/>\n<title>{}</title>\n\
         <style type=\"text/css\">{CSS}</style>\n</head>\n<body>\n<div style=\"display:none\"><ix:header>\n\
         <ix:references><link:schemaRef xlink:type=\"simple\" xlink:href=\"{schema}\"/></ix:references>\n\
         <ix:resources>\n{resources}</ix:resources>\n</ix:header></div>\n{body}</body>\n</html>\n",
        esc(title)
    )
}

/// Årsredovisningen som XHTML med inline-XBRL.
pub fn annual_report(r: &AnnualReport) -> String {
    let org = &r.input.org_number;
    let mut resources = String::new();
    for (i, y) in r.multi_year().iter().enumerate() {
        resources.push_str(&context(&period_ctx(i), org, &duration(y.start, y.end)));
        resources.push_str(&context(&balance_ctx(i), org, &instant(y.end)));
    }
    if opening_ctx(r) == "ingang" {
        let start = r.current().start;
        let before = start.pred_opt().unwrap_or(start);
        resources.push_str(&context("ingang", org, &instant(before)));
    }
    resources.push_str(UNITS);
    let title = format!(
        "Årsredovisning {} {}",
        r.input.company_name,
        year_label(r.current())
    );
    document(
        &title,
        ENTRY_POINT,
        &resources,
        &html::render(r, Tagger { ixbrl: true }),
    )
}

/// Fastställelseintyget som eget XHTML-dokument med inline-XBRL, när
/// texterna anger årsstämman. Kontexterna är räkenskapsåret (`period0`, för
/// namnen) och balansdagen (`intyg`, för intygandet).
pub fn certificate(r: &AnnualReport) -> Option<String> {
    let body = html::certificate(r, Tagger { ixbrl: true })?;
    let y = r.current();
    let org = &r.input.org_number;
    let resources = format!(
        "{}{}",
        context(&period_ctx(0), org, &duration(y.start, y.end)),
        context("intyg", org, &instant(y.end))
    );
    let header = format!(
        "<p>{} ({})<br/>Årsredovisning för räkenskapsåret {} – {}</p>\n",
        esc(&r.input.company_name),
        esc(org),
        y.start,
        y.end
    );
    let title = format!(
        "Fastställelseintyg {} {}",
        r.input.company_name,
        year_label(y)
    );
    Some(document(
        &title,
        CERTIFICATE_ENTRY_POINT,
        &resources,
        &format!("{header}{body}"),
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::ixbrl_check::{check, check_sums};
    use crate::taxonomy::Taxonomy;
    use crate::testdata::{d, input};
    use crate::text::{Adoption, Signer};

    fn report() -> AnnualReport {
        let mut i = input();
        i.text.adoption = Some(Adoption {
            meeting: d(2027, 5, 20),
            decision: None,
            certifier: Signer {
                name: "Kim Exempel".into(),
                role: "Styrelseledamot".into(),
                given_name: None,
                family_name: None,
            },
            date: Some(d(2027, 5, 25)),
        });
        AnnualReport::build(i)
    }

    /// Det synliga: taggar och blanksteg borta, så att bara tecknen jämförs.
    fn visible(markup: &str) -> String {
        let mut out = String::new();
        let mut in_tag = false;
        for c in markup.chars() {
            match c {
                '<' => in_tag = true,
                '>' => in_tag = false,
                c if !in_tag && !c.is_whitespace() => out.push(c),
                _ => {}
            }
        }
        out
    }

    #[test]
    fn the_tagged_report_passes_the_offline_checks() {
        let r = report();
        let t = Taxonomy::bundled();
        let doc = annual_report(&r);
        let mut c = check(&doc, ENTRY_POINT, &t);
        check_sums(&mut c, &t);
        assert!(c.is_ok(), "{:#?}", c.problems);
        assert!(c.facts > 40, "{}", c.facts);
        assert_eq!(
            c.value("se-gen-base:Nettoomsattning", "period0"),
            Some(200_000.0)
        );
        // Kostnader visas negativa men lagras positiva (debetbegrepp).
        assert_eq!(
            c.value("se-gen-base:OvrigaExternaKostnader", "period0"),
            Some(30_000.0)
        );
        assert_eq!(
            c.value("se-gen-base:AretsResultat", "period0"),
            Some(162_000.0)
        );
        assert_eq!(
            c.value("se-gen-base:Aktiekapital", "balans0"),
            Some(25_000.0)
        );
        assert_eq!(c.value("se-gen-base:Aktiekapital", "ingang"), Some(0.0));
        assert_eq!(c.value("se-gen-base:Soliditet", "balans0"), Some(0.85));
        assert_eq!(
            c.value("se-gen-base:MedelantaletAnstallda", "period0"),
            Some(0.0)
        );
        assert_eq!(
            c.value(
                "se-gen-base:InventarierVerktygInstallationerAvskrivningar",
                "balans0"
            ),
            Some(8_000.0)
        );
        assert!(doc.contains(
            "<xbrli:identifier scheme=\"http://www.bolagsverket.se\">559000-0005</xbrli:identifier>"
        ));
        assert!(doc.contains(
            "<xbrli:startDate>2026-04-27</xbrli:startDate><xbrli:endDate>2026-12-31</xbrli:endDate>"
        ));
        assert!(
            doc.contains("<xbrli:instant>2026-04-26</xbrli:instant>"),
            "ingången"
        );
        assert!(doc.contains("−<ix:nonFraction name=\"se-gen-base:OvrigaExternaKostnader\""));
        assert!(
            doc.contains(
                "<ix:tuple name=\"se-gaap-ext:UnderskriftArsredovisningForetradareTuple\">"
            )
        );
        assert!(
            !doc.contains("Fastställelseintyg</h2>"),
            "intyget är ett eget dokument"
        );
    }

    #[test]
    fn html_and_ixbrl_show_the_same() {
        let r = report();
        let plain = visible(&html::render(&r, Tagger { ixbrl: false }));
        let tagged = visible(&html::render(&r, Tagger { ixbrl: true }));
        assert_eq!(plain, tagged);
        let c1 = visible(&html::certificate(&r, Tagger { ixbrl: false }).unwrap());
        let c2 = visible(&html::certificate(&r, Tagger { ixbrl: true }).unwrap());
        assert_eq!(c1, c2);
    }

    #[test]
    fn the_certificate_is_its_own_document() {
        let r = report();
        let doc = certificate(&r).unwrap();
        let c = check(&doc, CERTIFICATE_ENTRY_POINT, &Taxonomy::bundled());
        assert!(c.is_ok(), "{:#?}", c.problems);
        for needle in [
            "Jag intygar att resultaträkningen och balansräkningen har fastställts på årsstämma</ix:nonNumeric>",
            "name=\"se-comp-base:Arsstamma\" contextRef=\"intyg\">2027-05-20<",
            "Årsstämman beslöt att godkänna styrelsens förslag till vinstdisposition.",
            "name=\"se-comp-base:UnderskriftFaststallelseintygForetradareTilltalsnamn\" contextRef=\"period0\">Kim<",
        ] {
            assert!(doc.contains(needle), "saknar {needle:?}");
        }
        let mut no_meeting = input();
        no_meeting.text.adoption = None;
        assert!(certificate(&AnnualReport::build(no_meeting)).is_none());
    }

    #[test]
    fn a_wrong_tag_is_caught() {
        let doc = annual_report(&report()).replace(
            "se-gen-base:Nettoomsattning\"",
            "se-gen-base:Nettoomsattningen\"",
        );
        let c = check(&doc, ENTRY_POINT, &Taxonomy::bundled());
        assert!(
            c.problems
                .iter()
                .any(|p| p.contains("Nettoomsattningen finns inte"))
        );
    }
}
