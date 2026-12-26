//! Listan som ett kalenderflöde (iCalendar, RFC 5545) att prenumerera på.
//!
//! Kalendertjänsten läser också flödet. Därför innehåller det bara rubriker,
//! datum och lagrum: inga belopp, motparter, anteckningar eller källor, och
//! inte vems bokföring det är. Agentens förslag kommer med först när en
//! människa har bekräftat dem.
//!
//! En påminnelse är en egen händelse på dagen den gäller, eftersom flera
//! kalendrar bortser från alarm i ett flöde. Alarm klockan nio läggs till för
//! dem som inte gör det.

use chrono::{DateTime, Days, NaiveDate, Utc};

use crate::{Agenda, Deadline, Watch, is_working_day, weekday};

/// Så många dagar före som det årliga påminner, och det som kommer oftare.
const YEARLY: &[u32] = &[30, 7];
const OFTEN: &[u32] = &[7];

/// En heldag i kalendern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarEvent {
    /// Samma id varje gång, så att en ändrad händelse ersätter den gamla.
    pub uid: String,
    pub date: NaiveDate,
    pub title: String,
    pub description: String,
}

/// Händelserna från och med i dag, i datumordning. Det som är försenat ligger
/// på i dag tills det är gjort.
pub fn calendar_events(agenda: &Agenda, watches: &[Watch], today: NaiveDate) -> Vec<CalendarEvent> {
    let mut out = Vec::new();
    for d in &agenda.items {
        deadline(d, today, &mut out);
    }
    for w in watches.iter().filter(|w| w.confirmed) {
        let id = format!("bevakning-{}", w.id);
        if w.date < today {
            push(
                &mut out,
                &id,
                "dag",
                today,
                format!("Försenat: {}", w.title),
                "",
            );
            continue;
        }
        push(&mut out, &id, "dag", w.date, w.title.clone(), "");
        remind(&mut out, &id, w.date, &[w.remind_days], &w.title, "", today);
    }
    out.sort_by(|a, b| (a.date, &a.uid).cmp(&(b.date, &b.uid)));
    out
}

fn push(
    out: &mut Vec<CalendarEvent>,
    id: &str,
    slot: &str,
    date: NaiveDate,
    title: String,
    description: &str,
) {
    out.push(CalendarEvent {
        uid: format!("{id}-{slot}@bokis"),
        date,
        title,
        description: description.to_string(),
    });
}

fn remind(
    out: &mut Vec<CalendarEvent>,
    id: &str,
    due: NaiveDate,
    before: &[u32],
    title: &str,
    description: &str,
    today: NaiveDate,
) {
    for &n in before.iter().filter(|n| **n > 0) {
        let Some(day) = due
            .checked_sub_days(Days::new(n.into()))
            .filter(|d| *d >= today)
        else {
            continue;
        };
        let when = if n == 1 {
            "I morgon".to_string()
        } else {
            format!("Om {n} dagar")
        };
        push(
            out,
            id,
            &format!("{n}d"),
            day,
            format!("{when}: {title} ({due})"),
            description,
        );
    }
}

fn deadline(d: &Deadline, today: NaiveDate, out: &mut Vec<CalendarEvent>) {
    let mut text = d.law.to_string();
    if d.last_day != d.statutory {
        text.push_str(&format!(
            "\nFår göras {} {} enligt helgregeln (lagen 1930:173, 2 §).",
            weekday(d.last_day),
            d.last_day
        ));
    } else if !is_working_day(d.statutory) {
        text.push_str("\nDagen är ingen vardag. Räkna inte med att nästa vardag räcker.");
    }
    if !d.verified() {
        text.push_str("\nReglerna är inte kontrollerade för det året.");
    }
    if d.last_day < today {
        let title = format!("Försenat: {}", d.title);
        push(out, &d.id, "dag", today, title, &text);
        return;
    }
    // Har dagen i lagen passerat återstår vardagen efter helgen.
    let due = if d.statutory < today {
        d.last_day
    } else {
        d.statutory
    };
    push(
        out,
        &d.id,
        "dag",
        due,
        format!("Sista dag: {}", d.title),
        &text,
    );
    let yearly = (d.period.1 - d.period.0).num_days() > 100;
    let before = if yearly { YEARLY } else { OFTEN };
    remind(out, &d.id, due, before, &d.title, &text, today);
}

