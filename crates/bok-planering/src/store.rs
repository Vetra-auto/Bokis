//! `planering.db`: profilen, bevakningarna och vad som är markerat klart.
//!
//! Filen ligger bredvid bokföringen och skapas först när något sparas.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bok_store::Actor;
use chrono::NaiveDate;
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};

use crate::profile::{Fact, Profile, key_def};
use crate::watch::require_human;
use crate::{PlanError, Result};

pub const PLAN_DB_NAME: &str = "planering.db";
const VERSION: i64 = 2;

const SCHEMA_V1: &str = "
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

/// Version 2: agentens förslag och egna bevakningar.
const SCHEMA_V2: &str = "
-- Vem som föreslog uppgiften, om det var en agent. lagd_av är då den som bekräftade.
ALTER TABLE uppgifter ADD COLUMN foreslagen_av TEXT;
CREATE TABLE foreslagna_uppgifter (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    nyckel        TEXT NOT NULL,
    varde         TEXT NOT NULL,
    galler_fran   TEXT NOT NULL CHECK (galler_fran = '' OR date(galler_fran) IS galler_fran),
    kalla         TEXT NOT NULL CHECK (length(trim(kalla)) > 0),
    hamtad        TEXT NOT NULL CHECK (date(hamtad) IS hamtad),
    motivering    TEXT NOT NULL,
    foreslagen_av TEXT NOT NULL,
    skapad        TEXT NOT NULL CHECK (date(skapad) IS skapad),
    status        TEXT NOT NULL CHECK (status IN ('foreslagen', 'bekraftad', 'avvisad')),
    beslut_av     TEXT,
    beslutad      TEXT CHECK (beslutad IS NULL OR date(beslutad) IS beslutad),
    CHECK ((status = 'foreslagen') = (beslut_av IS NULL)),
    CHECK ((status = 'foreslagen') = (beslutad IS NULL))
) STRICT;
CREATE TABLE bevakningar (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    rubrik     TEXT NOT NULL CHECK (length(trim(rubrik)) > 0),
    datum      TEXT NOT NULL CHECK (date(datum) IS datum),
    paminn     INTEGER NOT NULL CHECK (paminn BETWEEN 0 AND 365),
    anteckning TEXT NOT NULL,
    kalla      TEXT NOT NULL,
    motivering TEXT NOT NULL,
    lagd_av    TEXT NOT NULL,
    skapad     TEXT NOT NULL CHECK (date(skapad) IS skapad),
    status     TEXT NOT NULL CHECK (status IN ('foreslagen', 'bekraftad', 'avvisad', 'klar')),
    beslut_av  TEXT,
    beslutad   TEXT CHECK (beslutad IS NULL OR date(beslutad) IS beslutad),
    CHECK ((status = 'foreslagen') = (beslut_av IS NULL)),
    CHECK ((status = 'foreslagen') = (beslutad IS NULL))
) STRICT;
";

/// Lägger till det som saknas efter version `found`, i samma transaktion.
fn upgrade(tx: &Transaction<'_>, found: i64) -> Result<()> {
    if found < 1 {
        tx.execute_batch(SCHEMA_V1)?;
    }
    if found < 2 {
        tx.execute_batch(SCHEMA_V2)?;
    }
    tx.pragma_update(None, "user_version", VERSION)?;
    Ok(())
}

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
}

pub struct PlanStore {
    pub(crate) conn: Connection,
}

pub(crate) fn invalid(text: String) -> PlanError {
    PlanError::Invalid(text)
}

pub(crate) fn date(text: &str) -> Result<NaiveDate> {
    text.parse()
        .map_err(|_| invalid(format!("planeringen har ett ogiltigt datum: {text}")))
}

/// Prövar nyckeln, värdet och att källan är angiven.
pub(crate) fn check_fact(f: &NewFact<'_>) -> Result<()> {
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
    Ok(())
}

/// Skriver uppgiften. En uppgift med samma nyckel och samma första dag ersätts.
pub(crate) fn put_fact(
    conn: &Connection,
    f: &NewFact<'_>,
    added_by: &str,
    proposed_by: Option<&str>,
) -> Result<()> {
    conn.execute(
        "INSERT INTO uppgifter (nyckel, varde, galler_fran, kalla, hamtad, lagd_av, foreslagen_av)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (nyckel, galler_fran) DO UPDATE SET
             varde = excluded.varde, kalla = excluded.kalla, hamtad = excluded.hamtad,
             lagd_av = excluded.lagd_av, foreslagen_av = excluded.foreslagen_av",
        params![
            f.key,
            f.value,
            f.valid_from.map(|d| d.to_string()).unwrap_or_default(),
            f.source.trim(),
            f.retrieved.to_string(),
            added_by,
            proposed_by
        ],
    )?;
    Ok(())
}

impl PlanStore {
    /// Öppnar planeringen, eller `None` om inget har sparats än.
    pub fn open(path: &Path) -> Result<Option<PlanStore>> {
        if !path.exists() {
            return Ok(None);
        }
        let mut conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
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
        if found < VERSION {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            // Ett annat program kan ha hunnit före.
            let found = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
            upgrade(&tx, found)?;
            tx.commit()?;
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
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let found: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if found == 0 {
            upgrade(&tx, 0)?;
            tx.execute(
                "INSERT INTO planering (id, skapad) VALUES (1, ?1)",
                params![today.to_string()],
            )?;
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
            "SELECT nyckel, varde, galler_fran, kalla, hamtad, lagd_av, foreslagen_av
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
                    r.get::<_, Option<String>>(6)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let facts = rows
            .into_iter()
            .map(
                |(key, value, from, source, retrieved, added_by, proposed_by)| {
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
                        proposed_by,
                    })
                },
            )
            .collect::<Result<_>>()?;
        Ok(Profile { facts })
    }

