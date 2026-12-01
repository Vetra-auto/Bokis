//! Anläggningstillgångarnas poster för noten (ÅRL 5 kap. 8 §, K2 punkt
//! 18.10), med BAS-kontona och taxonomins begrepp.
//!
//! Kontoområdena är taxonomins egna BAS-referenser (referenslänkbasen
//! `se-gen-base-rbas2026-2021-10-31-ref-bas.xml` i taxonomipaketet
//! 2026-08-31): till exempel Inventarier, verktyg och installationer 122x och
//! 125x–126x, Maskiner och andra tekniska anläggningar 121x och 123x–124x.
//! Varje post har samma begrepp för anskaffningsvärden och avskrivningar,
//! med postens namn först (`InventarierVerktygInstallationerAnskaffningsvarden`
//! …). Poster som taxonomin för K2 inte har noten för (egna utvecklings-
//! utgifter, förskott och pågående nyanläggningar) visas men taggas inte.

/// En post i anläggningsnoten.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssetPost {
    /// Postens rubrik.
    pub title: &'static str,
    /// Begreppets namn utan prefix (`se-gen-base:`), när noten kan taggas.
    pub base: Option<&'static str>,
    /// BAS-kontona, som slutna intervall.
    pub accounts: &'static [(i64, i64)],
}

/// Posterna i K2:s ordning: immateriella före materiella.
pub const ASSET_POSTS: [AssetPost; 11] = [
    AssetPost {
        title: "Balanserade utgifter för utvecklingsarbeten och liknande arbeten",
        base: None,
        accounts: &[(1010, 1019), (1081, 1081)],
    },
    AssetPost {
        title: "Koncessioner, patent, licenser, varumärken samt liknande rättigheter",
        base: Some("KoncessionerPatentLicenserVarumarkenLiknandeRattigheter"),
        accounts: &[(1020, 1059)],
    },
    AssetPost {
        title: "Hyresrätter och liknande rättigheter",
        base: Some("HyresratterLiknandeRattigheter"),
        accounts: &[(1060, 1069)],
    },
    AssetPost {
        title: "Goodwill",
        base: Some("Goodwill"),
        accounts: &[(1070, 1079)],
    },
    AssetPost {
        title: "Förskott avseende immateriella anläggningstillgångar",
        base: None,
        accounts: &[(1080, 1080), (1082, 1089)],
    },
    AssetPost {
        title: "Byggnader och mark",
        base: Some("ByggnaderMark"),
        accounts: &[(1110, 1119), (1130, 1159)],
    },
    AssetPost {
        title: "Förbättringsutgifter på annans fastighet",
        base: Some("ForbattringsutgifterAnnansFastighet"),
        accounts: &[(1120, 1129)],
    },
    AssetPost {
        title: "Maskiner och andra tekniska anläggningar",
        base: Some("MaskinerAndraTekniskaAnlaggningar"),
        accounts: &[(1210, 1219), (1230, 1249)],
    },
    AssetPost {
        title: "Inventarier, verktyg och installationer",
        base: Some("InventarierVerktygInstallationer"),
        accounts: &[(1220, 1229), (1250, 1269)],
    },
    AssetPost {
        title: "Pågående nyanläggningar och förskott avseende materiella anläggningstillgångar",
        base: None,
        accounts: &[(1180, 1189), (1280, 1289)],
    },
    AssetPost {
        title: "Övriga materiella anläggningstillgångar",
        base: Some("OvrigaMateriellaAnlaggningstillgangar"),
        accounts: &[(1290, 1299)],
    },
];

/// Platsen för den första materiella posten (Byggnader och mark); posterna
/// före den är immateriella.
pub const FIRST_TANGIBLE: usize = 5;

