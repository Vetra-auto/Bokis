//! Årsredovisningens texter som indata: det som inte står i bokföringen.
//!
//! Siffrorna kommer ur bokföringen. Texterna skriver styrelsen själv i en
//! JSON-fil (mall: `docs/arsredovisning-exempel.json`), som `bok
//! arsredovisning text` lägger in i behandlingshistoriken för räkenskapsåret,
//! precis som arkivplanen. Nycklarna är svenska, och okända nycklar avvisas
//! så att ett felstavat fält inte försvinner tyst.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::ReportError;

/// Längsta tillåtna text i ett fält.
pub const MAX_TEXT: usize = 10_000;

/// Texterna till ett räkenskapsårs årsredovisning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportText {
    /// Bolagets säte (K2 punkt 5.2), till exempel "Stockholm".
    #[serde(rename = "sate")]
    pub seat: String,
    /// Allmänt om verksamheten: vad bolaget gör och annat som särskilt
    /// berör det (ÅRL 6 kap. 1 §, K2 punkt 4.9).
    #[serde(rename = "verksamhet")]
    pub business: String,
    /// Väsentliga händelser under räkenskapsåret (ÅRL 6 kap. 1 § andra
    /// stycket 2). Utelämnas om det inte finns något att redovisa.
    #[serde(
        rename = "vasentliga_handelser",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub events: Option<String>,
    /// Kommentar till flerårsöversikten, till exempel när nettoomsättningen
    /// varierar mer än 30 procent (K2 punkt 5.5).
    #[serde(
        rename = "flerarsoversikt_kommentar",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub multi_year_comment: Option<String>,
    /// Medelantalet anställda (ÅRL 5 kap. 20 §), beräknat enligt BFNAR 2006:11.
    #[serde(rename = "medelantal_anstallda")]
    pub employees: f64,
    /// Föreslagen utdelning i hela kronor; resten av det fria egna kapitalet
    /// balanseras i ny räkning.
    #[serde(rename = "utdelning_kr", default)]
    pub dividend_kr: i64,
    /// Motiverat yttrande om utdelningen (ABL 18 kap. 4 §), om utdelning föreslås.
    #[serde(
        rename = "yttrande_utdelning",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub dividend_statement: Option<String>,
    /// Väsentliga händelser efter räkenskapsårets slut (ÅRL 5 kap. 22 §).
    #[serde(
        rename = "handelser_efter_balansdagen",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub after_year_end: Option<String>,
    /// Ställda säkerheter (ÅRL 5 kap. 14 §).
    #[serde(
        rename = "stallda_sakerheter",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub pledged: Option<String>,
    /// Eventualförpliktelser (ÅRL 5 kap. 15 §).
    #[serde(
        rename = "eventualforpliktelser",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub contingent: Option<String>,
    /// Övriga noter, med rubrik och text.
    #[serde(
        rename = "ovriga_noter",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub extra_notes: Vec<Note>,
    /// Underskrifterna (ÅRL 2 kap. 7 §).
    #[serde(rename = "undertecknande")]
    pub signing: Signing,
    /// Fastställelseintyget (ÅRL 8 kap. 3 §), när stämman har hållits.
    #[serde(
        rename = "faststallelse",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub adoption: Option<Adoption>,
}

/// En egen not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Note {
    /// Notens rubrik.
    #[serde(rename = "rubrik")]
    pub title: String,
    /// Notens text.
    #[serde(rename = "text")]
    pub text: String,
}

/// Var, när och av vem årsredovisningen skrivs under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signing {
    /// Orten.
    #[serde(rename = "ort")]
    pub place: String,
    /// Dagen för undertecknandet, när alla skriver under samma dag; tom
    /// lämnar en rad att fylla i för hand. En företrädare kan ha en egen dag.
    #[serde(rename = "datum", default, skip_serializing_if = "Option::is_none")]
    pub date: Option<NaiveDate>,
    /// Samtliga styrelseledamöter och en eventuell verkställande direktör.
    #[serde(rename = "foretradare")]
    pub signers: Vec<Signer>,
}

