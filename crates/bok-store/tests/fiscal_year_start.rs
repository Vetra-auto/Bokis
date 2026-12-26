//! Rättning av det första räkenskapsårets början: året börjar när bolaget
//! registreras, inte när aktiekapitalet sätts in.

mod common;

use common::{Book, acc, book, d, kr};

use bok_store::bok_core::Series;
use bok_store::bok_core::signature::SoftwareSigner;
use bok_store::bok_core::voucher::Line;
use bok_store::{Actor, FISCAL_YEAR_START_CORRECTED, StoreError};

const REASON: &str = "Registreringsbeviset anger första räkenskapsåret";

/// Aktiekapitalet den 15 januari och ett köp den 1 mars.
fn with_vouchers() -> Book {
    let mut b = book();
    let capital = b.proposal(
        Series::A,
        d(2026, 1, 15),
        "Aktiekapital",
        vec![
            Line::debit(acc(1930), kr(2_500_000)),
            Line::credit(acc(2081), kr(2_500_000)),
        ],
    );
    b.post(&capital);
    b.post_purchase(d(2026, 3, 1), "Skrivbord", 80_000);
    b
}

fn assert_verified(b: &Book) {
    let report = b.store.verify().unwrap();
    assert!(
        report.is_ok(),
        "{:?}",
        report.problems().collect::<Vec<_>>()
    );
}

#[test]
fn the_start_is_corrected_without_touching_what_is_booked() {
    let mut b = with_vouchers();
    let journal = b.store.journal(b.year.id).unwrap();
    let balance = b.store.trial_balance(b.year.id).unwrap();
    let periods = b.store.periods(b.year.id).unwrap();

    let y = b
        .store
        .correct_fiscal_year_start(&b.human, b.year.id, d(2026, 2, 11), REASON, &b.signer)
        .unwrap();
    assert_eq!(
        (y.start, y.end, y.original_start),
        (d(2026, 2, 11), d(2026, 12, 31), d(2026, 1, 1))
    );
    assert_eq!(b.store.fiscal_years().unwrap(), vec![y]);
    assert_eq!(b.store.fiscal_year(y.id).unwrap(), y);
    assert_eq!(y.label(), "2026");

    // Verifikationerna, hasharna och perioderna är desamma, och aktiekapitalet
    // är årets rörelse, inte en ingående balans.
    assert_eq!(b.store.journal(y.id).unwrap(), journal);
    assert_eq!(b.store.trial_balance(y.id).unwrap(), balance);
    assert_eq!(b.store.periods(y.id).unwrap(), periods);
    let equity = balance.iter().find(|r| r.account == acc(2081)).unwrap();
    assert!(equity.opening.is_zero());
    assert_eq!(equity.credit, kr(2_500_000));
    // Dagen före den nya början hör fortfarande till året.
    assert!(y.contains(d(2026, 1, 15)));
    assert_eq!(
        b.store
            .fiscal_year_for_date(d(2026, 1, 15))
            .unwrap()
            .unwrap(),
        y
    );
    assert_verified(&b);

    // Nya verifikationer och rättelser av gamla går att signera och verifiera.
    b.post_purchase(d(2026, 3, 2), "Stol", 40_000);
    let original = b.store.journal(y.id).unwrap()[0].id;
    let correction = b
        .store
        .propose_correction(&b.human, original, "fel belopp", &[])
        .unwrap();
    b.approve(correction);
    assert_verified(&b);

    let corrections = b.store.fiscal_year_start_corrections().unwrap();
    assert_eq!(corrections.len(), 1);
    assert_eq!(corrections[0].previous, d(2026, 1, 1));
    assert_eq!(corrections[0].reason, REASON);
    assert_eq!(corrections[0].actor, "granskare");
}

