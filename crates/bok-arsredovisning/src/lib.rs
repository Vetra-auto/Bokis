//! Årsredovisningen för ett mindre aktiebolag enligt K2 (BFNAR 2016:10).
//!
//! En årsredovisning består av balansräkning, resultaträkning, noter och
//! förvaltningsberättelse (årsredovisningslagen 2 kap. 1 §). Siffrorna kommer
//! ur bokföringen: resultat- och balansräkningens poster ur saldobalansen via
//! Skatteverkets räkenskapsschema INK2R (samma kontokoppling som
//! deklarationen), eget kapital per post ur kontona och anläggningsnoten ur
//! inventarieregistret. Det som inte står i bokföringen, som verksamhets-
//! beskrivningen, medelantalet anställda och vem som skriver under, är
//! styrelsens egna texter ([`text::ReportText`]).
//!
//! Utdata är en fristående HTML-sida som går att skriva ut till PDF
//! ([`html::page`]), samma innehåll för insynen ([`html::body`]), och samma
//! innehåll som XHTML med inline-XBRL för Bolagsverket ([`ixbrl`]), med
//! fastställelseintyget som eget dokument. [`ixbrl_check`] prövar filen mot
//! taxonomins elementlista utan nät.
//! Kontrollerna säger om balansräkningen balanserar, om årets resultat är
//! detsamma i resultat- och balansräkningen och om eget kapital går ihop.
//!
//! - [`amounts`] – hela kronor utan att summorna slutar stämma.
//! - [`layout`] – K2:s uppställningsformer och INK2R-fälten i varje post.
//! - [`equity`] – eget kapital per post ur BAS-kontona.
//! - [`figures`] – ett räkenskapsårs siffror.
//! - [`notes`] – noterna i K2:s ordning.
//! - [`text`] – styrelsens texter som indata.
//! - [`report`] – hela årsredovisningen med kontroller.
//! - [`html`] – sidan, och renderaren som också taggar iXBRL.
//! - [`concepts`] – taxonomins begrepp för varje post.
//! - [`taxonomy`] – elementlistan ur taxonomin.
//! - [`ixbrl`] – XHTML-dokumenten med kontexter och enheter.
//! - [`ixbrl_check`] – kontrollen utan nät.

pub mod amounts;
pub mod asset_posts;
pub mod concepts;
pub mod equity;
pub mod equity_changes;
pub mod figures;
pub mod html;
pub mod ixbrl;
pub mod ixbrl_check;
pub mod layout;
pub mod notes;
pub mod report;
pub mod taxonomy;
pub mod text;

#[cfg(test)]
mod testdata;

pub use equity::EquityMap;
pub use equity_changes::{ChangeKind, EquityEntry};
pub use figures::YearFigures;
pub use report::{AnnualReport, Check, ReportInput};
pub use text::ReportText;

use thiserror::Error;

/// Fel som stoppar årsredovisningen.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ReportError {
    /// Bokföringen eller kopplingen går inte att föra till uppställningen.
    #[error("årsredovisningen: {0}")]
    Data(String),
    /// Texterna är ofullständiga eller går inte att läsa.
    #[error("årsredovisningens texter: {0}")]
    Text(String),
}
