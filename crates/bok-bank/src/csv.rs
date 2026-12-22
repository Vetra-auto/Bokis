//! CSV-exporter från banker. Kolumnerna anges med ett [`CsvFormat`],
//! eftersom varje bank har sitt eget upplägg. Stripes saldohistorik har
//! kolumner som hittas på namn och läses av [`crate::stripe`].

use crate::{assign_entry_ids, parse_amount_with_decimal, parse_date, BankError, BankRow};

/// Teckenkodning i CSV-filen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEncoding {
    Utf8,
    /// Windows-1252, som också täcker ISO-8859-1 för svenska tecken.
    Windows1252,
}

/// I vilken ordning banken skriver raderna.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowOrder {
    /// Okänd. Raderna läses i filens ordning, och saldot kontrolleras inte.
    Unknown,
    /// Äldsta raden först.
    OldestFirst,
    /// Senaste raden först. Raderna vänds, så att de kommer i tidsordning.
    NewestFirst,
}

/// Hur kolumnerna hittas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CsvLayout {
    /// Kolumnerna står på fasta platser, som `CsvFormat` anger.
    Columns,
    /// Stripes saldohistorik: kolumnerna hittas på namn (se [`crate::stripe`]).
    Stripe,
    /// Skatteverkets kontoutdrag för skattekontot (se [`crate::skattekonto`]).
    TaxAccount,
}

/// Lunar Business kolumner, på svenska och engelska: appen skriver rubrikerna
/// på det språk den visas på. Datum, titel, belopp, saldo och id krävs.
const LUNAR_DATE: [&str; 2] = ["datum", "date"];
const LUNAR_TITLE: [&str; 2] = ["titel", "title"];
const LUNAR_AMOUNT: [&str; 2] = ["belopp", "amount"];
const LUNAR_BALANCE: [&str; 2] = ["balans", "balance"];
const LUNAR_ID: [&str; 3] = ["transaktions-id", "transaction id", "transaction-id"];
/// Beloppet i utländsk valuta, till exempel "-456,30 EUR", som finns i
/// senare exporter. Det läggs till radens text.
const LUNAR_FOREIGN: [&str; 2] = ["utländska belopp", "foreign amount"];

/// Beskriver hur en banks CSV-export är uppställd.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvFormat {
    /// Namnet som visas när filen läses in.
    pub name: &'static str,
    /// Kontot raderna hör till, till exempel IBAN.
    pub account: String,
    pub currency: String,
    pub delimiter: char,
    pub has_header: bool,
    pub encoding: TextEncoding,
    /// chrono-format, till exempel `%Y-%m-%d`.
    pub date_format: String,
    pub decimal_char: char,
    pub col_booking_date: usize,
    pub col_value_date: Option<usize>,
    pub col_text: usize,
    pub col_amount: usize,
    pub col_balance: Option<usize>,
    pub col_reference: Option<usize>,
    /// Bankens eget, unika id för raden. Då känns samma rad igen i en ny
    /// export som överlappar en tidigare, också om texten har ändrats.
    pub col_transaction_id: Option<usize>,
    /// Ett belopp i utländsk valuta som läggs till texten inom parentes.
    pub col_foreign: Option<usize>,
    pub order: RowOrder,
    /// Fasta kolumner eller Stripes kolumner på namn.
    pub layout: CsvLayout,
}

impl CsvFormat {
    /// Ett enkelt svenskt format: `Datum;Text;Belopp;Saldo`, UTF-8,
    /// ISO-datum och decimalkomma. Bankspecifika format bör läggas till
    /// först när de har kontrollerats mot en riktig export.
    pub fn simple(account: impl Into<String>) -> Self {
        Self {
            name: "enkel CSV (datum;text;belopp;saldo)",
            account: account.into(),
            currency: "SEK".into(),
            delimiter: ';',
            has_header: true,
            encoding: TextEncoding::Utf8,
            date_format: "%Y-%m-%d".into(),
            decimal_char: ',',
            col_booking_date: 0,
            col_value_date: None,
            col_text: 1,
            col_amount: 2,
            col_balance: Some(3),
            col_reference: None,
            col_transaction_id: None,
            col_foreign: None,
            order: RowOrder::Unknown,
            layout: CsvLayout::Columns,
        }
    }

