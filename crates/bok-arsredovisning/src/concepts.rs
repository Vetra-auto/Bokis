//! Taxonomins begrepp för årsredovisningens poster.
//!
//! Varje post i K2:s uppställning (se [`crate::layout`]) har ett begrepp i
//! taxonomin "Årsredovisning för aktiebolag enligt K2-regelverket" (version
//! 2024-09-12, se `data/k2-element.txt`). Begreppet har en saldotyp: kredit
//! för intäkter, eget kapital och skulder, debet för kostnader och
//! tillgångar. Resultaträkningen visar kostnaderna med minustecken (K2 punkt
//! 4.3), men ett debetbegrepp med ett debetbelopp lagras positivt; därför
//! säger `negate` att det synliga beloppet ska vändas för att bli
//! faktavärdet.

/// Ett begrepp och om det synliga beloppet ska vändas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Concept {
    /// Prefix och namn, till exempel `se-gen-base:Nettoomsattning`.
    pub name: &'static str,
    /// Sant för debetbegrepp i resultaträkningen, som visas negativa.
    pub negate: bool,
}

const fn credit(name: &'static str) -> Concept {
    Concept {
        name,
        negate: false,
    }
}

const fn cost(name: &'static str) -> Concept {
    Concept { name, negate: true }
}

/// Resultaträkningens rader: poster, summeringsrader och summor.
pub fn income(title: &str) -> Option<Concept> {
    Some(match title {
        "Nettoomsättning" => credit("se-gen-base:Nettoomsattning"),
        "Förändring av lager av produkter i arbete, färdiga varor och pågående arbete för annans räkning" => {
            credit(
                "se-gen-base:ForandringLagerProdukterIArbeteFardigaVarorPagaendeArbetenAnnansRakning",
            )
        }
        "Aktiverat arbete för egen räkning" => credit("se-gen-base:AktiveratArbeteEgenRakning"),
        "Övriga rörelseintäkter" => credit("se-gen-base:OvrigaRorelseintakter"),
        "Summa rörelseintäkter, lagerförändringar m.m." => {
            credit("se-gen-base:RorelseintakterLagerforandringarMm")
        }
        "Råvaror och förnödenheter" => cost("se-gen-base:RavarorFornodenheterKostnader"),
        "Handelsvaror" => cost("se-gen-base:HandelsvarorKostnader"),
        "Övriga externa kostnader" => cost("se-gen-base:OvrigaExternaKostnader"),
        "Personalkostnader" => cost("se-gen-base:Personalkostnader"),
        "Av- och nedskrivningar av materiella och immateriella anläggningstillgångar" => cost(
            "se-gen-base:AvskrivningarNedskrivningarMateriellaImmateriellaAnlaggningstillgangar",
        ),
        "Nedskrivningar av omsättningstillgångar utöver normala nedskrivningar" => {
            cost("se-gen-base:NedskrivningarOmsattningstillgangarUtoverNormalaNedskrivningar")
        }
        "Övriga rörelsekostnader" => cost("se-gen-base:OvrigaRorelsekostnader"),
        "Summa rörelsekostnader" => cost("se-gen-base:Rorelsekostnader"),
        "Rörelseresultat" => credit("se-gen-base:Rorelseresultat"),
        "Resultat från andelar i koncernföretag" => {
            credit("se-gen-base:ResultatAndelarKoncernforetag")
        }
        "Resultat från andelar i intresseföretag och gemensamt styrda företag" => {
            credit("se-gen-base:ResultatAndelarIntresseforetagGemensamtStyrda")
        }
        "Resultat från övriga företag som det finns ett ägarintresse i" => {
            credit("se-gen-base:ResultatOvrigaforetagAgarintresse")
        }
        "Resultat från övriga finansiella anläggningstillgångar" => {
            credit("se-gen-base:ResultatOvrigaFinansiellaAnlaggningstillgangar")
        }
        "Övriga ränteintäkter och liknande resultatposter" => {
            credit("se-gen-base:OvrigaRanteintakterLiknandeResultatposter")
        }
        "Nedskrivningar av finansiella anläggningstillgångar och kortfristiga placeringar" => {
            cost(
                "se-gen-base:NedskrivningarFinansiellaAnlaggningstillgangarKortfristigaPlaceringar",
            )
        }
        "Räntekostnader och liknande resultatposter" => {
            cost("se-gen-base:RantekostnaderLiknandeResultatposter")
        }
        "Summa finansiella poster" => credit("se-gen-base:FinansiellaPoster"),
        "Resultat efter finansiella poster" => credit("se-gen-base:ResultatEfterFinansiellaPoster"),
        "Erhållna koncernbidrag" => credit("se-gen-base:ErhallnaKoncernbidrag"),
        "Lämnade koncernbidrag" => cost("se-gen-base:LamnadeKoncernbidrag"),
        "Förändring av periodiseringsfonder" => {
            credit("se-gen-base:ForandringPeriodiseringsfond")
        }
        "Förändring av överavskrivningar" => credit("se-gen-base:ForandringOveravskrivningar"),
        "Övriga bokslutsdispositioner" => credit("se-gen-base:OvrigaBokslutsdispositioner"),
        "Summa bokslutsdispositioner" => credit("se-gen-base:Bokslutsdispositioner"),
        "Resultat före skatt" => credit("se-gen-base:ResultatForeSkatt"),
        "Skatt på årets resultat" => cost("se-gen-base:SkattAretsResultat"),
        "Årets resultat" => credit("se-gen-base:AretsResultat"),
        _ => return None,
    })
}

