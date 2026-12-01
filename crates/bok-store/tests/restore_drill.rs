//! Återläsningsövningen som händelse: godkänd och underkänd, och den senaste godkända.

mod common;

use bok_store::{Actor, DrillOutcome, RESTORE_DRILL, StoreError};
use common::*;

fn outcome(b: &Book, problems: Vec<String>) -> DrillOutcome {
    let (seq, hash) = b.store.chain_head().unwrap();
    DrillOutcome {
        backup: "/mnt/kopia/kopior/2026-12-01T02-30-00Z".into(),
        created: "2026-12-01T02:30:00Z".into(),
        head_seq: Some(seq),
        head_hash: Some(hash),
        documents: 2,
        timestamps: 1,
        problems,
    }
}

#[test]
fn drills_are_kept_and_the_last_passed_is_found() {
    let mut b = book();
    assert!(b.store.last_passed_restore_drill().unwrap().is_none());
    let system = Actor::system("bok-kopia-ova");
    let ok = outcome(&b, vec![]);
    let first = b.store.record_restore_drill(&system, &ok).unwrap();
    let bad = outcome(&b, vec!["kopian är äldre än ett dygn".into()]);
    let second = b.store.record_restore_drill(&system, &bad).unwrap();
    let all = b.store.restore_drills().unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].outcome, ok);
    assert!(!all[1].outcome.passed());
    assert_eq!(all[1].event_seq, second);
    assert_eq!(all[0].actor, "bok-kopia-ova");
    // Den senaste godkända är den första, inte den underkända efter den.
    let last = b.store.last_passed_restore_drill().unwrap().unwrap();
    assert_eq!(last.event_seq, first);
    let events = b.store.events(Some(1)).unwrap();
    assert_eq!(events[0].action, RESTORE_DRILL);
    let report = b.store.verify().unwrap();
    assert!(
        report.is_ok(),
        "{:?}",
        report.problems().collect::<Vec<_>>()
    );
}

#[test]
fn a_drill_without_a_copy_did_not_pass_and_agents_cannot_record() {
    let mut b = book();
    let none = DrillOutcome {
        problems: vec!["ingen kopia".into()],
        ..Default::default()
    };
    assert!(!none.passed());
    // Utan kedjans topp går den inte igenom, även utan problem.
    assert!(!DrillOutcome::default().passed());
    b.store
        .record_restore_drill(&Actor::system("bok-kopia-ova"), &none)
        .unwrap();
    assert!(b.store.last_passed_restore_drill().unwrap().is_none());
    let ok = outcome(&b, vec![]);
    let err = b
        .store
        .record_restore_drill(&Actor::agent("agent"), &ok)
        .unwrap_err();
    assert!(matches!(err, StoreError::NotAllowed(_)), "{err:?}");
}

#[test]
fn event_hashes_are_read_by_number() {
    let b = book();
    let (seq, hash) = b.store.chain_head().unwrap();
    assert_eq!(b.store.event_hash(seq).unwrap(), Some(hash));
    assert_eq!(b.store.event_hash(seq + 100).unwrap(), None);
}
