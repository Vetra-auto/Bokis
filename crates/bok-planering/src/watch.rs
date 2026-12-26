//! Egna bevakningar, och det agenten har föreslagit.
//!
//! En agent kan bara föreslå. Att bekräfta, avvisa och markera klart kräver en
//! [`Actor`] som är en människa, och det prövas här och inte bara i
//! programmen ovanpå. Avvisade förslag sparas, så att agenten inte lägger
//! samma sak igen.

use bok_store::Actor;
use bok_store::bok_core::period::ActorKind;
use chrono::{Days, Months, NaiveDate};
use rusqlite::{OptionalExtension, Row, params};

use crate::Result;
use crate::store::{NewFact, PlanStore, check_fact, date, invalid, put_fact};

/// Så många obekräftade förslag av varje sort får vänta samtidigt.
pub const MAX_OPEN_PROPOSALS: i64 = 50;
/// Dagar före som en bevakning påminner, om inget annat anges.
pub const DEFAULT_REMIND_DAYS: u32 = 7;

const MAX_TITLE: usize = 120;
const MAX_TEXT: usize = 1000;

/// En profiluppgift som agenten har föreslagit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposedFact {
    pub id: i64,
    pub key: String,
    pub value: String,
    pub valid_from: Option<NaiveDate>,
    pub source: String,
    pub retrieved: NaiveDate,
    /// Agentens motivering.
    pub rationale: String,
    pub proposed_by: String,
    pub proposed: NaiveDate,
}

/// En bevakning att lägga in.
#[derive(Debug, Clone)]
pub struct NewWatch<'a> {
    pub title: &'a str,
    pub date: NaiveDate,
    pub remind_days: u32,
    pub note: &'a str,
    pub source: &'a str,
    /// Agentens motivering; tom för en människa.
    pub rationale: &'a str,
}

/// Ett eget datum som inte är klart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watch {
    pub id: i64,
    pub title: String,
    pub date: NaiveDate,
    pub remind_days: u32,
    pub note: String,
    pub source: String,
    pub rationale: String,
    pub added_by: String,
    pub added: NaiveDate,
    /// Falskt för ett förslag från agenten som ingen har tagit ställning till.
    pub confirmed: bool,
}

impl Watch {
    /// Sant när bevakningen hör hemma i en lista till och med `until`: dagen
    /// ligger inom listan, eller påminnelsen har börjat.
    pub fn shown(&self, today: NaiveDate, until: NaiveDate) -> bool {
        let reminds = self
            .date
            .checked_sub_days(Days::new(self.remind_days.into()))
            .unwrap_or(self.date);
        self.date <= until || reminds <= today
    }
}

/// Svaret när något har lagts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Added {
    pub id: i64,
    /// Sant när samma sak redan väntade, så att inget nytt lades in.
    pub existed: bool,
}

fn is_human(actor: &Actor) -> bool {
    matches!(actor.kind, ActorKind::Human)
}

/// Fel om någon annan än en människa försöker besluta.
pub(crate) fn require_human(actor: &Actor) -> Result<()> {
    if is_human(actor) {
        Ok(())
    } else {
        Err(invalid(format!(
            "bara en människa kan besluta i planeringen, inte {}",
            actor.name
        )))
    }
}

/// Texten på en rad, utan styrtecken och tecken som vänder skrivriktningen.
fn clean(what: &str, text: &str, max: usize) -> Result<String> {
    let kept: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| {
            !matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
        })
        .collect();
    let kept = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    if kept.chars().count() > max {
        return Err(invalid(format!("{what} får ha högst {max} tecken")));
    }
    Ok(kept)
}

fn required(what: &str, text: &str, max: usize) -> Result<String> {
    let kept = clean(what, text, max)?;
    if kept.is_empty() {
        return Err(invalid(format!("{what} saknas")));
    }
    Ok(kept)
}

