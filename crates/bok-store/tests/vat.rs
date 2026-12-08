//! Momsrapporten: summor per ruta ur kontoplanens momskoder, med blankettens
//! tecken, ruta 49 framräknad och momsavräkningen bortlämnad.

mod common;

use bok_store::bok_core::Series;
use bok_store::bok_core::voucher::Line;
use bok_store::{AccountChange, Actor};
use common::*;

fn with_vat_codes(b: &mut Book) {
    let change = |n: i64, name: &str, code: Option<&str>| AccountChange {
        number: acc(n),
        name: name.into(),
        active: true,
        sru: None,
        vat_code: code.map(str::to_string),
    };
    b.store
        .change_chart(
            &b.human,
            d(2026, 1, 1),
            &[
                change(3010, "Försäljning", Some("05")),
                change(2611, "Utgående moms 25 %", Some("10")),
                change(2641, "Debiterad ingående moms", Some("48")),
                change(2650, "Redovisningskonto för moms", Some("49")),
                change(6570, "Bankkostnader", Some("99")),
            ],
            &b.signer,
        )
        .unwrap();
}

#[test]
fn boxes_signs_and_box_49() {
    let mut b = book();
    with_vat_codes(&mut b);
    let sale = b.proposal(
        Series::A,
        d(2026, 3, 5),
        "Försäljning",
        vec![
            Line::debit(acc(1930), kr(125_000)),
            Line::credit(acc(3010), kr(100_000)),
            Line::credit(acc(2611), kr(25_000)),
        ],
    );
    b.post(&sale);
    let purchase = b.proposal(
        Series::A,
        d(2026, 3, 6),
        "Inköp",
        vec![
            Line::debit(acc(5410), kr(80_000)),
            Line::debit(acc(2641), kr(20_000)),
            Line::credit(acc(1930), kr(100_000)),
        ],
    );
    b.post(&purchase);
    // Momsavräkningen nollar momskontona men ska inte påverka rapporten.
    let settlement = b.proposal(
        Series::A,
        d(2026, 3, 31),
        "Momsavräkning mars",
        vec![
            Line::debit(acc(2611), kr(25_000)),
            Line::credit(acc(2641), kr(20_000)),
            Line::credit(acc(2650), kr(5_000)),
        ],
    );
    b.post(&settlement);
    // Utanför perioden.
    b.post_purchase(d(2026, 4, 2), "April", 10_000);

    let report = b.store.vat_report(d(2026, 3, 1), d(2026, 3, 31)).unwrap();
    let amounts: Vec<(&str, i64)> = report
        .boxes
        .iter()
        .map(|x| (x.code.as_str(), x.amount.ore()))
        .collect();
    assert_eq!(
        amounts,
        vec![
            ("05", 100_000),
            ("10", 25_000),
            ("48", 20_000),
            ("49", 5_000)
        ]
    );
    assert_eq!(report.to_pay, kr(5_000));
    assert_eq!(report.settlements, 1);
    assert!(report.unknown_codes.is_empty());
    assert_eq!(report.boxes[0].accounts, vec![(acc(3010), kr(100_000))]);
}

#[test]
fn refunds_unknown_codes_and_empty_periods() {
    let mut b = book();
    with_vat_codes(&mut b);
    let purchase = b.proposal(
        Series::A,
        d(2026, 3, 6),
        "Inköp",
        vec![
            Line::debit(acc(5410), kr(80_000)),
            Line::debit(acc(2641), kr(20_000)),
            Line::credit(acc(1930), kr(100_000)),
        ],
    );
    b.post(&purchase);
    b.post(&b.purchase(d(2026, 3, 7), "Avgift", 6570, 500));
    let report = b.store.vat_report(d(2026, 3, 1), d(2026, 3, 31)).unwrap();
    assert_eq!(report.to_pay, kr(-20_000), "moms att få tillbaka");
    assert_eq!(report.unknown_codes, vec![("99".to_string(), acc(6570))]);

    let empty = b.store.vat_report(d(2026, 5, 1), d(2026, 5, 31)).unwrap();
    assert_eq!(empty.boxes.len(), 1, "bara ruta 49");
    assert_eq!(empty.to_pay, kr(0));
    assert!(b.store.vat_report(d(2026, 5, 31), d(2026, 5, 1)).is_err());
}

