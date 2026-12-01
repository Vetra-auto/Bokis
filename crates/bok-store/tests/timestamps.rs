//! Tidsstämplar som händelser: bara på en hash som finns i kedjan.

mod common;

use bok_store::{Actor, StoreError, TIMESTAMP_CREATED};
use common::*;

#[test]
fn a_timestamp_is_kept_for_a_hash_in_the_chain() {
    let mut b = book();
    let (seq, hash) = b.store.chain_head().unwrap();
    let id = b
        .store
        .record_timestamp(
            &b.human,
            seq,
            &hash,
            "http://tsa.example/",
            "Dec  1 10:00:00 2026 GMT",
            b"svar",
        )
        .unwrap();
    let all = b.store.timestamps().unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!((all[0].event_seq, all[0].stamped_seq), (id, seq));
    assert_eq!(all[0].hash, hash);
    assert_eq!(all[0].response, b"svar");
    assert_eq!(
        b.store.events(Some(1)).unwrap()[0].action,
        TIMESTAMP_CREATED
    );
    // Tidsstämpelns egen händelse blir kedjans nya topp.
    assert_eq!(b.store.chain_head().unwrap().0, id);
    let report = b.store.verify().unwrap();
    assert!(
        report.is_ok(),
        "{:?}",
        report.problems().collect::<Vec<_>>()
    );
}

#[test]
fn wrong_hashes_agents_and_empty_answers_are_refused() {
    let mut b = book();
    let (seq, hash) = b.store.chain_head().unwrap();
    let wrong = b
        .store
        .record_timestamp(&b.human, seq, &"0".repeat(64), "http://t/", "t", b"x");
    assert!(matches!(wrong, Err(StoreError::Invalid(_))), "{wrong:?}");
    let missing = b
        .store
        .record_timestamp(&b.human, 9_999, &hash, "http://t/", "t", b"x");
    assert!(missing.is_err());
    let agent =
        b.store
            .record_timestamp(&Actor::agent("agent"), seq, &hash, "http://t/", "t", b"x");
    assert!(matches!(agent, Err(StoreError::NotAllowed(_))), "{agent:?}");
    assert!(
        b.store
            .record_timestamp(&b.human, seq, &hash, "http://t/", "t", b"")
            .is_err()
    );
    // Ett schemalagt jobb kör som system.
    b.store
        .record_timestamp(
            &Actor::system("bok-tidsstampel"),
            seq,
            &hash,
            "http://t/",
            "t",
            b"x",
        )
        .unwrap();
}
