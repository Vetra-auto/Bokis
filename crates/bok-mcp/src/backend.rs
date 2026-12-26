//! Det MCP-servern behöver av lagret, och datatyperna som går över gränsen.
//!
//! [`AgentBackend`] innehåller bara läsning och förslag. Det finns ingen metod
//! för att bokföra, godkänna, stänga perioder eller ändra regler, så en agent
//! kan inte nå sådana operationer genom den här servern ens om den försöker.
//!
//! Fältnamnen i JSON är svenska eftersom det är dem agenten ser.

use serde::{Deserialize, Serialize};

/// Fel från lagret.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BackendError {
    #[error("{0} finns inte")]
    NotFound(String),
    #[error("ogiltigt: {0}")]
    Invalid(String),
    #[error("internt fel: {0}")]
    Internal(String),
}

/// Ett mottaget underlag i inkorgen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentInfo {
    pub id: String,
    pub sha256: String,
    #[serde(rename = "filnamn")]
    pub file_name: String,
    #[serde(rename = "filtyp")]
    pub media_type: String,
    #[serde(rename = "storlek")]
    pub size: u64,
    /// Serverns mottagningstid, ISO 8601.
    #[serde(rename = "mottagen")]
    pub received_at: String,
    #[serde(rename = "kanal")]
    pub channel: String,
    #[serde(rename = "avsandare")]
    pub sender: Option<String>,
    /// "oppen", "foreslagen", "bokford", "ej_rakenskapsinformation", "dubblett".
    pub status: String,
}

/// Ett underlag med innehåll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub info: DocumentInfo,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    #[serde(rename = "nummer")]
    pub number: u32,
    #[serde(rename = "namn")]
    pub name: String,
    /// "tillgang", "skuld", "eget_kapital", "intakt", "kostnad".
    #[serde(rename = "typ")]
    pub kind: String,
    #[serde(rename = "aktiv")]
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    pub version: u32,
    pub text: String,
    #[serde(rename = "giltig_fran")]
    pub valid_from: Option<String>,
    #[serde(rename = "giltig_till")]
    pub valid_to: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PastPosting {
    #[serde(rename = "verifikation")]
    pub voucher: String,
    #[serde(rename = "datum")]
    pub date: String,
    #[serde(rename = "beskrivning")]
    pub description: String,
    #[serde(rename = "rader")]
    pub lines: Vec<ProposalLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BankRow {
    pub post_id: String,
    #[serde(rename = "konto")]
    pub account: String,
    #[serde(rename = "bokforingsdag")]
    pub booking_date: String,
    #[serde(rename = "belopp_ore")]
    pub amount_ore: i64,
    pub text: String,
    #[serde(rename = "referens")]
    pub reference: Option<String>,
    #[serde(rename = "motpart")]
    pub counterparty: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counterparty {
    #[serde(rename = "namn")]
    pub name: String,
    #[serde(rename = "orgnr", default)]
    pub org_number: Option<String>,
    #[serde(rename = "momsnr", default)]
    pub vat_number: Option<String>,
    #[serde(rename = "land", default)]
    pub country: Option<String>,
    /// Postadressen. Namn och adress identifierar en motpart som saknar
    /// organisationsnummer, till exempel en privatperson.
    #[serde(rename = "adress", default)]
    pub address: Option<String>,
}

impl Counterparty {
    /// Motpartens nummer så som det sparas: ett svenskt nummer på formen
    /// NNNNNN-NNNN, ett utländskt med landskoden först. Står landet på
    /// motparten (till exempel `DK`) och numret saknar landskod läggs den
    /// till. Fel om ett svenskt nummer inte går igenom kontrollen.
    pub fn party_number(&self) -> Result<Option<String>, String> {
        let Some(number) = self
            .org_number
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
        else {
            return Ok(None);
        };
        let foreign_country = self
            .country
            .as_deref()
            .map(str::trim)
            .filter(|c| c.len() == 2 && c.chars().all(|ch| ch.is_ascii_alphabetic()))
            .map(str::to_uppercase)
            .filter(|c| c != "SE");
        let number = match foreign_country {
            Some(c) if !bok_core::id_number::is_foreign(number) => format!("{c}{number}"),
            _ => number.to_string(),
        };
        bok_core::id_number::normalize_party_number(&number)
            .map(Some)
            .map_err(|e| e.to_string())
    }
}

/// En konteringsrad i ett förslag. Exakt ett av debet och kredit ska vara satt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalLine {
    #[serde(rename = "konto")]
    pub account: u32,
    #[serde(rename = "debet_ore", default)]
    pub debit_ore: i64,
    #[serde(rename = "kredit_ore", default)]
    pub credit_ore: i64,
    #[serde(default)]
    pub text: Option<String>,
}

/// Agentens förslag till verifikation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proposal {
    #[serde(rename = "affarshandelse_datum")]
    pub transaction_date: String,
    #[serde(rename = "beskrivning")]
    pub description: String,
    #[serde(rename = "motpart", default)]
    pub counterparty: Option<Counterparty>,
    #[serde(rename = "rader")]
    pub lines: Vec<ProposalLine>,
    #[serde(rename = "underlag_ids", default)]
    pub document_ids: Vec<String>,
    /// Bankrader förslaget gäller, om något.
    #[serde(rename = "bankrad_ids", default)]
    pub bank_row_ids: Vec<String>,
    /// Regler i `hamta_regler` som förslaget bygger på.
    #[serde(rename = "regel_ids", default)]
    pub rule_ids: Vec<String>,
    /// Verifikation som förslaget rättar, om det är en rättelse.
    #[serde(rename = "rattar", default)]
    pub corrects: Option<String>,
}

