//! Hela årsredovisningen: förvaltningsberättelse, resultaträkning,
//! balansräkning, noter, underskrifter och fastställelseintyg, med
//! kontrollerna.
//!
//! Förvaltningsberättelsen har K2:s rubriker för aktiebolag (punkt 4.9):
//! verksamheten (allmänt, med sätet, och väsentliga händelser),
//! flerårsöversikt (punkt 5.5: nettoomsättning, resultat efter finansiella
//! poster och soliditet för året och upp till tre föregående år),
//! förändringar i eget kapital (ÅRL 6 kap. 2 § andra stycket) och
//! resultatdisposition (6 kap. 2 § första stycket, K2 punkt 5.8: summan av
//! fritt eget kapital, i hela kronor).

use std::collections::BTreeMap;

use bok_core::AccountNumber;
use bok_inventarier::Asset;

use crate::equity::{self, EquityMap, RESTRICTED};
use crate::equity_changes::{self, ChangeKind, EquityEntry};
use crate::figures::YearFigures;
use crate::notes::{self, Note};
use crate::text::ReportText;

/// Det som behövs för att ta fram årsredovisningen.
#[derive(Debug, Clone)]
pub struct ReportInput {
    /// Företagets namn.
    pub company_name: String,
    /// Organisationsnumret.
    pub org_number: String,
    /// Räkenskapsåren, det aktuella först och sedan bakåt (högst fyra används).
    pub years: Vec<YearFigures>,
    /// Inventarieregistret.
    pub assets: Vec<Asset>,
    /// Kontonamnen vid årets slut, för noterna.
    pub account_names: BTreeMap<AccountNumber, String>,
    /// Styrelsens texter.
    pub text: ReportText,
    /// Är det bolagets första räkenskapsår?
    pub first_year: bool,
    /// Årets verifikationer som rör eget kapital (2080–2099), utom ingående
    /// balanser, för förändringarna i eget kapital per slag.
    pub equity_entries: Vec<EquityEntry>,
    /// Rörelserna på kontona för finansiella anläggningstillgångar
    /// (1300–1399), för noten.
    pub financial_assets: Vec<notes::FinancialMovement>,
}

/// En kontroll av årsredovisningen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    /// Vad som kontrolleras.
    pub name: String,
    /// `None` när kontrollen gick igenom, annars vad som är fel.
    pub problem: Option<String>,
}

/// Förändringar i eget kapital för en post, i hela kronor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquityChange {
    /// Postens namn.
    pub post: &'static str,
    /// Belopp vid årets ingång.
    pub opening: i64,
    /// Förändringar under året utöver årets resultat: resultatdisposition,
    /// nyemission, aktieägartillskott, utdelning med mera.
    pub other: i64,
    /// Samma förändringar per slag; summan är `other`.
    pub changes: Vec<(ChangeKind, i64)>,
    /// Årets resultat (bara för posten Årets resultat).
    pub result: i64,
    /// Belopp vid årets utgång.
    pub closing: i64,
}

/// Årsredovisningen, färdig att visa.
#[derive(Debug, Clone)]
pub struct AnnualReport {
    /// Indata.
    pub input: ReportInput,
    /// Förändringar i eget kapital, poster med belopp.
    pub equity_changes: Vec<EquityChange>,
    /// Summan av fritt eget kapital i hela kronor.
    pub free_equity_kr: i64,
    /// Föreslagen utdelning i hela kronor.
    pub dividend_kr: i64,
    /// Det som balanseras i ny räkning.
    pub carried_forward_kr: i64,
    /// Noterna.
    pub notes: Vec<Note>,
    /// Notnumret för anläggningstillgångarna, som balansräkningen hänvisar till.
    pub asset_note: Option<u32>,
    /// Kontrollerna.
    pub checks: Vec<Check>,
    /// Vad som återstår i bokföringen innan årsredovisningen skrivs under:
    /// öppna perioder, obeslutade förslag, obokförd skatt. Fylls i av den som
    /// har bokföringen; de visas bland upplysningarna.
    pub readiness: Vec<String>,
}

