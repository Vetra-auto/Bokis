//! Noterna, i den ordning K2 punkt 18.2 anger: redovisningsprinciper,
//! noter till enskilda poster och övriga noter.
//!
//! - Redovisningsprinciper (ÅRL 5 kap. 4 §, K2 punkt 18.3–18.4): att
//!   årsredovisningslagen och K2 tillämpas, redovisningsvalutan och enheten
//!   (punkt 3.8–3.9) och grunderna för avskrivning per konto ur
//!   inventarieregistret.
//! - Medelantalet anställda (ÅRL 5 kap. 20 §), ur texterna.
//! - Anläggningstillgångar (ÅRL 5 kap. 8 §, K2 punkt 18.10): anskaffnings-
//!   värden och avskrivningar per konto ur inventarieregistret.
//! - Ställda säkerheter (5 kap. 14 §), eventualförpliktelser (5 kap. 15 §)
//!   och väsentliga händelser efter räkenskapsårets slut (5 kap. 22 §) när
//!   texterna anger dem, och egna noter.

use std::collections::BTreeMap;

use chrono::NaiveDate;

use bok_core::AccountNumber;
use bok_inventarier::{Asset, Plan};

use crate::amounts::round_kr;
use crate::text::ReportText;

/// En not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// Notens nummer.
    pub number: u32,
    /// Rubriken.
    pub title: String,
    /// Innehållet.
    pub body: NoteBody,
}

/// Vad en not innehåller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoteBody {
    /// Stycken med text.
    Text(Vec<String>),
    /// Anläggningstillgångar per konto.
    Assets(Vec<AssetNote>),
}

/// Anskaffningsvärden och avskrivningar för ett tillgångskonto, i hela kronor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetNote {
    /// Tillgångskontot.
    pub account: AccountNumber,
    /// Kontots namn.
    pub name: String,
    /// Ingående anskaffningsvärden.
    pub opening_cost: i64,
    /// Årets anskaffningar.
    pub purchases: i64,
    /// Avyttringar och utrangeringar.
    pub disposals: i64,
    /// Ingående ackumulerade avskrivningar (negativt).
    pub opening_depreciation: i64,
    /// Återförda avskrivningar på avyttringar och utrangeringar.
    pub disposed_depreciation: i64,
    /// Årets avskrivningar (negativt).
    pub year_depreciation: i64,
}

impl AssetNote {
    /// Utgående anskaffningsvärden.
    pub fn closing_cost(&self) -> i64 {
        self.opening_cost + self.purchases - self.disposals
    }

    /// Utgående ackumulerade avskrivningar (negativt).
    pub fn closing_depreciation(&self) -> i64 {
        self.opening_depreciation + self.disposed_depreciation + self.year_depreciation
    }

    /// Redovisat värde vid årets slut.
    pub fn book_value(&self) -> i64 {
        self.closing_cost() + self.closing_depreciation()
    }
}

fn held_at(a: &Asset, at: NaiveDate) -> bool {
    a.details.acquired <= at
        && match &a.disposal {
            None => true,
            Some(d) if d.is_void() => false,
            Some(d) => d.date > at,
        }
}

/// Anläggningsnoten per tillgångskonto för räkenskapsåret, i öre före
/// avrundning. Felregistrerade inventarier räknas inte.
pub fn asset_notes(
    assets: &[Asset],
    start: NaiveDate,
    end: NaiveDate,
    names: &BTreeMap<AccountNumber, String>,
) -> Vec<AssetNote> {
    let before = start.pred_opt().unwrap_or(start);
    let mut per: BTreeMap<AccountNumber, [i64; 6]> = BTreeMap::new();
    for a in assets.iter().filter(|a| !a.is_void()) {
        let in_year_disposal = a
            .disposal
            .as_ref()
            .filter(|d| !d.is_void() && d.date >= start && d.date <= end);
        let relevant = held_at(a, before)
            || (a.details.acquired >= start && a.details.acquired <= end)
            || in_year_disposal.is_some();
        if !relevant {
            continue;
        }
        let plan = Plan::of(&a.details);
        let cost = a.details.cost.ore();
        let e = per.entry(a.details.accounts.asset).or_insert([0; 6]);
        let opening_acc = if held_at(a, before) {
            plan.accumulated_through(before).ore()
        } else {
            0
        };
        if held_at(a, before) {
            e[0] += cost;
            e[3] -= opening_acc;
        } else {
            e[1] += cost;
        }
        let closing_acc = match in_year_disposal {
            Some(d) => {
                let acc = plan.accumulated_before(d.date).ore();
                e[2] += cost;
                e[4] += acc;
                acc
            }
            None => plan.accumulated_through(end).ore(),
        };
        e[5] -= closing_acc - opening_acc;
    }
    per.into_iter()
        .map(|(account, v)| AssetNote {
            account,
            name: names.get(&account).cloned().unwrap_or_default(),
            opening_cost: round_kr(v[0]),
            purchases: round_kr(v[1]),
            disposals: round_kr(v[2]),
            opening_depreciation: round_kr(v[3]),
            disposed_depreciation: round_kr(v[4]),
            year_depreciation: round_kr(v[5]),
        })
        .collect()
}