#[test]
fn the_latest_correction_applies() {
    let mut b = with_vouchers();
    for start in [d(2026, 2, 11), d(2026, 2, 10), d(2026, 1, 1)] {
        let y = b
            .store
            .correct_fiscal_year_start(&b.human, b.year.id, start, REASON, &b.signer)
            .unwrap();
        assert_eq!(b.store.fiscal_year(b.year.id).unwrap().start, start);
        assert_eq!(y.original_start, d(2026, 1, 1));
    }
    assert_verified(&b);
}

#[test]
fn what_cannot_be_corrected_is_refused() {
    let mut b = with_vouchers();
    let events = b.event_count();
    let id = b.year.id;
    let refused = |b: &mut Book, start, reason: &str, needle: &str| {
        let e = b
            .store
            .correct_fiscal_year_start(&b.human, id, start, reason, &b.signer)
            .unwrap_err()
            .to_string();
        assert!(e.contains(needle), "{e}");
    };
    refused(&mut b, d(2026, 2, 11), "  ", "ange orsaken");
    refused(&mut b, d(2026, 1, 1), REASON, "börjar redan");
    refused(&mut b, d(2025, 12, 20), REASON, "inga perioder före");
    refused(&mut b, d(2027, 1, 1), REASON, "1–18 månader");
    let agent = Actor::agent("agent");
    assert!(matches!(
        b.store
            .correct_fiscal_year_start(&agent, id, d(2026, 2, 11), REASON, &b.signer),
        Err(StoreError::NotAllowed(_))
    ));
    // En nyckel som inte är registrerad.
    let stranger = SoftwareSigner::from_seed([9; 32]);
    assert!(
        b.store
            .correct_fiscal_year_start(&b.human, id, d(2026, 2, 11), REASON, &stranger)
            .is_err()
    );
    assert_eq!(b.event_count(), events, "inget skrivs när det nekas");

    // Ett senare år börjar alltid dagen efter det förra.
    let next = b
        .store
        .add_fiscal_year(&b.human, d(2027, 1, 1), d(2027, 12, 31))
        .unwrap();
    let e = b
        .store
        .correct_fiscal_year_start(&b.human, next.id, d(2027, 2, 1), REASON, &b.signer)
        .unwrap_err();
    assert!(e.to_string().contains("bara det första"), "{e}");
}

#[test]
fn closing_entries_must_be_corrected_first() {
    let mut b = with_vouchers();
    b.set_today(d(2027, 1, 10));
    let closing = b.proposal(
        Series::B,
        d(2026, 12, 31),
        "Periodisering",
        vec![
            Line::debit(acc(5410), kr(10_000)),
            Line::credit(acc(2440), kr(10_000)),
        ],
    );
    b.post(&closing);
    let e = b
        .store
        .check_fiscal_year_start(b.year.id, d(2026, 2, 11))
        .unwrap_err();
    assert!(e.to_string().contains("bokslutsposter i serie B"), "{e}");
}

/// En rättning som skrivs förbi programmet, med en riktig kedja men utan
/// signatur, syns vid verifieringen.
#[test]
fn an_unsigned_correction_is_found() {
    let mut b = with_vouchers();
    b.store
        .correct_fiscal_year_start(&b.human, b.year.id, d(2026, 2, 11), REASON, &b.signer)
        .unwrap();
    let raw = b.raw();
    raw.execute_batch("DROP TRIGGER handelser_ingen_andring;")
        .unwrap();
    let changed = raw
        .execute(
            "UPDATE handelser SET nya = replace(nya, '2026-02-11', '2026-02-12') WHERE handling = ?1",
            [FISCAL_YEAR_START_CORRECTED],
        )
        .unwrap();
    assert_eq!(changed, 1);
    let report = b.store.verify().unwrap();
    let problems: Vec<String> = report.problems().map(|p| format!("{p:?}")).collect();
    assert!(
        problems
            .iter()
            .any(|p| p.contains("stämmer inte med sitt signerade beslut")),
        "{problems:?}"
    );
}
