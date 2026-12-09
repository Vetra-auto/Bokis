//! Bokslutsförslagen mot en riktig databas: avskrivningar, avyttring,
//! periodisering och skatt blir förslag i serie B och bokförs först när
//! granskaren godkänner dem.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use chrono::{NaiveDate, TimeZone, Utc};

use bok_bokslut::accrual::{Accrual, AccrualKind};
use bok_bokslut::{depreciation, disposal, excess, reserve, tax};
use bok_core::signature::SoftwareSigner;
use bok_core::voucher::Line;
use bok_core::{AccountNumber, Money, Series};
use bok_inventarier::{AssetAccounts, Disposal, DisposalAccounts, DisposalKind, NewAsset};
use bok_store::{AccountChange, Actor, FiscalYear, NewBook, NewProposal, Provenance, Store};

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

fn acc(n: i64) -> AccountNumber {
    AccountNumber::new(n).unwrap()
}

fn kr(k: i64) -> Money {
    Money::from_ore(k * 100)
}

struct Book {
    store: Store,
    _dir: tempfile::TempDir,
    signer: SoftwareSigner,
    human: Actor,
    year: FiscalYear,
}

fn book() -> Book {
    book_with(&[
        (d(2026, 4, 27), d(2026, 12, 31)),
        (d(2027, 1, 1), d(2027, 12, 31)),
    ])
}

/// En bokföring med räkenskapsåren `years`; `Book::year` är det första.
fn book_with(years: &[(NaiveDate, NaiveDate)]) -> Book {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bokis.db");
    let signer = SoftwareSigner::from_seed([7; 32]);
    let clock = std::sync::Mutex::new(Utc.with_ymd_and_hms(2027, 1, 15, 12, 0, 0).unwrap());
    let mut store = Store::create_with_clock(
        &path,
        "bok-bokslut-test",
        NewBook {
            company_name: "Provbolaget AB",
            org_number: "559000-0005",
            key_name: "granskare",
            public_key: &signer.public_key_openssh(),
            signer: &signer,
            security_level: bok_core::security::SecurityLevel::Software,
        },
        Box::new(move || {
            let mut t = clock.lock().unwrap();
            *t += chrono::Duration::seconds(1);
            *t
        }),
    )
    .unwrap();
    let human = Actor::human("granskare");
    let added: Vec<FiscalYear> = years
        .iter()
        .map(|(start, end)| store.add_fiscal_year(&human, *start, *end).unwrap())
        .collect();
    let year = added[0];
    let chart: Vec<AccountChange> = [
        (1220, "Inventarier och verktyg"),
        (1229, "Ackumulerade avskrivningar på inventarier"),
        (1790, "Övriga förutbetalda kostnader och upplupna intäkter"),
        (1930, "Företagskonto"),
        (2081, "Aktiekapital"),
        (2125, "Periodiseringsfond 2025"),
        (2126, "Periodiseringsfond 2026"),
        (2136, "Periodiseringsfond 2026 – nr 2"),
        (
            2153,
            "Ackumulerade överavskrivningar på maskiner respektive inventarier",
        ),
        (2512, "Beräknad inkomstskatt"),
        (2611, "Utgående moms på försäljning inom Sverige, 25 %"),
        (2990, "Övriga upplupna kostnader och förutbetalda intäkter"),
        (3001, "Försäljning inom Sverige, 25 % moms"),
        (3973, "Vinst vid avyttring av maskiner och inventarier"),
        (6072, "Representation, ej avdragsgill"),
        (6310, "Företagsförsäkringar"),
        (7832, "Avskrivningar på inventarier och verktyg"),
        (7973, "Förlust vid avyttring av maskiner och inventarier"),
        (8811, "Avsättning till periodiseringsfond"),
        (
            8853,
            "Förändring av överavskrivningar, maskiner respektive inventarier",
        ),
        (8910, "Skatt som belastar årets resultat"),
    ]
    .into_iter()
    .map(|(n, name)| AccountChange {
        number: acc(n),
        name: name.into(),
        active: true,
        sru: None,
        vat_code: None,
    })
    .collect();
    store
        .change_chart(&human, years[0].0, &chart, &signer)
        .unwrap();
    Book {
        store,
        _dir: dir,
        signer,
        human,
        year,
    }
}

