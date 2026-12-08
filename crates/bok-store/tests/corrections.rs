//! Rättelser rättas en gång och stannar i originalets år (jämförelsen med
//! Accounted, december 2026).

mod common;

use bok_store::bok_core::voucher::Line;
use bok_store::bok_core::{PeriodStatus, Series};
use common::*;

fn close(b: &mut Book, label: &str) {
    let id = b.period_id(label);
    b.store
        .transition_period(&b.human, id, PeriodStatus::UnderReview, None)
        .unwrap();
    b.store
        .transition_period(&b.human, id, PeriodStatus::Closed, Some(&b.signer))
        .unwrap();
}

#[test]
fn a_voucher_is_corrected_once_and_a_wrong_correction_is_corrected_in_turn() {
    let mut b = book();
    let original = b.post_purchase(d(2026, 3, 2), "Papper", 10000);
    let first = b
        .store
        .propose_correction(&b.human, original.voucher_id, "dubbelbokförd", &[])
        .unwrap();

    let err = b
        .store
        .propose_correction(&b.human, original.voucher_id, "dubbelbokförd", &[])
        .unwrap_err();
    assert!(
        err.to_string().contains(&format!("förslag {first}")),
        "{err}"
    );

    let r1 = b.approve(first);
    let err = b
        .store
        .propose_correction(&b.human, original.voucher_id, "igen", &[])
        .unwrap_err();
    assert!(err.to_string().contains("redan rättad genom R1"), "{err}");

    let again = b
        .store
        .propose_correction(&b.human, r1.voucher_id, "var inte dubbelbokförd", &[])
        .unwrap();
    assert_eq!(b.approve(again).reference.to_string(), "R2");
    let tb = b.store.trial_balance(b.year.id).unwrap();
    assert_eq!(
        tb.iter().find(|r| r.account == acc(5410)).unwrap().closing,
        kr(10000),
        "originalet gäller igen, inte med omvänt tecken"
    );
    assert!(b.store.verify().unwrap().is_ok());
}

#[test]
fn the_database_also_refuses_a_second_correction() {
    // Spärren i schemat gäller hur raden än skrivs. Den kan inte nås utan att
    // först gå förbi kontrollerna ovan, så här prövas att den finns.
    let b = book();
    let sql: String = b
        .raw()
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'trigger' AND name = 'rattelser_en_gang'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(sql.contains("original_id = NEW.original_id"), "{sql}");
}

#[test]
fn a_correction_of_a_closed_month_stays_in_its_open_year() {
    let mut b = book();
    let original = b.post_purchase(d(2026, 2, 10), "Papper", 10000);
    close(&mut b, "2026-02");
    // Januari året efter: 2026 är inte avslutat, och 2027 finns inte ens än.
    b.set_today(d(2027, 1, 20));
    let proposal = b
        .store
        .propose_correction(&b.human, original.voucher_id, "dubbelbokförd", &[])
        .unwrap();
    let correction = b.approve(proposal);
    assert_eq!(correction.fiscal_year_id, b.year.id);
    assert_eq!(correction.period, "2026-12");
    assert_eq!(correction.date, d(2026, 12, 31));
    let decision = b.store.proposal(proposal).unwrap().decision.unwrap();
    assert!(decision.changes.unwrap().contains("2026-12"));
    assert!(b.store.verify().unwrap().is_ok());
}

#[test]
fn a_correction_skips_closed_months_after_the_original() {
    let mut b = book();
    let original = b.post_purchase(d(2026, 2, 10), "Papper", 10000);
    close(&mut b, "2026-02");
    close(&mut b, "2026-03");
    b.set_today(d(2026, 4, 5));
    let proposal = b
        .store
        .propose_correction(&b.human, original.voucher_id, "dubbelbokförd", &[])
        .unwrap();
    let correction = b.approve(proposal);
    assert_eq!(correction.period, "2026-04");
    assert_eq!(correction.date, d(2026, 4, 5));
}

#[test]
fn a_corrected_opening_balance_is_still_the_opening_balance() {
    let mut b = book();
    let ib = b.proposal(
        Series::I,
        d(2026, 1, 1),
        "Ingående balans",
        vec![
            Line::debit(acc(1930), kr(1_000_000)),
            Line::credit(acc(2081), kr(1_000_000)),
        ],
    );
    let i1 = b.post(&ib);
    b.post_purchase(d(2026, 2, 3), "Papper", 10000);

    let wrong_account = b
        .store
        .propose_correction(
            &b.human,
            i1.voucher_id,
            "fel belopp",
            &[
                Line::debit(acc(5410), kr(1_200_000)),
                Line::credit(acc(2081), kr(1_200_000)),
            ],
        )
        .unwrap_err();
    assert!(
        wrong_account.to_string().contains("5410"),
        "{wrong_account}"
    );

    let p = b
        .store
        .propose_correction(
            &b.human,
            i1.voucher_id,
            "fel belopp",
            &[
                Line::debit(acc(1930), kr(1_200_000)),
                Line::credit(acc(2081), kr(1_200_000)),
            ],
        )
        .unwrap();
    let r1 = b.approve(p);
    assert!(b.store.voucher(r1.voucher_id).unwrap().opening);

    let tb = b.store.trial_balance(b.year.id).unwrap();
    let bank = tb.iter().find(|r| r.account == acc(1930)).unwrap();
    assert_eq!(
        bank.opening,
        kr(1_200_000),
        "rättelsen hör till ingående balans"
    );
    assert_eq!(bank.debit, kr(0));
    assert_eq!(bank.credit, kr(10000), "bara årets köp är en rörelse");
    assert_eq!(bank.closing, kr(1_190_000));

    let ledger = b.store.ledger(b.year.id, Some(acc(1930))).unwrap();
    assert_eq!(ledger[0].opening, kr(1_200_000));
    assert_eq!(ledger[0].entries.len(), 1);
    assert_eq!(
        b.store.account_balance(acc(1930), d(2026, 1, 1)).unwrap(),
        kr(1_200_000)
    );
}