    /// Lunar Business: "Exportera kontoutdrag" under kontots Detaljer, med
    /// filformatet CSV. Rubrikraden är `Datum,Tid,Titel,Belopp,Balans,Transaktions-ID`,
    /// filen är UTF-8 med BOM, fälten skiljs med komma, belopp och saldo står
    /// inom citattecken med decimalkomma, och senaste raden kommer först.
    /// Kontrollerat mot en riktig export 2026-11-15.
    pub fn lunar(account: impl Into<String>) -> Self {
        Self {
            name: "Lunar Business",
            account: account.into(),
            currency: "SEK".into(),
            delimiter: ',',
            has_header: true,
            encoding: TextEncoding::Utf8,
            date_format: "%Y-%m-%d".into(),
            decimal_char: ',',
            col_booking_date: 0,
            col_value_date: None,
            col_text: 2,
            col_amount: 3,
            col_balance: Some(4),
            col_reference: None,
            col_transaction_id: Some(5),
            col_foreign: None,
            order: RowOrder::NewestFirst,
            layout: CsvLayout::Columns,
        }
    }

    /// Stripes saldohistorik, `balance_history.csv` (Dashboard, Saldon,
    /// Exportera). Kolumnerna hittas på namn, raden får nettot som belopp och
    /// raderna sorteras på tidpunkt. Filen har inget löpande saldo, så
    /// saldokontrollen görs inte. Se [`crate::stripe`].
    pub fn stripe(account: impl Into<String>) -> Self {
        Self {
            name: "Stripe saldohistorik (balance_history.csv)",
            delimiter: ',',
            layout: CsvLayout::Stripe,
            ..Self::simple(account)
        }
    }

    /// Skatteverkets kontoutdrag för skattekontot, ur e-tjänsten Skattekonto.
    /// Raderna stäms av mot skattekontot i bokföringen, normalt 1630.
    pub fn tax_account(account: impl Into<String>) -> Self {
        Self {
            name: "Skatteverkets kontoutdrag för skattekontot",
            layout: CsvLayout::TaxAccount,
            order: RowOrder::OldestFirst,
            ..Self::simple(account)
        }
    }

    /// Lunar Business efter rubrikraden, på svenska eller engelska, med
    /// kolumnen för utländska belopp om den finns. Avgränsaren är komma, men
    /// en kopia sparad med semikolon eller tabb känns också igen. `None` om
    /// rubrikerna inte är Lunars.
    pub fn lunar_from_header(header: &str, account: impl Into<String>) -> Option<Self> {
        let delimiter = [',', ';', '\t']
            .into_iter()
            .max_by_key(|d| header.split(*d).count())
            .unwrap_or(',');
        let names: Vec<String> = split_line(header, delimiter)
            .iter()
            .map(|n| n.trim().to_lowercase())
            .collect();
        let find = |alts: &[&str]| names.iter().position(|n| alts.contains(&n.as_str()));
        Some(Self {
            delimiter,
            col_booking_date: find(&LUNAR_DATE)?,
            col_text: find(&LUNAR_TITLE)?,
            col_amount: find(&LUNAR_AMOUNT)?,
            col_balance: Some(find(&LUNAR_BALANCE)?),
            col_transaction_id: Some(find(&LUNAR_ID)?),
            col_foreign: find(&LUNAR_FOREIGN),
            ..Self::lunar(account)
        })
    }

    /// Väljer format efter filens rubrikrad. Lunar Business och Stripes
    /// saldohistorik och Skatteverkets kontoutdrag för skattekontot känns igen;
    /// allt annat läses som det enkla formatet.
    pub fn detect(data: &[u8], account: impl Into<String>) -> Self {
        let text = decode(data, TextEncoding::Utf8);
        let header = text.lines().next().unwrap_or("").trim();
        let account = account.into();
        if let Some(lunar) = Self::lunar_from_header(header, account.clone()) {
            lunar
        } else if crate::skattekonto::is_tax_account_statement(&text) {
            Self::tax_account(account)
        } else if crate::stripe::is_header(header) {
            Self::stripe(account)
        } else {
            Self::simple(account)
        }
    }
}