/// Härkomst för ett förslag: vem som föreslog och på vilket underlag.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Provenance {
    /// Modellens id, som agenten själv anger.
    #[serde(rename = "modell")]
    pub model: String,
    #[serde(rename = "leverantor")]
    pub provider: Option<String>,
    pub region: Option<String>,
    /// MCP-klientens namn och version från `initialize`.
    #[serde(rename = "klient")]
    pub client: Option<String>,
    /// Agentens motivering i klartext.
    #[serde(rename = "motivering")]
    pub rationale: String,
    /// 0 = helt säker, 1 = helt osäker.
    #[serde(rename = "osakerhet")]
    pub uncertainty: f64,
    /// SHA-256 av argumenten exakt som de kom in, för spårbarhet.
    #[serde(rename = "argument_sha256")]
    pub arguments_sha256: String,
}

/// Svar när ett förslag har tagits emot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    pub id: String,
    #[serde(rename = "varningar")]
    pub warnings: Vec<String>,
}

/// Ett inventarium i registret, som agenten ser det.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetInfo {
    #[serde(rename = "nummer")]
    pub id: i64,
    #[serde(rename = "beskrivning")]
    pub description: String,
    #[serde(rename = "anskaffad")]
    pub acquired: String,
    #[serde(rename = "anskaffningsvarde_ore")]
    pub cost_ore: i64,
    #[serde(rename = "nyttjandeperiod_manader")]
    pub life_months: u32,
    #[serde(rename = "avskrivning_fran")]
    pub depreciation_start: String,
    /// Tillgång, ackumulerade avskrivningar och kostnad.
    #[serde(rename = "konton")]
    pub accounts: [u16; 3],
    /// Ackumulerad avskrivning enligt plan vid räkenskapsårets slut.
    #[serde(rename = "ackumulerad_avskrivning_ore")]
    pub accumulated_ore: i64,
    #[serde(rename = "bokfort_varde_ore")]
    pub book_value_ore: i64,
    /// "i_bruk", "forsaljning", "utrangering" eller "felregistrering".
    pub status: String,
}

/// En uppgift i företagsprofilen, som agenten ser den.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactInfo {
    /// Förslagets nummer, bara för en obekräftad uppgift.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    #[serde(rename = "nyckel")]
    pub key: String,
    #[serde(rename = "varde")]
    pub value: String,
    /// Första dagen den gäller; saknas när den gäller från början.
    #[serde(rename = "galler_fran")]
    pub valid_from: Option<String>,
    #[serde(rename = "kalla")]
    pub source: String,
    #[serde(rename = "hamtad")]
    pub retrieved: String,
    #[serde(rename = "bekraftad")]
    pub confirmed: bool,
}

/// En nyckel som saknas i profilen, med de värden den kan ha.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissingFact {
    #[serde(rename = "nyckel")]
    pub key: String,
    #[serde(rename = "rubrik")]
    pub title: String,
    #[serde(rename = "varden")]
    pub values: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileInfo {
    #[serde(rename = "uppgifter")]
    pub facts: Vec<FactInfo>,
    /// Förslag som inte påverkar några datum än.
    #[serde(rename = "obekraftade")]
    pub proposed: Vec<FactInfo>,
    #[serde(rename = "saknas")]
    pub missing: Vec<MissingFact>,
}

/// Ett datum som Bokis har räknat fram ur lagen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeadlineInfo {
    pub id: String,
    #[serde(rename = "rubrik")]
    pub title: String,
    /// Dagen som står i lagen.
    #[serde(rename = "lagens_dag")]
    pub statutory: String,
    /// Dagen efter helgregeln.
    #[serde(rename = "sista_dag")]
    pub last_day: String,
    #[serde(rename = "forsenad")]
    pub overdue: bool,
    #[serde(rename = "varfor")]
    pub reasons: Vec<String>,
    #[serde(rename = "lagrum")]
    pub law: String,
    #[serde(rename = "lank")]
    pub url: String,
    /// Falskt när reglerna inte är kontrollerade för det året.
    #[serde(rename = "kontrollerad")]
    pub verified: bool,
}