impl Book {
    fn post(&mut self, date: NaiveDate, text: &str, lines: Vec<Line>) {
        let id = self
            .store
            .create_proposal(
                &self.human,
                &NewProposal {
                    series: Series::A,
                    date,
                    description: text.into(),
                    counterparty: None,
                    lines,
                    attachments: vec![],
                    idempotency_key: None,
                    provenance: Provenance::default(),
                },
            )
            .unwrap();
        self.approve(id);
    }

    fn approve(&mut self, id: i64) {
        self.store.approve(&self.human, id, &self.signer).unwrap();
    }

    fn balance(&self, n: i64) -> Money {
        self.store.account_balance(acc(n), self.year.end).unwrap()
    }

    fn laptop(&mut self) -> i64 {
        self.post(
            d(2026, 5, 12),
            "Dator",
            vec![
                Line::debit(acc(1220), kr(36_000)),
                Line::credit(acc(1930), kr(36_000)),
            ],
        );
        self.store
            .register_asset(
                &self.human,
                &NewAsset {
                    description: "Bärbar dator".into(),
                    acquired: d(2026, 5, 12),
                    cost: kr(36_000),
                    life_months: 36,
                    depreciation_start: d(2026, 5, 1),
                    residual: Money::ZERO,
                    accounts: AssetAccounts {
                        asset: acc(1220),
                        accumulated: acc(1229),
                        expense: acc(7832),
                    },
                },
                None,
            )
            .unwrap()
    }
}

#[test]
fn depreciation_is_a_proposal_until_approved_and_only_once() {
    let mut b = book();
    b.laptop();
    let year = b.year;
    let (proposed, rows) =
        depreciation::propose_depreciation(&mut b.store, &b.human, &year, Provenance::default())
            .unwrap();
    assert_eq!(rows[0].amount, kr(8_000));
    assert!(proposed.notes.is_empty(), "{:?}", proposed.notes);
    assert_eq!(b.store.proposal(proposed.id).unwrap().series, Series::B);
    // Inget är bokfört förrän granskaren godkänner.
    assert_eq!(b.balance(1229), Money::ZERO);
    // Samma förslag igen ger samma id.
    let (again, _) =
        depreciation::propose_depreciation(&mut b.store, &b.human, &year, Provenance::default())
            .unwrap();
    assert_eq!(again.id, proposed.id);
    b.approve(proposed.id);
    assert_eq!(b.balance(1229), kr(-8_000));
    assert_eq!(b.balance(7832), kr(8_000));
    let checks = depreciation::reconcile(&b.store, &year).unwrap();
    assert!(
        checks.iter().all(|c| c.difference().is_zero()),
        "{checks:?}"
    );
    // Bokförda: inget nytt förslag.
    assert!(
        depreciation::propose_depreciation(&mut b.store, &b.human, &year, Provenance::default())
            .is_err()
    );
}

#[test]
fn an_agent_may_propose_depreciation_but_not_approve_it() {
    let mut b = book();
    b.laptop();
    let year = b.year;
    let agent = Actor::agent("agent");
    let (p, _) =
        depreciation::propose_depreciation(&mut b.store, &agent, &year, Provenance::default())
            .unwrap();
    assert!(b.store.approve(&agent, p.id, &b.signer).is_err());
}