/// Ingående och utgående saldo ur radernas saldon, när ordningen är känd och
/// varje rad har ett saldo: saldot efter första raden minus dess belopp, och
/// saldot efter sista raden. Raderna ska vara i tidsordning, som
/// [`parse_csv`] lämnar dem.
pub fn balances_from_rows(rows: &[BankRow], order: RowOrder) -> Option<(i64, i64)> {
    if order == RowOrder::Unknown {
        return None;
    }
    let first = rows.first()?;
    let last = rows.last()?;
    if rows.iter().any(|r| r.balance_ore.is_none()) {
        return None;
    }
    Some((first.balance_ore? - first.amount_ore, last.balance_ore?))
}

fn decode(data: &[u8], encoding: TextEncoding) -> String {
    let without_bom = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
    match encoding {
        TextEncoding::Utf8 => String::from_utf8_lossy(without_bom).into_owned(),
        TextEncoding::Windows1252 => encoding_rs::WINDOWS_1252.decode(without_bom).0.into_owned(),
    }
}

/// Delar en CSV-rad i fält. Hanterar citerade fält med avgränsare och
/// dubblerade citattecken inuti.
pub(crate) fn split_line(line: &str, delimiter: char) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                current.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == delimiter && !quoted => fields.push(std::mem::take(&mut current)),
            c => current.push(c),
        }
    }
    fields.push(current);
    fields
}

fn field(fields: &[String], col: usize, line: usize) -> Result<&str, BankError> {
    fields
        .get(col)
        .map(|s| s.trim())
        .ok_or_else(|| BankError::Line {
            line,
            error: format!("kolumn {col} saknas"),
        })
}