type WatchRow = (
    i64,
    String,
    String,
    u32,
    String,
    String,
    String,
    String,
    String,
    String,
);

fn watch_row(r: &Row<'_>) -> rusqlite::Result<WatchRow> {
    Ok((
        r.get(0)?,
        r.get(1)?,
        r.get(2)?,
        r.get(3)?,
        r.get(4)?,
        r.get(5)?,
        r.get(6)?,
        r.get(7)?,
        r.get(8)?,
        r.get(9)?,
    ))
}

impl PlanStore {
    fn check_room(&self, table: &str) -> Result<()> {
        let open: i64 = self.conn.query_row(
            &format!("SELECT count(*) FROM {table} WHERE status = 'foreslagen'"),
            [],
            |r| r.get(0),
        )?;
        if open >= MAX_OPEN_PROPOSALS {
            return Err(invalid(format!(
                "{open} förslag väntar redan på att bekräftas; inget nytt läggs in förrän de är avgjorda"
            )));
        }
        Ok(())
    }

    /// Lägger ett förslag till profiluppgift. Det påverkar inget förrän en
    /// människa bekräftar det med [`PlanStore::confirm_fact`].
    pub fn propose_fact(
        &mut self,
        f: &NewFact<'_>,
        rationale: &str,
        by: &Actor,
        today: NaiveDate,
    ) -> Result<Added> {
        check_fact(f)?;
        let source = required("källan", f.source, MAX_TEXT)?;
        let rationale = required("motiveringen", rationale, MAX_TEXT)?;
        if f.retrieved > today {
            return Err(invalid(format!(
                "uppgiften kan inte vara hämtad {}, som är efter i dag",
                f.retrieved
            )));
        }
        let from = f.valid_from.map(|d| d.to_string()).unwrap_or_default();
        let current: Option<String> = self
            .conn
            .query_row(
                "SELECT varde FROM uppgifter WHERE nyckel = ?1 AND galler_fran = ?2",
                params![f.key, from],
                |r| r.get(0),
            )
            .optional()?;
        if current.as_deref() == Some(f.value) {
            return Err(invalid(format!(
                "{} är redan {} i profilen",
                f.key, f.value
            )));
        }
        let open: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM foreslagna_uppgifter
                 WHERE status = 'foreslagen' AND nyckel = ?1 AND varde = ?2 AND galler_fran = ?3",
                params![f.key, f.value, from],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = open {
            return Ok(Added { id, existed: true });
        }
        let refused: Option<String> = self
            .conn
            .query_row(
                "SELECT beslutad FROM foreslagna_uppgifter
                 WHERE status = 'avvisad' AND nyckel = ?1 AND varde = ?2 AND galler_fran = ?3
                   AND kalla = ?4",
                params![f.key, f.value, from, source],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(day) = refused {
            return Err(invalid(format!(
                "förslaget avvisades {day}; lägg det igen bara med en ny källa"
            )));
        }
        self.check_room("foreslagna_uppgifter")?;
        self.conn.execute(
            "INSERT INTO foreslagna_uppgifter
                 (nyckel, varde, galler_fran, kalla, hamtad, motivering, foreslagen_av, skapad, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'foreslagen')",
            params![
                f.key,
                f.value,
                from,
                source,
                f.retrieved.to_string(),
                rationale,
                by.name,
                today.to_string()
            ],
        )?;
        Ok(Added {
            id: self.conn.last_insert_rowid(),
            existed: false,
        })
    }

    /// Förslagen till profiluppgifter som ingen har tagit ställning till.
    pub fn proposed_facts(&self) -> Result<Vec<ProposedFact>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, nyckel, varde, galler_fran, kalla, hamtad, motivering, foreslagen_av, skapad
             FROM foreslagna_uppgifter WHERE status = 'foreslagen' ORDER BY id",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    [
                        r.get::<_, String>(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                    ],
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter()
            .map(|(id, row)| {
                let [
                    key,
                    value,
                    from,
                    source,
                    retrieved,
                    rationale,
                    proposed_by,
                    proposed,
                ] = row;
                Ok(ProposedFact {
                    id,
                    key,
                    value,
                    valid_from: if from.is_empty() {
                        None
                    } else {
                        Some(date(&from)?)
                    },
                    source,
                    retrieved: date(&retrieved)?,
                    rationale,
                    proposed_by,
                    proposed: date(&proposed)?,
                })
            })
            .collect()
    }

