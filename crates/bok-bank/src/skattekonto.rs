//! Skatteverkets kontoutdrag för skattekontot, som CSV ur e-tjänsten
//! Skattekonto. Filen har semikolon mellan fälten, citattecken runt varje
//! fält och tre kolumner: datum, text och belopp i hela kronor. Överst står
//! företagets namn och organisationsnummer, och saldot står på egna rader
//! utan datum:
//!
//! ```text
//! "Bolaget AB";"559999-9991";""
//! "";"";""
//! "";"Ingående saldo 2026-05-03";"-500"
//! "2026-06-06";"Kostnadsränta";"-10"
//! "2026-07-11";"Inbetalning bokförd 260710";"24 000"
//! "";"Utgående saldo 2026-08-01";"23 490"
//! ```
//!
//! Ett positivt belopp ökar tillgodohavandet, som en insättning på ett
//! bankkonto, så raderna stäms av mot skattekontot i bokföringen (normalt
//! 1630) på samma sätt som bankrader. Saldot efter varje rad räknas fram ur
//! det ingående saldot, och det utgående saldot kontrolleras mot det.

use crate::csv::split_line;
use crate::{assign_entry_ids, parse_amount_with_decimal, parse_date, BankError, BankRow};

fn fields(line: &str) -> Vec<String> {
    split_line(line, ';')
        .into_iter()
        .map(|f| f.trim().to_string())
        .collect()
}

fn marker(text: &str, word: &str) -> bool {
    text.to_lowercase().starts_with(word)
}

/// Om texten är ett kontoutdrag för skattekontot: en rad med ingående saldo
/// i andra kolumnen och ett tomt datum.
pub fn is_tax_account_statement(text: &str) -> bool {
    text.lines().take(10).any(|l| {
        let f = fields(l);
        f.len() >= 3 && f[0].is_empty() && marker(&f[1], "ingående saldo")
    })
}

/// Läser utdraget till rader i tidsordning, med saldot efter varje rad.
pub fn parse(text: &str, account: &str) -> Result<Vec<BankRow>, BankError> {
    let amount = |s: &str| parse_amount_with_decimal(s, Some(','));
    let mut opening: Option<i64> = None;
    let mut closing: Option<i64> = None;
    let mut rows = Vec::new();
    for (index, line_text) in text.lines().enumerate() {
        let line = index + 1;
        let f = fields(line_text);
        if f.len() < 3 || f.iter().all(String::is_empty) {
            continue;
        }
        let at_line = |e: BankError| BankError::Line {
            line,
            error: e.to_string(),
        };
        if f[0].is_empty() {
            if marker(&f[1], "ingående saldo") && opening.is_none() {
                opening = Some(amount(&f[2]).map_err(at_line)?);
            } else if marker(&f[1], "utgående saldo") {
                closing = Some(amount(&f[2]).map_err(at_line)?);
            }
            continue;
        }
        // Rubrikraden med företagets namn och organisationsnummer.
        let Ok(date) = parse_date(&f[0], "%Y-%m-%d") else {
            if rows.is_empty() && opening.is_none() {
                continue;
            }
            return Err(at_line(BankError::Missing("datum")));
        };
        rows.push(BankRow {
            account: account.to_string(),
            booking_date: date,
            value_date: None,
            amount_ore: amount(&f[2]).map_err(at_line)?,
            currency: "SEK".into(),
            text: f[1].clone(),
            reference: None,
            counterparty: Some("Skatteverket".into()),
            balance_ore: None,
            entry_id: String::new(),
            previous_entry_ids: Vec::new(),
            bank_ref: None,
        });
    }
    let opening = opening.ok_or(BankError::Missing("ingående saldo"))?;
    // Skatteverket skriver raderna i datumordning; en stabil sortering
    // behåller ordningen inom en dag.
    rows.sort_by_key(|r| r.booking_date);
    let mut saldo = opening;
    for r in &mut rows {
        saldo += r.amount_ore;
        r.balance_ore = Some(saldo);
    }
    if let Some(c) = closing {
        if c != saldo {
            return Err(BankError::Line {
                line: 0,
                error: format!(
                    "utgående saldo är {c} öre men ingående saldo och raderna ger {saldo} öre"
                ),
            });
        }
    }
    let refs = vec![None; rows.len()];
    assign_entry_ids(&mut rows, "skattekonto", &refs);
    Ok(rows)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const EXPORT: &str = "\u{feff}\"Testbolaget AB\";\"559999-9991\";\"\"\r\n\
        \"\";\"\";\"\"\r\n\
        \"\";\"Ingående saldo 2026-05-03\";\"-500\"\r\n\
        \"2026-06-06\";\"Kostnadsränta\";\"-10\"\r\n\
        \"2026-07-11\";\"Inbetalning bokförd 260710\";\"24 000\"\r\n\
        \"2026-07-13\";\"Moms juni 2026\";\"-15 000\"\r\n\
        \"2026-08-01\";\"Intäktsränta\";\"7\"\r\n\
        \"\";\"Utgående saldo 2026-08-01\";\"8 497\"\r\n";

    #[test]
    fn the_tax_account_export_is_read_with_running_balances() {
        let text = EXPORT.trim_start_matches('\u{feff}');
        assert!(is_tax_account_statement(text));
        let rows = parse(text, "Skattekonto").unwrap();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].booking_date.to_string(), "2026-06-06");
        assert_eq!(rows[0].amount_ore, -1_000);
        assert_eq!(rows[0].balance_ore, Some(-51_000));
        assert_eq!(rows[1].text, "Inbetalning bokförd 260710");
        assert_eq!(rows[1].amount_ore, 2_400_000);
        assert_eq!(rows[3].balance_ore, Some(849_700));
        assert!(rows.iter().all(|r| r.entry_id.len() == 64));
    }

    #[test]
    fn a_closing_balance_that_does_not_add_up_is_refused() {
        let text = EXPORT.replace("\"8 497\"", "\"8 500\"");
        assert!(parse(&text, "Skattekonto").is_err());
    }

    #[test]
    fn bank_files_are_not_tax_account_statements() {
        assert!(!is_tax_account_statement(
            "Datum;Text;Belopp;Saldo\n2026-11-01;Hyra;-12 500,00;87 500,00\n"
        ));
    }
}
