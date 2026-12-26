//! `planering.db`: profilen och vad som är markerat klart.
//!
//! Filen ligger bredvid bokföringen och skapas först när något sparas.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::NaiveDate;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use crate::profile::{Fact, Profile, key_def};
use crate::{PlanError, Result};

pub const PLAN_DB_NAME: &str = "planering.db";
const VERSION: i64 = 1;

const SCHEMA: &str = "
CREATE TABLE planering (
    id     INTEGER PRIMARY KEY CHECK (id = 1),
    skapad TEXT NOT NULL CHECK (date(skapad) IS skapad)
) STRICT;
-- galler_fran är tom när uppgiften gäller från början.
CREATE TABLE uppgifter (
    nyckel      TEXT NOT NULL,
    varde       TEXT NOT NULL,
    galler_fran TEXT NOT NULL CHECK (galler_fran = '' OR date(galler_fran) IS galler_fran),
    kalla       TEXT NOT NULL CHECK (length(trim(kalla)) > 0),
    hamtad      TEXT NOT NULL CHECK (date(hamtad) IS hamtad),
    lagd_av     TEXT NOT NULL,
    PRIMARY KEY (nyckel, galler_fran)
) STRICT;
CREATE TABLE avklarade (
    datum_id TEXT PRIMARY KEY,
    klar     TEXT NOT NULL CHECK (date(klar) IS klar),
    av       TEXT NOT NULL
) STRICT;
";

/// Planeringens fil bredvid bokföringens databas.
pub fn beside(db: &Path) -> PathBuf {
    db.with_file_name(PLAN_DB_NAME)
}

/// En uppgift att lägga in i profilen.
#[derive(Debug, Clone)]
pub struct NewFact<'a> {
    pub key: &'a str,
    pub value: &'a str,
    pub valid_from: Option<NaiveDate>,
    pub source: &'a str,
    pub retrieved: NaiveDate,
    pub added_by: &'a str,
}

pub struct PlanStore {
    conn: Connection,
}

fn invalid(text: String) -> PlanError {
    PlanError::Invalid(text)
}

fn date(text: &str) -> Result<NaiveDate> {
    text.parse()
        .map_err(|_| invalid(format!("planeringen har ett ogiltigt datum: {text}")))
}

impl PlanStore {
    /// Öppnar planeringen, eller `None` om inget har sparats än.
    pub fn open(path: &Path) -> Result<Option<PlanStore>> {
        if !path.exists() {
            return Ok(None);
        }
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        let found: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if found > VERSION {
            return Err(PlanError::Newer {
                found,
                known: VERSION,
            });
        }
        if found == 0 {
            return Err(invalid(format!(
                "{} är ingen planering från Bokis",
                path.display()
            )));
        }
        Ok(Some(PlanStore { conn }))
    }

