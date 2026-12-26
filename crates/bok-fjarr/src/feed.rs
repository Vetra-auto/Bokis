//! Kalenderflödet: en personlig länk som telefonens kalender prenumererar på.
//!
//! - `/kal/<hemlighet>` är sidan som visar hur man lägger till kalendern.
//! - `/kal/<hemlighet>.ics` är flödet som kalendern hämtar. Det räknas fram
//!   varje gång, ur profilen, bevakningarna och bokföringen.
//!
//! Länken kan bara läsa, och bara det [`bok_planering::calendar_events`] tar
//! med. Den ligger i en egen lista i tillståndet, så att den aldrig kan
//! användas för att skicka underlag.

use bok_planering::{beside, calendar_events, render_calendar, Agenda, Watch};
use chrono::{DateTime, Days, NaiveDate};

use crate::http::{Request, Response};
use crate::{pages, App};

/// Så långt fram som flödet räknas.
const DAYS: u64 = 400;

impl App {
    pub(crate) fn calendar(&mut self, req: &Request) -> Response {
        let head = req.method == "HEAD";
        if !head && req.method != "GET" {
            return Response::empty(405).with("Allow", "GET, HEAD");
        }
        let name = req.path().trim_start_matches("/kal/");
        let (secret, feed) = match name.strip_suffix(".ics") {
            Some(s) => (s, true),
            None => (name, false),
        };
        let known = match self.state.read() {
            Ok(s) => s.calendar(secret).is_some(),
            Err(e) => return pages::message(500, "Fel", &e.to_string()),
        };
        if !known {
            return pages::calendar_gone();
        }
        // Ett fel ger 500 och inte en tom kalender, så att telefonen behåller
        // det den redan har.
        let (agenda, watches, today) = match self.agenda() {
            Ok(a) => a,
            Err(e) => return pages::message(500, "Fel", &e),
        };
        if !feed {
            return pages::calendar(&self.config, secret, &agenda.missing);
        }
        let now = self.now();
        if !head {
            let _ = self.state.update(now, |s| {
                if let Some(l) = s.calendar_mut(secret) {
                    l.last_used = Some(now);
                }
            });
        }
        let stamp = DateTime::from_timestamp(now, 0).unwrap_or_default();
        let text = render_calendar(&calendar_events(&agenda, &watches, today), stamp);
        Response::new(
            200,
            "text/calendar; charset=utf-8",
            if head { String::new() } else { text },
        )
        .with("Content-Disposition", "inline; filename=\"bokis.ics\"")
    }

    fn agenda(&self) -> Result<(Agenda, Vec<Watch>, NaiveDate), String> {
        let today = self.store.today();
        let until = today
            .checked_add_days(Days::new(DAYS))
            .ok_or("datumet är för långt fram")?;
        let (agenda, watches) =
            bok_planering::upcoming(&beside(&self.config.db), &self.store, today, until)
                .map_err(|e| e.to_string())?;
        Ok((agenda, watches, today))
    }
}
