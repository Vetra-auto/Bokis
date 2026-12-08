//! Momsrapporten: bokförda belopp per ruta i momsdeklarationen.
//!
//! Vilken ruta ett konto hör till är data, inte kod: kontoplanens momskod
//! (`kontoplan.momskod`) är rutans nummer, till exempel `10` för utgående
//! moms 25 % eller `48` för ingående moms. Rapporten summerar de bokförda
//! raderna i perioden per momskod, med det tecken rutan har i blanketten.
//! Ruta 49 räknas fram: utgående moms (10–12, 30–32, 60–62) minus ingående
//! moms (48).
//!
//! Konton med momskod 49 (normalt 2650, redovisningskonto för moms) markerar
//! momsavräkningen. Verifikationer med en sådan rad räknas inte med, annars
//! skulle avräkningen nolla rapporten.
//!
//! Vinstmarginalbeskattning (ruta 07): beskattningsunderlaget är
//! vinstmarginalen minskad med momsen på den (ML 2023:200 20 kap. 11 och
//! 14 §§, för resebyråer 19 kap. 5 §). Försäljningskontot (utan momsen, som
//! bokförs på ett konto med ruta 10–12) och inköpskontot för varorna får båda
//! momskod 07; inköpet i debet minskar rutan, så summan blir marginalen utan
//! moms. En negativ marginal redovisas som 0 kronor, som Skatteverket anger,
//! och rapporten säger till.
//!
//! Trepartshandel (rutorna 37 och 38): mellanmannens inköp (debet) och
//! försäljning (kredit) redovisas utan utgående moms. Beloppen i rutorna 35,
//! 38 och 39 ska också med i den periodiska sammanställningen, och rapporten
//! påminner om det.
//!
//! En momsavräkning kan också bokföras utan redovisningskontot, direkt mot
//! skattekontot (1630) eller en momsfordran (1650): en verifikation som bara
//! har momsrader i avräkningens riktning (utgående moms i debet, ingående i
//! kredit) och en motpost på ett konto 1600–1699 räknas också som avräkning.
//!
//! Rapporten säger till när ett intäkts- eller momskonto (3000–3699,
//! 2610–2649) har bokförda belopp men ingen momskod, och gör Skatteverkets
//! parkontroller: underlag utan moms, moms utan underlag och moms som är mer
//! än 25 % av underlaget.
//!
//! En inlämnad deklaration registreras (`moms.deklarerad`) med rutorna som de
//! lämnades. Ändras bokföringen i perioden efteråt säger rapporten, `bok
//! verify` och godkännandet till, så att en rättelse kan lämnas.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::NaiveDate;
use rusqlite::params;
use serde_json::json;

use bok_core::{AccountNumber, Money};

use crate::ops::{account_at, require_human};
use crate::write::{Actor, EventDraft};
use crate::{Result, Store, StoreError, parse_date};

/// Händelsen när en momsdeklaration har lämnats.
pub const VAT_DECLARED: &str = "moms.deklarerad";