fn check(name: &str, problem: Option<String>) -> Check {
    Check {
        name: name.into(),
        problem,
    }
}

impl AnnualReport {
    /// Tar fram årsredovisningen ur indata.
    pub fn build(input: ReportInput) -> AnnualReport {
        let current = &input.years[0];
        let result_kr = current.result_kr();
        let posts: Vec<&'static str> = equity::posts().collect();
        let result_of = |i: usize| {
            if i == equity::YEAR_RESULT {
                result_kr
            } else {
                0
            }
        };
        let other_kr: Vec<i64> = (0..posts.len())
            .map(|i| current.equity_kr[i] - current.opening_equity_kr[i] - result_of(i))
            .collect();
        let split = match EquityMap::bas() {
            Ok(map) => equity_changes::split(&input.equity_entries, &map, &other_kr),
            Err(_) => other_kr
                .iter()
                .map(|o| vec![(ChangeKind::Other, *o)])
                .collect(),
        };
        let equity_changes: Vec<EquityChange> = posts
            .iter()
            .enumerate()
            .zip(split)
            .map(|((i, post), changes)| EquityChange {
                post,
                opening: current.opening_equity_kr[i],
                other: other_kr[i],
                changes,
                result: result_of(i),
                closing: current.equity_kr[i],
            })
            .filter(|c| c.opening != 0 || c.other != 0 || c.result != 0 || c.closing != 0)
            .collect();
        let free_equity_kr: i64 = current.equity_kr[RESTRICTED.len()..].iter().sum();
        let dividend_kr = input.text.dividend_kr;
        let (notes, asset_note) = notes::build(
            &input.text,
            &input.assets,
            current.start,
            current.end,
            &input.account_names,
            &input.financial_assets,
        );
        let mut report = AnnualReport {
            input,
            equity_changes,
            free_equity_kr,
            dividend_kr,
            carried_forward_kr: free_equity_kr - dividend_kr,
            notes,
            asset_note,
            checks: Vec::new(),
            readiness: Vec::new(),
        };
        report.checks = report.run_checks();
        report
    }

    /// Det aktuella räkenskapsåret.
    pub fn current(&self) -> &YearFigures {
        &self.input.years[0]
    }

    /// Föregående räkenskapsår, om det finns i bokföringen.
    pub fn prior(&self) -> Option<&YearFigures> {
        self.input.years.get(1)
    }

    /// Åren i flerårsöversikten: det aktuella och upp till tre föregående.
    pub fn multi_year(&self) -> &[YearFigures] {
        &self.input.years[..self.input.years.len().min(4)]
    }

    /// Sant om alla kontroller gick igenom.
    pub fn is_ok(&self) -> bool {
        self.checks.iter().all(|c| c.problem.is_none())
    }