/// Läser en CSV-export till bankrader, i tidsordning när formatet säger att
/// banken skriver senaste raden först och annars i filens ordning.
pub fn parse_csv(data: &[u8], format: &CsvFormat) -> Result<Vec<BankRow>, BankError> {
    let text = decode(data, format.encoding);
    match format.layout {
        CsvLayout::Stripe => return crate::stripe::parse(&text, &format.account),
        CsvLayout::TaxAccount => return crate::skattekonto::parse(&text, &format.account),
        CsvLayout::Columns => {}
    }
    let mut rows = Vec::new();
    let mut bank_refs = Vec::new();
    for (index, line_text) in text.lines().enumerate() {
        let line = index + 1;
        if (format.has_header && index == 0) || line_text.trim().is_empty() {
            continue;
        }
        let fields = split_line(line_text, format.delimiter);
        let at_line = |e: BankError| BankError::Line {
            line,
            error: e.to_string(),
        };
        let booking_date = parse_date(
            field(&fields, format.col_booking_date, line)?,
            &format.date_format,
        )
        .map_err(at_line)?;
        let value_date = match format.col_value_date {
            Some(c) => {
                let v = field(&fields, c, line)?;
                if v.is_empty() {
                    None
                } else {
                    Some(parse_date(v, &format.date_format).map_err(at_line)?)
                }
            }
            None => None,
        };
        let amount_ore = parse_amount_with_decimal(
            field(&fields, format.col_amount, line)?,
            Some(format.decimal_char),
        )
        .map_err(at_line)?;
        let balance_ore = match format.col_balance {
            Some(c) => {
                let v = field(&fields, c, line)?;
                if v.is_empty() {
                    None
                } else {
                    Some(parse_amount_with_decimal(v, Some(format.decimal_char)).map_err(at_line)?)
                }
            }
            None => None,
        };
        let reference = match format.col_reference {
            Some(c) => Some(field(&fields, c, line)?.to_string()).filter(|s| !s.is_empty()),
            None => None,
        };
        bank_refs.push(match format.col_transaction_id {
            Some(c) => Some(field(&fields, c, line)?.to_string()).filter(|s| !s.is_empty()),
            None => None,
        });
        rows.push(BankRow {
            account: format.account.clone(),
            booking_date,
            value_date,
            amount_ore,
            currency: format.currency.clone(),
            text: match format.col_foreign {
                Some(c) if fields.get(c).is_some_and(|f| !f.trim().is_empty()) => {
                    format!(
                        "{} ({})",
                        field(&fields, format.col_text, line)?,
                        field(&fields, c, line)?
                    )
                }
                _ => field(&fields, format.col_text, line)?.to_string(),
            },
            reference,
            counterparty: None,
            balance_ore,
            entry_id: String::new(),
            previous_entry_ids: Vec::new(),
            bank_ref: None,
        });
    }
    if format.order == RowOrder::NewestFirst {
        rows.reverse();
        bank_refs.reverse();
    }
    assign_entry_ids(&mut rows, "csv", &bank_refs);
    Ok(rows)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn simple_csv_with_quotes_and_swedish_amounts() {
        let data = "Datum;Text;Belopp;Saldo\n\
                    2026-11-01;\"Hyra; kontor\";-12 500,00;87 500,00\n\
                    2026-11-02;\"Kund AB \"\"faktura 7\"\"\";1 234,56;88 734,56\n\
                    \n\
                    2026-11-02;Öresavrundning;-0,40;88 734,16\n";
        let rows = parse_csv(
            data.as_bytes(),
            &CsvFormat::simple("SE45 5000 0000 0583 9825 7466"),
        )
        .unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].text, "Hyra; kontor");
        assert_eq!(rows[0].amount_ore, -1_250_000);
        assert_eq!(rows[0].balance_ore, Some(8_750_000));
        assert_eq!(rows[1].text, "Kund AB \"faktura 7\"");
        assert_eq!(rows[1].amount_ore, 123_456);
        assert_eq!(rows[2].amount_ore, -40);
        assert_eq!(rows[2].text, "Öresavrundning");
    }

    #[test]
    fn windows_1252_and_bom() {
        let mut data = b"\xef\xbb\xbfDatum;Text;Belopp;Saldo\n".to_vec();
        // "Löneutbetalning" i Windows-1252 (ö = 0xF6).
        data.extend_from_slice(b"2026-11-25;L\xf6neutbetalning;-30 000,00;\n");
        let mut format = CsvFormat::simple("konto");
        format.encoding = TextEncoding::Windows1252;
        let rows = parse_csv(&data, &format).unwrap();
        assert_eq!(rows[0].text, "Löneutbetalning");
        assert_eq!(rows[0].balance_ore, None);
    }

    #[test]
    fn identical_rows_get_distinct_but_stable_ids() {
        let data =
            "Datum;Text;Belopp;Saldo\n2026-11-03;Kortköp;-50,00;\n2026-11-03;Kortköp;-50,00;\n";
        let format = CsvFormat::simple("konto");
        let a = parse_csv(data.as_bytes(), &format).unwrap();
        let b = parse_csv(data.as_bytes(), &format).unwrap();
        assert_ne!(a[0].entry_id, a[1].entry_id);
        assert_eq!(a[0].entry_id, b[0].entry_id);
        assert_eq!(a[1].entry_id, b[1].entry_id);
    }

    #[test]
    fn errors_report_the_line_number() {
        let data = "Datum;Text;Belopp;Saldo\n2026-11-01;Ok;10,00;\n2026-13-01;Fel datum;10,00;\n";
        let err = parse_csv(data.as_bytes(), &CsvFormat::simple("konto")).unwrap_err();
        assert!(matches!(err, BankError::Line { line: 3, .. }), "{err:?}");
        let data = "Datum;Text;Belopp;Saldo\n2026-11-01;Tre decimaler;10,005;\n";
        assert!(matches!(
            parse_csv(data.as_bytes(), &CsvFormat::simple("konto")),
            Err(BankError::Line { line: 2, .. })
        ));
    }

    #[test]
    fn other_format_with_point_and_value_date() {
        let format = CsvFormat {
            name: "test",
            account: "1234".into(),
            currency: "SEK".into(),
            delimiter: ',',
            has_header: false,
            encoding: TextEncoding::Utf8,
            date_format: "%d.%m.%Y".into(),
            decimal_char: '.',
            col_booking_date: 0,
            col_value_date: Some(1),
            col_text: 2,
            col_amount: 3,
            col_balance: None,
            col_reference: Some(4),
            col_transaction_id: None,
            col_foreign: None,
            order: RowOrder::Unknown,
            layout: CsvLayout::Columns,
        };
        let data = "02.11.2026,03.11.2026,\"Bankgiro, Telia\",-150.50,OCR123\n";
        let rows = parse_csv(data.as_bytes(), &format).unwrap();
        assert_eq!(rows[0].amount_ore, -15_050);
        assert_eq!(rows[0].text, "Bankgiro, Telia");
        assert_eq!(rows[0].reference.as_deref(), Some("OCR123"));
        assert_eq!(
            rows[0].value_date.map(|d| d.to_string()).as_deref(),
            Some("2026-11-03")
        );
    }

    /// Påhittade rader i samma form som Lunar Business export: senaste först,
    /// belopp och saldo inom citattecken, ett id per rad.
    const LUNAR: &str = "\u{feff}Datum,Tid,Titel,Belopp,Balans,Transaktions-ID\n\
        2026-05-20,13:45,Kontorsmaterial AB,\"-249,00\",\"12 751,00\",11111111-2222-4333-8444-555555555555-aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee\n\
        2026-05-02,09:10,\"Kund AB, faktura 12\",\"12 500,00\",\"13 000,00\",11111111-2222-4333-8444-555555555555-ffffffff-0000-4111-8222-333333333333\n\
        2026-04-27,16:02,Bankavgift,\"-0,50\",\"500,00\",11111111-2222-4333-8444-555555555555-44444444-5555-4666-8777-888888888888\n";

    #[test]
    fn lunar_in_english_and_with_foreign_amounts_is_recognised() {
        let english = "\u{feff}Date,Time,Title,Amount,Balance,Transaction ID\n\
            2026-06-30,12:11,Incoming payment,\"12 345,00\",\"98 764,94\",7f0a4c9e-1111\n\
            2026-06-12,05:47,Fee,\"-1,49\",\"86 419,94\",7f0a4c9e-2222\n";
        let format = CsvFormat::detect(english.as_bytes(), "1930");
        assert_eq!(format.name, "Lunar Business");
        let rows = parse_csv(english.as_bytes(), &format).unwrap();
        assert_eq!(rows[0].text, "Fee");
        assert_eq!(rows[1].amount_ore, 1_234_500);
        assert_eq!(rows[1].balance_ore, Some(9_876_494));

        let foreign = "\u{feff}Datum,Tid,Titel,Belopp,Balans,Transaktions-ID,Utländska belopp\n\
            2026-08-15,21:30,Bankgironummer avgift,\"-39,00\",\"13 034,28\",3464e5f2-aaaa,\n\
            2026-08-13,20:12,STRIPE Shopi,\"-5 058,13\",\"13 073,28\",3464e5f2-bbbb,\"-456,30 EUR\"\n";
        let format = CsvFormat::detect(foreign.as_bytes(), "1930");
        assert_eq!(format.name, "Lunar Business");
        let rows = parse_csv(foreign.as_bytes(), &format).unwrap();
        assert_eq!(rows[0].text, "STRIPE Shopi (-456,30 EUR)");
        assert_eq!(rows[0].amount_ore, -505_813);
        assert_eq!(rows[1].text, "Bankgironummer avgift");
        // Samma rad med och utan kolumnen får samma id: det kommer ur bankens id.
        let plain = foreign
            .replace(",Utländska belopp", "")
            .replace(",\"-456,30 EUR\"", "")
            .replace("3464e5f2-aaaa,\n", "3464e5f2-aaaa\n");
        let without = parse_csv(
            plain.as_bytes(),
            &CsvFormat::detect(plain.as_bytes(), "1930"),
        )
        .unwrap();
        assert_eq!(without[0].entry_id, rows[0].entry_id);

        let semicolon = english
            .replace(',', ";")
            .replace("\"12 345;00\"", "\"12 345,00\"");
        assert_eq!(
            CsvFormat::lunar_from_header(
                semicolon
                    .trim_start_matches('\u{feff}')
                    .lines()
                    .next()
                    .unwrap(),
                "1930"
            )
            .map(|f| f.delimiter),
            Some(';')
        );
    }

    #[test]
    fn lunar_business_is_recognised_and_read_oldest_first() {
        let format = CsvFormat::detect(LUNAR.as_bytes(), "97100000001");
        assert_eq!(format.name, "Lunar Business");
        let rows = parse_csv(LUNAR.as_bytes(), &format).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].booking_date.to_string(), "2026-04-27");
        assert_eq!(rows[0].text, "Bankavgift");
        assert_eq!(rows[0].amount_ore, -50);
        assert_eq!(rows[0].balance_ore, Some(50_000));
        assert_eq!(rows[1].text, "Kund AB, faktura 12");
        assert_eq!(rows[1].amount_ore, 1_250_000);
        assert_eq!(rows[2].amount_ore, -24_900);
        assert_eq!(rows[2].balance_ore, Some(1_275_100));
        assert!(rows
            .iter()
            .all(|r| r.account == "97100000001" && r.currency == "SEK"));
        // Ingående saldo är saldot efter första raden minus dess belopp.
        assert_eq!(
            balances_from_rows(&rows, format.order),
            Some((50_050, 1_275_100))
        );
    }

    #[test]
    fn a_lunar_row_keeps_its_id_when_the_text_changes() {
        let format = CsvFormat::lunar("97100000001");
        let before = parse_csv(LUNAR.as_bytes(), &format).unwrap();
        let renamed = LUNAR.replace("Kontorsmaterial AB", "Kontorsmaterial Sverige AB");
        let after = parse_csv(renamed.as_bytes(), &format).unwrap();
        assert_eq!(before[2].entry_id, after[2].entry_id);
        assert_ne!(before[0].entry_id, before[1].entry_id);
    }

    #[test]
    fn a_lunar_row_keeps_its_id_under_another_label() {
        let a = parse_csv(LUNAR.as_bytes(), &CsvFormat::lunar("97100000001")).unwrap();
        let b = parse_csv(LUNAR.as_bytes(), &CsvFormat::lunar("Lunar")).unwrap();
        assert_eq!(a[0].entry_id, b[0].entry_id);
        // Tidigare versioner tog med etiketten; det id:t följer med så att
        // rader inlästa med samma etikett känns igen.
        assert_ne!(a[0].previous_entry_ids, b[0].previous_entry_ids);
        assert_ne!(a[0].previous_entry_ids[0], a[0].entry_id);
    }

    #[test]
    fn a_lunar_row_knows_its_id_before_v7_under_any_label() {
        let old = parse_csv(LUNAR.as_bytes(), &CsvFormat::lunar("97100000001")).unwrap();
        let new = parse_csv(LUNAR.as_bytes(), &CsvFormat::lunar("lunar")).unwrap();
        // Raden inläst som "lunar" kan räkna fram id:t den fick före schema v7
        // när den lästes in som "97100000001".
        assert_eq!(
            new[0].entry_id_before_v7("97100000001").as_ref(),
            old[0].previous_entry_ids.first()
        );
        assert_eq!(
            new[0].entry_id_before_v7("lunar").as_ref(),
            new[0].previous_entry_ids.first()
        );
        assert_ne!(
            new[0].entry_id_before_v7("97100000001"),
            new[1].entry_id_before_v7("97100000001")
        );
    }

    #[test]
    fn other_files_keep_the_simple_format_and_an_empty_lunar_file_has_no_balances() {
        let simple = "Datum;Text;Belopp;Saldo\n2026-11-01;Hyra;-100,00;900,00\n";
        let format = CsvFormat::detect(simple.as_bytes(), "konto");
        assert_eq!(format, CsvFormat::simple("konto"));
        let rows = parse_csv(simple.as_bytes(), &format).unwrap();
        assert_eq!(balances_from_rows(&rows, format.order), None);
        let empty = "\u{feff}Datum,Tid,Titel,Belopp,Balans,Transaktions-ID\n";
        let format = CsvFormat::detect(empty.as_bytes(), "konto");
        let rows = parse_csv(empty.as_bytes(), &format).unwrap();
        assert!(rows.is_empty());
        assert_eq!(balances_from_rows(&rows, format.order), None);
    }

    #[test]
    fn stripe_is_recognized_by_its_header() {
        let data = crate::stripe::tests::EXAMPLE.as_bytes();
        let format = CsvFormat::detect(data, "Stripe");
        assert_eq!(format.layout, CsvLayout::Stripe);
        let rows = parse_csv(data, &format).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(balances_from_rows(&rows, format.order), None);
    }
}