#[test]
fn selling_an_asset() {
    let mut b = book();
    let id = b.laptop();
    let sold = Disposal {
        date: d(2026, 11, 20),
        kind: DisposalKind::Sold { price: kr(30_000) },
        note: Some("Såld till Exempel AB".into()),
    };
    let accounts = DisposalAccounts {
        payment: acc(1930),
        output_vat: acc(2611),
        gain: acc(3973),
        loss: acc(7973),
    };
    let (proposed, voucher) = disposal::dispose(
        &mut b.store,
        &b.human,
        id,
        &sold,
        kr(7_500),
        &accounts,
        Provenance::default(),
    )
    .unwrap()
    .unwrap();
    // Maj–oktober: 6 000 avskrivet, bokfört värde 30 000, ingen vinst.
    assert_eq!(voucher.depreciation_this_year, kr(6_000));
    assert_eq!(voucher.result, Money::ZERO);
    b.approve(proposed.id);
    assert_eq!(b.balance(1220), Money::ZERO);
    assert_eq!(b.balance(1229), Money::ZERO);
    assert_eq!(b.balance(1930), kr(-36_000 + 37_500));
    assert!(b.store.asset(id).unwrap().disposal.is_some());
    // Ett sålt inventarium skrivs inte av vid årets slut.
    let year = b.year;
    assert!(
        depreciation::propose_depreciation(&mut b.store, &b.human, &year, Provenance::default())
            .is_err()
    );
}

#[test]
fn selling_after_the_years_depreciation_is_booked_does_not_book_it_again() {
    let mut b = book();
    let id = b.laptop();
    let year = b.year;
    let (p, _) =
        depreciation::propose_depreciation(&mut b.store, &b.human, &year, Provenance::default())
            .unwrap();
    b.approve(p.id);
    assert_eq!(b.balance(7832), kr(8_000));
    // Försäljningen 20 november registreras först efter årets avskrivning.
    let sold = Disposal {
        date: d(2026, 11, 20),
        kind: DisposalKind::Sold { price: kr(30_000) },
        note: None,
    };
    let accounts = DisposalAccounts {
        payment: acc(1930),
        output_vat: acc(2611),
        gain: acc(3973),
        loss: acc(7973),
    };
    let (proposed, voucher) = disposal::dispose(
        &mut b.store,
        &b.human,
        id,
        &sold,
        kr(7_500),
        &accounts,
        Provenance::default(),
    )
    .unwrap()
    .unwrap();
    // Planen fram till avgången är maj–oktober, 6 000; 8 000 var bokfört.
    assert_eq!(voucher.depreciation_booked_now, kr(-2_000));
    assert!(proposed.notes.iter().any(|n| n.contains("redan bokförd")));
    b.approve(proposed.id);
    assert_eq!(b.balance(1220), Money::ZERO);
    assert_eq!(b.balance(1229), Money::ZERO, "inget saldo kvar på 1229");
    assert_eq!(
        b.balance(7832),
        kr(6_000),
        "året bär planen fram till avgången"
    );
    assert_eq!(b.balance(3973).ore() + b.balance(7973).ore(), 0);
}

#[test]
fn accrual_with_reversal_next_year() {
    let mut b = book();
    b.post(
        d(2026, 11, 1),
        "Försäkring",
        vec![
            Line::debit(acc(6310), kr(12_000)),
            Line::credit(acc(1930), kr(12_000)),
        ],
    );
    let year = b.year;
    let accrual = Accrual {
        kind: AccrualKind::PrepaidExpense,
        account: acc(6310),
        balance_account: acc(1790),
        amount: kr(12_000),
        from: d(2026, 11, 1),
        to: d(2027, 10, 31),
        text: "Företagsförsäkring".into(),
    };
    let (p, plan) = bok_bokslut::accrual::propose(
        &mut b.store,
        &b.human,
        &year,
        &accrual,
        true,
        false,
        Provenance::default(),
    )
    .unwrap();
    assert_eq!(plan.amount, Money::from_ore(999_452));
    assert_eq!(p.notes.len(), 2, "{:?}", p.notes);
    b.approve(p.id);
    assert_eq!(b.balance(1790), Money::from_ore(999_452));
    let reversal = b.store.proposals(true).unwrap();
    assert_eq!(reversal.len(), 1);
    assert_eq!(reversal[0].date, d(2027, 1, 1));

    // Under gränsen bara med --anda.
    let mut small = accrual.clone();
    small.amount = kr(6_000);
    assert!(
        bok_bokslut::accrual::propose(
            &mut b.store,
            &b.human,
            &year,
            &small,
            false,
            false,
            Provenance::default()
        )
        .is_err()
    );
}

