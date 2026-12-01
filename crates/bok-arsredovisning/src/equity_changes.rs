//! Förändringar i eget kapital per slag (ÅRL 6 kap. 2 § andra stycket, K2
//! punkt 4.12), ur årets verifikationer mot kontona 2080–2099.
//!
//! Taxonomin för K2 har begrepp för varje slag av förändring och post (till
//! exempel `ForandringEgetKapitalBalanseratResultatUtdelning`), men inget för
//! "övriga förändringar". Varje verifikation som rör eget kapital förs därför
//! till ett slag efter vilka konton den rör:
//!
//! - bara eget kapital-konton: nyemission när ej registrerat aktiekapital
//!   registreras (aktiekapitalet krediteras och ej registrerat debiteras),
//!   fondemission när bundet kapital krediteras, förändring av reservfond när
//!   reservfonden rörs, annars balansering i ny räkning (till exempel
//!   föregående års resultat till balanserat resultat);
//! - med andra konton: erhållna aktieägartillskott eller återbetalning när
//!   2093 krediteras respektive debiteras, nyemission när aktiekapital eller
//!   överkursfond krediteras, utdelning när bara fritt eget kapital debiteras;
//! - med ett resultatkonto (3000–8999): årets resultat, som har en egen rad.
//!
//! Det som inte går att föra till ett slag står kvar som övriga förändringar,
//! visas men taggas inte, och ger en varning.

use crate::amounts::allocate;
use crate::equity::{self, EquityMap, RESTRICTED};

/// En verifikation som rör eget kapital: kontonummer och belopp i öre med
/// kredit positiv, för alla dess rader.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EquityEntry {
    /// Raderna: konto och belopp (kredit positivt, debet negativt).
    pub lines: Vec<(i64, i64)>,
}

/// Slaget av förändring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChangeKind {
    /// Nyemission, och registrering av ej registrerat aktiekapital.
    NewIssue,
    /// Fondemission.
    BonusIssue,
    /// Erhållna aktieägartillskott.
    ShareholderContribution,
    /// Återbetalning av aktieägartillskott.
    RepaidContribution,
    /// Utdelning.
    Dividend,
    /// Balansering i ny räkning (resultatdisposition).
    CarriedForward,
    /// Förändring av reservfond.
    ReserveFund,
    /// Det som inte går att föra till ett slag.
    Other,
}

const AKTIEKAPITAL: usize = 0;
const EJ_REGISTRERAT: usize = 1;
const BUNDEN_OVERKURS: usize = 2;
const RESERVFOND: usize = 4;
const FRI_OVERKURS: usize = 5;
/// Kontot för erhållna aktieägartillskott (BAS 2093).
const AKTIEAGARTILLSKOTT: i64 = 2093;

impl ChangeKind {
    /// Slagen i tabellens ordning.
    pub const ALL: [ChangeKind; 8] = [
        ChangeKind::NewIssue,
        ChangeKind::BonusIssue,
        ChangeKind::ShareholderContribution,
        ChangeKind::RepaidContribution,
        ChangeKind::Dividend,
        ChangeKind::CarriedForward,
        ChangeKind::ReserveFund,
        ChangeKind::Other,
    ];