/// Rutorna i momsdeklarationen och deras rubriker, i blankettens ordning.
/// Rubrikerna följer Skatteverkets blankett SKV 4700 utgåva 22 (efter
/// mervärdesskattelagen 2023:200), kontrollerade 2026-11-15 mot
/// skatteverket.se ("Fylla i momsdeklarationen"). I rutorna 30–32 och 60–62
/// står avsnittets rubrik med, så att rutan går att förstå ensam.
pub const VAT_BOXES: [(&str, &str); 29] = [
    (
        "05",
        "Momspliktig försäljning som inte ingår i ruta 06, 07 eller 08",
    ),
    ("06", "Momspliktiga uttag"),
    ("07", "Beskattningsunderlag vid vinstmarginalbeskattning"),
    ("08", "Hyresinkomster vid frivillig beskattning"),
    ("10", "Utgående moms 25 %"),
    ("11", "Utgående moms 12 %"),
    ("12", "Utgående moms 6 %"),
    ("20", "Inköp av varor från ett annat EU-land"),
    (
        "21",
        "Inköp av tjänster från ett annat EU-land enligt huvudregeln",
    ),
    ("22", "Inköp av tjänster från ett land utanför EU"),
    (
        "23",
        "Inköp av varor i Sverige som köparen är betalningsskyldig för",
    ),
    (
        "24",
        "Övriga inköp av tjänster i Sverige som köparen är betalningsskyldig för",
    ),
    ("30", "Utgående moms 25 % på inköp i ruta 20–24"),
    ("31", "Utgående moms 12 % på inköp i ruta 20–24"),
    ("32", "Utgående moms 6 % på inköp i ruta 20–24"),
    ("35", "Försäljning av varor till ett annat EU-land"),
    ("36", "Försäljning av varor utanför EU"),
    ("37", "Mellanmans inköp av varor vid trepartshandel"),
    ("38", "Mellanmans försäljning av varor vid trepartshandel"),
    (
        "39",
        "Försäljning av tjänster till beskattningsbar person i annat EU-land enligt huvudregeln",
    ),
    (
        "40",
        "Övrig försäljning av tjänster som tillhandahållits utomlands",
    ),
    (
        "41",
        "Försäljning när köparen är betalningsskyldig i Sverige",
    ),
    ("42", "Övrig försäljning m.m."),
    ("48", "Ingående moms att dra av"),
    ("49", "Moms att betala eller få tillbaka"),
    ("50", "Beskattningsunderlag vid import"),
    ("60", "Utgående moms 25 % på import i ruta 50"),
    ("61", "Utgående moms 12 % på import i ruta 50"),
    ("62", "Utgående moms 6 % på import i ruta 50"),
];

/// Rutor som avser inköp och ingående moms, där debet är positivt. I övriga
/// rutor (försäljning och utgående moms) är kredit positivt.
const DEBIT_BOXES: [&str; 8] = ["20", "21", "22", "23", "24", "37", "48", "50"];

const OUTPUT_VAT_BOXES: [&str; 9] = ["10", "11", "12", "30", "31", "32", "60", "61", "62"];

/// Skatteverkets parkontroller: underlaget och momsen på det.
const PAIRS: [(&[&str], &[&str], &str, &str); 3] = [
    (
        &["05", "06", "07", "08"],
        &["10", "11", "12"],
        "05–08",
        "10–12",
    ),
    (
        &["20", "21", "22", "23", "24"],
        &["30", "31", "32"],
        "20–24",
        "30–32",
    ),
    (&["50"], &["60", "61", "62"], "50", "60–62"),
];

/// Rutor som också ska med i den periodiska sammanställningen.
const EC_SALES_LIST_BOXES: [(&str, &str); 3] = [
    ("35", "varuförsäljning till ett annat EU-land"),
    ("38", "trepartshandel"),
    ("39", "tjänsteförsäljning till ett annat EU-land"),
];

/// Konton som normalt har en momskod: försäljning och momskonton.
fn expects_vat_code(account: i64) -> bool {
    (3000..=3699).contains(&account) || (2610..=2649).contains(&account)
}

fn is_tax_box(code: &str) -> bool {
    OUTPUT_VAT_BOXES.contains(&code) || code == "48"
}

/// Rubriken för en ruta, eller `None` om rutan inte finns i blanketten.
pub fn box_title(code: &str) -> Option<&'static str> {
    VAT_BOXES.iter().find(|(c, _)| *c == code).map(|(_, t)| *t)
}

/// En ruta med belopp och de konton som bidrar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VatBox {
    pub code: String,
    pub title: String,
    /// Beloppet som deklareras: hela kronor, öret struket (mot noll).
    pub amount: Money,
    /// Det bokförda beloppet i kronor och öre.
    pub exact: Money,
    pub accounts: Vec<(AccountNumber, Money)>,
}

