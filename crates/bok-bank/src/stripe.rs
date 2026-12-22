//! Stripes saldohistorik (`balance_history.csv`) som bankrader.
//!
//! Pengar från kortbetalningar via Stripe ligger hos Stripe tills de betalas
//! ut till banken, och bokförs under tiden som en fordran (till exempel BAS
//! 1686, Fordringar för kontokort och kuponger). Saldohistoriken är
//! kontoutdraget för den fordran: en rad per saldotransaktion med typ
//! (betalning, återbetalning, avgift, utbetalning), bruttobelopp, avgift och
//! netto.
//!
//! Varje rad blir en bankrad med nettot som belopp, eftersom det är nettot
//! som ändrar saldot hos Stripe. Bruttobeloppet och avgiften står i texten,
//! så att verifikationen kan bokas brutto med avgiften för sig. En
//! utbetalning (typ `payout`) blir en negativ rad, som stäms av mot
//! verifikationen där pengarna kommer in på bankkontot. Raden får sitt
//! stabila id ur Stripes transaktions-id (`txn_…`), så att en ny export som
//! överlappar en tidigare inte ger dubbletter.
//!
//! Kolumnerna hittas på namn, eftersom ordningen kan skilja mellan exporter:
//! `id`, `Type`, `Amount`, `Fee`, `Net`, `Currency` och `Created (UTC)` krävs,
//! `Source`, `Description` och `Available On (UTC)` används när de finns.
//! Beloppen får ha decimalkomma eller decimalpunkt och stå inom citattecken.
//! Datumet är Stripes datum i UTC.

use crate::{assign_entry_ids, parse_amount, parse_date, BankError, BankRow};

/// Kolumnerna som måste finnas, med namnen i gemener.
const REQUIRED: [&str; 7] = [
    "id",
    "type",
    "amount",
    "fee",
    "net",
    "currency",
    "created (utc)",
];

/// Sant om rubrikraden är Stripes saldohistorik.
pub fn is_header(header: &str) -> bool {
    let names = names(header);
    REQUIRED.iter().all(|r| names.iter().any(|n| n == r))
}

fn names(header: &str) -> Vec<String> {
    super::csv::split_line(header, ',')
        .into_iter()
        .map(|n| n.trim().trim_start_matches('\u{feff}').to_lowercase())
        .collect()
}

/// En svensk benämning för Stripes vanligaste typer.
fn type_title(kind: &str) -> &str {
    match kind {
        "charge" | "payment" => "Betalning",
        "refund" | "payment_refund" => "Återbetalning",
        "payout" => "Utbetalning till bank",
        "payout_cancel" | "payout_failure" => "Återförd utbetalning",
        "stripe_fee" | "application_fee" => "Stripe-avgift",
        "adjustment" => "Justering",
        "dispute" | "dispute_reversal" => "Tvist",
        _ => kind,
    }
}

/// Öre som text med decimalkomma, till exempel "125,00" eller "-4,38".
fn ore_text(ore: i64) -> String {
    let sign = if ore < 0 { "-" } else { "" };
    format!(
        "{sign}{},{:02}",
        ore.unsigned_abs() / 100,
        ore.unsigned_abs() % 100
    )
}

