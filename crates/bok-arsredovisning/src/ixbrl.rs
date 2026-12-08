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
//! Värdelistorna (språk, redovisningsvaluta, beloppsformat, land för sätet
//! och vem som avger årsredovisningen, se [`html::enumerations`]) syns inte i
//! handlingen och står i `ix:hidden`, med domänmedlemmens QName som värde
//! (Extensible Enumerations 1.0). Fastställelseintygets fasta texter står
//! ordagrant som i taxonomin och syns i intyget.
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

fn document(title: &str, schema: &str, hidden: &str, resources: &str, body: &str) -> String {
    let mut ns = String::from(XMLNS);
    for (prefix, uri) in NAMESPACES {
        let _ = write!(ns, " xmlns:{prefix}=\"{uri}\"");
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<html {ns} xml:lang=\"sv\">\n<head>\n\
         <meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\"/>\n<title>{}</title>\n\
         <style type=\"text/css\">{CSS}</style>\n</head>\n<body>\n<div style=\"display:none\"><ix:header>\n{hidden}\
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
    let mut hidden = String::from("<ix:hidden>\n");
    for (name, member) in html::enumerations(r) {
        let _ = writeln!(
            hidden,
            "<ix:nonNumeric name=\"{name}\" contextRef=\"{}\">{member}</ix:nonNumeric>",
            period_ctx(0)
        );
    }
    hidden.push_str("</ix:hidden>\n");
    document(
        &title,
        ENTRY_POINT,
        &hidden,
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
        "",
        &resources,
        &format!("{header}{body}"),
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::figures::YearFigures;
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
                date: None,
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
    fn the_enumerations_are_hidden_and_the_new_issue_is_tagged() {
        let r = report();
        let t = Taxonomy::bundled();
        let doc = annual_report(&r);
        let header = &doc[doc.find("<ix:header>").unwrap()..doc.find("</ix:header>").unwrap()];
        for (name, member) in [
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
            (
                "se-gen-base:FinansiellRapportList",
                "se-mem-base:FinansiellRapportStyrelsenAvgerArsredovisningMember",
            ),
        ] {
            let fact = format!(
                "<ix:nonNumeric name=\"{name}\" contextRef=\"period0\">{member}</ix:nonNumeric>"
            );
            assert!(header.contains(&fact), "saknar {fact}");
        }
        assert!(header.starts_with("<ix:header>\n<ix:hidden>"));
        let c = check(&doc, ENTRY_POINT, &t);
        assert!(c.is_ok(), "{:#?}", c.problems);
        // Aktiekapitalet vid bildandet är en nyemission, i posten och totalt.
        for name in [
            "se-gen-base:ForandringEgetKapitalAktiekapitalNyemission",
            "se-gen-base:ForandringEgetKapitalTotaltNyemission",
        ] {
            assert_eq!(c.value(name, "period0"), Some(25_000.0), "{name}");
        }
        assert!(!doc.contains("Övriga förändringar"));
        assert_eq!(
            c.value("se-gen-base:KassaBankExklRedovisningsmedel", "balans0"),
            Some(192_499.0)
        );
        // En verkställande direktör bland undertecknarna ändrar vem som avger.
        let mut i = input();
        i.text.signing.signers[0].role = "Verkställande direktör".into();
        let vd = AnnualReport::build(i);
        assert_eq!(
            html::issuer(&vd).0,
            "se-mem-base:FinansiellRapportStyrelsenVerkstallandeDirektorenAvgerArsredovisningMember"
        );
        assert!(
            html::render(&vd, Tagger { ixbrl: false })
                .contains("Styrelsen och verkställande direktören avger följande årsredovisning.")
        );
    }

    #[test]
    fn every_fixed_text_and_enumeration_value_is_the_taxonomys() {
        let t = Taxonomy::bundled();
        for (name, text) in html::FIXED_TEXTS {
            let allowed = t.allowed_values(name).unwrap();
            assert!(allowed.iter().any(|v| v == text), "{name}: {text:?}");
        }
        // Alla tre som kan avge årsredovisningen.
        for role in ["Styrelseledamot", "Verkställande direktör", "Likvidator"] {
            let mut i = input();
            i.text.signing.signers[0].role = role.into();
            for (name, member) in html::enumerations(&AnnualReport::build(i)) {
                assert!(
                    t.allowed_values(name).unwrap().iter().any(|v| v == member),
                    "{name}: {member}"
                );
            }
        }
        // Företrädarens roll skrivs som i taxonomin även med små bokstäver.
        let mut r = report();
        if let Some(a) = r.input.text.adoption.as_mut() {
            a.certifier.role = "styrelseledamot".into();
        }
        let doc = certificate(&r).unwrap();
        assert!(doc.contains(">Styrelseledamot</ix:nonNumeric>"), "{doc}");
        let c = check(&doc, CERTIFICATE_ENTRY_POINT, &t);
        assert!(c.is_ok(), "{:#?}", c.problems);
        // En roll som taxonomin inte har stoppas av kontrollen.
        if let Some(a) = r.input.text.adoption.as_mut() {
            a.certifier.role = "Ordförande".into();
        }
        let c = check(&certificate(&r).unwrap(), CERTIFICATE_ENTRY_POINT, &t);
        assert!(
            c.problems.iter().any(|p| p.contains("Ordförande")),
            "{:#?}",
            c.problems
        );
    }

    /// Andra året: föregående års resultat balanseras, 50 000 kr delas ut,
    /// 5 000 kr redovisningsmedel, och inventarier på 1210, 1220 och 1250.
    fn second_year() -> AnnualReport {
        use crate::equity_changes::EquityEntry;
        use crate::testdata::{acc, bal, laptop, year};
        use bok_deklaration::catalog::Catalog;
        use bok_deklaration::{AccountBalance, AccountMap};
        let mut machine = laptop(2);
        machine.details.accounts.asset = acc(1210);
        machine.details.accounts.accumulated = acc(1219);
        let mut pc = laptop(3);
        pc.details.accounts.asset = acc(1250);
        pc.details.accounts.accumulated = acc(1259);
        let balances: Vec<AccountBalance> = vec![
            bal(1220, 10_800_000),
            bal(1229, -6_000_000),
            bal(1930, 15_300_000),
            bal(1990, 500_000),
            bal(2081, -2_500_000),
            bal(2091, -11_200_000),
            bal(2899, -500_000),
            bal(3001, -10_000_000),
            bal(7832, 3_600_000),
        ];
        let openings = vec![bal(2081, -2_500_000), bal(2099, -16_200_000)];
        let now = YearFigures::compute(
            d(2027, 1, 1),
            d(2027, 12, 31),
            // Blanketten för 2027 finns inte ännu; fälten är desamma.
            &Catalog::for_year_end(d(2026, 12, 31)).unwrap(),
            &AccountMap::ink2r_bas().unwrap(),
            &crate::equity::EquityMap::bas().unwrap(),
            &balances,
            &openings,
        )
        .unwrap();
        let mut i = input();
        i.years = vec![now, year()];
        i.first_year = false;
        i.assets = vec![laptop(1), machine, pc];
        i.text.multi_year_comment = Some("Försäljningen halverades.".into());
        i.equity_entries = vec![
            EquityEntry {
                lines: vec![(2099, -16_200_000), (2091, 16_200_000)],
            },
            EquityEntry {
                lines: vec![(2091, -5_000_000), (2898, 5_000_000)],
            },
            // Utbetalningen rör inte eget kapital och räknas inte.
            EquityEntry {
                lines: vec![(2898, -5_000_000), (1930, 5_000_000)],
            },
        ];
        AnnualReport::build(i)
    }

    #[test]
    fn a_second_year_tags_the_changes_the_client_funds_and_each_asset_post() {
        let r = second_year();
        assert!(r.is_ok(), "{:#?}", r.checks);
        assert!(r.warnings().is_empty(), "{:#?}", r.warnings());
        let t = Taxonomy::bundled();
        let doc = annual_report(&r);
        let mut c = check(&doc, ENTRY_POINT, &t);
        check_sums(&mut c, &t);
        assert!(c.is_ok(), "{:#?}", c.problems);
        let v = |name: &str, ctx: &str| c.value(&format!("se-gen-base:{name}"), ctx);
        assert_eq!(
            v(
                "ForandringEgetKapitalBalanseratResultatBalanserasNyRakning",
                "period0"
            ),
            Some(162_000.0)
        );
        assert_eq!(
            v(
                "ForandringEgetKapitalAretsResultatBalanserasNyRakning",
                "period0"
            ),
            Some(-162_000.0)
        );
        assert_eq!(
            v("ForandringEgetKapitalTotaltBalanserasNyRakning", "period0"),
            Some(0.0)
        );
        assert_eq!(
            v(
                "ForandringEgetKapitalBalanseratResultatUtdelning",
                "period0"
            ),
            Some(-50_000.0)
        );
        assert_eq!(
            v("ForandringEgetKapitalTotaltUtdelning", "period0"),
            Some(-50_000.0)
        );
        assert_eq!(
            v("KassaBankExklRedovisningsmedel", "balans0"),
            Some(153_000.0)
        );
        assert_eq!(v("Redovisningsmedel", "balans0"), Some(5_000.0));
        assert_eq!(v("Redovisningsmedel", "balans1"), Some(0.0));
        assert_eq!(
            v(
                "MaskinerAndraTekniskaAnlaggningarAnskaffningsvarden",
                "balans0"
            ),
            Some(36_000.0)
        );
        assert_eq!(
            v("MaskinerAndraTekniskaAnlaggningar", "balans0"),
            Some(16_000.0)
        );
        // 1220 och 1250 är samma post: en tabell och ett värde per begrepp.
        assert_eq!(
            v(
                "InventarierVerktygInstallationerAnskaffningsvarden",
                "balans0"
            ),
            Some(72_000.0)
        );
        assert_eq!(
            v(
                "InventarierVerktygInstallationerAnskaffningsvarden",
                "balans1"
            ),
            Some(72_000.0)
        );
        assert_eq!(
            v(
                "InventarierVerktygInstallationerForandringAvskrivningarAretsAvskrivningar",
                "period0"
            ),
            Some(24_000.0)
        );
        assert_eq!(
            v("InventarierVerktygInstallationer", "balans0"),
            Some(32_000.0)
        );
        assert!(doc.contains("<h4>Inventarier, verktyg och installationer (1220, 1250)</h4>"));
        assert!(doc.contains("<h4>Maskiner och andra tekniska anläggningar (1210)</h4>"));
        assert!(doc.contains("<td>Balanseras i ny räkning</td>"));
        assert!(doc.contains("<td>Utdelning</td>"));
        let plain = visible(&html::render(&r, Tagger { ixbrl: false }));
        let tagged = visible(&html::render(&r, Tagger { ixbrl: true }));
        assert_eq!(plain, tagged);
    }

    #[test]
    fn an_unclassified_change_and_an_untaggable_note_are_warned_about() {
        let mut i = input();
        i.equity_entries.clear();
        let mut patent = crate::testdata::laptop(2);
        patent.details.accounts.asset = crate::testdata::acc(1310);
        i.assets.push(patent);
        let r = AnnualReport::build(i);
        let w = r.warnings().join("\n");
        assert!(w.contains("kunde inte föras till ett slag"), "{w}");
        assert!(w.contains("hör inte till någon post"), "{w}");
        let doc = annual_report(&r);
        assert!(doc.contains("<td>Övriga förändringar</td>"));
        // Det otaggade står kvar synligt, och filen är ändå giltig.
        let c = check(&doc, ENTRY_POINT, &Taxonomy::bundled());
        assert!(c.is_ok(), "{:#?}", c.problems);
    }

    #[test]
    fn each_signer_has_a_tagged_date_and_the_report_is_dated_by_the_last() {
        let mut i = input();
        let first = i.text.signing.signers[0].clone();
        i.text.signing.signers = vec![
            Signer {
                date: Some(d(2027, 3, 10)),
                ..first.clone()
            },
            Signer {
                name: "Alex Prov".into(),
                date: Some(d(2027, 3, 12)),
                ..first
            },
        ];
        assert!(i.text.signing.undated().is_empty());
        let r = AnnualReport::build(i);
        let doc = annual_report(&r);
        for day in ["2027-03-10", "2027-03-12"] {
            assert!(
                doc.contains(&format!(
                    "<ix:nonNumeric name=\"se-gen-base:UndertecknandeDatum\" contextRef=\"period0\" order=\"4\">{day}</ix:nonNumeric>"
                )),
                "{day}"
            );
        }
        assert!(doc.contains(
            "name=\"se-gen-base:UndertecknandeArsredovisningDatum\" contextRef=\"period0\">2027-03-12<"
        ));
        let c = check(&doc, ENTRY_POINT, &Taxonomy::bundled());
        assert!(c.is_ok(), "{:?}", c.problems);
    }

    #[test]
    fn a_signer_without_a_date_is_named() {
        let mut i = input();
        i.text.signing.date = None;
        assert_eq!(i.text.signing.undated(), vec!["Kim Exempel"]);
        i.text.signing.date = Some(d(2027, 3, 10));
        assert!(i.text.signing.undated().is_empty());
        assert_eq!(i.text.signing.completed_on(), Some(d(2027, 3, 10)));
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
            "<ix:nonNumeric name=\"se-comp-base:IntygandeOriginalInnehall\" contextRef=\"intyg\">Jag intygar att innehållet i dessa elektroniska handlingar överensstämmer med originalen och att originalen undertecknats av samtliga personer som enligt lag ska underteckna dessa.</ix:nonNumeric>",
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
