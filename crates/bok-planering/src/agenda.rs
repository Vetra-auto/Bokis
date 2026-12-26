//! De lagstadgade datumen för ett aktiebolag, uträknade ur profilen och
//! bokföringen.
//!
//! Lagtexterna är lästa hos riksdagen 2026-12-26 och jämförda med
//! Skatteverkets sidor om moms och inkomstdeklaration. När de kontrolleras
//! nästa gång flyttas [`VERIFIED_THROUGH`] fram.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, Days, Months, NaiveDate};

use crate::profile::{EMPLOYER, PRELIMINARY_TAX, Profile, VAT_PERIOD};
use crate::{BookFacts, Result, next_working_day};

/// Reglerna är kontrollerade för datum till och med det här året.
pub const VERIFIED_THROUGH: i32 = 2027;

/// Över det här beskattningsunderlaget gäller andra momsdatum (SFL 26 kap.
/// 30 §). I öre.
const LARGE_COMPANY: i64 = 40_000_000 * 100;

const SFL: &str = "https://www.riksdagen.se/sv/dokument-och-lagar/dokument/svensk-forfattningssamling/skatteforfarandelag-20111244_sfs-2011-1244/";
const ARL: &str = "https://www.riksdagen.se/sv/dokument-och-lagar/dokument/svensk-forfattningssamling/arsredovisningslag-19951554_sfs-1995-1554/";
const ABL: &str = "https://www.riksdagen.se/sv/dokument-och-lagar/dokument/svensk-forfattningssamling/aktiebolagslag-2005551_sfs-2005-551/";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Vat,
    PreliminaryTax,
    EmployerReturn,
    EcSalesList,
    AnnualMeeting,
    AnnualReport,
    IncomeTax,
}

impl Kind {
    /// Momsen är klar när deklarationen är registrerad i bokföringen. Det
    /// andra markeras för hand.
    pub fn done_by_hand(self) -> bool {
        self != Kind::Vat
    }
}

/// Något som ska göras senast en viss dag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deadline {
    /// Till exempel `moms-2026` eller `agi-2027-02`.
    pub id: String,
    pub kind: Kind,
    pub title: String,
    /// Första och sista dagen i perioden som det gäller.
    pub period: (NaiveDate, NaiveDate),
    /// Dagen som står i lagen.
    pub statutory: NaiveDate,
    /// Dagen efter helgregeln (lagen 1930:173). Samma som `statutory` på en
    /// vardag, och när det är oklart om regeln gäller.
    pub last_day: NaiveDate,
    /// Varför datumet gäller och vad som kan ändra det.
    pub reasons: Vec<String>,
    pub law: &'static str,
    pub url: &'static str,
}