    fn run_checks(&self) -> Vec<Check> {
        let y = self.current();
        let mut out = Vec::new();
        let ore_balanced = y.ink2r_assets_ore == y.ink2r_equity_and_liabilities_ore;
        let kr_balanced = y.total_assets_kr() == y.total_equity_and_liabilities_kr();
        out.push(check(
            "Balansräkningen balanserar",
            (!ore_balanced || !kr_balanced).then(|| {
                format!(
                    "tillgångar {} kr, eget kapital och skulder {} kr (i öre {} mot {})",
                    y.total_assets_kr(),
                    y.total_equity_and_liabilities_kr(),
                    y.ink2r_assets_ore,
                    y.ink2r_equity_and_liabilities_ore
                )
            }),
        ));
        let rr_ore: i64 = y.income_ore.iter().sum();
        out.push(check(
            "Resultaträkningens årets resultat stämmer med resultatkontona",
            (rr_ore != y.result_ore).then(|| {
                format!(
                    "posterna summerar till {rr_ore} öre men resultatkontona ger {} öre",
                    y.result_ore
                )
            }),
        ));
        out.push(check(
            "Årets resultat är detsamma i resultat- och balansräkningen",
            (y.equity_kr[equity::YEAR_RESULT] != y.result_kr()).then(|| {
                format!(
                    "{} kr i balansräkningen, {} kr i resultaträkningen",
                    y.equity_kr[equity::YEAR_RESULT],
                    y.result_kr()
                )
            }),
        ));
        let equity_ore: i64 = y.equity_ore.iter().sum();
        let changes_closing: i64 = self.equity_changes.iter().map(|c| c.closing).sum();
        out.push(check(
            "Eget kapital går ihop: posterna, INK2R och förändringarna",
            (equity_ore != y.ink2r_equity_ore || changes_closing != y.total_equity_kr()).then(|| {
                format!(
                    "posterna {equity_ore} öre, INK2R 2.27–2.28 {} öre; förändringarna slutar på {changes_closing} kr mot {} kr",
                    y.ink2r_equity_ore,
                    y.total_equity_kr()
                )
            }),
        ));
        out.push(check(
            "Resultatdispositionen ryms i det fria egna kapitalet",
            (self.dividend_kr > 0 && self.dividend_kr > self.free_equity_kr).then(|| {
                format!(
                    "utdelningen {} kr är större än fritt eget kapital {} kr",
                    self.dividend_kr, self.free_equity_kr
                )
            }),
        ));
        if let Some(n) = self.asset_note {
            let note_value: i64 = self
                .notes
                .iter()
                .find(|x| x.number == n)
                .map(|x| match &x.body {
                    notes::NoteBody::Assets(rows) => rows
                        .iter()
                        .filter(|r| r.is_tangible())
                        .map(|r| r.book_value())
                        .sum(),
                    notes::NoteBody::Text(_)
                    | notes::NoteBody::Employees(_)
                    | notes::NoteBody::Financial(_) => 0,
                })
                .unwrap_or(0);
            let br = y.assets_kr[1];
            out.push(check(
                "Inventarieregistret stämmer med materiella anläggningstillgångar",
                (note_value.abs_diff(br) > 1)
                    .then(|| format!("noten ger {note_value} kr, balansräkningen {br} kr")),
            ));
        }
        if let Some(prior) = self.prior() {
            let (now, then) = (y.net_sales_kr(), prior.net_sales_kr());
            let big_change = then != 0 && (now - then).abs() * 100 > then.abs() * 30;
            out.push(check(
                "Flerårsöversikten kommenterar en nettoomsättning som varierar mer än 30 procent",
                (big_change && self.input.text.multi_year_comment.is_none())
                    .then(|| format!("från {then} kr till {now} kr utan kommentar (K2 punkt 5.5)")),
            ));
        }
        let signing = &self.input.text.signing;
        let early: Vec<String> = signing
            .signers
            .iter()
            .filter_map(|s| {
                let d = signing.date_of(s)?;
                (d <= y.end).then(|| format!("{} {d}", s.name))
            })
            .collect();
        out.push(check(
            "Underskrifterna är daterade efter räkenskapsårets slut",
            (!early.is_empty()).then(|| {
                format!(
                    "året slutar {}, men {} är daterad då eller tidigare",
                    y.end,
                    early.join(", ")
                )
            }),
        ));
        if let Some(a) = &self.input.text.adoption {
            let signed = signing.completed_on();
            out.push(check(
                "Årsstämman hålls efter underskrifterna",
                match signed {
                    Some(d) if a.meeting < d => {
                        Some(format!("stämman {} är före underskrifterna {d}", a.meeting))
                    }
                    _ if a.meeting <= y.end => Some(format!(
                        "stämman {} är inte efter räkenskapsårets slut {}",
                        a.meeting, y.end
                    )),
                    _ => None,
                },
            ));
            out.push(check(
                "Fastställelseintyget är daterat på eller efter stämman",
                a.date
                    .filter(|d| *d < a.meeting)
                    .map(|d| format!("intyget är daterat {d}, stämman hölls {}", a.meeting)),
            ));
        }
        out.push(check(
            "Motiverat yttrande när utdelning föreslås",
            (self.dividend_kr > 0 && self.input.text.dividend_statement.is_none())
                .then(|| "utdelning föreslås utan yttrande enligt ABL 18 kap. 4 §".to_string()),
        ));
        out
    }

