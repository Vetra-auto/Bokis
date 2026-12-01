//! Uppställningsformerna i K2 (BFNAR 2016:10) och vilka INK2R-fält som
//! ingår i varje post.
//!
//! Resultaträkningen följer punkt 4.4 (kostnadsslagsindelad, med rubriker
//! och summeringsrader). Balansräkningen följer den förkortade formen i
//! punkt 4.8, som ett mindre företag får använda (årsredovisningslagen
//! 3 kap. 4 § femte stycket), med aktiebolagets eget kapital enligt punkt
//! 4.12. Den förkortade formen behövs för att Skatteverkets räkenskapsschema
//! INK2R slår ihop några av den fullständiga uppställningens poster, till
//! exempel maskiner och inventarier.
//!
//! Posternas namn är K2:s. Fältnumren är INK2R:s (fältförteckningen för
//! perioden, se `bok-deklaration`), där resultaträkningens fält har tecken:
//! intäkter positiva och kostnader negativa, som K2 punkt 4.3 vill ha dem.

/// En post: K2:s namn och INK2R-fälten (fältnummer) som summeras.
pub type PostDef = (&'static str, &'static [&'static str]);

/// En grupp i resultaträkningen: rubrik, poster, summeringsrad och raden
/// som följer gruppen (till exempel Rörelseresultat).
#[derive(Debug, Clone, Copy)]
pub struct RrGroup {
    /// Rubriken.
    pub heading: &'static str,
    /// Posterna.
    pub posts: &'static [PostDef],
    /// Summeringsraden för gruppen, om uppställningen har en.
    pub sum: Option<&'static str>,
    /// Raden efter gruppen med summan av allt hittills.
    pub total: Option<Total>,
}

/// En summeringsrad över allt hittills och när den visas.
#[derive(Debug, Clone, Copy)]
pub struct Total {
    /// Radens namn.
    pub title: &'static str,
    /// Visas alltid, eller bara när gruppen (eller, för Resultat före skatt,
    /// gruppen Skatter) har något att redovisa (K2 punkt 3.5).
    pub show: Show,
}

/// När en summeringsrad visas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// Alltid.
    Always,
    /// När gruppen har poster.
    WithGroup,
    /// När nästa grupp har poster.
    WithNextGroup,
}

/// Resultaträkningen enligt K2 punkt 4.4.
pub const INCOME_STATEMENT: [RrGroup; 5] = [
    RrGroup {
        heading: "Rörelseintäkter, lagerförändringar m.m.",
        posts: &[
            ("Nettoomsättning", &["3.1"]),
            (
                "Förändring av lager av produkter i arbete, färdiga varor och pågående arbete för annans räkning",
                &["3.2"],
            ),
            ("Aktiverat arbete för egen räkning", &["3.3"]),
            ("Övriga rörelseintäkter", &["3.4"]),
        ],
        sum: Some("Summa rörelseintäkter, lagerförändringar m.m."),
        total: None,
    },
    RrGroup {
        heading: "Rörelsekostnader",
        posts: &[
            ("Råvaror och förnödenheter", &["3.5"]),
            ("Handelsvaror", &["3.6"]),
            ("Övriga externa kostnader", &["3.7"]),
            ("Personalkostnader", &["3.8"]),
            (
                "Av- och nedskrivningar av materiella och immateriella anläggningstillgångar",
                &["3.9"],
            ),
            (
                "Nedskrivningar av omsättningstillgångar utöver normala nedskrivningar",
                &["3.10"],
            ),
            ("Övriga rörelsekostnader", &["3.11"]),
        ],
        sum: Some("Summa rörelsekostnader"),
        total: Some(Total {
            title: "Rörelseresultat",
            show: Show::Always,
        }),
    },
    RrGroup {
        heading: "Finansiella poster",
        posts: &[
            ("Resultat från andelar i koncernföretag", &["3.12"]),
            (
                "Resultat från andelar i intresseföretag och gemensamt styrda företag",
                &["3.13"],
            ),
            (
                "Resultat från övriga företag som det finns ett ägarintresse i",
                &["3.14"],
            ),
            (
                "Resultat från övriga finansiella anläggningstillgångar",
                &["3.15"],
            ),
            (
                "Övriga ränteintäkter och liknande resultatposter",
                &["3.16"],
            ),
            (
                "Nedskrivningar av finansiella anläggningstillgångar och kortfristiga placeringar",
                &["3.17"],
            ),
            ("Räntekostnader och liknande resultatposter", &["3.18"]),
        ],
        sum: Some("Summa finansiella poster"),
        total: Some(Total {
            title: "Resultat efter finansiella poster",
            show: Show::WithGroup,
        }),
    },
    RrGroup {
        heading: "Bokslutsdispositioner",
        posts: &[
            ("Erhållna koncernbidrag", &["3.20"]),
            ("Lämnade koncernbidrag", &["3.19"]),
            ("Förändring av periodiseringsfonder", &["3.21", "3.22"]),
            ("Förändring av överavskrivningar", &["3.23"]),
            ("Övriga bokslutsdispositioner", &["3.24"]),
        ],
        sum: Some("Summa bokslutsdispositioner"),
        total: Some(Total {
            title: "Resultat före skatt",
            show: Show::WithNextGroup,
        }),
    },
    RrGroup {
        heading: "Skatter",
        posts: &[("Skatt på årets resultat", &["3.25"])],
        sum: None,
        total: Some(Total {
            title: "Årets resultat",
            show: Show::Always,
        }),
    },
];

/// En grupp i balansräkningen: underrubrik, poster och summeringsrad.
#[derive(Debug, Clone, Copy)]
pub struct BrGroup {
    /// Underrubriken, eller `None` för poster som står för sig själva.
    pub heading: Option<&'static str>,
    /// Posterna.
    pub posts: &'static [PostDef],
    /// Summeringsraden.
    pub sum: Option<&'static str>,
}

/// Tillgångssidan i förkortad form (K2 punkt 4.8).
pub const ASSETS: [BrGroup; 2] = [
    BrGroup {
        heading: Some("Anläggningstillgångar"),
        posts: &[
            ("Immateriella anläggningstillgångar", &["2.1", "2.2"]),
            (
                "Materiella anläggningstillgångar",
                &["2.3", "2.4", "2.5", "2.6"],
            ),
            (
                "Finansiella anläggningstillgångar",
                &["2.7", "2.8", "2.9", "2.10", "2.11", "2.12"],
            ),
        ],
        sum: Some("Summa anläggningstillgångar"),
    },
    BrGroup {
        heading: Some("Omsättningstillgångar"),
        posts: &[
            (
                "Varulager m.m.",
                &["2.13", "2.14", "2.15", "2.16", "2.17", "2.18"],
            ),
            (
                "Kortfristiga fordringar",
                &["2.19", "2.20", "2.21", "2.22", "2.23"],
            ),
            ("Kortfristiga placeringar", &["2.24", "2.25"]),
            ("Kassa och bank", &["2.26"]),
        ],
        sum: Some("Summa omsättningstillgångar"),
    },
];

/// Namnet på posten med materiella anläggningstillgångar, som får not om
/// anläggningstillgångarna.
pub const TANGIBLE: &str = "Materiella anläggningstillgångar";
/// Posten Kassa och bank, som taxonomin skiljer från redovisningsmedel.
pub const CASH: &str = "Kassa och bank";
/// Redovisningsmedel (BAS 199x), en egen rad när det finns sådana.
pub const CLIENT_FUNDS: &str = "Redovisningsmedel";

/// Summeringsraden för tillgångarna.
pub const TOTAL_ASSETS: &str = "SUMMA TILLGÅNGAR";
/// Rubriken för eget kapital och skulder.
pub const EQUITY_AND_LIABILITIES: &str = "EGET KAPITAL OCH SKULDER";
/// Summeringsraden för eget kapital och skulder.
pub const TOTAL_EQUITY_AND_LIABILITIES: &str = "SUMMA EGET KAPITAL OCH SKULDER";

/// Posterna efter eget kapital i förkortad form (K2 punkt 4.8).
pub const LIABILITIES: [PostDef; 5] = [
    ("Obeskattade reserver", &["2.29", "2.30", "2.31"]),
    ("Avsättningar", &["2.33", "2.34"]),
    (
        "Avsättningar för pensioner och liknande förpliktelser enligt lagen (1967:531) om tryggande av pensionsutfästelse m.m.",
        &["2.32"],
    ),
    (
        "Långfristiga skulder",
        &["2.35", "2.36", "2.37", "2.38", "2.39"],
    ),
    (
        "Kortfristiga skulder",
        &[
            "2.40", "2.41", "2.42", "2.43", "2.44", "2.45", "2.46", "2.47", "2.48", "2.49", "2.50",
        ],
    ),
];

/// Antal poster i resultaträkningen.
pub fn income_posts() -> usize {
    INCOME_STATEMENT.iter().map(|g| g.posts.len()).sum()
}

/// Antal poster på tillgångssidan.
pub fn asset_posts() -> usize {
    ASSETS.iter().map(|g| g.posts.len()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_ink2r_field_belongs_to_exactly_one_post() {
        let mut seen = BTreeSet::new();
        let all = INCOME_STATEMENT
            .iter()
            .flat_map(|g| g.posts.iter())
            .chain(ASSETS.iter().flat_map(|g| g.posts.iter()))
            .chain(LIABILITIES.iter());
        for (_, fields) in all {
            for f in *fields {
                assert!(seen.insert(*f), "{f} finns i två poster");
            }
        }
        // 2.27 och 2.28 är eget kapital, som räknas per konto; 3.26 och 3.27
        // är årets resultat, som räknas fram.
        for n in 1..=50 {
            let f = format!("2.{n}");
            assert_eq!(seen.contains(f.as_str()), n != 27 && n != 28, "{f}");
        }
        for n in 1..=25 {
            assert!(seen.contains(format!("3.{n}").as_str()), "3.{n}");
        }
        assert_eq!(income_posts(), 24);
        assert_eq!(asset_posts(), 7);
    }
}