#[test]
fn tax_on_the_surplus_with_non_deductible_costs_added_back() {
    let mut b = book();
    b.post(
        d(2026, 6, 1),
        "Aktiekapital",
        vec![
            Line::debit(acc(1930), kr(25_000)),
            Line::credit(acc(2081), kr(25_000)),
        ],
    );
    b.post(
        d(2026, 9, 1),
        "Försäljning",
        vec![
            Line::debit(acc(1930), kr(125_000)),
            Line::credit(acc(3001), kr(100_000)),
            Line::credit(acc(2611), kr(25_000)),
        ],
    );
    b.post(
        d(2026, 10, 1),
        "Kundmiddag",
        vec![
            Line::debit(acc(6072), kr(2_005)),
            Line::credit(acc(1930), kr(2_005)),
        ],
    );
    let year = b.year;
    let outcome = tax::propose_tax(
        &mut b.store,
        &b.human,
        &year,
        vec![],
        acc(8910),
        acc(2512),
        Provenance::default(),
    )
    .unwrap();
    // Resultat 97 995 + ej avdragsgill representation 2 005 = 100 000.
    assert_eq!(outcome.declaration.tax.taxable, 100_000);
    assert_eq!(outcome.declaration.tax.tax_ore, 2_060_000);
    let p = outcome.proposed.unwrap();
    b.approve(p.id);
    assert_eq!(b.balance(8910), kr(20_600));
    assert_eq!(b.balance(2512), kr(-20_600));
    // När skatten är bokförd blir den samma och inget nytt förslag läggs.
    let again = tax::propose_tax(
        &mut b.store,
        &b.human,
        &year,
        vec![],
        acc(8910),
        acc(2512),
        Provenance::default(),
    )
    .unwrap();
    assert!(again.proposed.is_none());
    assert_eq!(again.declaration.tax.tax_ore, 2_060_000);
    assert!(again.declaration.is_ok());
}

/// Försäljning 100 000 kr och ej avdragsgill representation 2 005 kr:
/// överskottet är 100 000 kr.
fn surplus_of_100_000(b: &mut Book) {
    b.post(
        d(2026, 6, 1),
        "Aktiekapital",
        vec![
            Line::debit(acc(1930), kr(25_000)),
            Line::credit(acc(2081), kr(25_000)),
        ],
    );
    b.post(
        d(2026, 9, 1),
        "Försäljning",
        vec![
            Line::debit(acc(1930), kr(125_000)),
            Line::credit(acc(3001), kr(100_000)),
            Line::credit(acc(2611), kr(25_000)),
        ],
    );
    b.post(
        d(2026, 10, 1),
        "Kundmiddag",
        vec![
            Line::debit(acc(6072), kr(2_005)),
            Line::credit(acc(1930), kr(2_005)),
        ],
    );
}

fn propose_reserve(
    b: &mut Book,
    amount: Option<Money>,
) -> bok_bokslut::Result<reserve::ReserveOutcome> {
    let year = b.year;
    reserve::propose_reserve(
        &mut b.store,
        &b.human,
        &year,
        vec![],
        amount,
        acc(8811),
        None,
        Provenance::default(),
    )
}

#[test]
fn the_reserve_is_a_quarter_of_the_surplus_and_lowers_the_tax() {
    let mut b = book();
    surplus_of_100_000(&mut b);
    let outcome = propose_reserve(&mut b, None).unwrap();
    assert_eq!(outcome.base, 100_000);
    assert_eq!(outcome.max, kr(25_000));
    // Kontot som heter "Periodiseringsfond 2026", inte 2025 eller "nr 2".
    assert_eq!(outcome.fund_account, acc(2126));
    let p = outcome.proposed.unwrap();
    assert_eq!(b.store.proposal(p.id).unwrap().series, Series::B);
    assert!(b.balance(8811).is_zero(), "ett förslag bokför inget");
    b.approve(p.id);
    assert_eq!(b.balance(8811), kr(25_000));
    assert_eq!(b.balance(2126), kr(-25_000));

    // Bokförd avsättning läggs tillbaka i underlaget: samma tak, inget nytt förslag.
    let again = propose_reserve(&mut b, None).unwrap();
    assert_eq!(again.base, 100_000);
    assert!(again.proposed.is_none());

    // Skatten räknas på överskottet efter avsättningen: 75 000 kr.
    let year = b.year;
    let t = tax::propose_tax(
        &mut b.store,
        &b.human,
        &year,
        vec![],
        acc(8910),
        acc(2512),
        Provenance::default(),
    )
    .unwrap();
    assert_eq!(t.declaration.tax.taxable, 75_000);
    assert_eq!(t.declaration.tax.tax_ore, 1_545_000);
}