    /// Öppnar planeringen och skapar den om den inte finns. `today` blir
    /// dagen den skapades.
    pub fn open_or_create(path: &Path, today: NaiveDate) -> Result<PlanStore> {
        if let Some(store) = Self::open(path)? {
            return Ok(store);
        }
        let mut conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
                .map_err(|e| invalid(format!("{}: {e}", path.display())))?;
        }
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let found: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if found == 0 {
            tx.execute_batch(SCHEMA)?;
            tx.execute(
                "INSERT INTO planering (id, skapad) VALUES (1, ?1)",
                params![today.to_string()],
            )?;
            tx.pragma_update(None, "user_version", VERSION)?;
        }
        tx.commit()?;
        Ok(PlanStore { conn })
    }

    pub fn created(&self) -> Result<NaiveDate> {
        let text: String =
            self.conn
                .query_row("SELECT skapad FROM planering WHERE id = 1", [], |r| {
                    r.get(0)
                })?;
        date(&text)
    }

    pub fn profile(&self) -> Result<Profile> {
        let mut stmt = self.conn.prepare(
            "SELECT nyckel, varde, galler_fran, kalla, hamtad, lagd_av
             FROM uppgifter ORDER BY nyckel, galler_fran",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let facts = rows
            .into_iter()
            .map(|(key, value, from, source, retrieved, added_by)| {
                Ok(Fact {
                    key,
                    value,
                    valid_from: if from.is_empty() {
                        None
                    } else {
                        Some(date(&from)?)
                    },
                    source,
                    retrieved: date(&retrieved)?,
                    added_by,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Profile { facts })
    }

    /// Lägger in en uppgift. En uppgift med samma nyckel och samma
    /// första dag ersätts.
    pub fn set_fact(&mut self, f: &NewFact<'_>) -> Result<()> {
        let def = key_def(f.key).ok_or_else(|| {
            let keys: Vec<&str> = crate::KEYS.iter().map(|k| k.key).collect();
            invalid(format!(
                "\"{}\" finns inte i profilen (välj {})",
                f.key,
                keys.join(", ")
            ))
        })?;
        if !def.values.contains(&f.value) {
            return Err(invalid(format!(
                "{} kan inte vara \"{}\" (välj {})",
                f.key,
                f.value,
                def.values.join(", ")
            )));
        }
        if f.source.trim().is_empty() {
            return Err(invalid("ange var uppgiften står".into()));
        }
        self.conn.execute(
            "INSERT INTO uppgifter (nyckel, varde, galler_fran, kalla, hamtad, lagd_av)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (nyckel, galler_fran) DO UPDATE SET
                 varde = excluded.varde, kalla = excluded.kalla,
                 hamtad = excluded.hamtad, lagd_av = excluded.lagd_av",
            params![
                f.key,
                f.value,
                f.valid_from.map(|d| d.to_string()).unwrap_or_default(),
                f.source.trim(),
                f.retrieved.to_string(),
                f.added_by
            ],
        )?;
        Ok(())
    }

    /// Det som är markerat klart, med dagen det gjordes.
    pub fn done(&self) -> Result<BTreeMap<String, NaiveDate>> {
        let mut stmt = self.conn.prepare("SELECT datum_id, klar FROM avklarade")?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter().map(|(k, d)| Ok((k, date(&d)?))).collect()
    }

    pub fn mark_done(&mut self, id: &str, day: NaiveDate, by: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO avklarade (datum_id, klar, av) VALUES (?1, ?2, ?3)
             ON CONFLICT (datum_id) DO UPDATE SET klar = excluded.klar, av = excluded.av",
            params![id, day.to_string(), by],
        )?;
        Ok(())
    }

    /// Tar bort markeringen, så att datumet visas igen.
    pub fn reopen(&mut self, id: &str) -> Result<()> {
        let was: Option<String> = self
            .conn
            .query_row(
                "DELETE FROM avklarade WHERE datum_id = ?1 RETURNING klar",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        was.map(|_| ())
            .ok_or_else(|| invalid(format!("{id} är inte markerat klart")))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn fact<'a>(key: &'a str, value: &'a str, from: Option<&str>) -> NewFact<'a> {
        NewFact {
            key,
            value,
            valid_from: from.map(d),
            source: "Verksamt",
            retrieved: d("2026-12-01"),
            added_by: "testare",
        }
    }

    #[test]
    fn facts_are_dated_and_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = beside(&dir.path().join("bokis.db"));
        assert!(PlanStore::open(&path).unwrap().is_none());
        let mut s = PlanStore::open_or_create(&path, d("2026-12-26")).unwrap();
        s.set_fact(&fact("arbetsgivare", "ja", None)).unwrap();
        s.set_fact(&fact("arbetsgivare", "nej", Some("2027-02-01")))
            .unwrap();
        s.set_fact(&fact("momsperiod", "kvartal", None)).unwrap();
        s.set_fact(&fact("momsperiod", "helar", None)).unwrap();
        drop(s);

        let mut s = PlanStore::open_or_create(&path, d("2030-01-01")).unwrap();
        assert_eq!(s.created().unwrap(), d("2026-12-26"));
        let p = s.profile().unwrap();
        assert_eq!(p.facts.len(), 3);
        assert!(p.is("momsperiod", "helar", d("2026-01-01")));
        assert!(p.is("arbetsgivare", "ja", d("2027-01-31")));
        assert!(p.is("arbetsgivare", "nej", d("2027-02-01")));
        // En felaktig uppgift rättas genom att den läggs in igen.
        s.set_fact(&fact("arbetsgivare", "ja", Some("2027-02-01")))
            .unwrap();
        let p = s.profile().unwrap();
        assert_eq!(p.facts.len(), 3);
        assert!(p.is("arbetsgivare", "ja", d("2027-02-01")));
    }

    #[test]
    fn unknown_keys_values_and_missing_sources_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut s =
            PlanStore::open_or_create(&dir.path().join(PLAN_DB_NAME), d("2026-12-26")).unwrap();
        assert!(s.set_fact(&fact("skostorlek", "42", None)).is_err());
        assert!(s.set_fact(&fact("momsperiod", "vecka", None)).is_err());
        let mut f = fact("momsperiod", "helar", None);
        f.source = "  ";
        assert!(s.set_fact(&f).is_err());
        assert!(s.profile().unwrap().facts.is_empty());
    }

    #[test]
    fn done_can_be_undone() {
        let dir = tempfile::tempdir().unwrap();
        let mut s =
            PlanStore::open_or_create(&dir.path().join(PLAN_DB_NAME), d("2026-12-26")).unwrap();
        s.mark_done("ink2-2026", d("2027-05-01"), "testare")
            .unwrap();
        assert_eq!(s.done().unwrap()["ink2-2026"], d("2027-05-01"));
        s.reopen("ink2-2026").unwrap();
        assert!(s.reopen("ink2-2026").is_err());
        assert!(s.done().unwrap().is_empty());
    }

    #[test]
    fn a_newer_or_foreign_file_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(PLAN_DB_NAME);
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE x (y)").unwrap();
        assert!(matches!(PlanStore::open(&path), Err(PlanError::Invalid(_))));
        conn.pragma_update(None, "user_version", 99).unwrap();
        assert!(matches!(
            PlanStore::open(&path),
            Err(PlanError::Newer { .. })
        ));
    }
}