    fn proposed_fact(&self, id: i64) -> Result<ProposedFact> {
        self.proposed_facts()?
            .into_iter()
            .find(|f| f.id == id)
            .ok_or_else(|| {
                invalid(format!(
                    "det finns inget obekräftat förslag {id} i profilen"
                ))
            })
    }

    /// Bekräftar ett förslag, som då blir en uppgift i profilen.
    pub fn confirm_fact(&mut self, id: i64, by: &Actor, today: NaiveDate) -> Result<ProposedFact> {
        require_human(by)?;
        let f = self.proposed_fact(id)?;
        let tx = self.conn.transaction()?;
        put_fact(
            &tx,
            &NewFact {
                key: &f.key,
                value: &f.value,
                valid_from: f.valid_from,
                source: &f.source,
                retrieved: f.retrieved,
            },
            &by.name,
            Some(&f.proposed_by),
        )?;
        tx.execute(
            "UPDATE foreslagna_uppgifter SET status = 'bekraftad', beslut_av = ?2, beslutad = ?3
             WHERE id = ?1",
            params![id, by.name, today.to_string()],
        )?;
        tx.commit()?;
        Ok(f)
    }

    pub fn reject_fact(&mut self, id: i64, by: &Actor, today: NaiveDate) -> Result<ProposedFact> {
        require_human(by)?;
        let f = self.proposed_fact(id)?;
        self.conn.execute(
            "UPDATE foreslagna_uppgifter SET status = 'avvisad', beslut_av = ?2, beslutad = ?3
             WHERE id = ?1",
            params![id, by.name, today.to_string()],
        )?;
        Ok(f)
    }

    /// Lägger in en bevakning. En människas bevakning gäller direkt, en agents
    /// är ett förslag tills någon bekräftar den.
    pub fn add_watch(&mut self, w: &NewWatch<'_>, by: &Actor, today: NaiveDate) -> Result<Added> {
        let human = is_human(by);
        let title = required("rubriken", w.title, MAX_TITLE)?;
        let note = clean("anteckningen", w.note, MAX_TEXT)?;
        let (source, rationale) = if human {
            (
                clean("källan", w.source, MAX_TEXT)?,
                clean("motiveringen", w.rationale, MAX_TEXT)?,
            )
        } else {
            (
                required("källan", w.source, MAX_TEXT)?,
                required("motiveringen", w.rationale, MAX_TEXT)?,
            )
        };
        if w.date < today {
            return Err(invalid(format!("{} har redan passerat", w.date)));
        }
        if today
            .checked_add_months(Months::new(120))
            .is_none_or(|limit| w.date > limit)
        {
            return Err(invalid(format!("{} är mer än tio år bort", w.date)));
        }
        if w.remind_days > 365 {
            return Err(invalid("påminnelsen får komma högst 365 dagar före".into()));
        }
        let same: Vec<(i64, String, String)> = {
            let mut stmt = self.conn.prepare(
                "SELECT id, rubrik, status FROM bevakningar WHERE datum = ?1 ORDER BY id DESC",
            )?;
            stmt.query_map(params![w.date.to_string()], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?
        };
        let same = same
            .into_iter()
            .find(|(_, t, _)| t.to_lowercase() == title.to_lowercase());
        match same {
            Some((id, _, status))
                if status == "bekraftad" || (status == "foreslagen" && !human) =>
            {
                return Ok(Added { id, existed: true });
            }
            Some((id, _, status)) if status == "foreslagen" => {
                return Err(invalid(format!(
                    "agenten har redan föreslagit samma sak; bekräfta bevakning {id} i stället"
                )));
            }
            Some((id, _, status)) if !human => {
                return Err(invalid(format!(
                    "bevakning {id} med samma rubrik och datum är redan {}",
                    if status == "klar" { "klar" } else { "avvisad" }
                )));
            }
            _ => {}
        }
        if !human {
            self.check_room("bevakningar")?;
        }
        let day = today.to_string();
        self.conn.execute(
            "INSERT INTO bevakningar
                 (rubrik, datum, paminn, anteckning, kalla, motivering, lagd_av, skapad,
                  status, beslut_av, beslutad)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                title,
                w.date.to_string(),
                w.remind_days,
                note,
                source,
                rationale,
                by.name,
                day,
                if human { "bekraftad" } else { "foreslagen" },
                human.then_some(&by.name),
                human.then_some(&day),
            ],
        )?;
        Ok(Added {
            id: self.conn.last_insert_rowid(),
            existed: false,
        })
    }