impl Deadline {
    /// Falskt när datumet ligger efter det år reglerna är kontrollerade för.
    pub fn verified(&self) -> bool {
        self.statutory.year() <= VERIFIED_THROUGH
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Agenda {
    /// Det som inte är gjort, närmast först. Försenat ligger först.
    pub items: Vec<Deadline>,
    /// Datum som inte går att räkna ut, och vad som saknas.
    pub missing: Vec<String>,
}

fn ymd(year: i32, month: u32, day: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(year, month, day)
}

/// Månaden `add` månader efter månaden `first` börjar.
fn month_after(first: NaiveDate, add: u32) -> Option<NaiveDate> {
    first.with_day(1)?.checked_add_months(Months::new(add))
}

fn month_end(first: NaiveDate) -> Option<NaiveDate> {
    month_after(first, 1)?.pred_opt()
}

/// Den 12 i månaden, i januari och augusti den 17.
fn twelfth(month: NaiveDate) -> Option<NaiveDate> {
    month.with_day(if matches!(month.month(), 1 | 8) {
        17
    } else {
        12
    })
}

/// Inkomstdeklaration 2 på papper och digitalt (SFL 32 kap. 2 §). Lagen
/// räknar upp fyra bokslutsdagar; övriga följer Skatteverkets grupper.
fn income_tax_dates(end: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    let y = end.year();
    Some(match end.month() {
        1..=4 => (ymd(y, 11, 1)?, ymd(y, 12, 1)?),
        5..=6 => (ymd(y, 12, 15)?, ymd(y + 1, 1, 15)?),
        7..=8 => (ymd(y + 1, 3, 1)?, ymd(y + 1, 4, 1)?),
        _ => (ymd(y + 1, 7, 1)?, ymd(y + 1, 8, 1)?),
    })
}

/// Helårsmoms utan EU-handel, på papper och digitalt (SFL 26 kap. 33 b §).
fn yearly_vat_dates(end: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    let y = end.year();
    Some(match end.month() {
        1..=4 => (ymd(y, 11, 12)?, ymd(y, 12, 12)?),
        5..=6 => (ymd(y, 12, 27)?, ymd(y + 1, 1, 17)?),
        7..=8 => (ymd(y + 1, 3, 12)?, ymd(y + 1, 4, 12)?),
        _ => (ymd(y + 1, 7, 12)?, ymd(y + 1, 8, 17)?),
    })
}

/// Helårsmoms med EU-handel: den 26 i andra månaden efter perioden, i
/// december den 27 (SFL 26 kap. 33 §).
fn yearly_vat_with_trade(end: NaiveDate) -> Option<NaiveDate> {
    let month = month_after(end, 2)?;
    month.with_day(if month.month() == 12 { 27 } else { 26 })
}

/// Bokslutsårets namn i id och rubrik: `2026`, eller `2026-06` och
/// "2025/26" för ett brutet år.
fn year_names(start: NaiveDate, end: NaiveDate) -> (String, String) {
    let id = if end.month() == 12 {
        end.year().to_string()
    } else {
        end.format("%Y-%m").to_string()
    };
    let title = if start.year() == end.year() {
        end.year().to_string()
    } else {
        format!("{}/{:02}", start.year(), end.year() % 100)
    };
    (id, title)
}

const MONTHS: [&str; 12] = [
    "januari",
    "februari",
    "mars",
    "april",
    "maj",
    "juni",
    "juli",
    "augusti",
    "september",
    "oktober",
    "november",
    "december",
];

fn month_name(date: NaiveDate) -> String {
    let name = MONTHS.get(date.month0() as usize).copied().unwrap_or("");
    format!("{name} {}", date.year())
}

fn day_name(date: NaiveDate) -> String {
    format!("{} {}", date.day(), month_name(date))
}

fn quarter(date: NaiveDate) -> u32 {
    date.month0() / 3 + 1
}

/// Rutorna i `boxes` som finns bland `wanted`, för en mening.
fn listed(boxes: &BTreeSet<String>, wanted: &[&str]) -> Option<String> {
    let found: Vec<&str> = wanted
        .iter()
        .copied()
        .filter(|w| boxes.contains(*w))
        .collect();
    (!found.is_empty()).then(|| format!("ruta {}", found.join(", ")))
}

struct Builder<'a> {
    profile: &'a Profile,
    books: &'a dyn BookFacts,
    done: &'a BTreeMap<String, NaiveDate>,
    declared: Vec<(NaiveDate, NaiveDate)>,
    years: Vec<(NaiveDate, NaiveDate)>,
    until: NaiveDate,
    out: Agenda,
}

/// Det som ska göras till och med `until`.
///
/// `tracked_from` är dagen då planeringen började användas. Det som markeras
/// för hand och hade sista dag före den visas inte, eftersom Bokis inte kan
/// veta om det är gjort. Moms visas alltid tills den är registrerad.
pub fn agenda(
    profile: &Profile,
    books: &dyn BookFacts,
    done: &BTreeMap<String, NaiveDate>,
    tracked_from: NaiveDate,
    today: NaiveDate,
    until: NaiveDate,
) -> Result<Agenda> {
    // Den första siffran i organisationsnumret är 5 för aktiebolag.
    if !books.org_number()?.trim().starts_with('5') {
        return Ok(Agenda {
            items: Vec::new(),
            missing: vec![
                "Företaget är inget aktiebolag. Bokis kan bara datumen för aktiebolag.".into(),
            ],
        });
    }
    let mut b = Builder {
        profile,
        books,
        done,
        declared: books.declared_vat()?,
        years: extended(books.years()?, until),
        until,
        out: Agenda::default(),
    };
    b.missing_facts();
    b.vat()?;
    b.sales_lists()?;
    b.monthly();
    b.yearly();
    let mut out = b.out;
    out.items.retain(|d| {
        if d.statutory > until {
            return false;
        }
        match d.kind {
            Kind::Vat => true,
            // Betalningen syns på skattekontot, och tolv markeringar om året
            // skulle dränka det andra.
            Kind::PreliminaryTax => d.last_day >= today && !done.contains_key(&d.id),
            _ => d.last_day >= tracked_from && !done.contains_key(&d.id),
        }
    });
    out.items
        .sort_by(|a, b| (a.statutory, a.kind, &a.id).cmp(&(b.statutory, b.kind, &b.id)));
    Ok(out)
}

/// Räkenskapsåren, och de följande tolvmånadersåren fram till `until` även
/// om de inte är upplagda än.
fn extended(
    mut years: Vec<(NaiveDate, NaiveDate)>,
    until: NaiveDate,
) -> Vec<(NaiveDate, NaiveDate)> {
    while let Some((_, end)) = years.last().copied() {
        if end >= until {
            break;
        }
        // Slutet räknas från dagen efter, så att den sista februari blir rätt.
        let next = end.checked_add_days(Days::new(1)).and_then(|start| {
            let after = start.checked_add_months(Months::new(12))?;
            Some((start, after.pred_opt()?))
        });
        match next {
            Some(year) => years.push(year),
            None => break,
        }
    }
    years
}

impl Builder<'_> {
    fn missing_facts(&mut self) {
        for (key, what) in [
            (VAT_PERIOD, "momsdeklarationen"),
            (EMPLOYER, "arbetsgivardeklarationen"),
            (PRELIMINARY_TAX, "den debiterade preliminärskatten"),
        ] {
            if !self.profile.has(key) {
                self.out.missing.push(format!(
                    "{key} saknas i profilen, så datumen för {what} visas inte."
                ));
            }
        }
        if self.years.is_empty() {
            self.out
                .missing
                .push("Bokföringen har inget räkenskapsår.".into());
        }
    }

