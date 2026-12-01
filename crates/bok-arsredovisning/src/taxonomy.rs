//! Elementlistan ur taxonomierna, för att kontrollera iXBRL-filen utan nät.
//!
//! `data/k2-element.txt` är ett utdrag ur taxonomiernas dokumentation på
//! taxonomier.se (källa och version står i filens huvud): varje element med
//! typ (item eller tuple), periodtyp, saldotyp, datatyp och om det är
//! abstrakt. Kontrollen i [`crate::ixbrl_check`] använder listan för att se
//! att varje tagg finns, inte är abstrakt och har rätt slags kontext.

use std::collections::HashMap;

/// Taxonomin för K2-årsredovisning för aktiebolag (inbyggd).
pub const ENTRY_POINT: &str =
    "http://xbrl.taxonomier.se/se/fr/gaap/k2-all/ab/risab/2024-09-12/se-k2-ab-risab-2024-09-12.xsd";
/// Taxonomin för fastställelseintyg, aktiebolag utan koncern.
pub const CERTIFICATE_ENTRY_POINT: &str =
    "http://xbrl.taxonomier.se/se/fr/gaap/coa/rplc/2020-12-01/se-coa-rplc-2020-12-01.xsd";

/// Prefixen och deras namnrymder, ur taxonomiernas scheman.
pub const NAMESPACES: [(&str, &str); 5] = [
    (
        "se-gen-base",
        "http://www.taxonomier.se/se/fr/gen-base/2021-10-31",
    ),
    (
        "se-cd-base",
        "http://www.taxonomier.se/se/fr/cd-base/2021-10-31",
    ),
    (
        "se-mem-base",
        "http://www.taxonomier.se/se/fr/mem-base/2021-10-31",
    ),
    (
        "se-gaap-ext",
        "http://www.taxonomier.se/se/fr/gaap/gaap-ext/2024-09-12",
    ),
    (
        "se-comp-base",
        "http://www.bolagsverket.se/se/fr/comp-base/2020-12-01",
    ),
];

const BUNDLED: &str = include_str!("../data/k2-element.txt");

/// Periodtyp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeriodType {
    /// En tidpunkt (balansposter).
    Instant,
    /// En period (resultatposter och texter).
    Duration,
}

/// Ett element ur listan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    /// Prefix och namn.
    pub name: String,
    /// Sant för en tuple.
    pub is_tuple: bool,
    /// Periodtypen, saknas för tupler.
    pub period: Option<PeriodType>,
    /// `credit`, `debit` eller tomt.
    pub balance: String,
    /// Datatypen, till exempel `xbrli:monetaryItemType`.
    pub data_type: String,
    /// Abstrakta element får inte taggas.
    pub is_abstract: bool,
}

impl Element {
    /// Är elementet numeriskt (taggas med `ix:nonFraction`)?
    pub fn is_numeric(&self) -> bool {
        matches!(
            self.data_type.as_str(),
            "xbrli:monetaryItemType" | "xbrli:pureItemType" | "xbrli:decimalItemType"
        )
    }
}

/// Elementlistan.
#[derive(Debug, Clone)]
pub struct Taxonomy {
    elements: HashMap<String, Element>,
}

impl Taxonomy {
    /// Den inbyggda listan.
    pub fn bundled() -> Taxonomy {
        Taxonomy::parse(BUNDLED)
    }

    /// Läser en lista; rader som inte går att läsa hoppas över.
    pub fn parse(text: &str) -> Taxonomy {
        let elements = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|l| {
                let f: Vec<&str> = l.split(';').collect();
                (f.len() >= 6).then(|| Element {
                    name: f[0].to_string(),
                    is_tuple: f[1] == "tuple",
                    period: match f[2] {
                        "instant" => Some(PeriodType::Instant),
                        "duration" => Some(PeriodType::Duration),
                        _ => None,
                    },
                    balance: f[3].to_string(),
                    data_type: f[4].to_string(),
                    is_abstract: f[5] == "abstrakt",
                })
            })
            .map(|e| (e.name.clone(), e))
            .collect();
        Taxonomy { elements }
    }

    /// Ett element efter prefix och namn.
    pub fn get(&self, name: &str) -> Option<&Element> {
        self.elements.get(name)
    }

    /// Antal element.
    pub fn len(&self) -> usize {
        self.elements.len()
    }

    /// Sant om listan är tom.
    pub fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_list_has_the_statements_and_the_certificate() {
        let t = Taxonomy::bundled();
        assert!(t.len() > 1000, "{}", t.len());
        let n = t.get("se-gen-base:Nettoomsattning").unwrap();
        assert_eq!(
            (n.period, n.balance.as_str()),
            (Some(PeriodType::Duration), "credit")
        );
        assert!(n.is_numeric() && !n.is_abstract);
        let a = t.get("se-gen-base:Tillgangar").unwrap();
        assert_eq!(
            (a.period, a.balance.as_str()),
            (Some(PeriodType::Instant), "debit")
        );
        assert!(
            t.get("se-gaap-ext:UnderskriftArsredovisningForetradareTuple")
                .unwrap()
                .is_tuple
        );
        assert!(t.get("se-comp-base:Arsstamma").is_some());
        assert!(
            t.get("se-gen-base:ResultatrakningKostnadsslagsindeladAbstract")
                .unwrap()
                .is_abstract
        );
        assert!(t.get("se-gen-base:Finns").is_none());
    }
}