    /// Lägger in en uppgift. En uppgift med samma nyckel och samma
    /// första dag ersätts.
    pub fn set_fact(&mut self, f: &NewFact<'_>, by: &Actor) -> Result<()> {
        require_human(by)?;
        check_fact(f)?;
        put_fact(&self.conn, f, &by.name, None)
    }

    /// Det som är markerat klart, med dagen det gjordes.
    pub fn done(&self) -> Result<BTreeMap<String, NaiveDate>> {
        let mut stmt = self.conn.prepare("SELECT datum_id, klar FROM avklarade")?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter().map(|(k, d)| Ok((k, date(&d)?))).collect()
    }

    pub fn mark_done(&mut self, id: &str, day: NaiveDate, by: &Actor) -> Result<()> {
        require_human(by)?;
        self.conn.execute(
            "INSERT INTO avklarade (datum_id, klar, av) VALUES (?1, ?2, ?3)
             ON CONFLICT (datum_id) DO UPDATE SET klar = excluded.klar, av = excluded.av",
            params![id, day.to_string(), by.name],
        )?;
        Ok(())
    }

    /// Tar bort markeringen, så att datumet visas igen.
    pub fn reopen(&mut self, id: &str, by: &Actor) -> Result<()> {
        require_human(by)?;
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

    fn me() -> Actor {
        Actor::human("testare")
    }

    fn fact<'a>(key: &'a str, value: &'a str, from: Option<&str>) -> NewFact<'a> {
        NewFact {
            key,
            value,
            valid_from: from.map(d),
            source: "Verksamt",
            retrieved: d("2026-12-01"),
        }
    }

    #[test]
    fn facts_are_dated_and_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = beside(&dir.path().join("bokis.db"));
        assert!(PlanStore::open(&path).unwrap().is_none());
        let mut s = PlanStore::open_or_create(&path, d("2026-12-26")).unwrap();
        s.set_fact(&fact("arbetsgivare", "ja", None), &me())
            .unwrap();
        s.set_fact(&fact("arbetsgivare", "nej", Some("2027-02-01")), &me())
            .unwrap();
        s.set_fact(&fact("momsperiod", "kvartal", None), &me())
            .unwrap();
        s.set_fact(&fact("momsperiod", "helar", None), &me())
            .unwrap();
        drop(s);

        let mut s = PlanStore::open_or_create(&path, d("2030-01-01")).unwrap();
        assert_eq!(s.created().unwrap(), d("2026-12-26"));
        let p = s.profile().unwrap();
        assert_eq!(p.facts.len(), 3);
        assert!(p.is("momsperiod", "helar", d("2026-01-01")));
        assert!(p.is("arbetsgivare", "ja", d("2027-01-31")));
        assert!(p.is("arbetsgivare", "nej", d("2027-02-01")));
        // En felaktig uppgift rättas genom att den läggs in igen.
        s.set_fact(&fact("arbetsgivare", "ja", Some("2027-02-01")), &me())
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
        assert!(s.set_fact(&fact("skostorlek", "42", None), &me()).is_err());
        assert!(
            s.set_fact(&fact("momsperiod", "vecka", None), &me())
                .is_err()
        );
        let mut f = fact("momsperiod", "helar", None);
        f.source = "  ";
        assert!(s.set_fact(&f, &me()).is_err());
        assert!(s.profile().unwrap().facts.is_empty());
    }

    #[test]
    fn done_can_be_undone() {
        let dir = tempfile::tempdir().unwrap();
        let mut s =
            PlanStore::open_or_create(&dir.path().join(PLAN_DB_NAME), d("2026-12-26")).unwrap();
        s.mark_done("ink2-2026", d("2027-05-01"), &me()).unwrap();
        assert_eq!(s.done().unwrap()["ink2-2026"], d("2027-05-01"));
        s.reopen("ink2-2026", &me()).unwrap();
        assert!(s.reopen("ink2-2026", &me()).is_err());
        assert!(s.done().unwrap().is_empty());
    }

    #[test]
    fn a_plan_from_the_first_version_is_upgraded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(PLAN_DB_NAME);
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(SCHEMA_V1).unwrap();
        conn.execute_batch(
            "INSERT INTO planering VALUES (1, '2026-12-26');
             INSERT INTO uppgifter VALUES
                 ('momsperiod', 'helar', '', 'Verksamt', '2026-11-29', 'henrik');
             INSERT INTO avklarade VALUES ('ink2-2026', '2027-05-01', 'henrik');
             PRAGMA user_version = 1;",
        )
        .unwrap();
        drop(conn);
        let s = PlanStore::open(&path).unwrap().unwrap();
        let p = s.profile().unwrap();
        assert!(p.is("momsperiod", "helar", d("2026-12-31")));
        assert_eq!(p.facts[0].proposed_by, None);
        assert_eq!(s.done().unwrap().len(), 1);
        assert_eq!(s.created().unwrap(), d("2026-12-26"));
        assert!(s.watches().unwrap().is_empty());
        drop(s);
        assert!(PlanStore::open(&path).unwrap().is_some());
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
