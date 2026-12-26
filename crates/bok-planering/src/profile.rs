//! Profilen: uppgifter om företaget, var och en med källa och datum.

use chrono::NaiveDate;

/// En nyckel i profilen och de värden den kan ha.
#[derive(Debug)]
pub struct KeyDef {
    pub key: &'static str,
    pub title: &'static str,
    pub values: &'static [&'static str],
}

pub const VAT_PERIOD: &str = "momsperiod";
pub const EMPLOYER: &str = "arbetsgivare";
pub const PRELIMINARY_TAX: &str = "preliminarskatt";

/// Nycklarna är en fast lista: bara de kan påverka ett datum.
pub const KEYS: &[KeyDef] = &[
    KeyDef {
        key: VAT_PERIOD,
        title: "Redovisningsperiod för moms",
        values: &["helar", "kvartal", "manad", "ingen"],
    },
    KeyDef {
        key: "momsmetod",
        title: "Redovisningsmetod för moms",
        values: &["faktureringsmetoden", "bokslutsmetoden"],
    },
    KeyDef {
        key: EMPLOYER,
        title: "Registrerad som arbetsgivare",
        values: &["ja", "nej"],
    },
    KeyDef {
        key: PRELIMINARY_TAX,
        title: "Betalar debiterad preliminärskatt varje månad",
        values: &["ja", "nej"],
    },
    KeyDef {
        key: "f-skatt",
        title: "Godkänd för F-skatt",
        values: &["ja", "nej"],
    },
];

pub fn key_def(key: &str) -> Option<&'static KeyDef> {
    KEYS.iter().find(|k| k.key == key)
}

/// En uppgift i profilen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    pub key: String,
    pub value: String,
    /// Från och med vilken dag den gäller; `None` är från början.
    pub valid_from: Option<NaiveDate>,
    /// Var uppgiften står, till exempel "Verksamt, Skatter och avgifter".
    pub source: String,
    /// Dagen då uppgiften lästes i källan.
    pub retrieved: NaiveDate,
    /// Den som lade in eller bekräftade uppgiften.
    pub added_by: String,
    /// Agenten som föreslog den, om det var en agent.
    pub proposed_by: Option<String>,
}

/// Uppgifterna, sorterade efter nyckel och dag.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Profile {
    pub facts: Vec<Fact>,
}

impl Profile {
    /// Uppgiften som gäller den dagen.
    pub fn at(&self, key: &str, date: NaiveDate) -> Option<&Fact> {
        self.facts
            .iter()
            .filter(|f| f.key == key && f.valid_from.is_none_or(|from| from <= date))
            .max_by_key(|f| f.valid_from)
    }

    pub fn is(&self, key: &str, value: &str, date: NaiveDate) -> bool {
        self.at(key, date).is_some_and(|f| f.value == value)
    }

    pub fn has(&self, key: &str) -> bool {
        self.facts.iter().any(|f| f.key == key)
    }
}