/// Rutor som ändrats sedan deklarationen: ruta, deklarerat och nu.
pub type BoxChanges = Vec<(String, Money, Money)>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VatReport {
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// Rutorna med belopp, i blankettens ordning. Ruta 49 ingår.
    pub boxes: Vec<VatBox>,
    /// Ruta 49: positivt är moms att betala, negativt att få tillbaka. Den
    /// räknas, som i blanketten, ur rutorna i hela kronor.
    pub to_pay: Money,
    /// Den bokförda momsen netto i kronor och öre. Skillnaden mot ruta 49 är
    /// öresavrundningen, som bokförs (normalt på 3740) när momsen avräknas.
    pub exact_to_pay: Money,
    /// Momskoder i kontoplanen som inte är någon ruta, med kontona.
    pub unknown_codes: Vec<(String, AccountNumber)>,
    /// Verifikationer som inte räknades med eftersom de är momsavräkningar.
    pub settlements: usize,
    /// Upplysningar om rutorna: negativ vinstmarginal som blev 0, belopp som
    /// också ska med i den periodiska sammanställningen, parkontrollerna och
    /// konton utan momskod.
    pub notes: Vec<String>,
    /// Intäkts- och momskonton med bokförda belopp men utan momskod. De är
    /// inte med i rapporten.
    pub uncoded: Vec<(AccountNumber, Money)>,
    /// Den senaste registrerade deklarationen för exakt den här perioden.
    pub declared: Option<VatDeclaration>,
    /// Rutor som skiljer sig från den deklarerade: ruta, deklarerat, nu.
    pub changed_since_declared: BoxChanges,
}

/// En inlämnad momsdeklaration, som den registrerades.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VatDeclaration {
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// Händelsens nummer i behandlingshistoriken.
    pub seq: i64,
    pub time: String,
    pub by: String,
    /// Rutorna i hela kronor (öre), ruta 49 med.
    pub boxes: BTreeMap<String, i64>,
}

impl VatDeclaration {
    /// Rutor där rapporten nu skiljer sig från det deklarerade.
    pub fn differences(&self, report: &VatReport) -> BoxChanges {
        let now: BTreeMap<String, i64> = report
            .boxes
            .iter()
            .map(|b| (b.code.clone(), b.amount.ore()))
            .collect();
        let codes: BTreeSet<&String> = self.boxes.keys().chain(now.keys()).collect();
        codes
            .into_iter()
            .filter_map(|c| {
                let was = self.boxes.get(c).copied().unwrap_or(0);
                let is = now.get(c).copied().unwrap_or(0);
                (was != is).then(|| (c.clone(), Money::from_ore(was), Money::from_ore(is)))
            })
            .collect()
    }
}

/// Hela kronor som deklareras: öret stryks, mot noll. Momsdeklarationen
/// tar belopp i hela kronor utan ören, och ruta 49 räknas ur de rutorna.
fn whole_kronor(ore: i64) -> i64 {
    ore / 100 * 100
}

/// Belopp i kronor och öre för en upplysning, till exempel "-1 234,50".
fn kronor(ore: i64) -> String {
    let sign = if ore < 0 { "-" } else { "" };
    let abs = ore.unsigned_abs();
    let whole = (abs / 100).to_string();
    let mut grouped = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            grouped.push(' ');
        }
        grouped.push(c);
    }
    format!("{sign}{grouped},{:02}", abs % 100)
}