    /// Bevakningarna som inte är klara eller avvisade, närmast först.
    pub fn watches(&self) -> Result<Vec<Watch>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, rubrik, datum, paminn, anteckning, kalla, motivering, lagd_av, skapad, status
             FROM bevakningar WHERE status IN ('foreslagen', 'bekraftad') ORDER BY datum, id",
        )?;
        let rows = stmt
            .query_map([], watch_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter()
            .map(
                |(
                    id,
                    title,
                    day,
                    remind_days,
                    note,
                    source,
                    rationale,
                    added_by,
                    added,
                    status,
                )| {
                    Ok(Watch {
                        id,
                        title,
                        date: date(&day)?,
                        remind_days,
                        note,
                        source,
                        rationale,
                        added_by,
                        added: date(&added)?,
                        confirmed: status == "bekraftad",
                    })
                },
            )
            .collect()
    }

    /// Byter status när den är någon av `from`, och ger rubriken.
    fn decide(
        &mut self,
        id: i64,
        from: &[&str],
        to: &str,
        by: &Actor,
        today: NaiveDate,
    ) -> Result<String> {
        require_human(by)?;
        let tx = self.conn.transaction()?;
        let found: Option<(String, String)> = tx
            .query_row(
                "SELECT rubrik, status FROM bevakningar WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((title, status)) = found else {
            return Err(invalid(format!("bevakning {id} finns inte")));
        };
        if !from.contains(&status.as_str()) {
            let is = match status.as_str() {
                "foreslagen" => "inte bekräftad",
                "bekraftad" => "redan bekräftad",
                "klar" => "klar",
                _ => "avvisad",
            };
            return Err(invalid(format!("bevakning {id} är {is}")));
        }
        tx.execute(
            "UPDATE bevakningar SET status = ?2, beslut_av = ?3, beslutad = ?4 WHERE id = ?1",
            params![id, to, by.name, today.to_string()],
        )?;
        tx.commit()?;
        Ok(title)
    }

    pub fn confirm_watch(&mut self, id: i64, by: &Actor, today: NaiveDate) -> Result<String> {
        self.decide(id, &["foreslagen"], "bekraftad", by, today)
    }

    /// Avvisar ett förslag, eller en bevakning som inte längre är aktuell.
    pub fn reject_watch(&mut self, id: i64, by: &Actor, today: NaiveDate) -> Result<String> {
        self.decide(id, &["foreslagen", "bekraftad"], "avvisad", by, today)
    }

    pub fn finish_watch(&mut self, id: i64, by: &Actor, today: NaiveDate) -> Result<String> {
        self.decide(id, &["foreslagen", "bekraftad"], "klar", by, today)
    }

    /// Visar en klar eller avvisad bevakning igen, som bekräftad.
    pub fn reopen_watch(&mut self, id: i64, by: &Actor, today: NaiveDate) -> Result<String> {
        self.decide(id, &["klar", "avvisad"], "bekraftad", by, today)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{PLAN_DB_NAME, PlanError};

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn today() -> NaiveDate {
        d("2026-12-26")
    }

    fn open(dir: &tempfile::TempDir) -> PlanStore {
        PlanStore::open_or_create(&dir.path().join(PLAN_DB_NAME), today()).unwrap()
    }

    fn fact<'a>(value: &'a str, source: &'a str) -> NewFact<'a> {
        NewFact {
            key: "momsperiod",
            value,
            valid_from: None,
            source,
            retrieved: today(),
        }
    }

    fn watch<'a>(title: &'a str, day: &str) -> NewWatch<'a> {
        NewWatch {
            title,
            date: d(day),
            remind_days: DEFAULT_REMIND_DAYS,
            note: "",
            source: "Beslutet",
            rationale: "Står i beslutet.",
        }
    }

    #[test]
    fn a_proposed_fact_changes_nothing_until_a_human_confirms_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = open(&dir);
        let (agent, human) = (Actor::agent("modell"), Actor::human("granskare"));
        let a = s
            .propose_fact(&fact("helar", "Beslutet"), "Står där.", &agent, today())
            .unwrap();
        assert!(s.profile().unwrap().facts.is_empty());
        // Samma förslag igen ger samma id.
        let again = s
            .propose_fact(&fact("helar", "Annat"), "Står där.", &agent, today())
            .unwrap();
        assert_eq!(
            again,
            Added {
                id: a.id,
                existed: true
            }
        );

        s.confirm_fact(a.id, &human, today()).unwrap();
        let p = s.profile().unwrap();
        assert!(p.is("momsperiod", "helar", today()));
        assert_eq!(p.facts[0].added_by, "granskare");
        assert_eq!(p.facts[0].proposed_by.as_deref(), Some("modell"));
        assert!(s.proposed_facts().unwrap().is_empty());
        assert!(s.confirm_fact(a.id, &human, today()).is_err());
        assert!(
            s.propose_fact(&fact("helar", "Beslutet"), "Igen.", &agent, today())
                .is_err()
        );

        // Ett avvisat förslag läggs inte igen med samma källa, men med en ny.
        let b = s
            .propose_fact(&fact("kvartal", "Mejl"), "Står där.", &agent, today())
            .unwrap();
        s.reject_fact(b.id, &human, today()).unwrap();
        assert!(s.profile().unwrap().is("momsperiod", "helar", today()));
        assert!(
            s.propose_fact(&fact("kvartal", "Mejl"), "Igen.", &agent, today())
                .is_err()
        );
        s.propose_fact(&fact("kvartal", "Nytt beslut"), "Nytt.", &agent, today())
            .unwrap();
    }

    #[test]
    fn an_agent_can_propose_but_never_decide() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = open(&dir);
        let human = Actor::human("granskare");
        for other in [Actor::agent("modell"), Actor::system("jobb")] {
            let f = s
                .propose_fact(&fact("helar", "Beslutet"), "Står där.", &other, today())
                .unwrap();
            let w = s
                .add_watch(&watch("Följ upp", "2027-02-01"), &other, today())
                .unwrap();
            assert!(!s.watches().unwrap()[0].confirmed);
            assert!(s.confirm_fact(f.id, &other, today()).is_err());
            assert!(s.reject_fact(f.id, &other, today()).is_err());
            assert!(s.confirm_watch(w.id, &other, today()).is_err());
            assert!(s.reject_watch(w.id, &other, today()).is_err());
            assert!(s.finish_watch(w.id, &other, today()).is_err());
            assert!(s.reopen_watch(w.id, &other, today()).is_err());
            assert!(s.set_fact(&fact("helar", "Beslutet"), &other).is_err());
            assert!(s.mark_done("ink2-2026", today(), &other).is_err());
            assert!(s.reopen("ink2-2026", &other).is_err());
        }
        assert!(s.profile().unwrap().facts.is_empty());
        assert!(s.done().unwrap().is_empty());
        s.confirm_watch(1, &human, today()).unwrap();
        assert!(s.watches().unwrap()[0].confirmed);
        // En agent kan inte heller ta tillbaka det som är beslutat.
        assert!(s.reject_watch(1, &Actor::agent("modell"), today()).is_err());
    }

    #[test]
    fn watches_are_added_finished_and_shown_again() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = open(&dir);
        let (agent, human) = (Actor::agent("modell"), Actor::human("granskare"));
        let mut own = watch("Säg upp avtalet", "2027-03-01");
        (own.source, own.rationale) = ("", "");
        let a = s.add_watch(&own, &human, today()).unwrap();
        assert!(s.watches().unwrap()[0].confirmed);
        assert!(s.add_watch(&own, &human, today()).unwrap().existed);
        // Agenten måste ange källa.
        assert!(s.add_watch(&own, &agent, today()).is_err());
        s.finish_watch(a.id, &human, today()).unwrap();
        assert!(s.watches().unwrap().is_empty());
        // Agenten kan inte väcka det som är klart, men det kan människan.
        let e = s
            .add_watch(&watch("säg upp AVTALET", "2027-03-01"), &agent, today())
            .unwrap_err();
        assert!(e.to_string().contains("redan klar"), "{e}");
        s.reopen_watch(a.id, &human, today()).unwrap();
        assert_eq!(s.watches().unwrap().len(), 1);
        assert!(s.finish_watch(99, &human, today()).is_err());
    }

    #[test]
    fn titles_dates_and_the_number_of_proposals_are_limited() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = open(&dir);
        let agent = Actor::agent("modell");
        let long = "x".repeat(MAX_TITLE + 1);
        for (title, day) in [
            ("", "2027-01-01"),
            (" \n\t", "2027-01-01"),
            (long.as_str(), "2027-01-01"),
            ("För sent", "2026-12-25"),
            ("För långt bort", "2036-12-27"),
        ] {
            assert!(
                s.add_watch(&watch(title, day), &agent, today()).is_err(),
                "{title} {day}"
            );
        }
        let mut w = watch("Påminn", "2027-01-01");
        w.remind_days = 366;
        assert!(s.add_watch(&w, &agent, today()).is_err());

        s.add_watch(
            &watch("Rad ett\nrad\u{1b}[31m två\u{202e}", "2027-01-01"),
            &agent,
            today(),
        )
        .unwrap();
        assert_eq!(s.watches().unwrap()[0].title, "Rad ett rad [31m två");

        for i in 1..MAX_OPEN_PROPOSALS {
            s.add_watch(&watch(&format!("Nr {i}"), "2027-01-02"), &agent, today())
                .unwrap();
        }
        let e = s
            .add_watch(&watch("En till", "2027-01-02"), &agent, today())
            .unwrap_err();
        assert!(matches!(e, PlanError::Invalid(_)));
        // Människan kan fortfarande lägga in egna.
        s.add_watch(
            &watch("Egen", "2027-01-02"),
            &Actor::human("granskare"),
            today(),
        )
        .unwrap();
    }

    #[test]
    fn a_long_reminder_shows_the_watch_early() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = open(&dir);
        let mut w = watch("Hyresavtalet", "2027-09-01");
        w.remind_days = 250;
        s.add_watch(&w, &Actor::human("granskare"), today())
            .unwrap();
        let w = s.watches().unwrap().remove(0);
        assert!(w.shown(today(), d("2027-04-25")));
        assert!(!w.shown(d("2026-12-24"), d("2027-04-23")));
        assert!(w.shown(d("2026-12-24"), d("2027-09-01")));
        assert!(w.shown(d("2028-01-01"), d("2028-02-01")), "försenad");
    }
}
