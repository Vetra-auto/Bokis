//! Rättning av det första räkenskapsårets början.
//!
//! Ett aktiebolags första räkenskapsår börjar den dag Bolagsverket
//! registrerar bolaget: då inträder bokföringsskyldigheten (BFL 2 kap. 1 §,
//! 3 kap. 3 §, ABL 2 kap. 25 §). Är året upplagt med en tidigare dag, till
//! exempel dagen då aktiekapitalet sattes in, rättas början här.
//!
//! Årets datum ingår i det som varje verifikation signeras över. Raden i
//! `rakenskapsar` ändras därför aldrig: rättningen är en signerad händelse i
//! behandlingshistoriken, och den senaste gäller. [`FiscalYear::start`] är
//! den rättade dagen och [`FiscalYear::original_start`] den upplagda.
//! Verifikationerna däremellan ligger kvar med sina datum och hör till året.

use chrono::{Datelike, NaiveDate};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

use bok_core::canonical::{CanonicalWriter, sha256_hex};
use bok_core::fiscal_year;
use bok_core::signature::{NS_SYSTEM, Signer};

use super::{fiscal_year_by_id, require_human, verify_registered};
use crate::model::{FiscalYear, FiscalYearStartCorrection};
use crate::write::{Actor, EventDraft};
use crate::{Result, Store, StoreError, parse_date};

/// Händelsen för en rättad början.
pub const FISCAL_YEAR_START_CORRECTED: &str = "rakenskapsar.start_rattad";

/// Kolumnerna som [`super::fiscal_year_from_row`] läser, ur `rakenskapsar r`:
/// id, början som gäller, slut och början som den lades upp.
pub(crate) const FISCAL_YEAR_COLUMNS: &str = "r.id, \
    COALESCE((SELECT json_extract(h.nya, '$.start') FROM handelser h \
              WHERE h.handling = 'rakenskapsar.start_rattad' AND h.objekt = 'rakenskapsar:' || r.id \
              ORDER BY h.seq DESC LIMIT 1), r.start), \
    r.slut, r.start";

/// Hashen som signeras för en rättad början.
pub(crate) fn start_correction_hash(
    original: NaiveDate,
    end: NaiveDate,
    c: &FiscalYearStartCorrection,
) -> String {
    let mut w = CanonicalWriter::new("bokis-rakenskapsar-start-v1");
    w.int("rakenskapsar", c.fiscal_year_id);
    w.field("upplagd_start", &original.to_string());
    w.field("slut", &end.to_string());
    w.field("tidigare", &c.previous.to_string());
    w.field("start", &c.start.to_string());
    w.field("orsak", &c.reason);
    w.field("beslutad", &c.decided);
    sha256_hex(&w.finish())
}