/// En som skriver under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signer {
    /// Namnet.
    #[serde(rename = "namn")]
    pub name: String,
    /// Tilltalsnamnet, om namnet inte delas rätt vid sista mellanslaget
    /// (iXBRL har tilltalsnamn och efternamn för sig).
    #[serde(
        rename = "tilltalsnamn",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub given_name: Option<String>,
    /// Efternamnet, se `tilltalsnamn`.
    #[serde(rename = "efternamn", default, skip_serializing_if = "Option::is_none")]
    pub family_name: Option<String>,
    /// Rollen, till exempel "Styrelseledamot" eller "Verkställande direktör".
    #[serde(rename = "roll")]
    pub role: String,
    /// Dagen då just den här företrädaren skrev under, om den skiljer sig
    /// från `undertecknande.datum`.
    #[serde(rename = "datum", default, skip_serializing_if = "Option::is_none")]
    pub date: Option<NaiveDate>,
}

impl Signing {
    /// Dagen då `signer` skrev under: den egna dagen, annars den gemensamma.
    pub fn date_of(&self, signer: &Signer) -> Option<NaiveDate> {
        signer.date.or(self.date)
    }

    /// Dagen då årsredovisningen är undertecknad: den gemensamma dagen, annars
    /// den sista företrädarens, när alla har en dag.
    pub fn completed_on(&self) -> Option<NaiveDate> {
        self.date.or_else(|| {
            self.signers
                .iter()
                .map(|s| s.date)
                .collect::<Option<Vec<_>>>()?
                .into_iter()
                .max()
        })
    }

    /// Företrädarna som saknar dag för underskriften. Årsredovisningen till
    /// Bolagsverket ska ha en dag för var och en (ÅRL 2 kap. 7 §).
    pub fn undated(&self) -> Vec<&str> {
        self.signers
            .iter()
            .filter(|s| self.date_of(s).is_none())
            .map(|s| s.name.as_str())
            .collect()
    }
}

/// Fastställelseintyget på kopian till Bolagsverket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Adoption {
    /// Dagen då årsstämman fastställde resultat- och balansräkningen.
    #[serde(rename = "stamma")]
    pub meeting: NaiveDate,
    /// Stämmans beslut om vinsten eller förlusten; tomt betyder att
    /// stämman godkände styrelsens förslag.
    #[serde(rename = "beslut", default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
    /// Styrelseledamoten eller den verkställande direktören som intygar.
    #[serde(rename = "intygare")]
    pub certifier: Signer,
    /// Dagen för intyget; tom lämnar en rad att fylla i.
    #[serde(rename = "datum", default, skip_serializing_if = "Option::is_none")]
    pub date: Option<NaiveDate>,
}

fn check(field: &str, text: &str, required: bool) -> Result<(), ReportError> {
    if required && text.trim().is_empty() {
        return Err(ReportError::Text(format!("{field} är tomt")));
    }
    if text.chars().count() > MAX_TEXT
        || text
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return Err(ReportError::Text(format!(
            "{field} är längre än {MAX_TEXT} tecken eller innehåller styrtecken"
        )));
    }
    Ok(())
}

impl Signer {
    /// Tilltalsnamn och efternamn: de angivna, annars namnet delat vid
    /// sista mellanslaget. `None` om namnet inte går att dela.
    pub fn split_name(&self) -> Option<(String, String)> {
        if let (Some(g), Some(f)) = (&self.given_name, &self.family_name) {
            return Some((g.trim().to_string(), f.trim().to_string()));
        }
        let name = self.name.trim();
        let (given, family) = name.rsplit_once(char::is_whitespace)?;
        Some((given.trim().to_string(), family.trim().to_string()))
    }
}

impl ReportText {
    /// Läser och kontrollerar texterna ur JSON.
    pub fn from_json(text: &str) -> Result<ReportText, ReportError> {
        let t: ReportText = serde_json::from_str(text)
            .map_err(|e| ReportError::Text(format!("kan inte läsas: {e}")))?;
        t.validate()?;
        Ok(t)
    }

