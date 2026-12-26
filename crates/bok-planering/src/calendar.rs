//! Svenska helgdagar, för lagen (1930:173) om beräkning av lagstadgad tid:
//! infaller sista dagen på en söndag, annan allmän helgdag, lördag,
//! midsommarafton, julafton eller nyårsafton får åtgärden vidtas nästa vardag.

use chrono::{Datelike, Days, NaiveDate, Weekday};

/// Påskdagen (Gauss/Meeus, gregorianska kalendern).
fn easter(year: i32) -> Option<NaiveDate> {
    let a = year % 19;
    let (b, c) = (year / 100, year % 100);
    let (d, e) = (b / 4, b % 4);
    let g = (8 * b + 13) / 25;
    let h = (19 * a + b - d - g + 15) % 30;
    let (i, k) = (c / 4, c % 4);
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let n = h + l - 7 * m + 114;
    NaiveDate::from_ymd_opt(year, (n / 31) as u32, (n % 31 + 1) as u32)
}

fn is_holiday(date: NaiveDate) -> bool {
    let fixed = matches!(
        (date.month(), date.day()),
        // Nyårsdagen, trettondedag jul, första maj, nationaldagen, juldagen,
        // annandag jul, och aftnarna som lagen räknar upp.
        (1, 1) | (1, 6) | (5, 1) | (6, 6) | (12, 25) | (12, 26) | (12, 24) | (12, 31)
    );
    // Midsommarafton är fredagen 19–25 juni. Midsommardagen och alla helgons
    // dag är lördagar.
    let midsummer_eve =
        date.month() == 6 && date.weekday() == Weekday::Fri && (19..=25).contains(&date.day());
    // Långfredagen, annandag påsk och Kristi himmelsfärdsdag. Påskdagen och
    // pingstdagen är söndagar.
    let movable = easter(date.year()).is_some_and(|e| {
        let days = (date - e).num_days();
        matches!(days, -2 | 1 | 39)
    });
    fixed || midsummer_eve || movable
}

/// Sant för en vardag som lagen (1930:173) inte flyttar från.
pub fn is_working_day(date: NaiveDate) -> bool {
    !matches!(date.weekday(), Weekday::Sat | Weekday::Sun) && !is_holiday(date)
}

/// Dagen själv om den är en vardag, annars nästa vardag.
pub fn next_working_day(date: NaiveDate) -> NaiveDate {
    let mut day = date;
    while !is_working_day(day) {
        match day.checked_add_days(Days::new(1)) {
            Some(next) => day = next,
            None => break,
        }
    }
    day
}

/// Veckodagen på svenska.
pub fn weekday(date: NaiveDate) -> &'static str {
    match date.weekday() {
        Weekday::Mon => "måndag",
        Weekday::Tue => "tisdag",
        Weekday::Wed => "onsdag",
        Weekday::Thu => "torsdag",
        Weekday::Fri => "fredag",
        Weekday::Sat => "lördag",
        Weekday::Sun => "söndag",
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn easter_is_right() {
        for (year, day) in [
            (2024, "2024-03-31"),
            (2025, "2025-04-20"),
            (2026, "2026-04-05"),
            (2027, "2027-03-28"),
            (2028, "2028-04-16"),
            (2038, "2038-04-25"),
        ] {
            assert_eq!(easter(year), Some(d(day)));
        }
    }

    #[test]
    fn holidays_and_eves_are_moved_past() {
        for (day, next) in [
            ("2027-02-26", "2027-02-26"), // fredag
            ("2027-08-01", "2027-08-02"), // söndag, INK2 enligt Skatteverket
            ("2027-03-26", "2027-03-30"), // långfredag
            ("2027-05-06", "2027-05-07"), // Kristi himmelsfärd
            ("2027-06-25", "2027-06-28"), // midsommarafton
            ("2027-12-24", "2027-12-27"), // julafton
            ("2027-12-31", "2028-01-03"), // nyårsafton
            ("2028-01-06", "2028-01-07"), // trettondedag jul
            ("2028-06-06", "2028-06-07"), // nationaldagen
            ("2026-10-31", "2026-11-02"), // alla helgons dag
        ] {
            assert_eq!(next_working_day(d(day)), d(next), "{day}");
        }
    }
}
