//! Årsredovisningens texter i behandlingshistoriken.
//!
//! Siffrorna i årsredovisningen kommer ur bokföringen; det styrelsen skriver
//! själv (verksamheten, medelantalet anställda, underskrifter och annat) är
//! en JSON-text per räkenskapsår. Den har ingen egen tabell: varje version
//! blir en händelse (`arsredovisning.text.satt`) med hela texten som nya
//! värden och den förra versionen som gamla. Innehållet kontrolleras av
//! `bok-arsredovisning` innan det läggs in; lagret kräver bara ett
//! JSON-objekt och en människa.

use rusqlite::{OptionalExtension, params};

use super::require_human;
use crate::write::{Actor, EventDraft};
use crate::{Result, Store, StoreError};

/// Händelsen när årsredovisningens texter läggs in.
pub const ANNUAL_REPORT_TEXT_SET: &str = "arsredovisning.text.satt";

/// De gällande texterna för ett räkenskapsår och när de lades in.
#[derive(Debug, Clone, PartialEq)]
pub struct AnnualReportText {
    /// Texterna som JSON.
    pub text: serde_json::Value,
    /// När de lades in.
    pub time: String,
    /// Vem som lade in dem.
    pub actor: String,
    /// Händelsens nummer.
    pub event_seq: i64,
}

fn object(year_id: i64) -> String {
    format!("rakenskapsar:{year_id}")
}

impl Store {
    /// Lägger in en ny version av årsredovisningens texter för räkenskapsåret.
    pub fn set_annual_report_text(
        &mut self,
        actor: &Actor,
        year_id: i64,
        text: &serde_json::Value,
    ) -> Result<i64> {
        require_human(actor, "lägga in årsredovisningens texter")?;
        if !text.is_object() {
            return Err(StoreError::Invalid(
                "årsredovisningens texter ska vara ett JSON-objekt".into(),
            ));
        }
        crate::ops::fiscal_year_by_id(self.conn(), year_id)?;
        let old = self.annual_report_text(year_id)?;
        if old.as_ref().is_some_and(|o| &o.text == text) {
            return Err(StoreError::Invalid(
                "texterna är desamma som de som redan gäller".into(),
            ));
        }
        self.write(actor, |ctx| {
            let mut event =
                EventDraft::new(ANNUAL_REPORT_TEXT_SET, object(year_id)).new_values(text.clone());
            if let Some(o) = &old {
                event = event.old(o.text.clone());
            }
            Ok((ctx.event_seq, event))
        })
    }

    /// De gällande texterna för räkenskapsåret, om några är inlagda.
    pub fn annual_report_text(&self, year_id: i64) -> Result<Option<AnnualReportText>> {
        let row: Option<(i64, String, String, Option<String>)> = self
            .conn()
            .query_row(
                "SELECT seq, tid, aktor, nya FROM handelser WHERE handling = ?1 AND objekt = ?2
                 ORDER BY seq DESC LIMIT 1",
                params![ANNUAL_REPORT_TEXT_SET, object(year_id)],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((event_seq, time, actor, values)) = row else {
            return Ok(None);
        };
        Ok(Some(AnnualReportText {
            text: serde_json::from_str(values.as_deref().unwrap_or("null"))?,
            time,
            actor,
            event_seq,
        }))
    }
}