impl Store {
    /// Momsrapporten för bokförda verifikationer daterade `from`–`to`.
    pub fn vat_report(&self, from: NaiveDate, to: NaiveDate) -> Result<VatReport> {
        if from > to {
            return Err(StoreError::Invalid(format!(
                "perioden börjar {from} men slutar {to}"
            )));
        }
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT v.id, v.datum, r.konto, r.debet - r.kredit
             FROM verifikationer v JOIN rader r ON r.verifikation_id = v.id
             WHERE v.datum BETWEEN ?1 AND ?2
             ORDER BY v.id, r.radnr",
        )?;
        let rows: Vec<(i64, String, i64, i64)> = stmt
            .query_map(params![from.to_string(), to.to_string()], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?
            .collect::<rusqlite::Result<_>>()?;

        // Momskoden gäller per konto och datum, eftersom kontoplanen ändras över tid.
        let mut codes: HashMap<(i64, NaiveDate), Option<String>> = HashMap::new();
        let mut lines = Vec::with_capacity(rows.len());
        for (voucher, date, account, net) in rows {
            let date = parse_date(&date)?;
            let code = match codes.get(&(account, date)) {
                Some(c) => c.clone(),
                None => {
                    let number = AccountNumber::new(account)?;
                    let c = account_at(conn, number, date)?.and_then(|a| a.vat_code);
                    codes.insert((account, date), c.clone());
                    c
                }
            };
            lines.push((voucher, account, net, code));
        }

        let mut settlement_vouchers: BTreeSet<i64> = lines
            .iter()
            .filter(|(_, _, _, code)| code.as_deref() == Some("49"))
            .map(|(v, _, _, _)| *v)
            .collect();
        // Avräkning direkt mot skattekontot eller en momsfordran: bara
        // momsrader i avräkningens riktning och en motpost på 1600–1699.
        // Per verifikation: konto, belopp och momskod.
        type Lines<'a> = Vec<(i64, i64, Option<&'a str>)>;
        let mut by_voucher: BTreeMap<i64, Lines> = BTreeMap::new();
        for (voucher, account, net, code) in &lines {
            by_voucher.entry(*voucher).or_default().push((
                *account,
                *net,
                code.as_deref().map(str::trim).filter(|c| !c.is_empty()),
            ));
        }
        for (voucher, rows) in &by_voucher {
            let mut tax = false;
            let mut counter = false;
            let settles = rows.iter().all(|(account, net, code)| match code {
                Some(c) if is_tax_box(c) => {
                    tax = true;
                    if *c == "48" { *net <= 0 } else { *net >= 0 }
                }
                Some(_) => false,
                None if (1600..=1699).contains(account) => {
                    counter = true;
                    true
                }
                // Öresavrundningen.
                None => (3700..=3799).contains(account),
            });
            if settles && tax && counter {
                settlement_vouchers.insert(*voucher);
            }
        }

        let mut sums: BTreeMap<String, BTreeMap<i64, i64>> = BTreeMap::new();
        let mut unknown: Vec<(String, AccountNumber)> = Vec::new();
        let mut uncoded: BTreeMap<i64, i64> = BTreeMap::new();
        for (voucher, account, net, code) in &lines {
            let Some(code) = code.as_deref().map(str::trim).filter(|c| !c.is_empty()) else {
                if expects_vat_code(*account) && !settlement_vouchers.contains(voucher) {
                    *uncoded.entry(*account).or_default() += *net;
                }
                continue;
            };
            if settlement_vouchers.contains(voucher) || code == "49" {
                continue;
            }
            if box_title(code).is_none() {
                let number = AccountNumber::new(*account)?;
                if !unknown.iter().any(|(c, a)| c == code && *a == number) {
                    unknown.push((code.to_string(), number));
                }
                continue;
            }
            let signed = if DEBIT_BOXES.contains(&code) {
                *net
            } else {
                -*net
            };
            *sums
                .entry(code.to_string())
                .or_default()
                .entry(*account)
                .or_default() += signed;
        }

