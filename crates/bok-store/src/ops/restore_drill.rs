//! Återläsningsövningen: resultatet av att en kopia lästes in och prövades.
//!
//! Övningen har ingen egen tabell. Den är händelsen `kopia.ovning` med
//! kopians namn och tid, kedjans topp i kopian, antal underlag och
//! tidsstämplar som prövades, om den gick igenom och i så fall inga problem,
//! annars problemen. Händelsen loggas av den som körde övningen, för ett
//! schemalagt jobb systemet `bok-kopia-ova`. En agent kan inte spara den.
//! Det visar när återläsningen senast prövades och gick igenom (BFNAR
//! 2013:2 punkt 8.2 om säkerhetskopior).

use rusqlite::params;
use serde::{Deserialize, Serialize};

use bok_core::period::ActorKind;

use crate::write::{Actor, EventDraft};
use crate::{Result, Store, StoreError};

/// Händelsen när en återläsningsövning har körts.
pub const RESTORE_DRILL: &str = "kopia.ovning";

/// Vad en återläsningsövning kom fram till.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DrillOutcome {
    /// Kopians katalog, `<mål>/kopior/<tid>`, eller tom om ingen kopia fanns.
    #[serde(rename = "kopia")]
    pub backup: String,
    /// När kopian skapades enligt manifestet.
    #[serde(rename = "kopian_skapad")]
    pub created: String,
    /// Kedjans topp i den inlästa kopian: händelsens nummer.
    #[serde(rename = "kedjans_topp")]
    pub head_seq: Option<i64>,
    /// Kedjans topp i den inlästa kopian: händelsens hash.
    #[serde(rename = "kedjans_hash")]
    pub head_hash: Option<String>,
    /// Antal underlag som lästes in.
    #[serde(rename = "underlag")]
    pub documents: usize,
    /// Antal tidsstämplar som prövades i kopian.
    #[serde(rename = "tidsstamplar")]
    pub timestamps: usize,
    /// Problemen; tom lista när övningen gick igenom.
    #[serde(rename = "problem")]
    pub problems: Vec<String>,
}

impl DrillOutcome {
    /// Gick övningen igenom?
    pub fn passed(&self) -> bool {
        self.problems.is_empty() && self.head_hash.is_some()
    }
}

/// En sparad återläsningsövning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrillRecord {
    /// Händelsens nummer.
    pub event_seq: i64,
    /// När övningen sparades.
    pub time: String,
    /// Vem som körde den (till exempel `bok-kopia-ova`).
    pub actor: String,
    /// Resultatet.
    pub outcome: DrillOutcome,
}

impl Store {
    /// Händelsens hash för nummer `seq`, om händelsen finns.
    pub fn event_hash(&self, seq: i64) -> Result<Option<String>> {
        use rusqlite::OptionalExtension;
        Ok(self
            .conn()
            .query_row(
                "SELECT hash FROM handelser WHERE seq = ?1",
                params![seq],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Sparar resultatet av en återläsningsövning, godkänd eller inte.
    /// En agent kan inte spara övningar.
    pub fn record_restore_drill(&mut self, actor: &Actor, outcome: &DrillOutcome) -> Result<i64> {
        if actor.kind == ActorKind::Agent {
            return Err(StoreError::NotAllowed(
                "en agent kan inte spara återläsningsövningar",
            ));
        }
        let mut values = serde_json::to_value(outcome)?;
        values["godkand"] = serde_json::Value::Bool(outcome.passed());
        let object = if outcome.backup.is_empty() {
            "kopia:-".to_string()
        } else {
            format!("kopia:{}", outcome.backup)
        };
        self.write(actor, |ctx| {
            Ok((
                ctx.event_seq,
                EventDraft::new(RESTORE_DRILL, object).new_values(values),
            ))
        })
    }

    /// Alla återläsningsövningar, äldst först.
    pub fn restore_drills(&self) -> Result<Vec<DrillRecord>> {
        let rows: Vec<(i64, String, String, Option<String>)> = self
            .conn()
            .prepare("SELECT seq, tid, aktor, nya FROM handelser WHERE handling = ?1 ORDER BY seq")?
            .query_map(params![RESTORE_DRILL], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        rows.into_iter()
            .map(|(seq, time, actor, values)| {
                let outcome: DrillOutcome =
                    serde_json::from_str(values.as_deref().unwrap_or("{}"))?;
                Ok(DrillRecord {
                    event_seq: seq,
                    time,
                    actor,
                    outcome,
                })
            })
            .collect()
    }

    /// Den senaste övningen som gick igenom, om någon.
    pub fn last_passed_restore_drill(&self) -> Result<Option<DrillRecord>> {
        Ok(self
            .restore_drills()?
            .into_iter()
            .rev()
            .find(|d| d.outcome.passed()))
    }
}