/// Läser saldohistoriken till bankrader i tidsordning. `account` är
/// Stripe-kontots namn (till exempel "Stripe"), som raderna hör till.
pub fn parse(text: &str, account: &str) -> Result<Vec<BankRow>, BankError> {
    let mut lines = text.lines().enumerate();
    let header = lines
        .next()
        .map(|(_, l)| l)
        .ok_or(BankError::Missing("rubrikrad"))?;
    let cols = names(header);
    let col = |name: &str| cols.iter().position(|c| c == name);
    let need = |name: &'static str| col(name).ok_or(BankError::Missing(name));
    let (c_id, c_type, c_amount, c_fee, c_net, c_currency, c_created) = (
        need("id")?,
        need("type")?,
        need("amount")?,
        need("fee")?,
        need("net")?,
        need("currency")?,
        need("created (utc)")?,
    );
    let (c_source, c_description, c_available) =
        (col("source"), col("description"), col("available on (utc)"));

    let mut parsed: Vec<(String, BankRow, String)> = Vec::new();
    for (index, line_text) in lines {
        let line = index + 1;
        if line_text.trim().is_empty() {
            continue;
        }
        let fields = super::csv::split_line(line_text, ',');
        let at = |error: String| BankError::Line { line, error };
        let get = |c: usize| -> Result<&str, BankError> {
            fields
                .get(c)
                .map(|s| s.trim())
                .ok_or_else(|| at(format!("kolumn {} saknas", c + 1)))
        };
        let opt = |c: Option<usize>| {
            c.and_then(|c| fields.get(c))
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
        };
        let id = get(c_id)?;
        if id.is_empty() {
            return Err(at("transaktions-id saknas".into()));
        }
        let currency = get(c_currency)?.to_uppercase();
        if currency != "SEK" {
            return Err(at(format!(
                "valutan {currency} stöds inte; Bokis tar bara emot rader i SEK"
            )));
        }
        let amount = parse_amount(get(c_amount)?).map_err(|e| at(e.to_string()))?;
        let fee = parse_amount(get(c_fee)?).map_err(|e| at(e.to_string()))?;
        let net = parse_amount(get(c_net)?).map_err(|e| at(e.to_string()))?;
        if amount - fee != net {
            return Err(at(format!(
                "netto {} stämmer inte med belopp {} minus avgift {}",
                ore_text(net),
                ore_text(amount),
                ore_text(fee)
            )));
        }
        let created = get(c_created)?;
        let date = |s: &str| {
            parse_date(s.get(..10).unwrap_or(s), "%Y-%m-%d").map_err(|e| at(e.to_string()))
        };
        let booking_date = date(created)?;
        let value_date = match opt(c_available) {
            Some(a) => Some(date(a)?),
            None => None,
        };
        let kind = get(c_type)?;
        let mut text = type_title(kind).to_string();
        if let Some(d) = opt(c_description) {
            text.push_str(": ");
            text.push_str(d);
        }
        if fee != 0 {
            text.push_str(&format!(
                " (brutto {}, avgift {})",
                ore_text(amount),
                ore_text(fee)
            ));
        }
        parsed.push((
            created.to_string(),
            BankRow {
                account: account.to_string(),
                booking_date,
                value_date,
                amount_ore: net,
                currency,
                text,
                reference: opt(c_source).map(str::to_string),
                counterparty: Some("Stripe".into()),
                balance_ore: None,
                entry_id: String::new(),
                previous_entry_ids: Vec::new(),
                bank_ref: None,
            },
            id.to_string(),
        ));
    }
    // Äldst först; samma tidpunkt behåller filens ordning.
    parsed.sort_by(|a, b| a.0.cmp(&b.0));
    let ids: Vec<Option<String>> = parsed.iter().map(|(_, _, id)| Some(id.clone())).collect();
    let mut rows: Vec<BankRow> = parsed.into_iter().map(|(_, r, _)| r).collect();
    assign_entry_ids(&mut rows, "stripe", &ids);
    Ok(rows)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;

    /// En påhittad export med påhittade id:n och belopp, senaste raden först.
    pub(crate) const EXAMPLE: &str = "\u{feff}id,Type,Source,Amount,Fee,Net,Currency,Created (UTC),Available On (UTC),Description\n\
        txn_exempel0003,payout,po_exempel0001,\"-240,87\",\"0,00\",\"-240,87\",sek,2026-11-20 06:00,2026-11-20 06:00,STRIPE PAYOUT\n\
        txn_exempel0002,charge,ch_exempel0002,\"125,00\",\"4,38\",\"120,62\",sek,2026-11-12 09:30,2026-11-19 00:00,Prenumeration november\n\
        txn_exempel0001,charge,ch_exempel0001,\"125,00\",\"4,75\",\"120,25\",sek,2026-11-11 23:45,2026-11-18 00:00,Prenumeration november\n";

    #[test]
    fn rows_in_time_order_with_net_amounts() {
        assert!(is_header(EXAMPLE.lines().next().unwrap()));
        let rows = parse(EXAMPLE, "Stripe").unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].booking_date.to_string(), "2026-11-11");
        assert_eq!(rows[0].amount_ore, 12_025);
        assert_eq!(
            rows[0].text,
            "Betalning: Prenumeration november (brutto 125,00, avgift 4,75)"
        );
        assert_eq!(rows[0].reference.as_deref(), Some("ch_exempel0001"));
        assert_eq!(rows[0].value_date.unwrap().to_string(), "2026-11-18");
        assert_eq!(rows[2].amount_ore, -24_087);
        assert_eq!(rows[2].text, "Utbetalning till bank: STRIPE PAYOUT");
        assert_eq!(rows[2].currency, "SEK");
        // Betalningarna minus utbetalningen: saldot hos Stripe blir noll.
        assert_eq!(rows.iter().map(|r| r.amount_ore).sum::<i64>(), 0);
    }

    #[test]
    fn ids_come_from_stripe_and_survive_reordering() {
        let a = parse(EXAMPLE, "Stripe").unwrap();
        let mut lines: Vec<&str> = EXAMPLE.lines().collect();
        lines[1..].reverse();
        let b = parse(&lines.join("\n"), "Stripe").unwrap();
        assert_eq!(a, b);
        assert_ne!(a[0].entry_id, a[1].entry_id);
    }

    #[test]
    fn columns_by_name_and_point_decimals() {
        let data = "Created (UTC),Net,Fee,Amount,Type,id,Currency\n\
                    2026-11-11 08:00,120.62,4.38,125.00,charge,txn_x1,SEK\n";
        let rows = parse(data, "Stripe").unwrap();
        assert_eq!(rows[0].amount_ore, 12_062);
    }

    #[test]
    fn wrong_files_are_refused() {
        let eur = EXAMPLE.replace(",sek,2026-11-12", ",eur,2026-11-12");
        assert!(parse(&eur, "Stripe")
            .unwrap_err()
            .to_string()
            .contains("EUR"));
        let bad_net = EXAMPLE.replace("\"120,62\"", "\"120,63\"");
        assert!(parse(&bad_net, "Stripe")
            .unwrap_err()
            .to_string()
            .contains("netto"));
        assert!(!is_header("Datum;Text;Belopp;Saldo"));
        assert!(parse("id,Type\n", "Stripe").is_err());
    }
}