        let mut boxes = Vec::new();
        let mut notes = Vec::new();
        for (code, title) in VAT_BOXES {
            let Some(accounts) = sums.get(code) else {
                continue;
            };
            let mut total: i64 = accounts.values().sum();
            if code == "07" && total < 0 {
                notes.push(format!(
                    "Vinstmarginalen i perioden är negativ ({} kr). Ruta 07 redovisas då som 0 kr.",
                    kronor(total)
                ));
                total = 0;
            }
            if let Some((_, what)) = EC_SALES_LIST_BOXES.iter().find(|(c, _)| *c == code)
                && total != 0
            {
                notes.push(format!(
                    "Beloppet i ruta {code} ska också redovisas som {what} i den periodiska \
                     sammanställningen."
                ));
            }
            boxes.push(VatBox {
                code: code.to_string(),
                title: title.to_string(),
                amount: Money::from_ore(whole_kronor(total)),
                exact: Money::from_ore(total),
                accounts: accounts
                    .iter()
                    .map(|(a, m)| Ok((AccountNumber::new(*a)?, Money::from_ore(*m))))
                    .collect::<Result<_>>()?,
            });
        }
        let amount_of = |code: &str| -> i64 {
            boxes
                .iter()
                .find(|b| b.code == code)
                .map_or(0, |b| b.amount.ore())
        };
        let exact_of = |code: &str| -> i64 {
            boxes
                .iter()
                .find(|b| b.code == code)
                .map_or(0, |b| b.exact.ore())
        };
        let output: i64 = OUTPUT_VAT_BOXES.iter().map(|c| amount_of(c)).sum();
        let to_pay = Money::from_ore(output - amount_of("48"));
        let exact_output: i64 = OUTPUT_VAT_BOXES.iter().map(|c| exact_of(c)).sum();
        let exact_to_pay = Money::from_ore(exact_output - exact_of("48"));
        if exact_to_pay != to_pay {
            notes.push(format!(
                "Rutorna deklareras i hela kronor. Den bokförda momsen netto är {} kr och ruta 49 {} kr; \
                 skillnaden, {} kr, är öresavrundning som bokförs när momsen avräknas (normalt på 3740).",
                kronor(exact_to_pay.ore()),
                kronor(to_pay.ore()),
                kronor(exact_to_pay.ore() - to_pay.ore())
            ));
        }
        // Parkontrollerna, på beloppen i hela kronor.
        for (bases, taxes, base_label, tax_label) in PAIRS {
            let base: i64 = bases.iter().map(|c| amount_of(c)).sum();
            let tax: i64 = taxes.iter().map(|c| amount_of(c)).sum();
            if base != 0 && tax == 0 {
                notes.push(format!(
                    "Ruta {base_label} har underlag ({} kr) men ruta {tax_label} ingen moms. \
                     Skatteverket frågar efter det; är försäljningen eller inköpet momsfritt hör \
                     det hemma i en annan ruta.",
                    kronor(base)
                ));
            } else if tax != 0 && base == 0 {
                notes.push(format!(
                    "Ruta {tax_label} har moms ({} kr) men ruta {base_label} inget underlag. \
                     Kontrollera momskoderna på intäkts- eller inköpskontona.",
                    kronor(tax)
                ));
            } else if base > 0 && tax > 0 && tax * 4 > base + 100 {
                notes.push(format!(
                    "Momsen i ruta {tax_label} ({} kr) är mer än 25 % av underlaget i ruta \
                     {base_label} ({} kr).",
                    kronor(tax),
                    kronor(base)
                ));
            }
        }
        let uncoded: Vec<(AccountNumber, Money)> = uncoded
            .into_iter()
            .filter(|(_, net)| *net != 0)
            .map(|(a, net)| Ok((AccountNumber::new(a)?, Money::from_ore(net))))
            .collect::<Result<_>>()?;
        if !uncoded.is_empty() {
            notes.push(format!(
                "{} har bokförda belopp men ingen momskod och är inte med i rapporten: {}. Ge \
                 kontot den ruta det hör till, för momsfri försäljning till exempel 42.",
                if uncoded.len() == 1 {
                    "Ett intäkts- eller momskonto"
                } else {
                    "Intäkts- och momskonton"
                },
                uncoded
                    .iter()
                    .map(|(a, m)| format!("{a} ({} kr)", kronor(m.ore())))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        let pos = boxes
            .iter()
            .position(|b| b.code.as_str() > "49")
            .unwrap_or(boxes.len());
        boxes.insert(
            pos,
            VatBox {
                code: "49".into(),
                title: box_title("49").unwrap_or_default().into(),
                amount: to_pay,
                exact: exact_to_pay,
                accounts: vec![],
            },
        );
        let mut report = VatReport {
            from,
            to,
            boxes,
            to_pay,
            exact_to_pay,
            unknown_codes: unknown,
            settlements: settlement_vouchers.len(),
            notes,
            uncoded,
            declared: None,
            changed_since_declared: Vec::new(),
        };
        if let Some(d) = self
            .vat_declarations()?
            .into_iter()
            .rev()
            .find(|d| d.from == from && d.to == to)
        {
            report.changed_since_declared = d.differences(&report);
            if !report.changed_since_declared.is_empty() {
                report.notes.push(format!(
                    "Perioden deklarerades {} och bokföringen har ändrats sedan dess: {}. Lämna en \
                     rättelse av momsdeklarationen till Skatteverket och registrera den.",
                    crate::display_timestamp(&d.time),
                    report
                        .changed_since_declared
                        .iter()
                        .map(|(c, was, is)| format!(
                            "ruta {c} var {} kr och är nu {} kr",
                            kronor(was.ore()),
                            kronor(is.ore())
                        ))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            report.declared = Some(d);
        }
        Ok(report)
    }

    /// Registrerar att momsdeklarationen för perioden är lämnad, med rutorna
    /// som bokföringen ger dem nu. Görs efter att deklarationen lämnats, och
    /// igen efter en rättelse.
    pub fn record_vat_declaration(
        &mut self,
        actor: &Actor,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<VatDeclaration> {
        require_human(actor, "registrera momsdeklarationer")?;
        let report = self.vat_report(from, to)?;
        let boxes: BTreeMap<String, i64> = report
            .boxes
            .iter()
            .map(|b| (b.code.clone(), b.amount.ore()))
            .collect();
        self.write(actor, |_ctx| {
            let event =
                EventDraft::new(VAT_DECLARED, format!("moms:{from}:{to}")).new_values(json!({
                    "fran": from.to_string(),
                    "till": to.to_string(),
                    "rutor_ore": boxes,
                    "att_betala_ore": report.to_pay.ore(),
                }));
            Ok(((), event))
        })?;
        self.vat_declarations()?
            .pop()
            .ok_or_else(|| StoreError::Invalid("deklarationen registrerades inte".into()))
    }

    /// De registrerade momsdeklarationerna, äldst först.
    pub fn vat_declarations(&self) -> Result<Vec<VatDeclaration>> {
        let mut out = Vec::new();
        for e in self.events(None)? {
            if e.action != VAT_DECLARED {
                continue;
            }
            let Some(v) = e
                .new_values
                .as_deref()
                .and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok())
            else {
                continue;
            };
            let (Some(from), Some(to)) = (
                v["fran"].as_str().and_then(|d| parse_date(d).ok()),
                v["till"].as_str().and_then(|d| parse_date(d).ok()),
            ) else {
                continue;
            };
            let boxes = v["rutor_ore"]
                .as_object()
                .map(|o| {
                    o.iter()
                        .filter_map(|(k, v)| v.as_i64().map(|n| (k.clone(), n)))
                        .collect()
                })
                .unwrap_or_default();
            out.push(VatDeclaration {
                from,
                to,
                seq: e.seq,
                time: e.time,
                by: e.actor,
                boxes,
            });
        }
        Ok(out)
    }

    /// Deklarerade perioder där bokföringen nu ger andra rutor, den senaste
    /// deklarationen per period.
    pub fn changed_vat_declarations(&self) -> Result<Vec<(VatDeclaration, BoxChanges)>> {
        let mut latest: BTreeMap<(NaiveDate, NaiveDate), VatDeclaration> = BTreeMap::new();
        for d in self.vat_declarations()? {
            latest.insert((d.from, d.to), d);
        }
        let mut out = Vec::new();
        for d in latest.into_values() {
            let report = self.vat_report(d.from, d.to)?;
            if !report.changed_since_declared.is_empty() {
                out.push((d, report.changed_since_declared));
            }
        }
        Ok(out)
    }
}