/// Alla rättningar av räkenskapsårens början, äldst först.
pub(crate) fn corrections(conn: &Connection) -> Result<Vec<FiscalYearStartCorrection>> {
    let mut stmt = conn.prepare(
        "SELECT seq, tid, aktor, objekt, COALESCE(nya, 'null') FROM handelser
         WHERE handling = ?1 ORDER BY seq",
    )?;
    let rows: Vec<(i64, String, String, String, String)> = stmt
        .query_map(params![FISCAL_YEAR_START_CORRECTED], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    rows.into_iter()
        .map(|(event, decided, actor, object, values)| {
            let v: Value = serde_json::from_str(&values)?;
            let text = |key: &str| {
                v[key].as_str().ok_or_else(|| {
                    StoreError::Invalid(format!("händelse {event}: \"{key}\" saknas"))
                })
            };
            Ok(FiscalYearStartCorrection {
                fiscal_year_id: object
                    .strip_prefix("rakenskapsar:")
                    .and_then(|id| id.parse().ok())
                    .ok_or_else(|| {
                        StoreError::Invalid(format!("händelse {event}: okänt objekt {object}"))
                    })?,
                previous: parse_date(text("tidigare")?)?,
                start: parse_date(text("start")?)?,
                reason: text("orsak")?.to_string(),
                decided,
                actor,
                event,
            })
        })
        .collect()
}

impl Store {
    /// Rättningarna av räkenskapsårens början, äldst först.
    pub fn fiscal_year_start_corrections(&self) -> Result<Vec<FiscalYearStartCorrection>> {
        corrections(self.conn())
    }

    /// Prövar om räkenskapsårets början kan rättas till `start`, utan att
    /// skriva något.
    pub fn check_fiscal_year_start(&self, fiscal_year_id: i64, start: NaiveDate) -> Result<()> {
        let year = fiscal_year_by_id(self.conn(), fiscal_year_id)?;
        self.validate_new_start(&year, start)
    }

    fn validate_new_start(&self, year: &FiscalYear, start: NaiveDate) -> Result<()> {
        let refuse = |why: String| Err(StoreError::Invalid(why));
        if self
            .fiscal_years()?
            .iter()
            .any(|y| y.original_start < year.original_start)
        {
            return refuse(
                "bara det första räkenskapsårets början kan rättas; de följande börjar dagen \
                 efter att året före slutar"
                    .into(),
            );
        }
        if start == year.start {
            return refuse(format!("räkenskapsåret börjar redan {start}"));
        }
        if start < year.original_start {
            return refuse(format!(
                "bokföringen har inga perioder före {}, så räkenskapsåret kan inte börja {start}",
                year.original_start
            ));
        }
        fiscal_year::validate_first(start, year.end)?;
        // Årets beteckning ("2026") står i underlag, händelser och länkar.
        if start.year() != year.original_start.year() {
            return refuse(format!(
                "räkenskapsåret {} skulle byta beteckning om det började {start}",
                year.label()
            ));
        }
        // Avskrivningar, periodiseringar och skatt räknas på årets längd.
        let closing: i64 = self.conn().query_row(
            "SELECT COUNT(*) FROM verifikationer v WHERE v.rakenskapsar_id = ?1 AND v.serie = 'B'
               AND NOT EXISTS (SELECT 1 FROM rattelser r WHERE r.original_id = v.id)",
            params![year.id],
            |r| r.get(0),
        )?;
        if closing > 0 {
            return refuse(format!(
                "räkenskapsåret {} har bokslutsposter i serie B, och de är räknade på årets \
                 nuvarande längd; rätta dem först",
                year.label()
            ));
        }
        if let Some(a) = self
            .assets()?
            .iter()
            .find(|a| a.details.acquired.min(a.details.depreciation_start) < start)
        {
            return refuse(format!(
                "inventarium {} är anskaffat eller börjar skrivas av före {start}",
                a.id
            ));
        }
        Ok(())
    }

    /// Rättar det första räkenskapsårets början till `start`. Rättningen är
    /// en signerad systemändring med orsak. Verifikationerna, perioderna och
    /// deras signaturer rörs inte.
    pub fn correct_fiscal_year_start(
        &mut self,
        actor: &Actor,
        fiscal_year_id: i64,
        start: NaiveDate,
        reason: &str,
        signer: &dyn Signer,
    ) -> Result<FiscalYear> {
        require_human(actor, "rätta räkenskapsårets början")?;
        let reason = reason.trim();
        if reason.is_empty() {
            return Err(StoreError::Invalid(
                "ange orsaken till att räkenskapsårets början rättas".into(),
            ));
        }
        let year = fiscal_year_by_id(self.conn(), fiscal_year_id)?;
        self.validate_new_start(&year, start)?;
        self.write(actor, |ctx| {
            if fiscal_year_by_id(ctx.tx, year.id)? != year {
                return Err(StoreError::Invalid(
                    "räkenskapsårets början ändrades samtidigt".into(),
                ));
            }
            let correction = FiscalYearStartCorrection {
                fiscal_year_id: year.id,
                previous: year.start,
                start,
                reason: reason.to_string(),
                decided: ctx.now_str.clone(),
                actor: String::new(),
                event: ctx.event_seq,
            };
            let hash = start_correction_hash(year.original_start, year.end, &correction);
            let sig = signer.sign(NS_SYSTEM, hash.as_bytes())?;
            let key = verify_registered(ctx.tx, NS_SYSTEM, hash.as_bytes(), &sig)?;
            let event = EventDraft::new(
                FISCAL_YEAR_START_CORRECTED,
                format!("rakenskapsar:{}", year.id),
            )
            .old(json!({ "start": year.start.to_string() }))
            .new_values(json!({
                "start": start.to_string(),
                "tidigare": year.start.to_string(),
                "orsak": reason,
                "beslutshash": hash,
                "nyckel": key.fingerprint,
            }))
            .signed(sig);
            Ok((FiscalYear { start, ..year }, event))
        })
    }
}