    /// Upplysningar från kontokopplingen som granskaren bör se, men som inte
    /// stoppar årsredovisningen.
    pub fn warnings(&self) -> Vec<String> {
        let mut out = self.readiness.clone();
        out.extend(self.current().warnings.iter().cloned());
        let y = self.current();
        let share_capital = y.equity_kr[0];
        let equity = y.total_equity_kr();
        if share_capital > 0 && equity * 2 < share_capital {
            out.push(format!(
                "Eget kapital, {} kr, är mindre än hälften av aktiekapitalet, {} kr. Styrelsen ska då \
                 genast upprätta en kontrollbalansräkning och låta revisorn granska den \
                 (ABL 25 kap. 13 §). Vissa justeringar får göras i den (25 kap. 14 §).",
                crate::amounts::kr_text(equity),
                crate::amounts::kr_text(share_capital)
            ));
        }
        let other: i64 = self
            .equity_changes
            .iter()
            .flat_map(|c| &c.changes)
            .filter(|(k, _)| *k == ChangeKind::Other)
            .map(|(_, v)| v.abs())
            .sum();
        if other != 0 {
            out.push(format!(
                "Förändringar i eget kapital på sammanlagt {} kr kunde inte föras till ett slag \
                 (nyemission, utdelning, aktieägartillskott, balansering i ny räkning …) ur årets \
                 verifikationer. De visas som övriga förändringar och taggas inte i iXBRL-filen, \
                 eftersom taxonomin för K2 saknar begrepp för det.",
                crate::amounts::kr_text(other)
            ));
        }
        for c in &self.equity_changes {
            for (k, v) in &c.changes {
                if *k != ChangeKind::Other && *v != 0 && k.concept(c.post).is_none() {
                    out.push(format!(
                        "{} på {} kr i posten {} har inget begrepp i taxonomin och taggas inte i \
                         iXBRL-filen.",
                        k.title(),
                        crate::amounts::kr_text(*v),
                        c.post
                    ));
                }
            }
        }
        out.extend(notes::untagged_asset_warnings(&self.notes));
        out
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::testdata::{input, year};

    #[test]
    fn the_first_year_adds_up() {
        let y = year();
        // Försäljning 200 000 − programvara 30 000,49 − avskrivning 8 000.
        assert_eq!(y.result_ore, 16_199_951);
        assert_eq!(y.result_kr(), 162_000);
        assert_eq!(y.net_sales_kr(), 200_000);
        assert_eq!(y.income_kr[6], -30_000, "övriga externa kostnader");
        assert_eq!(y.income_kr[8], -8_000, "avskrivningar");
        assert_eq!(y.total_assets_kr(), y.total_equity_and_liabilities_kr());
        assert_eq!(y.assets_kr[1], 28_000, "materiella anläggningstillgångar");
        assert_eq!(y.equity_kr[0], 25_000, "aktiekapital");
        assert_eq!(y.equity_kr[equity::YEAR_RESULT], 162_000);
        assert_eq!(y.solidity_percent(), Some(85));

        let r = AnnualReport::build(input());
        assert!(r.is_ok(), "{:?}", r.checks);
        assert_eq!(r.free_equity_kr, 162_000);
        assert_eq!(r.carried_forward_kr, 162_000);
        assert_eq!(r.asset_note, Some(3));
        let changes: Vec<(&str, i64, i64, i64)> = r
            .equity_changes
            .iter()
            .map(|c| (c.post, c.opening, c.other, c.closing))
            .collect();
        assert_eq!(
            changes,
            vec![
                ("Aktiekapital", 0, 25_000, 25_000),
                ("Årets resultat", 0, 0, 162_000)
            ]
        );
        // Aktiekapitalet vid bildandet är en nyemission.
        assert_eq!(
            r.equity_changes[0].changes,
            vec![(ChangeKind::NewIssue, 25_000)]
        );
        assert!(r.warnings().is_empty(), "{:?}", r.warnings());
        // Utan verifikationerna går förändringen inte att föra till ett slag.
        let mut without = input();
        without.equity_entries.clear();
        let w = AnnualReport::build(without);
        assert_eq!(
            w.equity_changes[0].changes,
            vec![(ChangeKind::Other, 25_000)]
        );
        assert!(
            w.warnings().iter().any(|x| x.contains("25\u{a0}000 kr")),
            "{:?}",
            w.warnings()
        );
    }

    #[test]
    fn the_checks_catch_a_dividend_that_does_not_fit() {
        let mut i = input();
        i.text.dividend_kr = 200_000;
        let r = AnnualReport::build(i);
        assert!(!r.is_ok());
        let failed: Vec<&str> = r
            .checks
            .iter()
            .filter(|c| c.problem.is_some())
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(
            failed,
            vec![
                "Resultatdispositionen ryms i det fria egna kapitalet",
                "Motiverat yttrande när utdelning föreslås"
            ]
        );
    }

    #[test]
    fn the_page_has_every_part_and_escapes_text() {
        let r = AnnualReport::build(input());
        let html = crate::html::page(&r);
        for needle in [
            "<h1>Årsredovisning för Exempelbolaget &lt;AB&gt;</h1>",
            "<h2>Förvaltningsberättelse</h2>",
            "Bolaget har sitt säte i Exempelstad.",
            "Räkenskapsåret är bolagets första och omfattar perioden 2026-04-27 – 2026-12-31.",
            "<h3>Flerårsöversikt</h3>",
            "<h3>Förändringar i eget kapital</h3>",
            "<h3>Resultatdisposition</h3>",
            "<h2>Resultaträkning</h2>",
            "Rörelseresultat",
            "<h2>Balansräkning</h2>",
            "SUMMA TILLGÅNGAR",
            "<h3>Not 1 Redovisningsprinciper</h3>",
            "Inventarier, verktyg och installationer (1220) skrivs av linjärt över 3 år.",
            "<h3>Not 2 Medelantal anställda</h3>",
            "<h3>Not 3 Materiella anläggningstillgångar</h3>",
            "<h2>Underskrifter</h2>",
            "Kim Exempel<br/>Styrelseledamot",
            "162\u{a0}000",
            "\u{2212}30\u{a0}000",
        ] {
            assert!(html.contains(needle), "saknar {needle:?}");
        }
        assert!(
            !html.contains("Fastställelseintyg"),
            "utan stämma inget intyg"
        );
        assert!(
            !html.contains("Finansiella poster"),
            "tomma grupper utelämnas (K2 punkt 3.5)"
        );
        assert!(!html.contains("class=\"utkast\""));
        assert!(!html.contains("<script"));
    }

    #[test]
    fn the_adoption_certificate_follows_the_meeting() {
        let mut i = input();
        i.text.adoption = Some(crate::text::Adoption {
            meeting: crate::testdata::d(2027, 5, 20),
            decision: None,
            certifier: crate::text::Signer {
                name: "Kim Exempel".into(),
                role: "Styrelseledamot".into(),
                given_name: None,
                family_name: None,
                date: None,
            },
            date: None,
        });
        let html = crate::html::page(&AnnualReport::build(i));
        assert!(
            html.contains("har fastställts på årsstämma den 2027-05-20."),
            "{html}"
        );
        assert!(
            html.contains(
                "Årsstämman beslöt att godkänna styrelsens förslag till vinstdisposition."
            )
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod checks_and_notes {
    use super::*;
    use crate::testdata::{d, input};

    fn problem(r: &AnnualReport, name: &str) -> Option<String> {
        r.checks
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("ingen kontroll {name}"))
            .problem
            .clone()
    }

    fn certifier() -> crate::text::Signer {
        crate::text::Signer {
            name: "Kim Exempel".into(),
            role: "Styrelseledamot".into(),
            given_name: None,
            family_name: None,
            date: None,
        }
    }

    #[test]
    fn signatures_meeting_and_certificate_come_in_order_after_the_year() {
        let mut i = input();
        i.text.signing.date = Some(d(2026, 12, 31));
        let r = AnnualReport::build(i.clone());
        assert!(problem(&r, "Underskrifterna är daterade efter räkenskapsårets slut").is_some());
        assert!(!r.is_ok());

        i.text.signing.date = Some(d(2027, 3, 10));
        i.text.adoption = Some(crate::text::Adoption {
            meeting: d(2027, 3, 1),
            decision: None,
            certifier: certifier(),
            date: Some(d(2027, 2, 1)),
        });
        let r = AnnualReport::build(i.clone());
        assert!(problem(&r, "Underskrifterna är daterade efter räkenskapsårets slut").is_none());
        let meeting = problem(&r, "Årsstämman hålls efter underskrifterna").unwrap();
        assert!(meeting.contains("2027-03-01"), "{meeting}");
        assert!(problem(&r, "Fastställelseintyget är daterat på eller efter stämman").is_some());

        i.text.adoption = Some(crate::text::Adoption {
            meeting: d(2027, 5, 20),
            decision: None,
            certifier: certifier(),
            date: Some(d(2027, 5, 20)),
        });
        let r = AnnualReport::build(i);
        assert!(r.is_ok(), "{:?}", r.checks);
    }

    #[test]
    fn equity_below_half_the_share_capital_asks_for_a_control_balance_sheet() {
        let ok = AnnualReport::build(input());
        assert!(
            !ok.warnings()
                .iter()
                .any(|w| w.contains("kontrollbalansräkning"))
        );
        let mut r = AnnualReport::build(input());
        // Ett års förlust som äter upp mer än halva aktiekapitalet.
        let y = &mut r.input.years[0];
        y.equity_kr = vec![25_000, 0, 0, 0, 0, 0, 0, -15_000];
        let warnings = r.warnings();
        let w = warnings
            .iter()
            .find(|w| w.contains("kontrollbalansräkning"))
            .expect("varning");
        assert!(
            w.contains("10\u{a0}000 kr") && w.contains("25\u{a0}000 kr"),
            "{w}"
        );
    }

    #[test]
    fn a_deposit_outside_the_register_gets_its_own_note() {
        let mut i = input();
        i.financial_assets = vec![
            notes::FinancialMovement {
                account: crate::testdata::acc(1380),
                name: "Andra långfristiga fordringar".into(),
                opening_ore: 0,
                debit_ore: 1_500_000,
                credit_ore: 0,
            },
            notes::FinancialMovement {
                account: crate::testdata::acc(1930),
                name: "Företagskonto".into(),
                opening_ore: 0,
                debit_ore: 100,
                credit_ore: 0,
            },
        ];
        let r = AnnualReport::build(i);
        let note = r
            .notes
            .iter()
            .find(|n| n.title == "Finansiella anläggningstillgångar")
            .expect("noten");
        let notes::NoteBody::Financial(rows) = &note.body else {
            panic!("fel slags not");
        };
        assert_eq!(rows.len(), 1, "bara 1300–1399");
        assert_eq!(rows[0].closing(), 15_000);
        let html = crate::html::page(&r);
        assert!(
            html.contains("Andra långfristiga fordringar (1380)"),
            "{html}"
        );
        assert!(
            r.is_ok(),
            "noten rör inte inventariekontrollen: {:?}",
            r.checks
        );
    }
}