/// Text i ett iCalendar-värde (RFC 5545, 3.3.11), utan andra styrtecken.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' | ';' | ',' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// Lägger till en rad, delad så att ingen del är längre än 75 byte (3.1).
fn line(out: &mut String, text: &str) {
    let mut used = 0;
    for c in text.chars() {
        if used + c.len_utf8() > 75 {
            out.push_str("\r\n ");
            used = 1;
        }
        out.push(c);
        used += c.len_utf8();
    }
    out.push_str("\r\n");
}

/// Hela flödet. `stamp` är när det räknades fram.
pub fn render_calendar(events: &[CalendarEvent], stamp: DateTime<Utc>) -> String {
    let mut out = String::new();
    for l in [
        "BEGIN:VCALENDAR",
        "VERSION:2.0",
        "PRODID:-//Bokis//Planering//SV",
        "CALSCALE:GREGORIAN",
        "METHOD:PUBLISH",
        "NAME:Bokis",
        "X-WR-CALNAME:Bokis",
        "REFRESH-INTERVAL;VALUE=DURATION:PT12H",
        "X-PUBLISHED-TTL:PT12H",
    ] {
        line(&mut out, l);
    }
    for e in events {
        let end = e.date.succ_opt().unwrap_or(e.date);
        let title = escape(&e.title);
        line(&mut out, "BEGIN:VEVENT");
        line(&mut out, &format!("UID:{}", e.uid));
        line(
            &mut out,
            &format!("DTSTAMP:{}", stamp.format("%Y%m%dT%H%M%SZ")),
        );
        line(
            &mut out,
            &format!("DTSTART;VALUE=DATE:{}", e.date.format("%Y%m%d")),
        );
        line(
            &mut out,
            &format!("DTEND;VALUE=DATE:{}", end.format("%Y%m%d")),
        );
        line(&mut out, &format!("SUMMARY:{title}"));
        if !e.description.is_empty() {
            line(&mut out, &format!("DESCRIPTION:{}", escape(&e.description)));
        }
        line(&mut out, "TRANSP:TRANSPARENT");
        line(&mut out, "BEGIN:VALARM");
        line(&mut out, "ACTION:DISPLAY");
        line(&mut out, &format!("DESCRIPTION:{title}"));
        line(&mut out, "TRIGGER:PT9H");
        line(&mut out, "END:VALARM");
        line(&mut out, "END:VEVENT");
    }
    line(&mut out, "END:VCALENDAR");
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::Kind;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn vat(period: (&str, &str), statutory: &str, last_day: &str) -> Deadline {
        Deadline {
            id: "moms-x".into(),
            kind: Kind::Vat,
            title: "Momsdeklaration".into(),
            period: (d(period.0), d(period.1)),
            statutory: d(statutory),
            last_day: d(last_day),
            reasons: vec!["Bolaget har handlat med andra EU-länder.".into()],
            law: "SFL 26 kap. 33 §",
            url: "https://example.org",
        }
    }

    fn watch(id: i64, day: &str, confirmed: bool) -> Watch {
        Watch {
            id,
            title: format!("Bevakning {id}"),
            date: d(day),
            remind_days: 14,
            note: "hemlig anteckning".into(),
            source: "hemlig källa".into(),
            rationale: "hemlig motivering".into(),
            added_by: "någon".into(),
            added: d("2026-12-01"),
            confirmed,
        }
    }

    fn list(items: Vec<Deadline>, watches: &[Watch], today: &str) -> Vec<(String, String)> {
        let agenda = Agenda {
            items,
            missing: vec![],
        };
        calendar_events(&agenda, watches, d(today))
            .into_iter()
            .map(|e| (e.date.to_string(), e.title))
            .collect()
    }

    fn row(day: &str, title: &str) -> (String, String) {
        (day.into(), title.into())
    }

    #[test]
    fn the_yearly_reminds_twice_and_the_monthly_once() {
        let year = vat(("2026-01-01", "2026-12-31"), "2027-02-26", "2027-02-26");
        assert_eq!(
            list(vec![year.clone()], &[], "2026-12-26"),
            [
                row("2027-01-27", "Om 30 dagar: Momsdeklaration (2027-02-26)"),
                row("2027-02-19", "Om 7 dagar: Momsdeklaration (2027-02-26)"),
                row("2027-02-26", "Sista dag: Momsdeklaration"),
            ]
        );
        // Påminnelser som har passerat försvinner, och det försenade ligger på i dag.
        assert_eq!(
            list(vec![year.clone()], &[], "2027-02-20"),
            [row("2027-02-26", "Sista dag: Momsdeklaration")]
        );
        assert_eq!(
            list(vec![year], &[], "2027-03-03"),
            [row("2027-03-03", "Försenat: Momsdeklaration")]
        );
        let month = vat(("2027-01-01", "2027-01-31"), "2027-02-26", "2027-02-26");
        assert_eq!(list(vec![month], &[], "2026-12-26").len(), 2);
    }

    #[test]
    fn a_weekend_keeps_the_day_in_the_law_until_it_has_passed() {
        let v = vat(("2026-01-01", "2026-12-31"), "2027-08-01", "2027-08-02");
        let agenda = Agenda {
            items: vec![v.clone()],
            missing: vec![],
        };
        let e = calendar_events(&agenda, &[], d("2027-07-30"));
        assert_eq!(e[0].date, d("2027-08-01"));
        assert!(e[0].description.contains("måndag 2027-08-02"));
        assert_eq!(
            list(vec![v], &[], "2027-08-02"),
            [row("2027-08-02", "Sista dag: Momsdeklaration")]
        );
    }

    #[test]
    fn only_confirmed_watches_are_shown_and_nothing_internal() {
        let watches = [
            watch(1, "2027-02-01", true),
            watch(2, "2027-02-01", false),
            watch(3, "2026-12-01", true),
        ];
        assert_eq!(
            list(vec![], &watches, "2026-12-26"),
            [
                row("2026-12-26", "Försenat: Bevakning 3"),
                row("2027-01-18", "Om 14 dagar: Bevakning 1 (2027-02-01)"),
                row("2027-02-01", "Bevakning 1"),
            ]
        );
        let agenda = Agenda {
            items: vec![vat(
                ("2026-01-01", "2026-12-31"),
                "2027-02-26",
                "2027-02-26",
            )],
            missing: vec!["momsperiod saknas".into()],
        };
        let text = render_calendar(
            &calendar_events(&agenda, &watches, d("2026-12-26")),
            DateTime::UNIX_EPOCH,
        );
        for hidden in ["hemlig", "någon", "EU-länder", "saknas", "Bevakning 2"] {
            assert!(!text.contains(hidden), "{hidden}");
        }
    }

    #[test]
    fn the_text_follows_the_format() {
        let mut w = watch(1, "2027-02-01", true);
        w.title = format!("Möte; a,b \\ c {}", "åäö".repeat(30));
        w.remind_days = 0;
        let agenda = Agenda::default();
        let events = calendar_events(&agenda, &[w], d("2026-12-26"));
        assert_eq!(events.len(), 1);
        let text = render_calendar(&events, DateTime::UNIX_EPOCH);
        assert!(text.split_inclusive("\r\n").all(|l| l.ends_with("\r\n")));
        assert!(text.lines().all(|l| l.len() <= 75), "{text}");
        assert!(!text.replace("\r\n", "").contains(['\r', '\n']));
        let whole = text.replace("\r\n ", "");
        assert!(
            whole.contains("SUMMARY:Möte\\; a\\,b \\\\ c åäö"),
            "{whole}"
        );
        assert!(whole.contains("DTSTART;VALUE=DATE:20270201\r\nDTEND;VALUE=DATE:20270202\r\n"));
        assert!(whole.contains("DTSTAMP:19700101T000000Z"));
        assert_eq!(escape("a\nb\rc"), "a\\nb c");
    }

    #[test]
    fn the_ids_are_stable_and_unique() {
        let agenda = Agenda {
            items: vec![vat(
                ("2026-01-01", "2026-12-31"),
                "2027-02-26",
                "2027-02-26",
            )],
            missing: vec![],
        };
        let ids = |today: &str| -> Vec<String> {
            calendar_events(&agenda, &[watch(1, "2027-02-26", true)], d(today))
                .into_iter()
                .map(|e| e.uid)
                .collect()
        };
        let first = ids("2026-12-26");
        assert_eq!(first, ids("2027-01-01"));
        let mut unique = first.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), first.len());
        // Det försenade ersätter händelsen på sista dagen.
        assert!(ids("2027-03-05").iter().all(|i| first.contains(i)));
    }
}
