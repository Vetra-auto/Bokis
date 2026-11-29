//! Årsredovisningens texter som händelser per räkenskapsår.

mod common;

use bok_store::{ANNUAL_REPORT_TEXT_SET, Actor, StoreError};
use common::*;
use serde_json::json;

#[test]
fn the_latest_text_applies_per_year() {
    let mut b = book();
    let year = b.year.id;
    assert_eq!(b.store.annual_report_text(year).unwrap(), None);
    let first = json!({"sate": "Exempelstad", "verksamhet": "Programvara."});
    let second = json!({"sate": "Exempelstad", "verksamhet": "Programvara och konsulttjänster."});
    b.store
        .set_annual_report_text(&b.human, year, &first)
        .unwrap();
    let seq = b
        .store
        .set_annual_report_text(&b.human, year, &second)
        .unwrap();
    let current = b.store.annual_report_text(year).unwrap().unwrap();
    assert_eq!((current.text, current.event_seq), (second.clone(), seq));
    let event = b.store.events(Some(1)).unwrap().remove(0);
    assert_eq!(event.action, ANNUAL_REPORT_TEXT_SET);
    assert!(event.old_values.unwrap().contains("Programvara."));
    let report = b.store.verify().unwrap();
    assert!(
        report.is_ok(),
        "{:?}",
        report.problems().collect::<Vec<_>>()
    );
}

#[test]
fn only_a_human_an_object_a_year_and_a_change() {
    let mut b = book();
    let year = b.year.id;
    let text = json!({"sate": "Exempelstad"});
    let agent = b
        .store
        .set_annual_report_text(&Actor::agent("agent"), year, &text);
    assert!(matches!(agent, Err(StoreError::NotAllowed(_))), "{agent:?}");
    assert!(
        b.store
            .set_annual_report_text(&b.human, year, &json!([1]))
            .is_err()
    );
    assert!(
        b.store
            .set_annual_report_text(&b.human, 999, &text)
            .is_err()
    );
    b.store
        .set_annual_report_text(&b.human, year, &text)
        .unwrap();
    let same = b.store.set_annual_report_text(&b.human, year, &text);
    assert!(matches!(same, Err(StoreError::Invalid(_))), "{same:?}");
}