/// Konton med momskod för vinstmarginalbeskattning och trepartshandel. Numren
/// är påhittade för testet; i en riktig kontoplan sätter du koden på dina
/// egna konton.
fn with_margin_and_triangle_codes(b: &mut Book) {
    let change = |n: i64, name: &str, code: &str| AccountChange {
        number: acc(n),
        name: name.into(),
        active: true,
        sru: None,
        vat_code: Some(code.into()),
    };
    b.store
        .change_chart(
            &b.human,
            d(2026, 1, 1),
            &[
                change(2611, "Utgående moms 25 %", "10"),
                change(3021, "Försäljning, vinstmarginalbeskattning", "07"),
                change(4021, "Inköp, vinstmarginalbeskattning", "07"),
                change(3046, "Försäljning, trepartshandel", "38"),
                change(4046, "Inköp, trepartshandel", "37"),
            ],
            &b.signer,
        )
        .unwrap();
}

#[test]
fn margin_scheme_reports_the_margin_without_vat() {
    let mut b = book();
    with_margin_and_triangle_codes(&mut b);
    // Köpt begagnat för 6 000 kr, sålt för 10 000 kr: marginalen 4 000 kr
    // innehåller 800 kr moms, så beskattningsunderlaget är 3 200 kr.
    b.post(&b.proposal(
        Series::A,
        d(2026, 3, 2),
        "Inköp av begagnad cykel",
        vec![
            Line::debit(acc(4021), kr(600_000)),
            Line::credit(acc(1930), kr(600_000)),
        ],
    ));
    b.post(&b.proposal(
        Series::A,
        d(2026, 3, 9),
        "Försäljning av begagnad cykel",
        vec![
            Line::debit(acc(1930), kr(1_000_000)),
            Line::credit(acc(3021), kr(920_000)),
            Line::credit(acc(2611), kr(80_000)),
        ],
    ));
    let report = b.store.vat_report(d(2026, 3, 1), d(2026, 3, 31)).unwrap();
    let amounts: Vec<(&str, i64)> = report
        .boxes
        .iter()
        .map(|x| (x.code.as_str(), x.amount.ore()))
        .collect();
    assert_eq!(
        amounts,
        vec![("07", 320_000), ("10", 80_000), ("49", 80_000)]
    );
    assert!(report.notes.is_empty(), "{:?}", report.notes);
    assert_eq!(
        report.boxes[0].accounts,
        vec![(acc(3021), kr(920_000)), (acc(4021), kr(-600_000))]
    );

    // En period med bara inköp ger negativ marginal: ruta 07 blir 0.
    b.post(&b.proposal(
        Series::A,
        d(2026, 4, 2),
        "Inköp av begagnad soffa",
        vec![
            Line::debit(acc(4021), kr(150_000)),
            Line::credit(acc(1930), kr(150_000)),
        ],
    ));
    let april = b.store.vat_report(d(2026, 4, 1), d(2026, 4, 30)).unwrap();
    assert_eq!(april.boxes[0].code, "07");
    assert_eq!(april.boxes[0].amount, kr(0));
    assert_eq!(
        april.notes,
        vec![
            "Vinstmarginalen i perioden är negativ (-1 500,00 kr). Ruta 07 redovisas då som 0 kr."
                .to_string()
        ]
    );
    assert_eq!(april.to_pay, kr(0));
}

#[test]
fn triangulation_has_no_output_vat_and_a_reminder() {
    let mut b = book();
    with_margin_and_triangle_codes(&mut b);
    b.post(&b.proposal(
        Series::A,
        d(2026, 3, 2),
        "Inköp från tysk leverantör, levererat direkt till kund i Finland",
        vec![
            Line::debit(acc(4046), kr(500_000)),
            Line::credit(acc(1930), kr(500_000)),
        ],
    ));
    b.post(&b.proposal(
        Series::A,
        d(2026, 3, 3),
        "Försäljning till finsk kund, trepartshandel",
        vec![
            Line::debit(acc(1930), kr(600_000)),
            Line::credit(acc(3046), kr(600_000)),
        ],
    ));
    let report = b.store.vat_report(d(2026, 3, 1), d(2026, 3, 31)).unwrap();
    let amounts: Vec<(&str, i64)> = report
        .boxes
        .iter()
        .map(|x| (x.code.as_str(), x.amount.ore()))
        .collect();
    assert_eq!(amounts, vec![("37", 500_000), ("38", 600_000), ("49", 0)]);
    assert_eq!(report.to_pay, kr(0));
    assert_eq!(report.notes.len(), 1);
    assert!(report.notes[0].contains("periodiska sammanställningen"));
}

