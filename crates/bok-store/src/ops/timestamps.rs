//! RFC 3161-tidsstämplar på behandlingshistorikens hashar.
//!
//! En tidsstämpel har ingen egen tabell. Den är händelsen
//! `tidsstampel.skapad` med den stämplade händelsens nummer och hash,
//! tjänstens adress, tidpunkten som tjänsten anger och hela svaret
//! (TimeStampResp, DER, base64). Lagret kontrollerar att den stämplade
//! händelsen finns och har just den hashen; svarets signatur prövas med
//! `bok-tidsstampel` (se `bok verifiera` och `bok tidsstampel kontrollera`).

use base64::Engine;
use rusqlite::{OptionalExtension, params};
use serde_json::json;

use bok_core::period::ActorKind;

use crate::write::{Actor, EventDraft};
use crate::{Result, Store, StoreError};

/// Händelsen när en tidsstämpel sparas.
pub const TIMESTAMP_CREATED: &str = "tidsstampel.skapad";

/// En sparad tidsstämpel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimestampRecord {
    /// Händelsens nummer (tidsstämpelns).
    pub event_seq: i64,
    /// När den sparades.
    pub time: String,
    /// Den stämplade händelsens nummer.
    pub stamped_seq: i64,
    /// Den stämplade händelsens hash (SHA-256, hex).
    pub hash: String,
    /// Tjänstens adress.
    pub tsa: String,
    /// Tidpunkten enligt tjänsten.
    pub tsa_time: String,
    /// Svaret från tjänsten (DER).
    pub response: Vec<u8>,
}

impl Store {
    /// Den senaste händelsens nummer och hash, som stämplas.
    pub fn chain_head(&self) -> Result<(i64, String)> {
        self.conn()
            .query_row(
                "SELECT seq, hash FROM handelser ORDER BY seq DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| StoreError::missing("händelse", ""))
    }

    /// Sparar en tidsstämpel på händelsen `stamped_seq`, vars hash måste
    /// vara `hash`. En agent kan inte spara tidsstämplar.
    pub fn record_timestamp(
        &mut self,
        actor: &Actor,
        stamped_seq: i64,
        hash: &str,
        tsa: &str,
        tsa_time: &str,
        response: &[u8],
    ) -> Result<i64> {
        if actor.kind == ActorKind::Agent {
            return Err(StoreError::NotAllowed(
                "en agent kan inte spara tidsstämplar",
            ));
        }
        if response.is_empty() || tsa.trim().is_empty() {
            return Err(StoreError::Invalid(
                "tidsstämpeln saknar svar eller tjänst".into(),
            ));
        }
        let stored: Option<String> = self
            .conn()
            .query_row(
                "SELECT hash FROM handelser WHERE seq = ?1",
                params![stamped_seq],
                |r| r.get(0),
            )
            .optional()?;
        match stored {
            None => return Err(StoreError::missing("händelse", stamped_seq)),
            Some(h) if h != hash => {
                return Err(StoreError::Invalid(format!(
                    "händelse {stamped_seq} har hashen {h}, inte {hash}"
                )));
            }
            Some(_) => {}
        }
        let values = json!({
            "handelse": stamped_seq,
            "hash": hash,
            "tsa": tsa.trim(),
            "tid": tsa_time,
            "svar": base64::engine::general_purpose::STANDARD.encode(response),
        });
        self.write(actor, |ctx| {
            let event = EventDraft::new(TIMESTAMP_CREATED, format!("handelse:{stamped_seq}"))
                .new_values(values);
            Ok((ctx.event_seq, event))
        })
    }

    /// Alla sparade tidsstämplar, äldst först.
    pub fn timestamps(&self) -> Result<Vec<TimestampRecord>> {
        let rows: Vec<(i64, String, Option<String>)> = self
            .conn()
            .prepare("SELECT seq, tid, nya FROM handelser WHERE handling = ?1 ORDER BY seq")?
            .query_map(params![TIMESTAMP_CREATED], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        rows.into_iter()
            .map(|(seq, time, values)| {
                let v: serde_json::Value = serde_json::from_str(values.as_deref().unwrap_or("{}"))?;
                let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
                Ok(TimestampRecord {
                    event_seq: seq,
                    time,
                    stamped_seq: v["handelse"].as_i64().unwrap_or(0),
                    hash: text("hash"),
                    tsa: text("tsa"),
                    tsa_time: text("tid"),
                    response: base64::engine::general_purpose::STANDARD
                        .decode(text("svar"))
                        .unwrap_or_default(),
                })
            })
            .collect()
    }
}