    /// Radens rubrik.
    pub fn title(self) -> &'static str {
        match self {
            ChangeKind::NewIssue => "Nyemission",
            ChangeKind::BonusIssue => "Fondemission",
            ChangeKind::ShareholderContribution => "Erhållna aktieägartillskott",
            ChangeKind::RepaidContribution => "Återbetalning av aktieägartillskott",
            ChangeKind::Dividend => "Utdelning",
            ChangeKind::CarriedForward => "Balanseras i ny räkning",
            ChangeKind::ReserveFund => "Förändring av reservfond",
            ChangeKind::Other => "Övriga förändringar",
        }
    }

    /// Begreppet för slaget i kolumnen Totalt.
    pub fn total_concept(self) -> Option<&'static str> {
        Some(match self {
            ChangeKind::NewIssue => "se-gen-base:ForandringEgetKapitalTotaltNyemission",
            ChangeKind::BonusIssue => "se-gen-base:ForandringEgetKapitalTotaltFondemission",
            ChangeKind::ShareholderContribution => {
                "se-gen-base:ForandringEgetKapitalTotaltErhallnaAktieagartillskott"
            }
            ChangeKind::RepaidContribution => {
                "se-gen-base:ForandringEgetKapitalTotaltAterbetalningAktieagartillskott"
            }
            ChangeKind::Dividend => "se-gen-base:ForandringEgetKapitalTotaltUtdelning",
            ChangeKind::CarriedForward => {
                "se-gen-base:ForandringEgetKapitalTotaltBalanserasNyRakning"
            }
            ChangeKind::ReserveFund => {
                "se-gen-base:ForandringEgetKapitalTotaltForandringReservfond"
            }
            ChangeKind::Other => return None,
        })
    }

    /// Begreppet för slaget i en posts kolumn, om taxonomin har det.
    pub fn concept(self, post: &str) -> Option<&'static str> {
        use ChangeKind::*;
        Some(match (self, post) {
            (NewIssue, "Aktiekapital") => "se-gen-base:ForandringEgetKapitalAktiekapitalNyemission",
            (NewIssue, "Ej registrerat aktiekapital") => {
                "se-gen-base:ForandringEgetKapitalEjRegistreratAktiekapitalNyemission"
            }
            (NewIssue, "Bunden överkursfond") => {
                "se-gen-base:ForandringEgetKapitalBundenOverkursfondNyemission"
            }
            (NewIssue, "Fri överkursfond") => {
                "se-gen-base:ForandringEgetKapitalOverkursfondNyemission"
            }
            (BonusIssue, "Aktiekapital") => {
                "se-gen-base:ForandringEgetKapitalAktiekapitalFondemission"
            }
            (BonusIssue, "Ej registrerat aktiekapital") => {
                "se-gen-base:ForandringEgetKapitalEjRegistreratAktiekapitalFondemission"
            }
            (BonusIssue, "Bunden överkursfond") => {
                "se-gen-base:ForandringEgetKapitalBundenOverkursfondFondemission"
            }
            (BonusIssue, "Reservfond") => "se-gen-base:ForandringEgetKapitalReservfondFondemission",
            (BonusIssue, "Fri överkursfond") => {
                "se-gen-base:ForandringEgetKapitalOverkursfondFondemission"
            }
            (BonusIssue, "Balanserat resultat") => {
                "se-gen-base:ForandringEgetKapitalBalanseratResultatFondemission"
            }
            (BonusIssue, "Årets resultat") => {
                "se-gen-base:ForandringEgetKapitalAretsResultatFondemission"
            }
            (ShareholderContribution, "Balanserat resultat") => {
                "se-gen-base:ForandringEgetKapitalBalanseratResultatErhallnaAktieagartillskott"
            }
            (RepaidContribution, "Fri överkursfond") => {
                "se-gen-base:ForandringEgetKapitalOverkursfondAterbetalningAktieagartillskott"
            }
            (RepaidContribution, "Balanserat resultat") => {
                "se-gen-base:ForandringEgetKapitalBalanseratResultatAterbetalningAktieagartillskott"
            }
            (RepaidContribution, "Årets resultat") => {
                "se-gen-base:ForandringEgetKapitalAretsResultatAterbetalningAktieagartillskott"
            }
            (Dividend, "Fri överkursfond") => {
                "se-gen-base:ForandringEgetKapitalOverkursfondUtdelning"
            }
            (Dividend, "Balanserat resultat") => {
                "se-gen-base:ForandringEgetKapitalBalanseratResultatUtdelning"
            }
            (Dividend, "Årets resultat") => {
                "se-gen-base:ForandringEgetKapitalAretsResultatUtdelning"
            }
            (CarriedForward, "Fri överkursfond") => {
                "se-gen-base:ForandringEgetKapitalOverkursfondBalanserasNyRakning"
            }
            (CarriedForward, "Balanserat resultat") => {
                "se-gen-base:ForandringEgetKapitalBalanseratResultatBalanserasNyRakning"
            }
            (CarriedForward, "Årets resultat") => {
                "se-gen-base:ForandringEgetKapitalAretsResultatBalanserasNyRakning"
            }
            (ReserveFund, "Reservfond") => {
                "se-gen-base:ForandringEgetKapitalReservfondForandringReservfond"
            }
            (ReserveFund, "Fri överkursfond") => {
                "se-gen-base:ForandringEgetKapitalOverkursfondForandringReservfond"
            }
            (ReserveFund, "Balanserat resultat") => {
                "se-gen-base:ForandringEgetKapitalBalanseratResultatForandringReservfond"
            }
            (ReserveFund, "Årets resultat") => {
                "se-gen-base:ForandringEgetKapitalAretsResultatReservfond"
            }
            _ => return None,
        })
    }
}

