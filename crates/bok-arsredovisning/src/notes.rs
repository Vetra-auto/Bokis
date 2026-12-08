//! Noterna, i den ordning K2 punkt 18.2 anger: redovisningsprinciper,
//! noter till enskilda poster och övriga noter.
//!
//! - Redovisningsprinciper (ÅRL 5 kap. 4 §, K2 punkt 18.3–18.4): att
//!   årsredovisningslagen och K2 tillämpas, redovisningsvalutan och enheten
//!   (punkt 3.8–3.9) och grunderna för avskrivning per konto ur
//!   inventarieregistret.
//! - Medelantalet anställda (ÅRL 5 kap. 20 §), ur texterna.
//! - Anläggningstillgångar (ÅRL 5 kap. 8 §, K2 punkt 18.10): anskaffnings-
//!   värden och avskrivningar per post (se [`crate::asset_posts`]) ur
//!   inventarieregistret; ett konto utan post står för sig.
//! - Finansiella anläggningstillgångar (ÅRL 5 kap. 8 §) ur kontona 1300–1399,
//!   som inte finns i inventarieregistret: till exempel en hyresdeposition.
//!   Årets debet är tillkommande, årets kredit avgående.
//! - Ställda säkerheter (5 kap. 14 §), eventualförpliktelser (5 kap. 15 §)
//!   och väsentliga händelser efter räkenskapsårets slut (5 kap. 22 §) när
//!   texterna anger dem, och egna noter.

use std::collections::BTreeMap;

use chrono::NaiveDate;

use bok_core::AccountNumber;
use bok_inventarier::{Asset, Plan};

use crate::amounts::round_kr;
use crate::asset_posts;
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
    /// Anläggningstillgångar per post.
    Assets(Vec<AssetNote>),
    /// Medelantalet anställda, som text med decimalkomma.
    Employees(String),
    /// Finansiella anläggningstillgångar per konto.
    Financial(Vec<FinancialNote>),
}

/// Ett kontos rörelser under året, i öre, ur bokföringen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinancialMovement {
    /// Kontot.
    pub account: AccountNumber,
    /// Kontots namn.
    pub name: String,
    /// Saldot vid årets början.
    pub opening_ore: i64,
    /// Årets debet.
    pub debit_ore: i64,
    /// Årets kredit.
    pub credit_ore: i64,
}

/// En finansiell anläggningstillgång i noten, i hela kronor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinancialNote {
    /// Kontot.
    pub account: AccountNumber,
    /// Kontots namn.
    pub name: String,
    /// Ingående anskaffningsvärden.
    pub opening: i64,
    /// Tillkommande tillgångar.
    pub additions: i64,
    /// Avgående tillgångar.
    pub disposals: i64,
}

impl FinancialNote {
    /// Utgående anskaffningsvärden, tillika redovisat värde.
    pub fn closing(&self) -> i64 {
        self.opening + self.additions - self.disposals
    }
}

/// Kontona i 1300–1399 som har ett saldo eller rörelser under året.
pub fn financial_notes(movements: &[FinancialMovement]) -> Vec<FinancialNote> {
    movements
        .iter()
        .filter(|m| (1300..=1399).contains(&i64::from(m.account)))
        .filter(|m| m.opening_ore != 0 || m.debit_ore != 0 || m.credit_ore != 0)
        .map(|m| FinancialNote {
            account: m.account,
            name: m.name.clone(),
            opening: round_kr(m.opening_ore),
            additions: round_kr(m.debit_ore),
            disposals: round_kr(m.credit_ore),
        })
        .collect()
}

