//! Behandlingshistoriken: en översikt i `historik.html` och en sida per
//! kalenderår, `historik-<år>.html`, med en sida per kategori
//! (`historik-<år>-<kategori>.html`) och en utskriftsversion med alla
//! detaljer öppna (`historik-<år>-utskrift.html`). Året är händelsens år i
//! lokal tid.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use bok_store::EventRow;

use crate::html::{esc, time, Frame, Tab};
use crate::pages::{action_label, capital, count, pretty_json, short_hash, who};
use crate::{Insyn, Result};

/// Kategorierna: adress, rubrik och händelsernas prefix.
pub(crate) const CATEGORIES: [(&str, &str, &[&str]); 9] = [
    (
        "verifikationer",
        "Förslag och verifikationer",
        &["forslag.", "verifikation."],
    ),
    (
        "perioder",
        "Räkenskapsår och perioder",
        &["rakenskapsar.", "period."],
    ),
    (
        "bank",
        "Bank och avstämning",
        &["bankrader.", "bankrad.", "matchning.", "konto.avstamt"],
    ),
    (
        "underlag",
        "Underlag och ärenden",
        &["underlag.", "arende."],
    ),
    (
        "grunddata",
        "Kontoplan, motparter, regler och arkivplan",
        &["kontoplan.", "motpart.", "regel.", "arkivplan."],
    ),
    (
        "bokslut",
        "Inventarier och årsredovisning",
        &["inventarie.", "arsredovisning."],
    ),
    (
        "sakerhet",
        "Nycklar, säkerhet och klocka",
        &["databas.", "nyckel.", "sakerhetsniva.", "klocka."],
    ),
    (
        "atkomst",
        "Åtkomst för agent och insyn",
        &["fjarr.", "insyn."],
    ),
    (
        "kopior",
        "Kopior, export och tidsstämplar",
        &["export.", "kopia.", "tidsstampel."],
    ),
];

const OTHER: (&str, &str) = ("ovrigt", "Övrigt");

/// Händelsens kategori: adress och rubrik.
pub(crate) fn category(action: &str) -> (&'static str, &'static str) {
    CATEGORIES
        .iter()
        .find(|(_, _, prefixes)| {
            prefixes
                .iter()
                .any(|p| action.starts_with(p) || action == p.trim_end_matches('.'))
        })
        .map(|(slug, title, _)| (*slug, *title))
        .unwrap_or(OTHER)
}

fn all_categories() -> impl Iterator<Item = (&'static str, &'static str)> {
    CATEGORIES
        .iter()
        .map(|(s, t, _)| (*s, *t))
        .chain(std::iter::once(OTHER))
}

/// Händelsens år i lokal tid.
pub(crate) fn year_of(e: &EventRow) -> String {
    bok_store::display_timestamp(&e.time)
        .chars()
        .take(4)
        .collect()
}

/// Adressen till en händelse i historiken, från sajtens rot.
pub(crate) fn event_href(e: &EventRow) -> String {
    format!("historik-{}.html#h{}", year_of(e), e.seq)
}

/// Åren som har händelser, och antalet per kategori.
fn by_year(events: &[EventRow]) -> BTreeMap<String, BTreeMap<&'static str, usize>> {
    let mut out: BTreeMap<String, BTreeMap<&'static str, usize>> = BTreeMap::new();
    for e in events {
        *out.entry(year_of(e))
            .or_default()
            .entry(category(&e.action).0)
            .or_default() += 1;
    }
    out
}

/// Sidorna i historiken utöver översikten, för en export.
pub(crate) fn paths(i: &Insyn) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for (year, cats) in by_year(i.events()?) {
        out.push(format!("historik-{year}.html"));
        out.push(format!("historik-{year}-utskrift.html"));
        for slug in cats.keys() {
            out.push(format!("historik-{year}-{slug}.html"));
        }
    }
    Ok(out)
}

const INTRO: &str =
    "<p>Händelserna bildar en hashkedja. Varje händelses hash räknas över händelsen \
     och hashen före den, så om en händelse ändras eller tas bort går kedjan inte längre ihop, och \
     kontrollen på översikten säger ifrån. Signerade händelser är beslut som gjorts med en \
     registrerad nyckel.</p>\n";

pub(crate) fn index(i: &Insyn) -> Result<String> {
    let events = i.events()?;
    let years = by_year(events);
    let mut b = String::new();
    b.push_str("<h1>Behandlingshistorik</h1>\n");
    writeln!(
        b,
        "<p class=\"ingress\">Varje ändring i bokföringen som en händelse: vem, i vilken roll, vad och \
         när, med gamla och nya värden. {} i ordning, en sida per år och kategori.</p>",
        capital(&count(events.len(), "händelse", "händelser"))
    )?;
    b.push_str(INTRO);
    if events.is_empty() {
        return Ok(i.page(&Frame::root("Behandlingshistorik", Tab::History), &b));
    }
    b.push_str(
        "<div class=\"rull\"><table class=\"bok\">\n<thead><tr><th scope=\"col\">Kategori</th>",
    );
    for year in years.keys() {
        write!(
            b,
            "<th scope=\"col\" class=\"num\"><a href=\"historik-{year}.html\">{year}</a></th>"
        )?;
    }
    b.push_str("</tr></thead>\n<tbody>\n");
    for (slug, title) in all_categories() {
        if !years.values().any(|c| c.contains_key(slug)) {
            continue;
        }
        write!(b, "<tr><td>{title}</td>")?;
        for (year, cats) in &years {
            match cats.get(slug) {
                Some(n) => write!(
                    b,
                    "<td class=\"num\"><a href=\"historik-{year}-{slug}.html\">{n}</a></td>"
                )?,
                None => b.push_str("<td></td>"),
            }
        }
        b.push_str("</tr>\n");
    }
    b.push_str("<tr class=\"summa\"><td>Alla</td>");
    for (year, cats) in &years {
        write!(
            b,
            "<td class=\"num\"><a href=\"historik-{year}.html\">{}</a></td>",
            cats.values().sum::<usize>()
        )?;
    }
    b.push_str("</tr>\n</tbody></table></div>\n<p class=\"utskrift-dold\">Att skriva ut:");
    for year in years.keys() {
        write!(
            b,
            " <a href=\"historik-{year}-utskrift.html\">{year} med alla detaljer</a>"
        )?;
    }
    b.push_str("</p>\n");
    Ok(i.page(&Frame::root("Behandlingshistorik", Tab::History), &b))
}