    /// Texterna som JSON (samma form som filen).
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Kontrollerar att texterna är fullständiga och går att visa.
    pub fn validate(&self) -> Result<(), ReportError> {
        check("sate", &self.seat, true)?;
        check("verksamhet", &self.business, true)?;
        for (field, value) in [
            ("vasentliga_handelser", &self.events),
            ("flerarsoversikt_kommentar", &self.multi_year_comment),
            ("yttrande_utdelning", &self.dividend_statement),
            ("handelser_efter_balansdagen", &self.after_year_end),
            ("stallda_sakerheter", &self.pledged),
            ("eventualforpliktelser", &self.contingent),
        ] {
            if let Some(v) = value {
                check(field, v, true)?;
            }
        }
        if !self.employees.is_finite() || !(0.0..=100_000.0).contains(&self.employees) {
            return Err(ReportError::Text(
                "medelantal_anstallda ska vara ett tal från 0 och uppåt".into(),
            ));
        }
        if self.dividend_kr < 0 {
            return Err(ReportError::Text(
                "utdelning_kr får inte vara negativ".into(),
            ));
        }
        for n in &self.extra_notes {
            check("ovriga_noter.rubrik", &n.title, true)?;
            check("ovriga_noter.text", &n.text, true)?;
        }
        check("undertecknande.ort", &self.signing.place, true)?;
        if self.signing.signers.is_empty() {
            return Err(ReportError::Text(
                "undertecknande.foretradare: samtliga styrelseledamöter ska skriva under (ÅRL 2 kap. 7 §)"
                    .into(),
            ));
        }
        for s in self
            .signing
            .signers
            .iter()
            .chain(self.adoption.as_ref().map(|a| &a.certifier))
        {
            check("namn", &s.name, true)?;
            check("roll", &s.role, true)?;
        }
        if let Some(a) = &self.adoption
            && let Some(d) = &a.decision
        {
            check("faststallelse.beslut", d, true)?;
        }
        Ok(())
    }

    /// Medelantalet anställda som text med decimalkomma, till exempel "0" eller "1,5".
    pub fn employees_text(&self) -> String {
        let rounded = (self.employees * 10.0).round() / 10.0;
        if rounded.fract() == 0.0 {
            format!("{rounded:.0}")
        } else {
            format!("{rounded:.1}").replace('.', ",")
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;

    /// Påhittade texter för ett påhittat bolag.
    pub(crate) fn example() -> &'static str {
        r#"{
          "sate": "Exempelstad",
          "verksamhet": "Bolaget utvecklar och säljer programvara för automatisering.",
          "vasentliga_handelser": "Bolaget bildades och registrerades under året.",
          "medelantal_anstallda": 0,
          "undertecknande": {
            "ort": "Exempelstad",
            "foretradare": [{"namn": "Kim Exempel", "roll": "Styrelseledamot"}]
          }
        }"#
    }

    #[test]
    fn the_example_is_read() {
        let t = ReportText::from_json(example()).unwrap();
        assert_eq!(t.seat, "Exempelstad");
        assert_eq!(t.dividend_kr, 0);
        assert_eq!(t.employees_text(), "0");
        assert_eq!(ReportText::from_json(&t.to_json()).unwrap(), t);
    }

    #[test]
    fn incomplete_or_misspelled_texts_are_refused() {
        let typo = example().replace("\"sate\"", "\"säte\"");
        assert!(ReportText::from_json(&typo).is_err());
        let mut t = ReportText::from_json(example()).unwrap();
        t.signing.signers.clear();
        assert!(t.validate().unwrap_err().to_string().contains("2 kap. 7 §"));
        let mut t = ReportText::from_json(example()).unwrap();
        t.dividend_kr = -1;
        assert!(t.validate().is_err());
        let mut t = ReportText::from_json(example()).unwrap();
        t.business = "\u{7}".into();
        assert!(t.validate().is_err());
        let mut t = ReportText::from_json(example()).unwrap();
        t.employees = 1.5;
        assert_eq!(t.employees_text(), "1,5");
    }
}