/// Anskaffningsvärden och avskrivningar för en post, i hela kronor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetNote {
    /// Posten (plats i [`crate::asset_posts::ASSET_POSTS`]), eller `None`
    /// för ett konto som inte hör till någon post.
    pub post: Option<usize>,
    /// Tillgångskontona i posten.
    pub accounts: Vec<AccountNumber>,
    /// Postens rubrik, eller kontots namn.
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

    /// Sant för en materiell post (eller ett konto i 11xx–12xx utan post).
    pub fn is_tangible(&self) -> bool {
        match self.post {
            Some(p) => p >= asset_posts::FIRST_TANGIBLE,
            None => self
                .accounts
                .iter()
                .all(|a| (1100..=1299).contains(&i64::from(*a))),
        }
    }

    /// Notens nio rader i [`crate::asset_posts::ROWS`] ordning, som de visas
    /// (avyttringar och avskrivningar negativa).
    pub fn values(&self) -> [i64; 9] {
        [
            self.opening_cost,
            self.purchases,
            -self.disposals,
            self.closing_cost(),
            self.opening_depreciation,
            self.disposed_depreciation,
            self.year_depreciation,
            self.closing_depreciation(),
            self.book_value(),
        ]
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

/// Sorteringsnyckeln för en tabell i anläggningsnoten: 0 och posten, eller 1
/// och kontot för ett konto utan post.
type PostKey = (u8, usize, i64);

/// Anläggningsnoten per post för räkenskapsåret, summerad i öre och sedan
/// avrundad. Felregistrerade inventarier räknas inte.
pub fn asset_notes(
    assets: &[Asset],
    start: NaiveDate,
    end: NaiveDate,
    names: &BTreeMap<AccountNumber, String>,
) -> Vec<AssetNote> {
    let before = start.pred_opt().unwrap_or(start);
    // Nyckeln: posterna i ordning först, sedan konton utan post.
    let mut per: BTreeMap<PostKey, ([i64; 6], Vec<AccountNumber>)> = BTreeMap::new();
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
        let account = a.details.accounts.asset;
        let key = match asset_posts::post_of(i64::from(account)) {
            Some(p) => (0, p, 0),
            None => (1, 0, i64::from(account)),
        };
        let (e, accounts) = per.entry(key).or_insert(([0; 6], Vec::new()));
        if !accounts.contains(&account) {
            accounts.push(account);
            accounts.sort();
        }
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
        .map(|((kind, post, _), (v, accounts))| AssetNote {
            post: (kind == 0).then_some(post),
            name: if kind == 0 {
                asset_posts::ASSET_POSTS[post].title.to_string()
            } else {
                accounts
                    .first()
                    .and_then(|a| names.get(a))
                    .cloned()
                    .unwrap_or_default()
            },
            accounts,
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
    financial: &[FinancialMovement],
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
        NoteBody::Employees(text.employees_text()),
    );
    let asset_rows = asset_notes(assets, start, end, names);
    let asset_note = if asset_rows.is_empty() {
        None
    } else {
        // Bara materiella poster (från Byggnader och mark) ger notens vanliga rubrik.
        let tangible = asset_rows.iter().all(AssetNote::is_tangible);
        Some(push(
            if tangible {
                "Materiella anläggningstillgångar"
            } else {
                "Anläggningstillgångar"
            },
            NoteBody::Assets(asset_rows),
        ))
    };
    let financial_rows = financial_notes(financial);
    if !financial_rows.is_empty() {
        push(
            "Finansiella anläggningstillgångar",
            NoteBody::Financial(financial_rows),
        );
    }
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

/// Varningar för anläggningsnoter som inte kan taggas i iXBRL-filen: konton
/// utan post, poster utan not i taxonomin för K2, och rader utan begrepp som
/// har ett belopp.
pub fn untagged_asset_warnings(notes: &[Note]) -> Vec<String> {
    let mut out = Vec::new();
    for n in notes {
        let NoteBody::Assets(rows) = &n.body else {
            continue;
        };
        for a in rows {
            let accounts: Vec<String> = a.accounts.iter().map(ToString::to_string).collect();
            let label = format!("{} ({})", a.name, accounts.join(", "));
            match a.post {
                None => out.push(format!(
                    "Anläggningsnoten för {label} taggas inte i iXBRL-filen: kontot hör inte till \
                     någon post i balansräkningens anläggningstillgångar."
                )),
                Some(p) if asset_posts::ASSET_POSTS[p].base.is_none() => out.push(format!(
                    "Anläggningsnoten för {label} taggas inte i iXBRL-filen: taxonomin för K2 har \
                     ingen sådan not."
                )),
                Some(p) => {
                    for (row, v) in a.values().iter().enumerate() {
                        if *v != 0 && asset_posts::concept(p, row).is_none() {
                            out.push(format!(
                                "Raden {} i anläggningsnoten för {label} taggas inte i \
                                 iXBRL-filen: taxonomin har inget begrepp för den.",
                                asset_posts::ROWS[row].0
                            ));
                        }
                    }
                }
            }
        }
    }
    out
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