#[test]
fn boxes_are_declared_in_whole_kronor_and_box_49_follows_them() {
    let mut b = book();
    with_vat_codes(&mut b);
    let sale = b.proposal(
        Series::A,
        d(2026, 3, 5),
        "Försäljning",
        vec![
            Line::debit(acc(1930), kr(625_450)),
            Line::credit(acc(3010), kr(500_360)),
            Line::credit(acc(2611), kr(125_090)),
        ],
    );
    b.post(&sale);
    let purchase = b.proposal(
        Series::A,
        d(2026, 3, 6),
        "Inköp",
        vec![
            Line::debit(acc(5410), kr(80_040)),
            Line::debit(acc(2641), kr(20_010)),
            Line::credit(acc(1930), kr(100_050)),
        ],
    );
    b.post(&purchase);
    let report = b.store.vat_report(d(2026, 3, 1), d(2026, 3, 31)).unwrap();
    let declared: Vec<(&str, i64, i64)> = report
        .boxes
        .iter()
        .map(|x| (x.code.as_str(), x.amount.ore(), x.exact.ore()))
        .collect();
    assert_eq!(
        declared,
        vec![
            ("05", 500_300, 500_360),
            ("10", 125_000, 125_090),
            ("48", 20_000, 20_010),
            ("49", 105_000, 105_080),
        ]
    );
    assert_eq!(report.to_pay, kr(105_000), "1 250 − 200 kr, inte 1 050,80");
    assert_eq!(report.exact_to_pay, kr(105_080));
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("öresavrundning") && n.contains("0,80")),
        "{:?}",
        report.notes
    );
}

/// Fler konton: skattekontot, en momsfordran, öresavrundningen, en
/// tjänsteförsäljning till EU med ruta 39 och ett försäljningskonto utan kod.
fn with_more_accounts(b: &mut Book) {
    let change = |n: i64, name: &str, code: Option<&str>| AccountChange {
        number: acc(n),
        name: name.into(),
        active: true,
        sru: None,
        vat_code: code.map(str::to_string),
    };
    b.store
        .change_chart(
            &b.human,
            d(2026, 1, 1),
            &[
                change(1630, "Skattekonto", None),
                change(1650, "Momsfordran", None),
                change(3740, "Öresavrundning", None),
                change(3044, "Tjänster till EU", Some("39")),
                change(3011, "Försäljning utan kod", None),
            ],
            &b.signer,
        )
        .unwrap();
}

#[test]
fn a_settlement_against_the_tax_account_is_recognised() {
    let mut b = book();
    with_vat_codes(&mut b);
    with_more_accounts(&mut b);
    b.post(&b.proposal(
        Series::A,
        d(2026, 3, 5),
        "Försäljning",
        vec![
            Line::debit(acc(1930), kr(125_000)),
            Line::credit(acc(3010), kr(100_000)),
            Line::credit(acc(2611), kr(25_000)),
        ],
    ));
    // Avräkningen direkt mot skattekontot, med öresavrundning, utan 2650.
    b.post(&b.proposal(
        Series::A,
        d(2026, 3, 31),
        "Momsavräkning mars",
        vec![
            Line::debit(acc(2611), kr(25_000)),
            Line::credit(acc(1630), kr(24_950)),
            Line::credit(acc(3740), kr(50)),
        ],
    ));
    let report = b.store.vat_report(d(2026, 3, 1), d(2026, 3, 31)).unwrap();
    assert_eq!(report.settlements, 1);
    assert_eq!(report.to_pay, kr(25_000));
    // En försäljning som betalas från skattekontot är ingen avräkning: den har underlag.
    b.post(&b.proposal(
        Series::A,
        d(2026, 4, 5),
        "Kvittning",
        vec![
            Line::debit(acc(1650), kr(12_500)),
            Line::credit(acc(3010), kr(10_000)),
            Line::credit(acc(2611), kr(2_500)),
        ],
    ));
    let april = b.store.vat_report(d(2026, 4, 1), d(2026, 4, 30)).unwrap();
    assert_eq!(april.settlements, 0);
    assert_eq!(april.to_pay, kr(2_500));
}

