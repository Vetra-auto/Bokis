//! Företagsprofilen och det som ska göras, med sista dag och lagrum.
//!
//! - [`PlanStore`] är `planering.db` bredvid bokföringen: profilens uppgifter
//!   och vad som är markerat klart. Innehållet är inte räkenskapsinformation
//!   och går att ändra.
//! - [`agenda`] räknar fram datumen ur profilen och bokföringen. De sparas
//!   aldrig, så ett nytt köp eller en ändrad uppgift slår igenom direkt.
//! - [`BookFacts`] är det regelverket behöver veta om bokföringen. Lagret
//!   implementerar den, och bokföringen läses bara.
//!
//! Vid tvekan gäller det tidigare datumet. Det som inte går att räkna ut
//! nämns i [`Agenda::missing`] i stället för att gissas.

mod agenda;
mod books;
mod calendar;
mod profile;
mod store;

pub use agenda::{Agenda, Deadline, Kind, VERIFIED_THROUGH, agenda};
pub use books::BookFacts;
pub use calendar::{is_working_day, next_working_day, weekday};
pub use profile::{Fact, KEYS, KeyDef, Profile, key_def};
pub use store::{NewFact, PLAN_DB_NAME, PlanStore, beside};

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
