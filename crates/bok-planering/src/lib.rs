//! Företagsprofilen och det som ska göras, med sista dag och lagrum.
//!
//! - [`PlanStore`] är `planering.db` bredvid bokföringen: profilens uppgifter,
//!   egna bevakningar och vad som är markerat klart. Agenten kan föreslå, och en
//!   människa bekräftar. Innehållet är inte räkenskapsinformation
//!   och går att ändra.
//! - [`agenda`] räknar fram datumen ur profilen och bokföringen. De sparas
//!   aldrig, så ett nytt köp eller en ändrad uppgift slår igenom direkt.
//! - [`calendar_events`] gör samma lista till ett kalenderflöde.
//! - [`BookFacts`] är det regelverket behöver veta om bokföringen. Lagret
//!   implementerar den, och bokföringen läses bara.
//!
//! Vid tvekan gäller det tidigare datumet. Det som inte går att räkna ut
//! nämns i [`Agenda::missing`] i stället för att gissas.

mod agenda;
mod books;
mod calendar;
mod calendar_feed;
mod profile;
mod store;
mod watch;

pub use agenda::{Agenda, Deadline, Kind, VERIFIED_THROUGH, agenda};
pub use books::BookFacts;
pub use calendar::{is_working_day, next_working_day, weekday};
pub use calendar_feed::{CalendarEvent, calendar_events, render_calendar};
pub use profile::{Fact, KEYS, KeyDef, Profile, key_def};
pub use store::{NewFact, PLAN_DB_NAME, PlanStore, beside};
pub use watch::{Added, DEFAULT_REMIND_DAYS, MAX_OPEN_PROPOSALS, NewWatch, ProposedFact, Watch};

/// Fel i planeringen.
#[derive(Debug, thiserror::Error)]
pub enum PlanError {
    #[error("planeringen: {0}")]
    Database(#[from] rusqlite::Error),
    #[error(transparent)]
    Books(#[from] bok_store::StoreError),
    #[error("{0}")]
    Invalid(String),
    #[error("planeringen har version {found}, men det här programmet känner till {known}")]
    Newer { found: i64, known: i64 },
}

pub type Result<T> = std::result::Result<T, PlanError>;

/// Det som är på gång till och med `until`, och alla bevakningar som inte är
/// klara. `plan` är sökvägen till `planering.db`, som inte behöver finnas och
/// inte skapas här.
pub fn upcoming(
    plan: &std::path::Path,
    books: &dyn BookFacts,
    today: chrono::NaiveDate,
    until: chrono::NaiveDate,
) -> Result<(Agenda, Vec<Watch>)> {
    let (profile, done, since, watches) = match PlanStore::open(plan)? {
        Some(p) => (p.profile()?, p.done()?, p.created()?, p.watches()?),
        None => (Profile::default(), Default::default(), today, Vec::new()),
    };
    Ok((
        agenda(&profile, books, &done, since, today, until)?,
        watches,
    ))
}