/// Grunderna för avskrivning per tillgångskonto (K2 punkt 18.4), som text.
pub fn depreciation_principles(
    assets: &[Asset],
    end: NaiveDate,
    names: &BTreeMap<AccountNumber, String>,
) -> Vec<String> {
    let mut lives: BTreeMap<AccountNumber, Vec<u32>> = BTreeMap::new();
    let mut residual = false;
    for a in assets
        .iter()
        .filter(|a| !a.is_void() && a.details.acquired <= end)
    {
        let list = lives.entry(a.details.accounts.asset).or_default();
        if !list.contains(&a.details.life_months) {
            list.push(a.details.life_months);
        }
        residual |= !a.details.residual.is_zero();
    }
    let mut out: Vec<String> = lives
        .into_iter()
        .map(|(account, mut months)| {
            months.sort_unstable();
            let periods: Vec<String> = months.iter().map(|m| life_text(*m)).collect();
            let name = names.get(&account).cloned().unwrap_or_default();
            format!(
                "{} ({account}) skrivs av linjärt över {}.",
                if name.is_empty() {
                    "Tillgångarna".to_string()
                } else {
                    name
                },
                periods.join(" respektive ")
            )
        })
        .collect();
    if residual {
        out.push(
            "Inventarier med ett beräknat restvärde skrivs av ned till restvärdet (K2 punkt 10.25)."
                .into(),
        );
    }
    out
}

/// En nyttjandeperiod som "3 år" eller "18 månader".
fn life_text(months: u32) -> String {
    if months.is_multiple_of(12) {
        format!("{} år", months / 12)
    } else {
        format!("{months} månader")
    }
}

/// Alla noter, numrerade i ordning. Ger också numret på anläggningsnoten,
/// som balansräkningen hänvisar till.
pub fn build(
    text: &ReportText,
    assets: &[Asset],
    start: NaiveDate,
    end: NaiveDate,
    names: &BTreeMap<AccountNumber, String>,
) -> (Vec<Note>, Option<u32>) {
    let mut notes = Vec::new();
    let mut push = |title: &str, body: NoteBody| {
        let number = u32::try_from(notes.len()).unwrap_or(0) + 1;
        notes.push(Note {
            number,
            title: title.to_string(),
            body,
        });
        number
    };
    let mut principles = vec![
        "Årsredovisningen är upprättad i enlighet med årsredovisningslagen och \
         Bokföringsnämndens allmänna råd (BFNAR 2016:10) om årsredovisning i mindre företag."
            .to_string(),
        "Redovisningsvalutan är svenska kronor. Beloppen anges i hela kronor.".to_string(),
    ];
    principles.extend(depreciation_principles(assets, end, names));
    push("Redovisningsprinciper", NoteBody::Text(principles));
    push(
        "Medelantal anställda",
        NoteBody::Text(vec![format!(
            "Medelantalet anställda under räkenskapsåret har varit {}.",
            text.employees_text()
        )]),
    );
    let asset_rows = asset_notes(assets, start, end, names);
    let asset_note = if asset_rows.is_empty() {
        None
    } else {
        Some(push(
            "Materiella anläggningstillgångar",
            NoteBody::Assets(asset_rows),
        ))
    };
    for (title, value) in [
        ("Ställda säkerheter", &text.pledged),
        ("Eventualförpliktelser", &text.contingent),
        (
            "Väsentliga händelser efter räkenskapsårets slut",
            &text.after_year_end,
        ),
    ] {
        if let Some(v) = value {
            push(title, NoteBody::Text(paragraphs(v)));
        }
    }
    for n in &text.extra_notes {
        push(n.title.trim(), NoteBody::Text(paragraphs(&n.text)));
    }
    (notes, asset_note)
}

/// En text delad i stycken vid tomma rader.
pub fn paragraphs(text: &str) -> Vec<String> {
    text.split("\n\n")
        .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|p| !p.is_empty())
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::testdata::{d, laptop};

    #[test]
    fn the_asset_note_follows_the_register() {
        let names = BTreeMap::from([(laptop(1).details.accounts.asset, "Inventarier".to_string())]);
        let rows = asset_notes(&[laptop(1)], d(2026, 4, 27), d(2026, 12, 31), &names);
        assert_eq!(rows.len(), 1);
        let r = &rows[0];
        assert_eq!((r.opening_cost, r.purchases, r.disposals), (0, 36_000, 0));
        // 36 000 kr på 36 månader från maj: åtta månader i år.
        assert_eq!(r.year_depreciation, -8_000);
        assert_eq!(r.book_value(), 28_000);

        let next = asset_notes(&[laptop(1)], d(2027, 1, 1), d(2027, 12, 31), &names);
        assert_eq!(next[0].opening_cost, 36_000);
        assert_eq!(next[0].opening_depreciation, -8_000);
        assert_eq!(next[0].year_depreciation, -12_000);
        assert_eq!(next[0].book_value(), 16_000);
    }

    #[test]
    fn principles_name_each_account() {
        let names = BTreeMap::from([(laptop(1).details.accounts.asset, "Inventarier".to_string())]);
        let lines = depreciation_principles(&[laptop(1)], d(2026, 12, 31), &names);
        assert_eq!(
            lines,
            vec!["Inventarier (1220) skrivs av linjärt över 3 år.".to_string()]
        );
        assert_eq!(life_text(18), "18 månader");
    }

    #[test]
    fn paragraphs_split_on_blank_lines() {
        assert_eq!(
            paragraphs("a\nb\n\n c "),
            vec!["a b".to_string(), "c".to_string()]
        );
    }
}