/// Ett eget datum.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchInfo {
    pub id: i64,
    #[serde(rename = "rubrik")]
    pub title: String,
    #[serde(rename = "datum")]
    pub date: String,
    #[serde(rename = "paminn_dagar_fore")]
    pub remind_days: u32,
    #[serde(rename = "anteckning")]
    pub note: String,
    #[serde(rename = "kalla")]
    pub source: String,
    #[serde(rename = "forsenad")]
    pub overdue: bool,
    #[serde(rename = "bekraftad")]
    pub confirmed: bool,
}

/// Det som är på gång, närmast först i varje lista.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgendaInfo {
    #[serde(rename = "i_dag")]
    pub today: String,
    #[serde(rename = "till_och_med")]
    pub until: String,
    #[serde(rename = "lagstadgade")]
    pub deadlines: Vec<DeadlineInfo>,
    #[serde(rename = "bevakningar")]
    pub watches: Vec<WatchInfo>,
    /// Datum som inte går att räkna ut, och varför.
    #[serde(rename = "saknas")]
    pub missing: Vec<String>,
}

/// En profiluppgift som agenten föreslår.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactProposal {
    pub key: String,
    pub value: String,
    pub valid_from: Option<String>,
    pub source: String,
    /// Dagen källan lästes; i dag när den saknas.
    pub retrieved: Option<String>,
}

/// En bevakning som agenten föreslår.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchProposal {
    pub title: String,
    pub date: String,
    pub remind_days: Option<u32>,
    pub note: String,
    pub source: String,
}

fn no_plan<T>() -> Result<T, BackendError> {
    Err(BackendError::Invalid(
        "planeringen finns inte i demoläget".into(),
    ))
}

/// Det MCP-servern får göra mot lagret. Inget här bokför.
pub trait AgentBackend {
    fn list_documents(
        &self,
        only_open: bool,
        max: usize,
    ) -> Result<Vec<DocumentInfo>, BackendError>;
    fn get_document(&self, id: &str) -> Result<Document, BackendError>;
    fn accounts(&self) -> Result<Vec<Account>, BackendError>;
    fn rules(&self) -> Result<Vec<Rule>, BackendError>;
    fn search_counterparty(
        &self,
        query: &str,
        max: usize,
    ) -> Result<Vec<PastPosting>, BackendError>;
    fn unmatched_bank_rows(&self, max: usize) -> Result<Vec<BankRow>, BackendError>;
    fn propose_voucher(
        &mut self,
        proposal: Proposal,
        provenance: Provenance,
    ) -> Result<Receipt, BackendError>;
    fn propose_match(
        &mut self,
        bank_row_id: &str,
        voucher: &str,
        provenance: Provenance,
    ) -> Result<Receipt, BackendError>;
    fn ask_question(
        &mut self,
        document_id: Option<&str>,
        question: &str,
        provenance: Provenance,
    ) -> Result<Receipt, BackendError>;
    fn flag_document(
        &mut self,
        document_id: &str,
        reason: &str,
        comment: &str,
        provenance: Provenance,
    ) -> Result<Receipt, BackendError>;
    /// Inventarieregistret med värden vid räkenskapsårets slut. Demoläget
    /// har inget register.
    fn assets(&self) -> Result<Vec<AssetInfo>, BackendError> {
        Ok(Vec::new())
    }
    /// Föreslår årets avskrivningar enligt plan för räkenskapsåret `year`
    /// ("2026"), eller året som omfattar i dag.
    fn propose_depreciation(
        &mut self,
        _year: Option<&str>,
        _provenance: Provenance,
    ) -> Result<Receipt, BackendError> {
        Err(BackendError::Invalid(
            "inventarieregistret finns inte i demoläget".into(),
        ))
    }
    /// Företagsprofilen, även det som inte är bekräftat.
    fn profile(&self) -> Result<ProfileInfo, BackendError> {
        no_plan()
    }
    /// Det som ska göras de närmaste `days` dagarna.
    fn upcoming(&self, _days: u32) -> Result<AgendaInfo, BackendError> {
        no_plan()
    }
    /// Föreslår en profiluppgift. Bara en människa kan bekräfta den, med `bok`.
    fn propose_fact(
        &mut self,
        _fact: FactProposal,
        _provenance: Provenance,
    ) -> Result<Receipt, BackendError> {
        no_plan()
    }
    /// Föreslår ett eget datum. Bara en människa kan bekräfta det, med `bok`.
    fn propose_watch(
        &mut self,
        _watch: WatchProposal,
        _provenance: Provenance,
    ) -> Result<Receipt, BackendError> {
        no_plan()
    }
}