#[test]
fn a_smaller_reserve_can_be_raised_but_never_above_the_cap() {
    let mut b = book();
    surplus_of_100_000(&mut b);
    let err = propose_reserve(&mut b, Some(kr(25_001)))
        .unwrap_err()
        .to_string();
    assert!(err.contains("mer än taket"), "{err}");
    let err = propose_reserve(&mut b, Some(kr(-1)))
        .unwrap_err()
        .to_string();
    assert!(err.contains("negativ"), "{err}");

    let p = propose_reserve(&mut b, Some(kr(10_000)))
        .unwrap()
        .proposed
        .unwrap();
    b.approve(p.id);
    assert_eq!(b.balance(2126), kr(-10_000));
    // Upp till taket: förslaget bokför bara skillnaden.
    let up = propose_reserve(&mut b, None).unwrap();
    let p = up.proposed.unwrap();
    assert!(
        p.notes.iter().any(|n| n.contains("Redan avsatt")),
        "{:?}",
        p.notes
    );
    b.approve(p.id);
    assert_eq!(b.balance(8811), kr(25_000));
    assert_eq!(b.balance(2126), kr(-25_000));
}

#[test]
fn a_deficit_gives_no_reserve() {
    let mut b = book();
    b.post(
        d(2026, 6, 1),
        "Försäkring",
        vec![
            Line::debit(acc(6310), kr(4_000)),
            Line::credit(acc(1930), kr(4_000)),
        ],
    );
    let outcome = propose_reserve(&mut b, None).unwrap();
    assert_eq!(outcome.max, Money::ZERO);
    assert!(outcome.proposed.is_none());
}

#[test]
fn the_declaration_reminds_of_pension_tax_last_years_deficit_and_fund_income() {
    // Två år som båda har INK2-förteckningen för 2026P4.
    let mut b = book_with(&[
        (d(2026, 1, 1), d(2026, 9, 30)),
        (d(2026, 10, 1), d(2026, 12, 31)),
    ]);
    b.store
        .change_chart(
            &b.human,
            d(2026, 1, 1),
            &[AccountChange {
                number: acc(7411),
                name: "Premier för kollektiva pensionsförsäkringar".into(),
                active: true,
                sru: None,
                vat_code: None,
            }],
            &b.signer,
        )
        .unwrap();
    // Det första året går med förlust.
    b.post(
        d(2026, 6, 1),
        "Försäkring",
        vec![
            Line::debit(acc(6310), kr(12_000)),
            Line::credit(acc(1930), kr(12_000)),
        ],
    );
    let next = b
        .store
        .fiscal_years()
        .unwrap()
        .into_iter()
        .find(|y| y.start == d(2026, 10, 1))
        .unwrap();
    b.post(
        d(2026, 10, 10),
        "Pensionspremie",
        vec![
            Line::debit(acc(7411), kr(5_000)),
            Line::credit(acc(1930), kr(5_000)),
        ],
    );
    let decl = bok_bokslut::input::declaration(&b.store, &next, vec![]).unwrap();
    let warnings = decl.warnings.join("\n");
    assert!(
        warnings.contains("INK2 1.4") && warnings.contains("5 000"),
        "{warnings}"
    );
    assert!(
        warnings.contains("4.14a") && warnings.contains("12 000"),
        "{warnings}"
    );
    // Uppgifterna för hand tystar påminnelserna.
    let decl = bok_bokslut::input::declaration(
        &b.store,
        &next,
        vec![
            ("1.4".into(), bok_deklaration::ManualValue::Amount(5_000)),
            ("4.14a".into(), bok_deklaration::ManualValue::Amount(12_000)),
        ],
    )
    .unwrap();
    assert!(
        !decl
            .warnings
            .iter()
            .any(|w| w.contains("INK2 1.4") || w.contains("4.14a")),
        "{:?}",
        decl.warnings
    );
}