/// För en verifikation till ett slag, med beloppet per post i öre. `None`
/// när den inte rör eget kapital eller är årets resultat.
pub fn classify(entry: &EquityEntry, map: &EquityMap) -> Option<(ChangeKind, Vec<(usize, i64)>)> {
    let mut posts: Vec<(usize, i64)> = Vec::new();
    let mut accounts: Vec<(i64, i64)> = Vec::new();
    let mut others: Vec<i64> = Vec::new();
    for &(account, amount) in &entry.lines {
        match map.post_of_number(account) {
            Some(p) => {
                accounts.push((account, amount));
                match posts.iter_mut().find(|(q, _)| *q == p) {
                    Some((_, sum)) => *sum += amount,
                    None => posts.push((p, amount)),
                }
            }
            None => others.push(account),
        }
    }
    posts.retain(|(_, a)| *a != 0);
    if posts.is_empty() || others.iter().any(|a| (3000..=8999).contains(a)) {
        return None;
    }
    let credited = |p: usize| posts.iter().any(|(q, a)| *q == p && *a > 0);
    let debited = |p: usize| posts.iter().any(|(q, a)| *q == p && *a < 0);
    let touches = |p: usize| posts.iter().any(|(q, _)| *q == p);
    let contribution: i64 = accounts
        .iter()
        .filter(|(a, _)| *a == AKTIEAGARTILLSKOTT)
        .map(|(_, v)| v)
        .sum();
    let kind = if others.is_empty() {
        if credited(AKTIEKAPITAL) && debited(EJ_REGISTRERAT) {
            ChangeKind::NewIssue
        } else if credited(AKTIEKAPITAL) || credited(EJ_REGISTRERAT) || credited(BUNDEN_OVERKURS) {
            ChangeKind::BonusIssue
        } else if touches(RESERVFOND) {
            ChangeKind::ReserveFund
        } else {
            ChangeKind::CarriedForward
        }
    } else if contribution > 0 {
        ChangeKind::ShareholderContribution
    } else if contribution < 0 {
        ChangeKind::RepaidContribution
    } else if [AKTIEKAPITAL, EJ_REGISTRERAT, BUNDEN_OVERKURS, FRI_OVERKURS]
        .into_iter()
        .any(credited)
    {
        ChangeKind::NewIssue
    } else if posts.iter().all(|(p, a)| *a < 0 && *p >= RESTRICTED.len()) {
        ChangeKind::Dividend
    } else {
        ChangeKind::Other
    };
    Some((kind, posts))
}