/// Ett år, eventuellt bara en kategori, eller utskriften med alla detaljer
/// öppna. `None` om året eller kategorin inte finns.
pub(crate) fn year_page(i: &Insyn, rest: &str) -> Result<Option<String>> {
    let (year, view) = match rest.split_once('-') {
        Some((y, v)) => (y, Some(v)),
        None => (rest, None),
    };
    if year.len() != 4 || !year.chars().all(|c| c.is_ascii_digit()) {
        return Ok(None);
    }
    let (print, only) = match view {
        None => (false, None),
        Some("utskrift") => (true, None),
        Some(slug) => match all_categories().find(|(s, _)| *s == slug) {
            Some(c) => (false, Some(c)),
            None => return Ok(None),
        },
    };
    let events: Vec<&EventRow> = i
        .events()?
        .iter()
        .filter(|e| year_of(e) == year)
        .filter(|e| only.is_none_or(|(slug, _)| category(&e.action).0 == slug))
        .collect();
    if events.is_empty() {
        return Ok(None);
    }
    let periods = i.all_periods()?;
    let counts = by_year(i.events()?);
    let title = match only {
        Some((_, t)) => format!("Behandlingshistorik {year}: {t}"),
        None => format!("Behandlingshistorik {year}"),
    };
    let mut b = String::new();
    writeln!(b, "<h1>{}</h1>", esc(&title))?;
    writeln!(
        b,
        "<p class=\"ingress\">{} {year}, i den ordning de skrevs. {}</p>",
        capital(&count(events.len(), "händelse", "händelser")),
        if print {
            "Utskriftsversion: alla gamla och nya värden visas."
        } else {
            "Detaljerna visar gamla och nya värden, programversion och hela hashen."
        }
    )?;
    if !print {
        b.push_str(
            "<nav class=\"utskrift-dold\" aria-label=\"Kategorier\"><ul class=\"konton\">\n",
        );
        let current = only.map(|(s, _)| s);
        write!(
            b,
            "<li><a href=\"historik-{year}.html\"{}>Alla</a></li>",
            if current.is_none() {
                " aria-current=\"page\""
            } else {
                ""
            }
        )?;
        if let Some(cats) = counts.get(year) {
            for (slug, t) in all_categories() {
                if let Some(n) = cats.get(slug) {
                    write!(
                        b,
                        "<li><a href=\"historik-{year}-{slug}.html\"{}>{t} ({n})</a></li>",
                        if current == Some(slug) {
                            " aria-current=\"page\""
                        } else {
                            ""
                        }
                    )?;
                }
            }
        }
        writeln!(
            b,
            "<li><a href=\"historik-{year}-utskrift.html\">Utskrift</a></li></ul></nav>"
        )?;
    }
    b.push_str(INTRO);
    b.push_str(
        "<div class=\"rull\"><table class=\"bok historik\">\n<thead><tr><th scope=\"col\" class=\"num\">Nr</th><th scope=\"col\">Tid</th>\
         <th scope=\"col\">Vem</th><th scope=\"col\">Händelse</th><th scope=\"col\">Hash</th></tr></thead>\n<tbody>\n",
    );
    for e in events {
        let mut details = String::new();
        if let Some(old) = &e.old_values {
            let _ = write!(details, "Före:\n{}\n\n", pretty_json(old));
        }
        if let Some(new) = &e.new_values {
            let _ = write!(details, "Efter:\n{}\n\n", pretty_json(new));
        }
        let _ = write!(
            details,
            "Programversion: {}\nHash: {}",
            e.program_version, e.hash
        );
        let kind = if only.is_none() {
            format!(" <span class=\"tyst\">{}</span>", category(&e.action).1)
        } else {
            String::new()
        };
        writeln!(
            b,
            "<tr id=\"h{seq}\"><td class=\"num\">{seq}</td><td class=\"dag\">{}</td><td>{}</td><td>{}{}{kind}<br><span class=\"tyst\">{}</span>\
             <details{}><summary>Detaljer</summary><pre>{}</pre></details></td><td class=\"hash\">{}</td></tr>",
            time(&e.time),
            who(e),
            esc(action_label(&e.action)),
            if e.signed { " <span class=\"signerad\">signerad</span>" } else { "" },
            i.object_html("", e.object.as_deref().unwrap_or(""), &periods)?,
            if print { " open" } else { "" },
            esc(&details),
            esc(if print { &e.hash } else { short_hash(&e.hash) }),
            seq = e.seq
        )?;
    }
    b.push_str("</tbody></table></div>\n");
    Ok(Some(i.page(&Frame::root(title, Tab::History), &b)))
}