#[test]
fn the_annual_report_says_what_is_left_before_signing() {
    let mut b = book();
    surplus_of_100_000(&mut b);
    let year = b.year;
    let notes = bok_bokslut::annual::readiness(&b.store, &year).unwrap();
    let text = notes.join("\n");
    assert!(
        !text.contains("Räkenskapsåret slutar"),
        "året har slutat: {text}"
    );
    assert!(text.contains("inte stängda"), "{text}");
    assert!(text.contains("ingen skatt är bokförd"), "{text}");

    let outcome = tax::propose_tax(
        &mut b.store,
        &b.human,
        &year,
        vec![],
        acc(8910),
        acc(2512),
        Provenance::default(),
    )
    .unwrap();
    let id = outcome.proposed.unwrap().id;
    let text = bok_bokslut::annual::readiness(&b.store, &year)
        .unwrap()
        .join("\n");
    assert!(text.contains("väntar på beslut"), "{text}");
    b.approve(id);
    let text = bok_bokslut::annual::readiness(&b.store, &year)
        .unwrap()
        .join("\n");
    assert!(
        !text.contains("skatt") && !text.contains("väntar"),
        "{text}"
    );

    // Nästa år har inte slutat enligt klockan (2027-01-15).
    let next = b
        .store
        .fiscal_years()
        .unwrap()
        .into_iter()
        .find(|y| y.start == d(2027, 1, 1))
        .unwrap();
    let text = bok_bokslut::annual::readiness(&b.store, &next)
        .unwrap()
        .join("\n");
    assert!(text.contains("Räkenskapsåret slutar 2027-12-31"), "{text}");
}

fn propose_excess(
    b: &mut Book,
    amount: Option<Money>,
) -> bok_bokslut::Result<excess::ExcessOutcome> {
    let year = b.year;
    excess::propose_excess(
        &mut b.store,
        &b.human,
        &year,
        amount,
        acc(8853),
        acc(2153),
        Provenance::default(),
    )
}

/// En maskin för 100 000 kr i januari 2026, fem år enligt plan, med årets
/// avskrivning bokförd.
fn machine_with_depreciation(b: &mut Book) {
    b.post(
        d(2026, 1, 10),
        "Maskin",
        vec![
            Line::debit(acc(1220), kr(100_000)),
            Line::credit(acc(1930), kr(100_000)),
        ],
    );
    b.store
        .register_asset(
            &b.human,
            &NewAsset {
                description: "Maskin".into(),
                acquired: d(2026, 1, 10),
                cost: kr(100_000),
                life_months: 60,
                depreciation_start: d(2026, 1, 1),
                residual: Money::ZERO,
                accounts: AssetAccounts {
                    asset: acc(1220),
                    accumulated: acc(1229),
                    expense: acc(7832),
                },
            },
            None,
        )
        .unwrap();
    let year = b.year;
    let (p, _) =
        depreciation::propose_depreciation(&mut b.store, &b.human, &year, Provenance::default())
            .unwrap();
    b.approve(p.id);
}