/// Förändringarna per post och slag i hela kronor. `other_kr` är varje posts
/// förändring utöver årets resultat (utgående minus ingående minus årets
/// resultat), som slagen ska summera till. Avrundningsskillnader läggs på
/// postens största slag; det som verifikationerna inte förklarar blir
/// övriga förändringar.
pub fn split(
    entries: &[EquityEntry],
    map: &EquityMap,
    other_kr: &[i64],
) -> Vec<Vec<(ChangeKind, i64)>> {
    let n = equity::posts().count();
    let mut ore: Vec<Vec<(ChangeKind, i64)>> = vec![Vec::new(); n];
    for e in entries {
        if let Some((kind, posts)) = classify(e, map) {
            for (p, amount) in posts {
                match ore[p].iter_mut().find(|(k, _)| *k == kind) {
                    Some((_, sum)) => *sum += amount,
                    None => ore[p].push((kind, amount)),
                }
            }
        }
    }
    ore.into_iter()
        .enumerate()
        .map(|(p, mut kinds)| {
            kinds.retain(|(_, a)| *a != 0);
            kinds.sort_by_key(|(k, _)| *k);
            let amounts: Vec<i64> = kinds.iter().map(|(_, a)| *a).collect();
            let mut kr: Vec<(ChangeKind, i64)> = kinds
                .iter()
                .map(|(k, _)| *k)
                .zip(allocate(&amounts))
                .collect();
            let target = other_kr.get(p).copied().unwrap_or(0);
            let residual = target - kr.iter().map(|(_, v)| v).sum::<i64>();
            let rounding = i64::try_from(kr.len()).unwrap_or(i64::MAX);
            if residual != 0 && residual.abs() <= rounding {
                if let Some(largest) = kr.iter_mut().max_by_key(|(_, v)| v.abs()) {
                    largest.1 += residual;
                }
            } else if residual != 0 {
                match kr.iter_mut().find(|(k, _)| *k == ChangeKind::Other) {
                    Some((_, v)) => *v += residual,
                    None => kr.push((ChangeKind::Other, residual)),
                }
            }
            kr.retain(|(_, v)| *v != 0);
            kr
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn entry(lines: &[(i64, i64)]) -> EquityEntry {
        EquityEntry {
            lines: lines.to_vec(),
        }
    }

    fn kind(lines: &[(i64, i64)]) -> Option<ChangeKind> {
        classify(&entry(lines), &EquityMap::bas().unwrap()).map(|(k, _)| k)
    }

    #[test]
    fn entries_are_classified_by_their_accounts() {
        // Aktiekapital vid bildandet, mot bank eller teckningsfordran.
        assert_eq!(
            kind(&[(1930, -2_500_000), (2081, 2_500_000)]),
            Some(ChangeKind::NewIssue)
        );
        // Registrering av ej registrerat aktiekapital.
        assert_eq!(
            kind(&[(2082, -500_000), (2081, 500_000)]),
            Some(ChangeKind::NewIssue)
        );
        assert_eq!(
            kind(&[(2091, -1_000_000), (2081, 1_000_000)]),
            Some(ChangeKind::BonusIssue)
        );
        assert_eq!(
            kind(&[(1930, -5_000_000), (2093, 5_000_000)]),
            Some(ChangeKind::ShareholderContribution)
        );
        assert_eq!(
            kind(&[(2093, -5_000_000), (2899, 5_000_000)]),
            Some(ChangeKind::RepaidContribution)
        );
        assert_eq!(
            kind(&[(2098, -3_000_000), (2898, 3_000_000)]),
            Some(ChangeKind::Dividend)
        );
        // Föregående års resultat till balanserat resultat.
        assert_eq!(
            kind(&[(2099, -4_000_000), (2091, 4_000_000)]),
            Some(ChangeKind::CarriedForward)
        );
        assert_eq!(
            kind(&[(2091, -100_000), (2086, 100_000)]),
            Some(ChangeKind::ReserveFund)
        );
        // Årets resultat har en egen rad, och en rad utan eget kapital räknas inte.
        assert_eq!(kind(&[(8999, 4_000_000), (2099, -4_000_000)]), None);
        assert_eq!(kind(&[(1930, -100), (2440, 100)]), None);
        // Fritt eget kapital som krediteras mot en skuld går inte att föra.
        assert_eq!(
            kind(&[(2091, 100_000), (2893, -100_000)]),
            Some(ChangeKind::Other)
        );
    }

    #[test]
    fn the_split_sums_to_each_posts_change() {
        let map = EquityMap::bas().unwrap();
        let entries = [
            entry(&[(2099, -4_000_049), (2091, 4_000_049)]),
            entry(&[(2091, -1_500_000), (2898, 1_500_000)]),
        ];
        let mut other = vec![0; equity::posts().count()];
        // Balanserat resultat: 40 000,49 in och 15 000 ut, i hela kronor 25 000.
        other[6] = 25_000;
        other[7] = -40_000;
        let s = split(&entries, &map, &other);
        assert_eq!(
            s[6],
            vec![
                (ChangeKind::Dividend, -15_000),
                (ChangeKind::CarriedForward, 40_000)
            ]
        );
        assert_eq!(s[7], vec![(ChangeKind::CarriedForward, -40_000)]);
        // Utan verifikationer blir hela förändringen övriga förändringar.
        let none = split(&[], &map, &other);
        assert_eq!(none[6], vec![(ChangeKind::Other, 25_000)]);
        assert!(none[0].is_empty());
    }

    #[test]
    fn every_concept_is_in_the_taxonomy() {
        let t = crate::taxonomy::Taxonomy::bundled();
        let mut used = 0;
        for k in ChangeKind::ALL {
            for name in k
                .total_concept()
                .into_iter()
                .chain(equity::posts().filter_map(|p| k.concept(p)))
            {
                let e = t.get(name).unwrap_or_else(|| panic!("{name} saknas"));
                assert!(e.is_numeric() && !e.is_abstract, "{name}");
                used += 1;
            }
        }
        assert!(used > 25, "{used}");
        assert!(ChangeKind::Other.total_concept().is_none());
    }
}