    /// Lägger till ett datum. `shift` säger att helgregeln gäller.
    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        id: String,
        kind: Kind,
        title: String,
        period: (NaiveDate, NaiveDate),
        statutory: Option<NaiveDate>,
        shift: bool,
        reasons: Vec<String>,
        law: &'static str,
        url: &'static str,
    ) {
        let Some(statutory) = statutory else { return };
        self.out.items.push(Deadline {
            id,
            kind,
            title,
            period,
            statutory,
            last_day: if shift {
                next_working_day(statutory)
            } else {
                statutory
            },
            reasons,
            law,
            url,
        });
    }

    /// Månaderna från det första räkenskapsårets början till `until`.
    fn months(&self) -> Vec<(NaiveDate, NaiveDate)> {
        let mut out = Vec::new();
        let Some((start, _)) = self.years.first() else {
            return out;
        };
        let mut first = start.with_day(1);
        while let Some(m) = first.filter(|m| *m <= self.until) {
            if let Some(end) = month_end(m) {
                out.push((m, end));
            }
            first = month_after(m, 1);
        }
        out
    }

    fn quarters(&self) -> Vec<(NaiveDate, NaiveDate)> {
        self.months()
            .into_iter()
            .filter_map(|(m, _)| ymd(m.year(), (quarter(m) - 1) * 3 + 1, 1))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|q| Some((q, month_after(q, 3)?.pred_opt()?)))
            .collect()
    }

    /// Sant om momsdeklarationen för perioden är registrerad. Början får
    /// vara räkenskapsårets eller periodens naturliga första dag.
    fn is_declared(&self, natural_start: NaiveDate, period: (NaiveDate, NaiveDate)) -> bool {
        self.declared
            .iter()
            .any(|(from, to)| *to == period.1 && *from >= natural_start && *from <= period.0)
    }

    fn vat(&mut self) -> Result<()> {
        let payment = "Momsen ska vara betald samma dag (SFL 62 kap. 3 §).";
        let Some((first, _)) = self.years.first().copied() else {
            return Ok(());
        };
        let years = self.years.clone();
        let mut large = BTreeSet::new();
        for &(start, end) in &years {
            if self.profile.has(VAT_PERIOD) && self.books.sales(start, end)? > LARGE_COMPANY {
                large.insert(start);
                self.out.missing.push(format!(
                    "Försäljningen under räkenskapsåret som slutar {end} är över 40 miljoner kronor. Då \
                     gäller andra momsdatum, och Bokis visar dem inte."
                ));
            }
        }
        let is_large = |day: NaiveDate| {
            years
                .iter()
                .any(|(s, e)| large.contains(s) && *s <= day && day <= *e)
        };

        for &(start, end) in &years {
            // Fler värden under samma år: perioden har ändrats, och då finns
            // särskilda regler (SFL 26 kap. 29 §).
            let changed = self.profile.facts.iter().any(|f| {
                f.key == VAT_PERIOD
                    && f.valid_from.is_some_and(|d| start < d && d <= end)
                    && self
                        .profile
                        .at(VAT_PERIOD, start)
                        .is_some_and(|before| before.value != f.value)
            });
            if changed {
                self.out.missing.push(format!(
                    "Momsperioden ändras under räkenskapsåret som slutar {end}. Kontrollera hos Skatteverket \
                     hur övergången redovisas."
                ));
            }
            if !self.profile.is(VAT_PERIOD, "helar", end) || is_large(end) {
                continue;
            }
            // `bok moms` räknar i hela månader och kalenderår, så deklarationen
            // kan vara registrerad från en dag före ett kort första år.
            let month = start.with_day(1).unwrap_or(start);
            let natural = ymd(end.year(), 1, 1).map_or(month, |d| d.min(month));
            if self.is_declared(natural, (start, end)) {
                continue;
            }
            let boxes = self.books.vat_boxes(start, end)?;
            let Some((paper, digital)) = yearly_vat_dates(end) else {
                continue;
            };
            let early = yearly_vat_with_trade(end);
            let eu = listed(&boxes, &["20", "21", "35", "37", "38", "39"]);
            let outside = listed(&boxes, &["22"]);
            let (due, reason, law) = if let Some(eu) = eu {
                (
                    early,
                    format!(
                        "Bolaget har handlat med andra EU-länder ({eu} i momsrapporten). Utan EU-handel hade \
                         sista dagen varit {}.",
                        day_name(digital)
                    ),
                    "SFL 26 kap. 33 § och 33 b § tredje stycket",
                )
            } else if outside.is_some() {
                (
                    early,
                    format!(
                        "Bolaget har köpt tjänster från länder utanför EU (ruta 22). Det är oklart om de \
                         räknas som EU-handel, så det tidigare datumet visas. Annars är det {}. Fråga \
                         Skatteverket.",
                        day_name(digital)
                    ),
                    "SFL 26 kap. 33 § och 33 b § tredje stycket",
                )
            } else {
                let mut text = format!(
                    "Gäller digitalt och utan EU-handel under året. På papper är det {}.",
                    day_name(paper)
                );
                if let Some(early) = early {
                    text.push_str(&format!(
                        " Ett enda köp eller en försäljning inom EU gör att det blir {}.",
                        day_name(early)
                    ));
                }
                (Some(digital), text, "SFL 26 kap. 33 b §")
            };
            let (id, title) = year_names(start, end);
            self.add(
                format!("moms-{id}"),
                Kind::Vat,
                format!("Momsdeklaration för {title}"),
                (start, end),
                due,
                true,
                vec![reason, payment.into()],
                law,
                SFL,
            );
        }

        for (start, end) in self.quarters() {
            let period = (start.max(first), end);
            if !self.profile.is(VAT_PERIOD, "kvartal", end)
                || is_large(end)
                || self.is_declared(start, period)
            {
                continue;
            }
            let q = quarter(start);
            self.add(
                format!("moms-{}k{q}", start.year()),
                Kind::Vat,
                format!("Momsdeklaration för kvartal {q} {}", start.year()),
                period,
                month_after(end, 2).and_then(twelfth),
                true,
                vec![payment.into()],
                "SFL 26 kap. 26 §",
                SFL,
            );
        }

        for (start, end) in self.months() {
            let period = (start.max(first), end);
            if !self.profile.is(VAT_PERIOD, "manad", end)
                || is_large(end)
                || self.is_declared(start, period)
            {
                continue;
            }
            self.add(
                format!("moms-{}", start.format("%Y-%m")),
                Kind::Vat,
                format!("Momsdeklaration för {}", month_name(start)),
                period,
                month_after(end, 2).and_then(twelfth),
                true,
                vec![payment.into()],
                "SFL 26 kap. 26 och 27 §§",
                SFL,
            );
        }
        Ok(())
    }

    /// Periodisk sammanställning: bara perioder med försäljning till andra
    /// EU-länder. Varor lämnas per månad, tjänster per kvartal; har varor
    /// sålts gäller månad också de fyra följande kvartalen.
    fn sales_lists(&mut self) -> Result<()> {
        const GOODS: [&str; 2] = ["35", "38"];
        let mut monthly_until: Option<NaiveDate> = None;
        for (start, end) in self.quarters() {
            let boxes = self.books.vat_boxes(start, end)?;
            if listed(&boxes, &GOODS).is_some() {
                monthly_until = month_after(start, 15).and_then(|d| d.pred_opt());
            }
            let monthly = monthly_until.is_some_and(|u| end <= u);
            let parts: Vec<(NaiveDate, NaiveDate, String, String)> = if monthly {
                (0..3)
                    .filter_map(|i| {
                        let m = month_after(start, i)?;
                        Some((
                            m,
                            month_end(m)?,
                            format!("ps-{}", m.format("%Y-%m")),
                            month_name(m),
                        ))
                    })
                    .collect()
            } else {
                let q = quarter(start);
                vec![(
                    start,
                    end,
                    format!("ps-{}k{q}", start.year()),
                    format!("kvartal {q} {}", start.year()),
                )]
            };
            for (from, to, id, name) in parts {
                let boxes = self.books.vat_boxes(from, to)?;
                let Some(found) = listed(&boxes, &["35", "38", "39"]) else {
                    continue;
                };
                self.add(
                    id,
                    Kind::EcSalesList,
                    format!("Periodisk sammanställning för {name}"),
                    (from, to),
                    month_after(to, 1).and_then(|m| m.with_day(25)),
                    true,
                    vec![format!(
                        "Bolaget har sålt till företag i andra EU-länder ({found}). Gäller digitalt; på \
                         papper är det den 20."
                    )],
                    "SFL 35 kap. 2, 3 och 9 §§",
                    SFL,
                );
            }
        }
        Ok(())
    }

    fn monthly(&mut self) {
        let first_year = self.years.first().map(|y| y.0);
        for (start, end) in self.months() {
            // Registrerad någon dag i månaden räcker.
            if self.profile.is(EMPLOYER, "ja", start) || self.profile.is(EMPLOYER, "ja", end) {
                self.add(
                    format!("agi-{}", start.format("%Y-%m")),
                    Kind::EmployerReturn,
                    format!("Arbetsgivardeklaration för {}", month_name(start)),
                    (start, end),
                    month_after(start, 1).and_then(twelfth),
                    true,
                    vec![
                        "Lämnas även för en månad utan lön. Skatt och avgifter ska vara betalda samma \
                         dag."
                            .into(),
                    ],
                    "SFL 26 kap. 26 och 32 §§, 62 kap. 3 §",
                    SFL,
                );
            }
            // Betalas från årets andra månad till månaden efter årets slut,
            // alltså varje månad utom det första årets första.
            let due = twelfth(start);
            let begun = first_year.and_then(|y| month_after(y, 1));
            if begun.is_some_and(|b| start >= b)
                && due.is_some_and(|d| self.profile.is(PRELIMINARY_TAX, "ja", d))
            {
                self.add(
                    format!("preliminarskatt-{}", start.format("%Y-%m")),
                    Kind::PreliminaryTax,
                    format!("Debiterad preliminärskatt för {}", month_name(start)),
                    (start, end),
                    due,
                    true,
                    vec!["Pengarna ska vara bokförda på skattekontot den dagen.".into()],
                    "SFL 62 kap. 2 och 4 §§",
                    SFL,
                );
            }
        }
    }

    fn yearly(&mut self) {
        for (start, end) in self.years.clone() {
            let (id, title) = year_names(start, end);
            let period = (start, end);

            // Tiden räknas från bokslutsdagen (lagen 1930:173, 1 §): från
            // den 30 juni blir det den 30 december, inte den 31.
            let meeting = format!("arsstamma-{id}");
            self.add(
                meeting.clone(),
                Kind::AnnualMeeting,
                format!("Årsstämma för {title}"),
                period,
                end.checked_add_months(Months::new(6)),
                false,
                vec!["Ange stämmans dag med --datum när den är hållen.".into()],
                "ABL 7 kap. 10 §",
                ABL,
            );

            let latest = end.checked_add_months(Months::new(7));
            let fee = "Kommer den in senare än sju månader efter årets slut tar Bolagsverket ut en \
                       förseningsavgift.";
            let (due, reason) = match self.done.get(&meeting) {
                Some(held) => (
                    held.checked_add_months(Months::new(1))
                        .into_iter()
                        .chain(latest)
                        .min(),
                    format!("En månad efter stämman {}. {fee}", day_name(*held)),
                ),
                None => (
                    latest,
                    format!(
                        "Ska in en månad efter stämman, och stämman är inte markerad klar. {fee}"
                    ),
                ),
            };
            self.add(
                format!("arsredovisning-{id}"),
                Kind::AnnualReport,
                format!("Årsredovisning för {title} till Bolagsverket"),
                period,
                due,
                false,
                vec![reason],
                "ÅRL 8 kap. 3 och 6 §§",
                ARL,
            );

            if let Some((paper, digital)) = income_tax_dates(end) {
                self.add(
                    format!("ink2-{id}"),
                    Kind::IncomeTax,
                    format!("Inkomstdeklaration 2 för {title}"),
                    period,
                    Some(digital),
                    true,
                    vec![format!(
                        "Gäller digitalt. På papper är det {} enligt lagen.",
                        day_name(paper)
                    )],
                    "SFL 32 kap. 2 §",
                    SFL,
                );
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::Fact;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[derive(Default)]
    struct Fake {
        org: Option<&'static str>,
        years: Vec<(&'static str, &'static str)>,
        /// Dag och ruta för bokförda belopp.
        lines: Vec<(&'static str, &'static str)>,
        sales: i64,
        declared: Vec<(&'static str, &'static str)>,
    }

    impl BookFacts for Fake {
        fn org_number(&self) -> Result<String> {
            Ok(self.org.unwrap_or("559999-9991").into())
        }
        fn years(&self) -> Result<Vec<(NaiveDate, NaiveDate)>> {
            Ok(self.years.iter().map(|(a, b)| (d(a), d(b))).collect())
        }
        fn vat_boxes(&self, from: NaiveDate, to: NaiveDate) -> Result<BTreeSet<String>> {
            Ok(self
                .lines
                .iter()
                .filter(|(day, _)| (from..=to).contains(&d(day)))
                .map(|(_, code)| code.to_string())
                .collect())
        }
        fn sales(&self, _: NaiveDate, _: NaiveDate) -> Result<i64> {
            Ok(self.sales)
        }
        fn declared_vat(&self) -> Result<Vec<(NaiveDate, NaiveDate)>> {
            Ok(self.declared.iter().map(|(a, b)| (d(a), d(b))).collect())
        }
    }

    fn profile(facts: &[(&str, &str, Option<&str>)]) -> Profile {
        Profile {
            facts: facts
                .iter()
                .map(|(key, value, from)| Fact {
                    key: key.to_string(),
                    value: value.to_string(),
                    valid_from: from.map(d),
                    source: "test".into(),
                    retrieved: d("2026-12-01"),
                    added_by: "test".into(),
                    proposed_by: None,
                })
                .collect(),
        }
    }

    fn yearly() -> Profile {
        profile(&[
            ("momsperiod", "helar", None),
            ("arbetsgivare", "nej", None),
            ("preliminarskatt", "nej", None),
        ])
    }

    fn run_with(p: &Profile, b: &Fake, done: &[(&str, &str)], today: &str, until: &str) -> Agenda {
        let done = done.iter().map(|(k, v)| (k.to_string(), d(v))).collect();
        agenda(p, b, &done, d("2026-01-01"), d(today), d(until)).unwrap()
    }

    /// Datumet i lagen och dagen efter helgregeln för ett id.
    fn due(a: &Agenda, id: &str) -> (NaiveDate, NaiveDate) {
        let item = a.items.iter().find(|i| i.id == id);
        let ids: Vec<&str> = a.items.iter().map(|i| i.id.as_str()).collect();
        let item = item.unwrap_or_else(|| panic!("{id} finns inte i {ids:?}"));
        (item.statutory, item.last_day)
    }

    fn has(a: &Agenda, id: &str) -> bool {
        a.items.iter().any(|i| i.id == id)
    }

    fn books_2026() -> Fake {
        Fake {
            years: vec![("2026-04-27", "2026-12-31")],
            ..Fake::default()
        }
    }

    #[test]
    fn one_purchase_from_the_eu_moves_the_yearly_vat() {
        let mut b = books_2026();
        let a = run_with(&yearly(), &b, &[], "2026-12-26", "2027-12-31");
        assert_eq!(due(&a, "moms-2026"), (d("2027-08-17"), d("2027-08-17")));
        assert!(a.missing.is_empty(), "{:?}", a.missing);

        b.lines = vec![("2026-09-30", "21")];
        let a = run_with(&yearly(), &b, &[], "2026-12-26", "2027-12-31");
        assert_eq!(due(&a, "moms-2026"), (d("2027-02-26"), d("2027-02-26")));
        assert!(a.items[0].reasons[0].contains("ruta 21"));

        // Ruta 22 ger det tidigare datumet men säger att det är oklart.
        b.lines = vec![("2026-05-13", "22")];
        let a = run_with(&yearly(), &b, &[], "2026-12-26", "2027-12-31");
        assert_eq!(due(&a, "moms-2026").0, d("2027-02-26"));
        assert!(a.items[0].reasons[0].contains("oklart"));

        // Försäljning i Sverige och export flyttar inget.
        b.lines = vec![("2026-05-13", "05"), ("2026-05-13", "36")];
        let a = run_with(&yearly(), &b, &[], "2026-12-26", "2027-12-31");
        assert_eq!(due(&a, "moms-2026").0, d("2027-08-17"));
    }

    #[test]
    fn a_declared_period_is_done() {
        // `bok moms 2026` registrerar hela kalenderåret.
        for from in ["2026-01-01", "2026-04-27"] {
            let mut b = books_2026();
            b.declared = vec![(from, "2026-12-31")];
            let a = run_with(&yearly(), &b, &[], "2027-02-01", "2027-12-31");
            assert!(!has(&a, "moms-2026"), "{from}");
        }
        // Ett kort första år som är brutet: hela månader från augusti.
        let b = Fake {
            years: vec![("2025-08-10", "2026-06-30")],
            declared: vec![("2025-08-01", "2026-06-30")],
            ..Fake::default()
        };
        let a = run_with(&yearly(), &b, &[], "2026-08-01", "2028-12-31");
        assert!(!has(&a, "moms-2026-06") && has(&a, "moms-2027-06"));
        // En del av året räcker inte, och den syns som försenad tills den är inne.
        let mut b = books_2026();
        b.declared = vec![("2026-10-01", "2026-12-31")];
        let a = run_with(&yearly(), &b, &[], "2028-02-01", "2028-02-01");
        assert!(has(&a, "moms-2026"));
    }

    #[test]
    fn every_row_in_the_yearly_tables() {
        // SFL 26 kap. 33 b § och 32 kap. 2 §, digitalt, och med EU-handel 33 §.
        for (end, vat, trade, tax) in [
            ("2026-12-31", "2027-08-17", "2027-02-26", "2027-08-01"),
            ("2026-04-30", "2026-12-12", "2026-06-26", "2026-12-01"),
            ("2026-06-30", "2027-01-17", "2026-08-26", "2027-01-15"),
            ("2026-08-31", "2027-04-12", "2026-10-26", "2027-04-01"),
            ("2026-10-31", "2027-08-17", "2026-12-27", "2027-08-01"),
        ] {
            assert_eq!(yearly_vat_dates(d(end)).unwrap().1, d(vat), "{end}");
            assert_eq!(yearly_vat_with_trade(d(end)).unwrap(), d(trade), "{end}");
            assert_eq!(income_tax_dates(d(end)).unwrap().1, d(tax), "{end}");
        }
        for (end, vat, tax) in [
            ("2026-12-31", "2027-07-12", "2027-07-01"),
            ("2026-04-30", "2026-11-12", "2026-11-01"),
            ("2026-06-30", "2026-12-27", "2026-12-15"),
            ("2026-08-31", "2027-03-12", "2027-03-01"),
        ] {
            assert_eq!(yearly_vat_dates(d(end)).unwrap().0, d(vat), "{end}");
            assert_eq!(income_tax_dates(d(end)).unwrap().0, d(tax), "{end}");
        }
    }

    #[test]
    fn quarterly_and_monthly_vat_follow_the_table() {
        let b = Fake {
            years: vec![("2026-01-01", "2026-12-31")],
            ..Fake::default()
        };
        let p = profile(&[("momsperiod", "kvartal", None)]);
        let a = run_with(&p, &b, &[], "2026-01-01", "2027-03-01");
        for (id, day) in [
            ("moms-2026k1", "2026-05-12"),
            ("moms-2026k2", "2026-08-17"),
            ("moms-2026k3", "2026-11-12"),
            ("moms-2026k4", "2027-02-12"),
        ] {
            assert_eq!(due(&a, id).0, d(day), "{id}");
        }
        assert!(!has(&a, "moms-2026"));

        let p = profile(&[("momsperiod", "manad", None)]);
        let a = run_with(&p, &b, &[], "2026-01-01", "2027-03-01");
        for (m, day) in [
            (1, "2026-03-12"),
            (2, "2026-04-12"),
            (3, "2026-05-12"),
            (4, "2026-06-12"),
            (5, "2026-07-12"),
            (6, "2026-08-17"),
            (7, "2026-09-12"),
            (8, "2026-10-12"),
            (9, "2026-11-12"),
            (10, "2026-12-12"),
            (11, "2027-01-17"),
            (12, "2027-02-12"),
        ] {
            assert_eq!(due(&a, &format!("moms-2026-{m:02}")).0, d(day), "{m}");
        }
        // 2026-04-12 är en söndag.
        assert_eq!(due(&a, "moms-2026-02").1, d("2026-04-13"));
    }

    #[test]
    fn a_declared_quarter_leaves_the_others() {
        let b = Fake {
            years: vec![("2026-01-01", "2026-12-31")],
            declared: vec![("2026-04-01", "2026-06-30")],
            ..Fake::default()
        };
        let p = profile(&[("momsperiod", "kvartal", None)]);
        let a = run_with(&p, &b, &[], "2026-09-01", "2026-12-31");
        assert!(has(&a, "moms-2026k1"), "försenad och kvar");
        assert!(!has(&a, "moms-2026k2"));
        assert!(has(&a, "moms-2026k3"));
    }

    #[test]
    fn employer_returns_follow_the_registration() {
        let p = profile(&[
            ("arbetsgivare", "ja", Some("2026-11-15")),
            ("arbetsgivare", "nej", Some("2027-02-01")),
            ("preliminarskatt", "nej", None),
        ]);
        let a = run_with(&p, &books_2026(), &[], "2026-12-26", "2027-12-31");
        let ids: Vec<&str> = a
            .items
            .iter()
            .filter(|i| i.kind == Kind::EmployerReturn)
            .map(|i| i.id.as_str())
            .collect();
        assert_eq!(ids, ["agi-2026-11", "agi-2026-12", "agi-2027-01"]);
        // December: den 17 januari 2027 är en söndag.
        assert_eq!(due(&a, "agi-2026-12"), (d("2027-01-17"), d("2027-01-18")));
        assert_eq!(due(&a, "agi-2027-01").0, d("2027-02-12"));
    }

    #[test]
    fn preliminary_tax_is_only_shown_ahead() {
        let p = profile(&[("preliminarskatt", "ja", None)]);
        let a = run_with(&p, &books_2026(), &[], "2026-12-26", "2027-03-31");
        let dates: Vec<NaiveDate> = a
            .items
            .iter()
            .filter(|i| i.kind == Kind::PreliminaryTax)
            .map(|i| i.statutory)
            .collect();
        assert_eq!(dates, [d("2027-01-17"), d("2027-02-12"), d("2027-03-12")]);
        // Första årets första månad betalas inte.
        let a = run_with(&p, &books_2026(), &[], "2026-04-01", "2026-06-30");
        assert!(!has(&a, "preliminarskatt-2026-04"));
        assert!(has(&a, "preliminarskatt-2026-05"));
    }

    #[test]
    fn the_annual_report_follows_the_meeting() {
        let b = books_2026();
        let a = run_with(&yearly(), &b, &[], "2026-12-26", "2027-12-31");
        assert_eq!(
            due(&a, "arsstamma-2026"),
            (d("2027-06-30"), d("2027-06-30"))
        );
        // Lördag, men det är inte bekräftat att helgregeln gäller avgiften.
        assert_eq!(
            due(&a, "arsredovisning-2026"),
            (d("2027-07-31"), d("2027-07-31"))
        );
        assert_eq!(due(&a, "ink2-2026"), (d("2027-08-01"), d("2027-08-02")));

        let held = [("arsstamma-2026", "2027-03-15")];
        let a = run_with(&yearly(), &b, &held, "2027-03-16", "2027-12-31");
        assert!(!has(&a, "arsstamma-2026"));
        assert_eq!(due(&a, "arsredovisning-2026").0, d("2027-04-15"));
        // En sen stämma flyttar inte fram sjumånadersgränsen.
        let held = [("arsstamma-2026", "2027-07-20")];
        let a = run_with(&yearly(), &b, &held, "2027-07-21", "2027-12-31");
        assert_eq!(due(&a, "arsredovisning-2026").0, d("2027-07-31"));
    }

    #[test]
    fn sales_to_the_eu_need_a_sales_list() {
        let b = Fake {
            years: vec![("2026-01-01", "2026-12-31")],
            lines: vec![("2026-02-10", "39")],
            ..Fake::default()
        };
        let a = run_with(&yearly(), &b, &[], "2026-01-01", "2026-12-31");
        // 2026-04-25 är en lördag.
        assert_eq!(due(&a, "ps-2026k1"), (d("2026-04-25"), d("2026-04-27")));
        assert!(!has(&a, "ps-2026k2"));

        // Varor ger månad, även för tjänster de fyra följande kvartalen.
        let b = Fake {
            years: vec![("2026-01-01", "2026-12-31"), ("2027-01-01", "2027-12-31")],
            lines: vec![
                ("2026-02-10", "35"),
                ("2027-02-10", "39"),
                ("2027-05-10", "39"),
            ],
            ..Fake::default()
        };
        let a = run_with(&yearly(), &b, &[], "2026-01-01", "2027-12-31");
        assert!(has(&a, "ps-2026-02") && !has(&a, "ps-2026-01") && !has(&a, "ps-2026k1"));
        assert!(has(&a, "ps-2027-02"), "fjärde kvartalet efter");
        assert!(has(&a, "ps-2027k2"), "sedan kvartal igen");
    }

    #[test]
    fn what_is_unknown_is_said_and_not_guessed() {
        let a = run_with(
            &Profile::default(),
            &books_2026(),
            &[],
            "2026-12-26",
            "2027-12-31",
        );
        assert_eq!(a.missing.len(), 3, "{:?}", a.missing);
        assert!(a.items.iter().all(|i| i.kind != Kind::Vat));
        assert!(has(&a, "ink2-2026"));

        let mut b = books_2026();
        b.org = Some("769600-0000");
        let a = run_with(&yearly(), &b, &[], "2026-12-26", "2027-12-31");
        assert!(a.items.is_empty());
        assert_eq!(a.missing.len(), 1);

        let mut b = books_2026();
        b.sales = LARGE_COMPANY + 1;
        let a = run_with(&yearly(), &b, &[], "2026-12-26", "2027-12-31");
        assert!(!has(&a, "moms-2026"));
        assert!(a.missing.iter().any(|m| m.contains("40 miljoner")));

        let p = profile(&[
            ("momsperiod", "helar", None),
            ("momsperiod", "kvartal", Some("2026-07-01")),
        ]);
        let a = run_with(&p, &books_2026(), &[], "2026-12-26", "2027-12-31");
        assert!(a.missing.iter().any(|m| m.contains("ändras")));
    }

    #[test]
    fn marked_items_and_items_before_the_start_are_left_out() {
        let done = [("ink2-2026", "2027-05-01")];
        let a = run_with(&yearly(), &books_2026(), &done, "2027-06-01", "2027-12-31");
        assert!(!has(&a, "ink2-2026") && has(&a, "arsstamma-2026"));

        // Planeringen började användas efter stämmans sista dag.
        let a = agenda(
            &yearly(),
            &books_2026(),
            &BTreeMap::new(),
            d("2027-07-15"),
            d("2027-07-15"),
            d("2027-12-31"),
        )
        .unwrap();
        assert!(!has(&a, "arsstamma-2026"));
        assert!(has(&a, "arsredovisning-2026") && has(&a, "moms-2026"));
    }

    #[test]
    fn later_years_are_foreseen_and_marked_unverified() {
        let a = run_with(&yearly(), &books_2026(), &[], "2026-12-26", "2028-12-31");
        assert_eq!(due(&a, "arsstamma-2027").0, d("2028-06-30"));
        let of = |id: &str| a.items.iter().find(|i| i.id == id).unwrap().verified();
        assert!(of("ink2-2026") && !of("ink2-2027"));
        // Ett brutet år som slutar den sista februari.
        assert_eq!(
            extended(vec![(d("2026-03-01"), d("2027-02-28"))], d("2028-06-01"))[1],
            (d("2027-03-01"), d("2028-02-29"))
        );
    }
}