/// Balansräkningens rader i förkortad form, och eget kapital.
pub fn balance(title: &str) -> Option<Concept> {
    Some(credit(match title {
        "Immateriella anläggningstillgångar" => "se-gen-base:ImmateriellaAnlaggningstillgangar",
        "Materiella anläggningstillgångar" => "se-gen-base:MateriellaAnlaggningstillgangar",
        "Finansiella anläggningstillgångar" => "se-gen-base:FinansiellaAnlaggningstillgangar",
        "Summa anläggningstillgångar" => "se-gen-base:Anlaggningstillgangar",
        "Varulager m.m." => "se-gen-base:VarulagerMm",
        "Kortfristiga fordringar" => "se-gen-base:KortfristigaFordringar",
        "Kortfristiga placeringar" => "se-gen-base:KortfristigaPlaceringar",
        "Kassa och bank" => "se-gen-base:KassaBankExklRedovisningsmedel",
        "Summa omsättningstillgångar" => "se-gen-base:Omsattningstillgangar",
        "SUMMA TILLGÅNGAR" => "se-gen-base:Tillgangar",
        "Aktiekapital" => "se-gen-base:Aktiekapital",
        "Ej registrerat aktiekapital" => "se-gen-base:EjRegistreratAktiekapital",
        "Bunden överkursfond" => "se-gen-base:OverkursfondBunden",
        "Uppskrivningsfond" => "se-gen-base:Uppskrivningsfond",
        "Reservfond" => "se-gen-base:Reservfond",
        "Summa bundet eget kapital" => "se-gen-base:BundetEgetKapital",
        "Fri överkursfond" => "se-gen-base:Overkursfond",
        "Balanserat resultat" => "se-gen-base:BalanseratResultat",
        "Årets resultat" => "se-gen-base:AretsResultatEgetKapital",
        "Summa fritt eget kapital" => "se-gen-base:FrittEgetKapital",
        "Summa eget kapital" => "se-gen-base:EgetKapital",
        "Obeskattade reserver" => "se-gen-base:ObeskattadeReserver",
        "Avsättningar" => "se-gen-base:AvsattningarForkortad",
        "Avsättningar för pensioner och liknande förpliktelser enligt lagen (1967:531) om tryggande av pensionsutfästelse m.m." => {
            "se-gen-base:AvsattningarPensionerLiknandeForpliktelserEnligtLag"
        }
        "Långfristiga skulder" => "se-gen-base:LangfristigaSkulder",
        "Kortfristiga skulder" => "se-gen-base:KortfristigaSkulder",
        "SUMMA EGET KAPITAL OCH SKULDER" => "se-gen-base:EgetKapitalSkulder",
        _ => return None,
    }))
}

/// Sant om tillgångskontot hör till posten Inventarier, verktyg och
/// installationer (BAS 122x), vars not har egna begrepp.
pub fn is_equipment_account(account: i64) -> bool {
    (1220..=1229).contains(&account)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::layout::{ASSETS, INCOME_STATEMENT, LIABILITIES};

    #[test]
    fn every_row_has_a_concept() {
        for g in INCOME_STATEMENT {
            for (title, _) in g.posts {
                assert!(income(title).is_some(), "{title}");
            }
            if let Some(s) = g.sum {
                assert!(income(s).is_some(), "{s}");
            }
            if let Some(t) = g.total {
                assert!(income(t.title).is_some(), "{}", t.title);
            }
        }
        for g in ASSETS {
            for (title, _) in g.posts {
                assert!(balance(title).is_some(), "{title}");
            }
            assert!(balance(g.sum.unwrap_or_default()).is_some());
        }
        for (title, _) in LIABILITIES {
            assert!(balance(title).is_some(), "{title}");
        }
        for post in crate::equity::posts() {
            assert!(balance(post).is_some(), "{post}");
        }
    }

    #[test]
    fn every_concept_is_in_the_taxonomy() {
        let list = crate::taxonomy::Taxonomy::bundled();
        let titles = INCOME_STATEMENT
            .iter()
            .flat_map(|g| {
                g.posts
                    .iter()
                    .map(|p| p.0)
                    .chain(g.sum)
                    .chain(g.total.map(|t| t.title))
            })
            .filter_map(income)
            .chain(
                ASSETS
                    .iter()
                    .flat_map(|g| g.posts.iter().map(|p| p.0).chain(g.sum))
                    .chain(LIABILITIES.iter().map(|p| p.0))
                    .chain(crate::equity::posts())
                    .chain([
                        "SUMMA TILLGÅNGAR",
                        "SUMMA EGET KAPITAL OCH SKULDER",
                        "Summa eget kapital",
                    ])
                    .filter_map(balance),
            );
        for c in titles {
            let e = list
                .get(c.name)
                .unwrap_or_else(|| panic!("{} saknas", c.name));
            assert!(!e.is_abstract, "{} är abstrakt", c.name);
        }
    }
}