#[test]
fn uncoded_accounts_pair_checks_and_the_ec_sales_list_are_reported() {
    let mut b = book();
    with_vat_codes(&mut b);
    with_more_accounts(&mut b);
    // Försäljning på ett konto utan momskod, och moms utan underlag.
    b.post(&b.proposal(
        Series::A,
        d(2026, 3, 5),
        "Försäljning",
        vec![
            Line::debit(acc(1930), kr(125_000)),
            Line::credit(acc(3011), kr(100_000)),
            Line::credit(acc(2611), kr(25_000)),
        ],
    ));
    // Tjänst till ett annat EU-land.
    b.post(&b.proposal(
        Series::A,
        d(2026, 3, 6),
        "Konsulttjänst Tyskland",
        vec![
            Line::debit(acc(1930), kr(50_000)),
            Line::credit(acc(3044), kr(50_000)),
        ],
    ));
    let report = b.store.vat_report(d(2026, 3, 1), d(2026, 3, 31)).unwrap();
    assert_eq!(report.uncoded, vec![(acc(3011), kr(-100_000))]);
    let notes = report.notes.join("\n");
    assert!(
        notes.contains("3011") && notes.contains("ingen momskod"),
        "{notes}"
    );
    assert!(notes.contains("Ruta 10–12 har moms"), "{notes}");
    assert!(
        notes.contains("ruta 39") && notes.contains("tjänsteförsäljning"),
        "{notes}"
    );

    // Moms som är mer än 25 % av underlaget.
    b.post(&b.proposal(
        Series::A,
        d(2026, 4, 5),
        "Försäljning med för mycket moms",
        vec![
            Line::debit(acc(1930), kr(140_000)),
            Line::credit(acc(3010), kr(100_000)),
            Line::credit(acc(2611), kr(40_000)),
        ],
    ));
    let april = b.store.vat_report(d(2026, 4, 1), d(2026, 4, 30)).unwrap();
    assert!(
        april.notes.iter().any(|n| n.contains("mer än 25 %")),
        "{:?}",
        april.notes
    );
}

#[test]
fn a_declared_period_warns_when_the_books_change() {
    let mut b = book();
    with_vat_codes(&mut b);
    let sale = |amount: i64| {
        vec![
            Line::debit(acc(1930), kr(amount * 5 / 4)),
            Line::credit(acc(3010), kr(amount)),
            Line::credit(acc(2611), kr(amount / 4)),
        ]
    };
    b.post(&b.proposal(Series::A, d(2026, 3, 5), "Försäljning", sale(100_000)));
    let declared = b
        .store
        .record_vat_declaration(&b.human, d(2026, 3, 1), d(2026, 3, 31))
        .unwrap();
    assert_eq!(declared.boxes.get("49"), Some(&25_000));
    assert!(
        b.store
            .record_vat_declaration(&Actor::agent("agent"), d(2026, 3, 1), d(2026, 3, 31))
            .is_err(),
        "agenten registrerar inga deklarationer"
    );
    let report = b.store.vat_report(d(2026, 3, 1), d(2026, 3, 31)).unwrap();
    assert!(report.declared.is_some());
    assert!(report.changed_since_declared.is_empty());
    assert!(b.store.changed_vat_declarations().unwrap().is_empty());

    // En försäljning till i mars, efter deklarationen.
    b.post(&b.proposal(Series::A, d(2026, 3, 20), "Sen faktura", sale(20_000)));
    let report = b.store.vat_report(d(2026, 3, 1), d(2026, 3, 31)).unwrap();
    assert_eq!(
        report.changed_since_declared,
        vec![
            ("05".to_string(), kr(100_000), kr(120_000)),
            ("10".to_string(), kr(25_000), kr(30_000)),
            ("49".to_string(), kr(25_000), kr(30_000)),
        ]
    );
    assert!(report.notes.iter().any(|n| n.contains("rättelse")));
    let verify = b.store.verify().unwrap();
    assert!(verify.is_ok());
    let warnings: Vec<&String> = verify.checks.iter().flat_map(|c| &c.warnings).collect();
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("2026-03-01 – 2026-03-31")
                && w.contains("bok moms 2026-03 --deklarerad")),
        "{warnings:?}"
    );

    // Rättelsen registreras; då stämmer perioden igen.
    b.store
        .record_vat_declaration(&b.human, d(2026, 3, 1), d(2026, 3, 31))
        .unwrap();
    assert!(b.store.changed_vat_declarations().unwrap().is_empty());
}