#[test]
fn excess_depreciation_up_to_the_main_rule() {
    let mut b = book_with(&[(d(2026, 1, 1), d(2026, 12, 31))]);
    machine_with_depreciation(&mut b);
    // Planen ger 20 000; 30-regeln tillåter 30 000.
    let too_much = propose_excess(&mut b, Some(kr(10_001))).unwrap_err();
    assert!(
        too_much.to_string().contains("mer än tillåtet"),
        "{too_much}"
    );
    let outcome = propose_excess(&mut b, None).unwrap();
    assert_eq!(outcome.limit.rule(), "30-regeln");
    assert_eq!(outcome.max_change, kr(10_000));
    let p = outcome.proposed.unwrap();
    assert_eq!(b.store.proposal(p.id).unwrap().series, Series::B);
    b.approve(p.id);
    assert_eq!(b.balance(8853), kr(10_000));
    assert_eq!(b.balance(2153), kr(-10_000));
    // Deklarationen (INK2R 3.23 minus = 7526, 2.30 = 7322) och
    // årsredovisningen läser kontona.
    let year = b.year;
    let input = bok_bokslut::input::declaration_input(&b.store, &year, vec![]).unwrap();
    let decl = bok_deklaration::Declaration::compute_bas(&input).unwrap();
    assert_eq!(
        decl.kronor(bok_deklaration::FormKind::Ink2R, "7526"),
        Some(10_000)
    );
    assert_eq!(
        decl.kronor(bok_deklaration::FormKind::Ink2R, "7322"),
        Some(10_000)
    );
    let text = bok_arsredovisning::ReportText::from_json(include_str!(
        "../../../docs/arsredovisning-exempel.json"
    ))
    .unwrap();
    let report = bok_arsredovisning::AnnualReport::build(
        bok_bokslut::annual::report_input(&b.store, &year, text).unwrap(),
    );
    assert!(
        report.current().income_kr.contains(&-10_000),
        "{:?}",
        report.current().income_kr
    );
    assert!(
        report.current().liabilities_kr.contains(&10_000),
        "{:?}",
        report.current().liabilities_kr
    );
    // Bokfört: inget nytt förslag.
    assert!(propose_excess(&mut b, None).unwrap().proposed.is_none());
    // Mindre i år bokför skillnaden tillbaka.
    let less = propose_excess(&mut b, Some(kr(4_000))).unwrap();
    b.approve(less.proposed.unwrap().id);
    assert_eq!(b.balance(2153), kr(-4_000));
}

#[test]
fn excess_depreciation_waits_for_the_plan_and_needs_assets() {
    let mut b = book_with(&[(d(2026, 1, 1), d(2026, 12, 31))]);
    assert!(propose_excess(&mut b, None).is_err());
    b.post(
        d(2026, 1, 10),
        "Maskin",
        vec![
            Line::debit(acc(1220), kr(100_000)),
            Line::credit(acc(1930), kr(100_000)),
        ],
    );
    b.store
        .register_asset(
            &b.human,
            &NewAsset {
                description: "Maskin".into(),
                acquired: d(2026, 1, 10),
                cost: kr(100_000),
                life_months: 60,
                depreciation_start: d(2026, 1, 1),
                residual: Money::ZERO,
                accounts: AssetAccounts {
                    asset: acc(1220),
                    accumulated: acc(1229),
                    expense: acc(7832),
                },
            },
            None,
        )
        .unwrap();
    let year = b.year;
    depreciation::propose_depreciation(&mut b.store, &b.human, &year, Provenance::default())
        .unwrap();
    // Avskrivningsförslaget väntar på beslut.
    let waiting = propose_excess(&mut b, None).unwrap_err();
    assert!(
        waiting.to_string().contains("väntar på beslut"),
        "{waiting}"
    );
}

#[test]
fn a_short_first_year_with_a_fast_plan_gives_no_excess() {
    // 2026-04-27–2026-12-31 är åtta hela månader: 30-regeln tillåter 7 200
    // på datorn, planen har redan skrivit av 8 000.
    let mut b = book();
    b.laptop();
    let year = b.year;
    let (p, _) =
        depreciation::propose_depreciation(&mut b.store, &b.human, &year, Provenance::default())
            .unwrap();
    b.approve(p.id);
    let outcome = propose_excess(&mut b, None).unwrap();
    assert_eq!(outcome.limit.months, 8);
    assert_eq!(outcome.max_change, Money::ZERO);
    assert!(outcome.proposed.is_none());
}
