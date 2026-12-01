//! Hela vägen mot en lokal tidsstämpeltjänst med egen testrot: förfrågan,
//! svar, tolkning och verifiering, och att fel hash och fel rot nekas.

#![allow(clippy::unwrap_used)]

use bok_tidsstampel::test_tsa::TestTsa;
use bok_tidsstampel::{inspect, stamp, verify, verify_any};

const DIGEST: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const OTHER: &str = "60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752";

#[test]
fn a_stamp_is_granted_and_verifies_offline() {
    let Some(tsa) = TestTsa::start() else {
        eprintln!("openssl saknas; hoppar över testet");
        return;
    };
    let root = tsa.root_certificate();
    let s = stamp(tsa.url(), DIGEST, std::slice::from_ref(&root)).unwrap();
    assert!(s.info.granted, "{:?}", s.info);
    assert_eq!(s.info.digest_hex, DIGEST);
    assert_eq!(s.info.hash_algorithm, "sha256");
    assert!(!s.info.time.is_empty());
    assert_eq!(inspect(&s.response).unwrap(), s.info);
    verify(&s.response, DIGEST, &root).unwrap();
    // Fel hash nekas.
    assert!(verify(&s.response, OTHER, &root).is_err());
    // En annan rot nekas.
    let Some(other) = TestTsa::start() else {
        return;
    };
    assert!(verify(&s.response, DIGEST, &other.root_certificate()).is_err());
    // Utan rot sparas svaret ändå efter kontrollen av hashen.
    let s2 = stamp(tsa.url(), OTHER, &[]).unwrap();
    assert_eq!(s2.info.digest_hex, OTHER);
    assert_ne!(s.info.serial, s2.info.serial);
}

#[test]
fn a_service_that_is_not_there_gives_an_error() {
    let err = stamp("http://127.0.0.1:9/tsr", DIGEST, &[]).unwrap_err();
    assert!(err.to_string().contains("tidsstämpeltjänsten"), "{err}");
}

#[test]
fn each_answer_verifies_against_its_own_root() {
    let (Some(a), Some(b)) = (TestTsa::start(), TestTsa::start()) else {
        eprintln!("openssl saknas; hoppar över testet");
        return;
    };
    let roots = vec![a.root_certificate(), b.root_certificate()];
    let from_a = stamp(a.url(), DIGEST, &roots).unwrap();
    let from_b = stamp(b.url(), DIGEST, &roots).unwrap();
    assert_eq!(
        verify_any(&from_a.response, DIGEST, &roots).unwrap(),
        roots[0]
    );
    assert_eq!(
        verify_any(&from_b.response, DIGEST, &roots).unwrap(),
        roots[1]
    );
    // Med bara A:s rot går B:s svar inte igenom, och stämplingen nekas.
    assert!(verify_any(&from_b.response, DIGEST, &roots[..1]).is_err());
    assert!(stamp(b.url(), DIGEST, &roots[..1]).is_err());
}