/// Raderna i noten: rubrik och ändelsen på begreppets namn.
pub const ROWS: [(&str, &str); 9] = [
    ("Ingående anskaffningsvärden", "Anskaffningsvarden"),
    ("Inköp", "ForandringAnskaffningsvardenInkop"),
    (
        "Avyttringar och utrangeringar",
        "ForandringAnskaffningsvardenForsaljningarUtrangeringar",
    ),
    ("Utgående anskaffningsvärden", "Anskaffningsvarden"),
    ("Ingående avskrivningar", "Avskrivningar"),
    (
        "Återförda avskrivningar på avyttringar och utrangeringar",
        "ForandringAvskrivningarAterfordaAvskrivningarForsaljningarRespUtrangeringar",
    ),
    (
        "Årets avskrivningar",
        "ForandringAvskrivningarAretsAvskrivningar",
    ),
    ("Utgående avskrivningar", "Avskrivningar"),
    ("Redovisat värde", ""),
];

/// Platsen i [`ASSET_POSTS`] för posten som kontot hör till.
pub fn post_of(account: i64) -> Option<usize> {
    ASSET_POSTS
        .iter()
        .position(|p| p.accounts.iter().any(|(a, b)| (*a..=*b).contains(&account)))
}

/// Begreppet för rad `row` (plats i [`ROWS`]) i postens not, om posten
/// taggas och taxonomin för K2 har begreppet.
pub fn concept(post: usize, row: usize) -> Option<String> {
    let base = ASSET_POSTS.get(post)?.base?;
    let name = format!("se-gen-base:{base}{}", ROWS.get(row)?.1);
    crate::taxonomy::Taxonomy::shared()
        .get(&name)
        .filter(|e| e.is_numeric() && !e.is_abstract)
        .map(|_| name)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn accounts_belong_to_the_taxonomys_posts() {
        let title = |a: i64| post_of(a).map(|p| ASSET_POSTS[p].title);
        assert_eq!(title(1220), Some("Inventarier, verktyg och installationer"));
        assert_eq!(title(1250), Some("Inventarier, verktyg och installationer"));
        assert_eq!(
            title(1210),
            Some("Maskiner och andra tekniska anläggningar")
        );
        assert_eq!(
            title(1240),
            Some("Maskiner och andra tekniska anläggningar")
        );
        assert_eq!(
            title(1120),
            Some("Förbättringsutgifter på annans fastighet")
        );
        assert_eq!(title(1110), Some("Byggnader och mark"));
        assert_eq!(
            title(1030),
            Some("Koncessioner, patent, licenser, varumärken samt liknande rättigheter")
        );
        assert_eq!(
            title(1081),
            Some("Balanserade utgifter för utvecklingsarbeten och liknande arbeten")
        );
        assert_eq!(
            title(1088),
            Some("Förskott avseende immateriella anläggningstillgångar")
        );
        assert_eq!(title(1290), Some("Övriga materiella anläggningstillgångar"));
        assert_eq!(title(1310), None);
        // Inga kontoområden överlappar.
        for a in 1000..1400 {
            let n = ASSET_POSTS
                .iter()
                .filter(|p| p.accounts.iter().any(|(x, y)| (*x..=*y).contains(&a)))
                .count();
            assert!(n <= 1, "{a}");
        }
    }

    #[test]
    fn every_tagged_post_has_the_notes_concepts() {
        for (i, p) in ASSET_POSTS.iter().enumerate() {
            let Some(base) = p.base else {
                assert!(concept(i, 0).is_none());
                continue;
            };
            for (row, (title, _)) in ROWS.iter().enumerate() {
                let c = concept(i, row);
                // Goodwill köps genom rörelseförvärv: taxonomin har inget "Inköp".
                if base == "Goodwill" && row == 1 {
                    assert!(c.is_none(), "{title}");
                } else {
                    assert!(c.is_some(), "{base}: {title}");
                }
            }
        }
        assert_eq!(
            concept(8, 8).as_deref(),
            Some("se-gen-base:InventarierVerktygInstallationer")
        );
    }
}
