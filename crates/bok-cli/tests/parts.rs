//! Inkorgen, kopiorna och bankfilerna genom `bok`, med signering via
//! `ssh-keygen -Y sign` och en ed25519-nyckel i mjukvara.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Env {
    dir: tempfile::TempDir,
}

impl Env {
    /// None om ssh-keygen saknas.
    fn new() -> Option<Env> {
        let dir = tempfile::tempdir().unwrap();
        let ok = Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-C", "testnyckel", "-f"])
            .arg(dir.path().join("nyckel"))
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        ok.then_some(Env { dir })
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn bok_with_db(&self, db: &Path, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bok"))
            .args(args)
            .env("BOKIS_DB", db)
            .env("BOKIS_KEY", self.path("nyckel"))
            .env("BOKIS_USER", "testare")
            .current_dir(self.dir.path())
            .output()
            .unwrap()
    }

    fn ok_with_db(&self, db: &Path, args: &[&str]) -> String {
        let out = self.bok_with_db(db, args);
        assert!(
            out.status.success(),
            "bok {args:?} misslyckades:\n{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        self.ok_with_db(&self.path("data/bokis.db"), args)
    }

    fn fails(&self, args: &[&str]) -> String {
        let out = self.bok_with_db(&self.path("data/bokis.db"), args);
        assert!(!out.status.success(), "bok {args:?} skulle ha misslyckats");
        String::from_utf8(out.stderr).unwrap() + &String::from_utf8(out.stdout).unwrap()
    }

    fn init(&self) {
        std::fs::create_dir_all(self.path("data")).unwrap();
        let year = chrono_year();
        self.ok(&[
            "init",
            "--security",
            "mjukvara",
            "--company",
            "Testbolaget AB",
            "--orgnr",
            "559999-9991",
            "--year",
            &year,
        ]);
    }
}

fn chrono_year() -> String {
    // Samma år som "i dag", så att kopian kan loggas i historiken.
    let out = Command::new("date").arg("+%Y").output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

const CAMT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.02">
 <BkToCstmrStmt><Stmt><Id>1</Id>
  <Acct><Id><IBAN>SE4550000000058398257466</IBAN></Id><Ccy>SEK</Ccy></Acct>
  <Bal><Tp><CdOrPrtry><Cd>OPBD</Cd></CdOrPrtry></Tp><Amt Ccy="SEK">1000.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Dt><Dt>2026-03-01</Dt></Dt></Bal>
  <Bal><Tp><CdOrPrtry><Cd>CLBD</Cd></CdOrPrtry></Tp><Amt Ccy="SEK">500.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Dt><Dt>2026-03-31</Dt></Dt></Bal>
  <Ntry><Amt Ccy="SEK">500.00</Amt><CdtDbtInd>DBIT</CdtDbtInd><Sts>BOOK</Sts>
   <BookgDt><Dt>2026-03-28</Dt></BookgDt><ValDt><Dt>2026-03-28</Dt></ValDt><AcctSvcrRef>X1</AcctSvcrRef>
   <NtryDtls><TxDtls><RmtInf><Ustrd>Exempel Hosting</Ustrd></RmtInf></TxDtls></NtryDtls></Ntry>
 </Stmt></BkToCstmrStmt></Document>"#;

#[test]
fn inbox_archives_registers_and_moves() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    let inbox = env.path("inkorg");
    std::fs::create_dir_all(&inbox).unwrap();
    std::fs::write(inbox.join("kvitto.pdf"), b"%PDF-1.7 kvitto").unwrap();
    std::fs::write(inbox.join("utdrag.xml"), CAMT).unwrap();
    std::fs::write(inbox.join(".dold"), b"x").unwrap();

    let out = env.ok(&["inkorg", inbox.to_str().unwrap(), "--min-age", "0"]);
    assert!(out.contains("2 nya underlag"), "{out}");
    assert!(inbox.join("inlasta/kvitto.pdf").is_file());
    assert!(!inbox.join("kvitto.pdf").exists());
    assert!(inbox.join(".dold").exists(), "dolda filer lämnas kvar");

    let list = env.ok(&["underlag", "lista"]);
    assert!(
        list.contains("kvitto.pdf") && list.contains("utdrag.xml"),
        "{list}"
    );

    // Samma innehåll igen blir inte ett nytt underlag.
    std::fs::write(inbox.join("kopia-av-kvitto.pdf"), b"%PDF-1.7 kvitto").unwrap();
    let out = env.ok(&["inkorg", inbox.to_str().unwrap(), "--min-age", "0"]);
    assert!(out.contains("0 nya underlag, 1 redan mottagna"), "{out}");

    let verify = env.ok(&["verifiera"]);
    assert!(verify.contains("Bokföringen är intakt"), "{verify}");
}

#[test]
fn backup_check_and_readback() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    let file = env.path("faktura.pdf");
    std::fs::write(&file, b"%PDF-1.7 faktura").unwrap();
    env.ok(&["underlag", "lagg-till", file.to_str().unwrap()]);

    let target = env.path("usb");
    let out = env.ok(&["kopia", "skapa", target.to_str().unwrap()]);
    assert!(out.contains("1 nya underlag kopierade"), "{out}");
    let list = env.ok(&["kopia", "lista", target.to_str().unwrap()]);
    let backup = list.lines().next().unwrap().trim().to_string();
    let out = env.ok(&["kopia", "kontrollera", &backup]);
    assert!(out.contains("Kopian är hel"), "{out}");

    // Kopian loggas i behandlingshistoriken.
    let history = env.ok(&["historik"]);
    assert!(history.contains("export.skapad"), "{history}");

    // Inläsning bara till en tom katalog, och den inlästa bokföringen verifieras.
    let readback = env.path("provlasning");
    let out = env.ok(&["kopia", "las-in", &backup, readback.to_str().unwrap()]);
    assert!(out.contains("Den inlästa bokföringen är intakt"), "{out}");
    let err = env.fails(&["kopia", "las-in", &backup, readback.to_str().unwrap()]);
    assert!(err.contains("inte tom") || err.contains("tom"), "{err}");
    let restored = readback.join("bokis.db");
    let out = env.ok_with_db(&restored, &["verifiera"]);
    assert!(out.contains("Bokföringen är intakt"), "{out}");

    // En ändrad kopia upptäcks.
    let manifest = PathBuf::from(&backup).join("bokis.db");
    let mut perms = std::fs::metadata(&manifest).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    std::fs::set_permissions(&manifest, perms).unwrap();
    let mut data = std::fs::read(&manifest).unwrap();
    let last = data.len() - 1;
    data[last] ^= 0xff;
    std::fs::write(&manifest, data).unwrap();
    let err = env.fails(&["kopia", "kontrollera", &backup]);
    assert!(err.contains("skadad"), "{err}");
}

#[test]
fn restore_drill_reads_back_the_latest_copy_and_is_recorded() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    let file = env.path("kvitto.pdf");
    std::fs::write(&file, b"%PDF-1.7 kvitto").unwrap();
    env.ok(&["underlag", "lagg-till", file.to_str().unwrap()]);
    let target = env.path("usb");
    let tmp = env.path("tmp");
    std::fs::create_dir_all(&tmp).unwrap();

    // Utan kopior går övningen inte igenom, men den sparas.
    let err = env.fails(&[
        "kopia",
        "ova",
        target.to_str().unwrap(),
        "--tmp",
        tmp.to_str().unwrap(),
        "--schemalagd",
    ]);
    assert!(err.contains("inga kopior"), "{err}");

    env.ok(&["kopia", "skapa", target.to_str().unwrap()]);
    let out = env.ok(&[
        "kopia",
        "ova",
        target.to_str().unwrap(),
        "--tmp",
        tmp.to_str().unwrap(),
        "--schemalagd",
    ]);
    assert!(
        out.contains("OK   Underlagen i kopian är oförändrade (1 kontrollerade)"),
        "{out}"
    );
    assert!(out.contains("finns med samma hash"), "{out}");
    assert!(
        out.contains("Den tillfälliga katalogen är borttagen"),
        "{out}"
    );
    assert!(out.contains("Återläsningsövningen gick igenom"), "{out}");
    // Den tillfälliga katalogen är städad.
    assert_eq!(std::fs::read_dir(&tmp).unwrap().count(), 0);

    // En skadad kopia ger felkod och ett underkänt resultat i historiken.
    let list = env.ok(&["kopia", "lista", target.to_str().unwrap()]);
    let backup = PathBuf::from(list.lines().last().unwrap().trim());
    let db = backup.join("bokis.db");
    let mut perms = std::fs::metadata(&db).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    std::fs::set_permissions(&db, perms).unwrap();
    let mut data = std::fs::read(&db).unwrap();
    let last = data.len() - 1;
    data[last] ^= 0xff;
    std::fs::write(&db, data).unwrap();
    let err = env.fails(&[
        "kopia",
        "ova",
        target.to_str().unwrap(),
        "--tmp",
        tmp.to_str().unwrap(),
    ]);
    assert!(err.contains("gick inte igenom"), "{err}");
    assert_eq!(std::fs::read_dir(&tmp).unwrap().count(), 0);

    let store = bok_store::Store::open(&env.path("data/bokis.db"), "test").unwrap();
    let drills = store.restore_drills().unwrap();
    assert_eq!(drills.len(), 3);
    assert_eq!(
        drills
            .iter()
            .map(|d| d.outcome.passed())
            .collect::<Vec<_>>(),
        [false, true, false]
    );
    assert_eq!(drills[1].actor, "bok-kopia-ova");
    assert_eq!(drills[2].actor, "testare");
    let passed = store.last_passed_restore_drill().unwrap().unwrap();
    assert_eq!(passed.event_seq, drills[1].event_seq);
    assert!(passed.outcome.documents >= 1);
    let history = env.ok(&["historik"]);
    assert!(history.contains("kopia.ovning"), "{history}");
}

#[test]
fn bank_statement_is_imported_and_reconciled() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    let chart = env.path("konton.txt");
    std::fs::write(
        &chart,
        "1930;Företagskonto\n2440;Leverantörsskulder\n5420;Programvaror\n6570;Bankkostnader\n",
    )
    .unwrap();
    env.ok(&["konto", "importera", chart.to_str().unwrap()]);

    let file = env.path("utdrag.xml");
    std::fs::write(&file, CAMT).unwrap();
    let out = env.ok(&["bank", "importera", file.to_str().unwrap()]);
    assert!(out.contains("mottaget som underlag 1"), "{out}");
    assert!(
        out.contains("Saldokontroll: ingående saldo plus raderna ger utgående saldo."),
        "{out}"
    );
    assert!(
        out.contains("1 nya bankrader inlästa mot konto 1930"),
        "{out}"
    );
    let again = env.ok(&["bank", "importera", file.to_str().unwrap()]);
    assert!(again.contains("finns redan som underlag 1"), "{again}");
    assert!(
        again.contains("0 nya bankrader inlästa mot konto 1930, 1 fanns redan"),
        "{again}"
    );

    let rows = env.ok(&["bank", "rader"]);
    assert!(
        rows.contains("-500,00") && rows.contains("ej avstämd"),
        "{rows}"
    );

    // En betalning som bokförs, och avstämningen mot den.
    env.ok(&[
        "foresla",
        "--date",
        "2026-03-27",
        "--text",
        "Exempel Hosting, molntjänst",
        "--line",
        "5420=500,00",
        "--line",
        "1930=-500,00",
    ]);
    env.ok(&["godkann", "1"]);
    let suggestions = env.ok(&["bank", "forslag"]);
    assert!(
        suggestions.contains("A1") && suggestions.contains("-1 dagar"),
        "{suggestions}"
    );
    let err = env.fails(&["bank", "matcha", "1"]);
    assert!(err.contains("--explanation"), "{err}");
    env.ok(&["bank", "matcha", "1", "A1"]);
    let rows = env.ok(&["bank", "rader"]);
    assert!(rows.contains("Alla bankrader är avstämda"), "{rows}");
    let all = env.ok(&["bank", "rader", "--all"]);
    assert!(all.contains("avstämd mot A1"), "{all}");
    let verify = env.ok(&["verifiera"]);
    assert!(
        verify.contains("Bankraderna i stängda perioder är avstämda"),
        "{verify}"
    );

    let csv = env.path("konto.csv");
    std::fs::write(
        &csv,
        "Datum;Text;Belopp;Saldo\n2026-03-02;Kortköp Café;-45,00;955,00\n",
    )
    .unwrap();
    let err = env.fails(&["bank", "importera", csv.to_str().unwrap()]);
    assert!(err.contains("--csv-account"), "{err}");
    let out = env.ok(&[
        "bank",
        "importera",
        csv.to_str().unwrap(),
        "--csv-account",
        "1234-5678",
    ]);
    assert!(
        out.contains("Konto 1234-5678 (SEK): 1 rader, summa -45,00"),
        "{out}"
    );
    env.ok(&[
        "bank",
        "matcha",
        "2",
        "--explanation",
        "Kortköp, kvittot saknas; utlägg",
    ]);
    assert!(
        env.ok(&["bank", "rader"])
            .contains("Alla bankrader är avstämda")
    );
}

/// En påhittad saldohistorik från Stripe: två betalningar och en utbetalning.
const STRIPE: &str = "id,Type,Source,Amount,Fee,Net,Currency,Created (UTC),Available On (UTC),Description\n\
    txn_exempel0003,payout,po_exempel0001,\"-240,87\",\"0,00\",\"-240,87\",sek,2026-11-20 06:00,2026-11-20 06:00,STRIPE PAYOUT\n\
    txn_exempel0002,charge,ch_exempel0002,\"125,00\",\"4,38\",\"120,62\",sek,2026-11-12 09:30,2026-11-19 00:00,Prenumeration\n\
    txn_exempel0001,charge,ch_exempel0001,\"125,00\",\"4,75\",\"120,25\",sek,2026-11-11 23:45,2026-11-18 00:00,Prenumeration\n";

/// En Lunar-rad som lästes in före schema v7 fick ett id som byggde på
/// etiketten från `--csv-account`. Samma rad i ett nytt utdrag, inläst med en
/// annan etikett, ska kännas igen och inte bli en dubblett.
#[test]
fn a_lunar_row_read_before_v7_under_another_label_is_not_read_again() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    let chart = env.path("konton.txt");
    std::fs::write(&chart, "1930;Företagskonto\n6570;Bankkostnader\n").unwrap();
    env.ok(&["konto", "importera", chart.to_str().unwrap()]);

    let year = chrono_year();
    let year = &year[..4];
    let first = format!(
        "\u{feff}Datum,Tid,Titel,Belopp,Balans,Transaktions-ID\n\
         {year}-03-10,07:58,Insättning,\"352,96\",\"352,96\",acc-0001-tx-0001\n"
    );
    // Före v7: raden inläst under etiketten 97100000001 med det gamla id:t.
    let legacy =
        bok_bank::parse_csv(first.as_bytes(), &bok_bank::CsvFormat::lunar("97100000001")).unwrap();
    let mut store = bok_store::Store::open(&env.path("data/bokis.db"), "test").unwrap();
    let human = bok_store::Actor::human("testare");
    let attachment = store
        .register_attachment(
            &human,
            &bok_store::NewAttachment {
                sha256: "ab".repeat(32),
                size: 1,
                channel: bok_store::Channel::Bank,
                sender: None,
                original_name: Some("lunar-mars.csv".into()),
                file_type: Some("text/csv".into()),
            },
        )
        .unwrap();
    let r = &legacy[0];
    store
        .import_bank_rows(
            &human,
            attachment,
            "1930".parse().unwrap(),
            &[bok_store::NewBankRow {
                post_id: r.previous_entry_ids[0].clone(),
                bank_account: r.account.clone(),
                booking_date: r.booking_date,
                value_date: r.value_date,
                amount: bok_store::bok_core::Money::from_ore(r.amount_ore),
                currency: r.currency.clone(),
                text: r.text.clone(),
                reference: None,
                counterparty: None,
                balance: r.balance_ore.map(bok_store::bok_core::Money::from_ore),
                previous_post_ids: Vec::new(),
            }],
        )
        .unwrap();
    drop(store);

    // Ett senare utdrag som överlappar, inläst med etiketten "lunar".
    let later = env.path("lunar-april.csv");
    std::fs::write(
        &later,
        format!(
            "\u{feff}Datum,Tid,Titel,Belopp,Balans,Transaktions-ID\n\
             {year}-04-02,09:00,Avgift,\"-43,77\",\"309,19\",acc-0001-tx-0002\n\
             {year}-03-10,07:58,Insättning,\"352,96\",\"352,96\",acc-0001-tx-0001\n"
        ),
    )
    .unwrap();
    let out = env.ok(&[
        "bank",
        "importera",
        "--csv-account",
        "lunar",
        later.to_str().unwrap(),
    ]);
    assert!(
        out.contains("1 nya bankrader inlästa mot konto 1930, 1 fanns redan"),
        "{out}"
    );
    assert!(!out.contains("VARNING"), "{out}");
}

#[test]
fn stripe_balance_is_a_bank_account() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    let chart = env.path("konton.txt");
    std::fs::write(
        &chart,
        "1686;Fordringar för kontokort och kuponger\n1930;Företagskonto\n2611;Utgående moms 25 %\n\
         3001;Försäljning\n6570;Bankkostnader\n",
    )
    .unwrap();
    env.ok(&["konto", "importera", chart.to_str().unwrap()]);
    let file = env.path("balance_history.csv");
    std::fs::write(&file, STRIPE).unwrap();
    let import = [
        "bank",
        "importera",
        file.to_str().unwrap(),
        "--csv-account",
        "Stripe",
        "--account",
        "1686",
    ];
    let out = env.ok(&import);
    assert!(out.contains("läses som Stripe saldohistorik"), "{out}");
    assert!(
        out.contains("Konto Stripe (SEK): 3 rader, summa 0,00"),
        "{out}"
    );
    assert!(
        out.contains("3 nya bankrader inlästa mot konto 1686"),
        "{out}"
    );
    let again = env.ok(&import);
    assert!(
        again.contains("0 nya bankrader inlästa mot konto 1686, 3 fanns redan"),
        "{again}"
    );
    let rows = env.ok(&["bank", "rader"]);
    assert!(rows.contains("brutto 125,00, avgift 4,75"), "{rows}");

    // Betalningen bokas brutto med avgiften för sig; 1686 får nettot.
    env.ok(&[
        "foresla",
        "--date",
        "2026-11-11",
        "--text",
        "Prenumeration via Stripe",
        "--line",
        "1686=120,25",
        "--line",
        "6570=4,75",
        "--line",
        "3001=-100,00",
        "--line",
        "2611=-25,00",
        "--approve",
    ]);
    env.ok(&["bank", "matcha", "1", "A1"]);
    // Utbetalningen till banken: 1930 debet, 1686 kredit.
    env.ok(&[
        "foresla",
        "--date",
        "2026-11-20",
        "--text",
        "Utbetalning från Stripe",
        "--line",
        "1930=240,87",
        "--line",
        "1686=-240,87",
        "--approve",
    ]);
    env.ok(&["bank", "matcha", "3", "A2"]);
    let all = env.ok(&["bank", "rader", "--all"]);
    assert!(
        all.contains("avstämd mot A1") && all.contains("avstämd mot A2"),
        "{all}"
    );
}

#[test]
fn cases_are_answered_and_only_flags_change_status() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    let inbox = env.path("inkorg");
    std::fs::create_dir_all(&inbox).unwrap();
    std::fs::write(inbox.join("reklam.pdf"), b"%PDF-1.7 reklam").unwrap();
    env.ok(&["inkorg", inbox.to_str().unwrap(), "--min-age", "0"]);
    assert!(
        env.ok(&["arende", "lista"])
            .contains("Inga ärenden väntar på svar")
    );

    // Agentens flagga läggs direkt i lagret, som bok-mcp gör.
    let db = env.path("data/bokis.db");
    let mut store = bok_store::Store::open(&db, "test").unwrap();
    store
        .open_case(
            &bok_store::Actor::agent("modell"),
            &bok_store::NewCase {
                kind: bok_store::CaseKind::Flag {
                    reason: "ej_rakenskapsinformation".into(),
                },
                attachment_id: Some(1),
                text: "Reklamblad, ingen affärshändelse".into(),
                model: Some("modell".into()),
                confidence: Some(0.9),
            },
        )
        .unwrap();
    drop(store);

    let list = env.ok(&["arende", "lista"]);
    assert!(
        list.contains("flagga (ej_rakenskapsinformation)") && list.contains("Reklamblad"),
        "{list}"
    );
    let out = env.ok(&[
        "arende",
        "svara",
        "1",
        "Stämmer, reklam",
        "--mark",
        "ej-rakenskapsinformation",
    ]);
    assert!(
        out.contains("markerat som ej_rakenskapsinformation"),
        "{out}"
    );
    let attachments = env.ok(&["underlag", "lista"]);
    assert!(
        attachments.contains("ej_rakenskapsinformation") || attachments.contains("Stämmer, reklam"),
        "{attachments}"
    );
    let all = env.ok(&["arende", "lista", "--all"]);
    assert!(all.contains("svar av testare: Stämmer, reklam"), "{all}");
    let err = env.fails(&["arende", "svara", "1", "igen"]);
    assert!(err.contains("redan besvarat"), "{err}");
    assert!(env.ok(&["verifiera"]).contains("Bokföringen är intakt"));
}

#[test]
fn vat_codes_and_vat_report() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    // Momskoderna läses in med kontoplanen: en tredje kolumn, eller en fil med --vat-codes.
    let chart = env.path("konton.txt");
    std::fs::write(
        &chart,
        "1930;Företagskonto\n2611;Utgående moms 25 %;10\n2641;Debiterad ingående moms\n3001;Försäljning 25 %\n5420;Programvaror\n",
    )
    .unwrap();
    let codes = env.path("momskoder.txt");
    std::fs::write(&codes, "// test\n3001;05\n2641;48\n9999;48\n").unwrap();
    let out = env.ok(&[
        "konto",
        "importera",
        chart.to_str().unwrap(),
        "--vat-codes",
        codes.to_str().unwrap(),
    ]);
    assert!(out.contains("3 av dem har momskod"), "{out}");
    assert!(env.ok(&["moms", "2026-03"]).contains("inga belopp"));

    env.ok(&[
        "foresla",
        "--date",
        "2026-03-05",
        "--text",
        "Försäljning",
        "--line",
        "1930=1250,00",
        "--line",
        "3001=-1000,00",
        "--line",
        "2611=-250,00",
    ]);
    env.ok(&[
        "foresla",
        "--date",
        "2026-03-06",
        "--text",
        "Programvara",
        "--line",
        "5420=800,00",
        "--line",
        "2641=200,00",
        "--line",
        "1930=-1000,00",
    ]);
    env.ok(&["godkann", "1", "2"]);
    let report = env.ok(&["moms", "2026-03"]);
    assert!(
        report.contains("Ruta 05") && report.contains("1 000,00"),
        "{report}"
    );
    assert!(
        report.contains("Ruta 10") && report.contains("250,00"),
        "{report}"
    );
    assert!(
        report.contains("Ruta 48") && report.contains("200,00"),
        "{report}"
    );
    assert!(report.contains("Moms att betala: 50,00"), "{report}");
    let quarter = env.ok(&["moms", "2026-01:2026-03"]);
    assert!(quarter.contains("Moms att betala: 50,00"), "{quarter}");
    assert!(env.ok(&["moms", "2026-04"]).contains("inga belopp"));
    assert!(env.fails(&["moms", "2026-13"]).contains("ingen månad"));

    // En senare ändring gäller från sitt datum och ändrar inte mars.
    std::fs::write(&codes, "3001;42\n").unwrap();
    let out = env.ok(&[
        "konto",
        "momskoder",
        codes.to_str().unwrap(),
        "--from",
        "2026-06-01",
    ]);
    assert!(
        out.contains("Momskod satt på 1 konton, gäller från 2026-06-01"),
        "{out}"
    );
    assert!(env.ok(&["moms", "2026-03"]).contains("Ruta 05"));
    std::fs::write(&codes, "3001;77\n").unwrap();
    assert!(
        env.fails(&["konto", "momskoder", codes.to_str().unwrap()])
            .contains("ingen ruta")
    );

    // En ny version av kontot utan momskod behåller den gamla koden.
    env.ok(&[
        "konto",
        "lagg-till",
        "2641",
        "Ingående moms",
        "--from",
        "2026-08-01",
    ]);
    let rename = env.path("ny-kontoplan.txt");
    std::fs::write(&rename, "2611;Utgående moms 25 procent\n").unwrap();
    let out = env.ok(&[
        "konto",
        "importera",
        rename.to_str().unwrap(),
        "--from",
        "2026-09-01",
    ]);
    assert!(out.contains("1 behållna från kontoplanen"), "{out}");
    env.ok(&[
        "foresla",
        "--date",
        "2026-09-05",
        "--text",
        "Försäljning september",
        "--line",
        "1930=125,00",
        "--line",
        "3001=-100,00",
        "--line",
        "2611=-25,00",
    ]);
    env.ok(&["godkann", "3"]);
    let september = env.ok(&["moms", "2026-09"]);
    assert!(
        september.contains("Ruta 10") && september.contains("25,00"),
        "{september}"
    );

    // Den medföljande filen går att läsa.
    let shipped =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/momskoder-bas.txt");
    let out = env.ok(&[
        "konto",
        "momskoder",
        shipped.to_str().unwrap(),
        "--from",
        "2026-07-01",
    ]);
    assert!(out.contains("Momskod satt på"), "{out}");
}

#[test]
fn system_documentation_is_generated_from_the_book() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    let chart = env.path("konton.txt");
    std::fs::write(
        &chart,
        "1930;Företagskonto\n2641;Debiterad ingående moms;48\n",
    )
    .unwrap();
    env.ok(&["konto", "importera", chart.to_str().unwrap()]);
    let out = env.path("systemdokumentation.md");
    let printed = env.ok(&["systemdokumentation", out.to_str().unwrap()]);
    assert!(
        printed.contains("Systemdokumentationen är skriven"),
        "{printed}"
    );
    let doc = std::fs::read_to_string(&out).unwrap();
    for needle in [
        "# Systemdokumentation för Bokis",
        "Testbolaget AB (559999-9991)",
        "| `lista_underlag` | agenten (läser)",
        "| `bokfor_forslag` | granskaren",
        "Alla tabeller som bara ska kunna växa har spärrar",
        "| `verifikationer` | UPDATE |",
        "2641 → ruta 48",
        "mjukvarunyckel",
        "- OK: Behandlingshistoriken är obruten",
    ] {
        assert!(doc.contains(needle), "saknar {needle:?} i\n{doc}");
    }
    assert!(!doc.contains("FEL"), "{doc}");
    // En befintlig fil skrivs aldrig över, och dokumentet loggas i historiken.
    let err = env.fails(&["systemdokumentation", out.to_str().unwrap()]);
    assert!(err.contains("finns redan"), "{err}");
    assert!(env.ok(&["historik"]).contains("export.skapad"));
}

#[test]
fn archive_plan_is_data_in_the_history() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    let before = env.ok(&["arkivplan", "visa"]);
    assert!(before.contains("Ingen arkivplan är inlagd"), "{before}");

    let target = env.path("kopior");
    std::fs::create_dir_all(&target).unwrap();
    env.ok(&["kopia", "skapa", target.to_str().unwrap()]);
    let example = include_str!("../../../docs/arkivplan-exempel.json")
        .replace("/mnt/kopior\"", &format!("{}\"", target.display()));
    let file = env.path("arkivplan.json");
    std::fs::write(&file, example).unwrap();
    let out = env.ok(&["arkivplan", "satt", file.to_str().unwrap()]);
    assert!(out.contains("Arkivplanen med 4 delar är inlagd"), "{out}");
    assert!(!out.contains("Att se över"), "{out}");
    let err = env.fails(&["arkivplan", "satt", file.to_str().unwrap()]);
    assert!(err.contains("densamma"), "{err}");

    let year = chrono_year();
    let shown = env.ok(&["arkivplan", "visa"]);
    for needle in [
        "## Arkivplan",
        "Ansvarig: Ekonomiansvarig i Exempel AB",
        "| säkerhetskopia |",
        &format!(
            "bevaras till och med {}-12-31",
            year.parse::<i32>().unwrap() + 7
        ),
        "Planen täcker original",
    ] {
        assert!(shown.contains(needle), "saknar {needle:?} i\n{shown}");
    }
    // Den nattliga kopian hittas i historiken under planens sökväg.
    let copy_row = shown
        .lines()
        .find(|l| l.starts_with("| Nattlig kopia"))
        .unwrap();
    assert!(
        copy_row.ends_with(" |") && copy_row.contains(&year),
        "{copy_row}"
    );
    assert!(!copy_row.contains("ingen i historiken"), "{copy_row}");

    let out = env.path("systemdokumentation.md");
    env.ok(&["systemdokumentation", out.to_str().unwrap()]);
    let doc = std::fs::read_to_string(&out).unwrap();
    assert!(doc.contains("## Arkivplan"), "{doc}");
    assert!(doc.contains("Kopia på USB-minne"), "{doc}");
    assert!(env.ok(&["historik"]).contains("arkivplan.satt"));

    std::fs::write(&file, r#"{"ansvarig": "X", "delar": [], "okänd": 1}"#).unwrap();
    let err = env.fails(&["arkivplan", "satt", file.to_str().unwrap()]);
    assert!(err.contains("kan inte läsas"), "{err}");
}

#[test]
fn insyn_links_per_person() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    let err = env.fails(&["insyn", "lank", "--namn", "Revisor X"]);
    assert!(err.contains("körs inte som tjänst"), "{err}");
    // Som när tjänsten har startats med --adress.
    let file = env.path("data/insyn.json");
    std::fs::write(&file, r#"{"adress": "https://bokis.example.ts.net:8443"}"#).unwrap();

    let out = env.ok(&["insyn", "lank", "--namn", "Revisor X", "--giltig", "30d"]);
    assert!(out.contains("till Revisor X gäller till"), "{out}");
    let url = out
        .lines()
        .find_map(|l| {
            l.trim()
                .strip_prefix("https://bokis.example.ts.net:8443/login?token=")
        })
        .unwrap()
        .to_string();
    assert_eq!(url.len(), 64);
    let id: String = out
        .split("Insynslänk ")
        .nth(1)
        .unwrap()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let stored = std::fs::read_to_string(&file).unwrap();
    assert!(!stored.contains(&url), "hemligheten sparas aldrig");
    assert!(stored.contains(&format!("\"id\":{id}")), "{stored}");

    let err = env.fails(&["insyn", "lank", "--namn", "Revisor X", "--giltig", "400d"]);
    assert!(err.contains("högst 366 dagar"), "{err}");
    let listed = env.ok(&["insyn", "lankar"]);
    assert!(listed.contains("Revisor X  gäller till"), "{listed}");
    assert!(listed.contains("0 inloggningar"), "{listed}");

    let out = env.ok(&["insyn", "aterkalla", &id]);
    assert!(out.contains("är återkallad"), "{out}");
    assert!(
        !std::fs::read_to_string(&file)
            .unwrap()
            .contains(&format!("\"id\":{id}"))
    );
    assert!(env.ok(&["insyn", "lankar"]).contains("återkallad"));
    let history = env.ok(&["historik"]);
    assert!(history.contains("insyn.lank.skapad") && history.contains("insyn.lank.aterkallad"));
}

#[test]
fn annual_report_through_the_command_line() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    // Ett fast år: fältförteckningen för INK2R finns för perioder som slutar 2026-12-31.
    std::fs::create_dir_all(env.path("data")).unwrap();
    env.ok(&[
        "init",
        "--security",
        "mjukvara",
        "--company",
        "Testbolaget AB",
        "--orgnr",
        "559999-9991",
        "--year",
        "2026-04-27:2026-12-31",
    ]);
    let chart = env.path("konton.txt");
    std::fs::write(
        &chart,
        "1930;Företagskonto\n2081;Aktiekapital\n2099;Årets resultat\n2611;Utgående moms 25 %\n\
         3001;Försäljning\n5420;Programvaror\n",
    )
    .unwrap();
    env.ok(&["konto", "importera", chart.to_str().unwrap()]);
    for (date, text, lines) in [
        (
            "2026-04-27",
            "Aktiekapital",
            ["1930=25000", "2081=-25000", ""],
        ),
        (
            "2026-09-01",
            "Konsultuppdrag",
            ["1930=12500", "3001=-10000", "2611=-2500"],
        ),
        (
            "2026-09-15",
            "Programvara",
            ["5420=3000,49", "1930=-3000,49", ""],
        ),
    ] {
        let mut args = vec!["foresla", "--date", date, "--text", text];
        for l in lines.iter().filter(|l| !l.is_empty()) {
            args.extend(["--line", l]);
        }
        args.push("--approve");
        env.ok(&args);
    }
    let err = env.fails(&["arsredovisning", "kontroll", "--year", "2026"]);
    assert!(err.contains("texter för 2026 saknas"), "{err}");
    let text = env.path("texter.json");
    std::fs::write(
        &text,
        include_str!("../../../docs/arsredovisning-exempel.json"),
    )
    .unwrap();
    let out = env.ok(&[
        "arsredovisning",
        "text",
        text.to_str().unwrap(),
        "--year",
        "2026",
    ]);
    assert!(out.contains("texter för 2026 är inlagda"), "{out}");
    let checks = env.ok(&["arsredovisning", "kontroll", "--year", "2026"]);
    assert!(
        checks.contains("OK   Balansräkningen balanserar"),
        "{checks}"
    );
    assert!(!checks.contains("FEL"), "{checks}");

    let page = env.path("arsredovisning-2026.html");
    let out = env.ok(&[
        "arsredovisning",
        "skriv",
        page.to_str().unwrap(),
        "--year",
        "2026",
    ]);
    assert!(out.contains("Skriv ut den till PDF"), "{out}");
    let html = std::fs::read_to_string(&page).unwrap();
    for needle in [
        "<h1>Årsredovisning för Testbolaget AB</h1>",
        "Räkenskapsåret är bolagets första och omfattar perioden 2026-04-27 – 2026-12-31.",
        "Nettoomsättning",
        "SUMMA EGET KAPITAL OCH SKULDER",
        "Kim Exempel",
    ] {
        assert!(html.contains(needle), "saknar {needle:?}");
    }
    // Resultatet 10 000 − 3 000,49 blir 7 000 kr i hela kronor.
    assert!(html.contains("7\u{a0}000"), "årets resultat i hela kronor");
    let err = env.fails(&[
        "arsredovisning",
        "skriv",
        page.to_str().unwrap(),
        "--year",
        "2026",
    ]);
    assert!(err.contains("finns redan"), "{err}");
    let history = env.ok(&["historik"]);
    assert!(history.contains("arsredovisning.text.satt") && history.contains("export.skapad"));

    // iXBRL: utan dag för underskriften ingen fil. Med två företrädare som
    // skriver under olika dagar, utan stämma bara årsredovisningen, med
    // stämma också intyget.
    let dir = env.path("ixbrl");
    let err = env.fails(&[
        "arsredovisning",
        "ixbrl",
        dir.to_str().unwrap(),
        "--year",
        "2026",
    ]);
    assert!(
        err.contains("dag för underskriften saknas för Kim Exempel"),
        "{err}"
    );
    let dated = include_str!("../../../docs/arsredovisning-exempel.json").replace(
        "{\"namn\": \"Kim Exempel\", \"roll\": \"Styrelseledamot\"}",
        "{\"namn\": \"Kim Exempel\", \"roll\": \"Styrelseledamot\", \"datum\": \"2027-03-10\"},\n      \
         {\"namn\": \"Alex Prov\", \"roll\": \"Styrelseledamot\", \"datum\": \"2027-03-12\"}",
    );
    assert!(dated.contains("Alex Prov"));
    std::fs::write(&text, &dated).unwrap();
    env.ok(&[
        "arsredovisning",
        "text",
        text.to_str().unwrap(),
        "--year",
        "2026",
    ]);
    let out = env.ok(&[
        "arsredovisning",
        "ixbrl",
        dir.to_str().unwrap(),
        "--year",
        "2026",
    ]);
    assert!(out.contains("OK   arsredovisning-2026.xhtml"), "{out}");
    assert!(out.contains("Fastställelseintyget skrivs när"), "{out}");
    let xhtml = std::fs::read_to_string(dir.join("arsredovisning-2026.xhtml")).unwrap();
    assert!(xhtml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(xhtml.contains("se-k2-ab-risab-2024-09-12.xsd"));
    let err = env.fails(&[
        "arsredovisning",
        "ixbrl",
        dir.to_str().unwrap(),
        "--year",
        "2026",
    ]);
    assert!(err.contains("finns redan"), "{err}");
    assert!(xhtml.contains(">2027-03-12</ix:nonNumeric>"), "sista dagen");
    let with_meeting = dated.replace(
        "\"ovriga_noter\": []",
        "\"ovriga_noter\": [],\n  \"faststallelse\": {\"stamma\": \"2027-05-20\", \
         \"intygare\": {\"namn\": \"Kim Exempel\", \"roll\": \"Styrelseledamot\"}}",
    );
    std::fs::write(&text, with_meeting).unwrap();
    env.ok(&[
        "arsredovisning",
        "text",
        text.to_str().unwrap(),
        "--year",
        "2026",
    ]);
    let dir2 = env.path("ixbrl2");
    let out = env.ok(&[
        "arsredovisning",
        "ixbrl",
        dir2.to_str().unwrap(),
        "--year",
        "2026",
    ]);
    assert!(out.contains("OK   faststallelseintyg-2026.xhtml"), "{out}");
    let cert = std::fs::read_to_string(dir2.join("faststallelseintyg-2026.xhtml")).unwrap();
    assert!(cert.contains("se-coa-rplc-2020-12-01.xsd"), "{cert}");
}

#[test]
fn closing_proposals_through_the_command_line() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    let chart = env.path("konton.txt");
    std::fs::write(
        &chart,
        "1930;Företagskonto\n2099;Årets resultat\n3001;Försäljning\n5420;Programvaror\n8999;Årets resultat\n",
    )
    .unwrap();
    env.ok(&["konto", "importera", chart.to_str().unwrap()]);
    let year = chrono_year();
    env.ok(&[
        "foresla",
        "--date",
        &format!("{year}-03-05"),
        "--text",
        "Försäljning",
        "--line",
        "1930=1000,00",
        "--line",
        "3001=-1000,00",
    ]);
    env.ok(&["godkann", "1"]);
    let next = (year.parse::<i32>().unwrap() + 1).to_string();
    let err = env.fails(&["bokslut", "ib", "--year", &year]);
    assert!(err.contains("lägg till det först"), "{err}");
    env.ok(&["ar", "lagg-till", &next]);
    let err = env.fails(&["bokslut", "ib", "--year", &year]);
    assert!(err.contains("bokför årets resultat"), "{err}");

    let out = env.ok(&["bokslut", "resultat", "--year", &year]);
    assert!(
        out.contains("Årets resultat") && out.contains("1 000,00") && out.contains("vinst"),
        "{out}"
    );
    assert!(out.contains("bok godkann 2"), "{out}");
    env.ok(&["godkann", "2"]);
    let err = env.fails(&["bokslut", "ib", "--year", &year]);
    assert!(err.contains("är inte stängt"), "{err}");
    for month in 1..=12 {
        let period = format!("{year}-{month:02}");
        env.ok(&["period", "review", &period]);
        env.ok(&["period", "close", &period]);
    }
    let out = env.ok(&["bokslut", "ib", "--year", &year]);
    assert!(
        out.contains("Ingående balans") && out.contains("bok godkann 3"),
        "{out}"
    );
    env.ok(&["godkann", "3"]);
    let journal = env.ok(&["grundbok", "--year", &next]);
    assert!(journal.contains("I1"), "{journal}");
    assert!(env.ok(&["verifiera"]).contains("Bokföringen är intakt"));
}

#[test]
fn year_archive_is_self_contained_and_verifiable() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    let chart = env.path("konton.txt");
    std::fs::write(&chart, "1930;Företagskonto\n5420;Programvaror\n").unwrap();
    env.ok(&["konto", "importera", chart.to_str().unwrap()]);
    let receipt = env.path("kvitto.pdf");
    std::fs::write(&receipt, b"%PDF-1.7 kvitto").unwrap();
    env.ok(&["underlag", "lagg-till", receipt.to_str().unwrap()]);
    let year = chrono_year();
    env.ok(&[
        "foresla",
        "--date",
        &format!("{year}-03-05"),
        "--text",
        "Programvara",
        "--line",
        "5420=100,00",
        "--line",
        "1930=-100,00",
        "--attachment",
        "1",
    ]);
    env.ok(&["godkann", "1"]);

    let target = env.path("usb");
    let out = env.ok(&["arkivpaket", target.to_str().unwrap(), "--year", &year]);
    assert!(
        out.contains("med 1 underlag") && out.contains("perioder är inte stängda"),
        "{out}"
    );
    let dir = target.join(format!("bokis-{year}"));
    for file in [
        "LASMIG.txt",
        "manifest.sha256",
        "historik.jsonl",
        "systemdokumentation.md",
        "program/bok",
        "rapporter/grundbok.txt",
        "rapporter/huvudbok.txt",
        "rapporter/saldobalans.txt",
        "rapporter/momsrapport.txt",
        "underlag/forteckning.csv",
    ] {
        assert!(dir.join(file).is_file(), "saknar {file}");
    }
    assert!(dir.join(format!("sie/bokis-{year}.se")).is_file());
    let journal = std::fs::read_to_string(dir.join("rapporter/grundbok.txt")).unwrap();
    assert!(
        journal.contains("A1") && journal.contains("Programvara"),
        "{journal}"
    );
    let index = std::fs::read_to_string(dir.join("underlag/forteckning.csv")).unwrap();
    assert!(
        index.contains("kvitto.pdf") && index.contains("A1"),
        "{index}"
    );

    // Kontrollen fungerar med vanliga verktyg, utan Bokis.
    if let Ok(check) = Command::new("sha256sum")
        .args(["-c", "--quiet", "manifest.sha256"])
        .current_dir(&dir)
        .output()
    {
        assert!(
            check.status.success(),
            "{}",
            String::from_utf8_lossy(&check.stdout)
        );
    }
    let err = env.fails(&["arkivpaket", target.to_str().unwrap(), "--year", &year]);
    assert!(err.contains("skrivs aldrig över"), "{err}");
    assert!(env.ok(&["historik"]).contains("arkivpaket"));
}

#[test]
fn reconcile_an_account_against_an_external_balance() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    let chart = env.path("konton.txt");
    std::fs::write(&chart, "1630;Skattekonto\n1930;Företagskonto\n").unwrap();
    env.ok(&["konto", "importera", chart.to_str().unwrap()]);
    let year = chrono_year();
    env.ok(&[
        "foresla",
        "--date",
        &format!("{year}-03-10"),
        "--text",
        "Till skattekontot",
        "--line",
        "1630=5000,00",
        "--line",
        "1930=-5000,00",
    ]);
    env.ok(&["godkann", "1"]);
    let ok = env.ok(&[
        "avstam",
        "1630",
        "--date",
        &format!("{year}-03-31"),
        "--balance",
        "5000,00",
    ]);
    assert!(ok.contains("Kontot stämmer."), "{ok}");
    let off = env.ok(&[
        "avstam",
        "1630",
        "--date",
        &format!("{year}-03-31"),
        "--balance",
        "4875,00",
        "--note",
        "ränta?",
    ]);
    assert!(
        off.contains("stämmer INTE") && off.contains("125,00"),
        "{off}"
    );
    assert!(env.ok(&["historik"]).contains("konto.avstamt"));
}

#[test]
fn rules_are_added_signed_and_listed() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    let out = env.ok(&[
        "regel",
        "lagg-till",
        "molntjanster",
        "--text",
        "Molntjänster: 5420 och 2641.",
        "--from",
        "2026-01-01",
    ]);
    assert!(out.contains("version 1 gäller från 2026-01-01"), "{out}");
    let out = env.ok(&[
        "regel",
        "lagg-till",
        "molntjanster",
        "--text",
        "Från juli: 6540.",
        "--from",
        "2026-07-01",
    ]);
    assert!(out.contains("version 2"), "{out}");
    let march = env.ok(&["regel", "lista", "--date", "2026-03-01"]);
    assert!(
        march.contains("molntjanster v1") && march.contains("5420"),
        "{march}"
    );
    let all = env.ok(&["regel", "lista", "--all"]);
    assert!(all.contains("v1") && all.contains("v2"), "{all}");
    assert!(
        env.fails(&["regel", "lagg-till", "x"])
            .contains("--text eller --file")
    );
    let verify = env.ok(&["verifiera"]);
    assert!(
        verify.contains("Reglerna ändras bara genom signerade systemändringar"),
        "{verify}"
    );
}

#[test]
fn insyn_export_is_readable_without_bokis() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    let chart = env.path("konton.txt");
    std::fs::write(&chart, "1930;Företagskonto\n5420;Programvaror\n").unwrap();
    env.ok(&["konto", "importera", chart.to_str().unwrap()]);
    let receipt = env.path("kvitto.pdf");
    std::fs::write(&receipt, b"%PDF-1.7 kvitto").unwrap();
    env.ok(&["underlag", "lagg-till", receipt.to_str().unwrap()]);
    let year = chrono_year();
    env.ok(&[
        "foresla",
        "--date",
        &format!("{year}-03-05"),
        "--text",
        "Programvara <b>licens</b>",
        "--line",
        "5420=100,00",
        "--line",
        "1930=-100,00",
        "--attachment",
        "1",
        "--approve",
    ]);

    let target = env.path("usb/insyn");
    let out = env.ok(&["insyn", "export", target.to_str().unwrap()]);
    assert!(out.contains("Manifestets SHA-256"), "{out}");
    for file in [
        "index.html".to_string(),
        "insyn.css".to_string(),
        format!("ar-{year}/grundbok.html"),
        format!("ar-{year}/grundbok.csv"),
        format!("ar-{year}/arsbokslut.html"),
        format!("ar-{year}/v-A1.html"),
        format!("sie/bokis-{year}.se"),
        "manifest.sha256".to_string(),
    ] {
        assert!(target.join(&file).is_file(), "saknar {file}");
    }
    let voucher = std::fs::read_to_string(target.join(format!("ar-{year}/v-A1.html"))).unwrap();
    assert!(
        voucher.contains("Programvara &lt;b&gt;licens&lt;/b&gt;"),
        "{voucher}"
    );
    assert!(voucher.contains("Öppna underlaget</a> (PDF"), "{voucher}");
    let sie = std::fs::read(target.join(format!("sie/bokis-{year}.se"))).unwrap();
    assert!(String::from_utf8_lossy(&sie).contains("#VER"));
    if let Ok(check) = Command::new("sha256sum")
        .args(["-c", "--quiet", "manifest.sha256"])
        .current_dir(&target)
        .output()
    {
        assert!(
            check.status.success(),
            "{}",
            String::from_utf8_lossy(&check.stdout)
        );
    }

    // Exporten hamnar i historiken, och en befintlig katalog skrivs aldrig över.
    assert!(env.ok(&["historik"]).contains("insyn"));
    let err = env.fails(&["insyn", "export", target.to_str().unwrap()]);
    assert!(err.contains("skrivs aldrig över"), "{err}");

    // Ett enskilt år, med året i katalogen.
    let one = env.path("usb/insyn-ett-ar");
    env.ok(&["insyn", "export", one.to_str().unwrap(), "--year", &year]);
    assert!(one.join(format!("ar-{year}/grundbok.html")).is_file());
}

#[test]
fn the_tax_account_statement_is_read_against_1630() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    let chart = env.path("konton.txt");
    std::fs::write(&chart, "1630;Skattekonto\n1930;Företagskonto\n").unwrap();
    env.ok(&["konto", "importera", chart.to_str().unwrap()]);
    let file = env.path("Kontoutdrag 559999-9991 2026-05-01--2026-08-01.csv");
    std::fs::write(
        &file,
        "\u{feff}\"Testbolaget AB\";\"559999-9991\";\"\"\r\n\"\";\"\";\"\"\r\n\
         \"\";\"Ingående saldo 2026-05-01\";\"0\"\r\n\
         \"2026-06-06\";\"Kostnadsränta\";\"-10\"\r\n\
         \"2026-07-11\";\"Inbetalning bokförd 260710\";\"24 000\"\r\n\
         \"\";\"Utgående saldo 2026-08-01\";\"23 990\"\r\n",
    )
    .unwrap();
    let out = env.ok(&["bank", "importera", file.to_str().unwrap()]);
    assert!(out.contains("läses som Skatteverkets kontoutdrag"), "{out}");
    assert!(
        out.contains("2 nya bankrader inlästa mot konto 1630"),
        "{out}"
    );
    let rows = env.ok(&["bank", "rader"]);
    assert!(rows.contains("Inbetalning bokförd 260710"), "{rows}");
}

#[test]
fn the_profile_and_the_agenda_live_beside_the_books() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    let year: i32 = chrono_year().parse().unwrap();
    let plan = env.path("data/planering.db");

    // Utan profil: datumen som inte beror på den, och vad som saknas. Att
    // titta skapar ingen fil.
    let out = env.ok(&["pagang", "--dagar", "1500"]);
    assert!(out.contains("momsperiod saknas i profilen"), "{out}");
    assert!(
        out.contains(&format!("Inkomstdeklaration 2 för {year}")),
        "{out}"
    );
    assert!(!out.contains("Momsdeklaration"), "{out}");
    env.ok(&["profil"]);
    assert!(!plan.exists());

    let source = ["--kalla", "Verksamt"];
    env.ok(&[&["profil", "satt", "momsperiod", "helar"], &source[..]].concat());
    env.ok(&[&["profil", "satt", "arbetsgivare", "nej"], &source[..]].concat());
    env.ok(&[&["profil", "satt", "preliminarskatt", "nej"], &source[..]].concat());
    let e = env.fails(&[&["profil", "satt", "momsperiod", "vecka"], &source[..]].concat());
    assert!(e.contains("helar, kvartal, manad, ingen"), "{e}");
    env.fails(&["profil", "satt", "momsperiod", "helar"]); // källan krävs
    let out = env.ok(&["profil"]);
    assert!(out.contains("Redovisningsperiod för moms: helar"), "{out}");

    let out = env.ok(&["pagang", "--dagar", "1500"]);
    assert!(out.contains(&format!("{}-08-17", year + 1)), "{out}");
    assert!(!out.contains("saknas i profilen"), "{out}");

    // Momsen blir klar genom bokföringen, det andra markeras för hand.
    let id = format!("moms-{year}");
    let e = env.fails(&["pagang", "klar", &id]);
    assert!(e.contains("--deklarerad"), "{e}");
    env.ok(&["moms", &year.to_string(), "--deklarerad"]);
    let out = env.ok(&["pagang", "--dagar", "1500"]);
    assert!(
        !out.contains(&format!("Momsdeklaration för {year}\n")),
        "{out}"
    );

    let ink2 = format!("ink2-{year}");
    env.ok(&["pagang", "klar", &ink2]);
    let out = env.ok(&["pagang", "--dagar", "1500"]);
    assert!(
        !out.contains(&format!("Inkomstdeklaration 2 för {year}\n")),
        "{out}"
    );
    env.fails(&["pagang", "klar", "finns-inte"]);
    // En stämma kan inte ha hållits före årets slut.
    env.fails(&["pagang", "klar", &format!("arsstamma-{year}")]);

    // Kopian tar med planeringen och den går att läsa in.
    let target = env.path("usb");
    let out = env.ok(&["kopia", "skapa", target.to_str().unwrap()]);
    assert!(out.contains("Planeringen"), "{out}");
    let copy = std::fs::read_dir(target.join("kopior"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let new = env.path("ny");
    let out = env.ok(&[
        "kopia",
        "las-in",
        copy.to_str().unwrap(),
        new.to_str().unwrap(),
    ]);
    assert!(
        out.contains("3 uppgifter i profilen, 1 markerade klara"),
        "{out}"
    );

    env.ok(&["pagang", "oppna", &ink2]);
    let out = env.ok(&["pagang", "--dagar", "1500"]);
    assert!(
        out.contains(&format!("Inkomstdeklaration 2 för {year}\n")),
        "{out}"
    );

    // Bokföringen har inte fått någon händelse av planeringen.
    let history = env.ok(&["historik"]);
    assert!(
        !history.contains("profil") && !history.contains("planering"),
        "{history}"
    );
    assert!(env.ok(&["verifiera"]).contains("Bokföringen är intakt"));
}

#[test]
fn watches_are_added_confirmed_and_finished() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    env.init();
    let day = |n: u64| {
        chrono::Local::now()
            .date_naive()
            .checked_add_days(chrono::Days::new(n))
            .unwrap()
            .to_string()
    };
    let (soon, far, past) = (day(30), day(300), "2020-01-01");
    assert!(env.ok(&["bevakning"]).contains("Inga bevakningar"));
    env.ok(&[
        "bevakning",
        "lagg-till",
        &soon,
        "Följ upp beslutet",
        "--paminn",
        "14",
    ]);
    env.ok(&["bevakning", "lagg-till", &far, "Säg upp avtalet"]);
    env.fails(&["bevakning", "lagg-till", past, "För sent"]);

    let out = env.ok(&["pagang"]);
    let (now, later) = out.split_once("Senare").unwrap();
    assert!(
        now.contains("Följ upp beslutet") && now.contains("bok bevakning klar 1"),
        "{out}"
    );
    assert!(later.contains("Säg upp avtalet"), "{out}");

    // Det agenten föreslår syns som obekräftat och bekräftas här.
    let today = chrono::Local::now().date_naive();
    let agent = bok_store::Actor::agent("testmodell");
    let mut plan = bok_planering::PlanStore::open(&env.path("data/planering.db"))
        .unwrap()
        .unwrap();
    let w = plan
        .add_watch(
            &bok_planering::NewWatch {
                title: "Kontrollera registreringen",
                date: soon.parse().unwrap(),
                remind_days: 7,
                note: "",
                source: "Beslutet",
                rationale: "Står i beslutet.",
            },
            &agent,
            today,
        )
        .unwrap();
    let f = plan
        .propose_fact(
            &bok_planering::NewFact {
                key: "arbetsgivare",
                value: "ja",
                valid_from: None,
                source: "Beslutet",
                retrieved: today,
            },
            "Står i beslutet.",
            &agent,
            today,
        )
        .unwrap();
    drop(plan);
    let out = env.ok(&["pagang"]);
    assert!(
        out.contains("Kontrollera registreringen (obekräftad)"),
        "{out}"
    );
    assert!(out.contains("1 uppgift i profilen väntar"), "{out}");
    assert!(out.contains("arbetsgivare saknas i profilen"), "{out}");
    let out = env.ok(&["profil"]);
    assert!(
        out.contains("Obekräftat") && out.contains("testmodell"),
        "{out}"
    );

    env.ok(&["bevakning", "bekrafta", &w.id.to_string()]);
    env.ok(&["profil", "bekrafta", &f.id.to_string()]);
    env.fails(&["profil", "avvisa", &f.id.to_string()]);
    let out = env.ok(&["pagang"]);
    assert!(
        !out.contains("obekräftad") && !out.contains("väntar"),
        "{out}"
    );
    assert!(!out.contains("arbetsgivare saknas"), "{out}");

    env.ok(&["bevakning", "klar", "1"]);
    env.ok(&["bevakning", "avvisa", "2"]);
    let out = env.ok(&["bevakning"]);
    assert!(
        !out.contains("Följ upp") && !out.contains("Säg upp"),
        "{out}"
    );
    env.ok(&["bevakning", "oppna", "1"]);
    assert!(env.ok(&["bevakning"]).contains("Följ upp beslutet"));
}

/// Bolaget registrerades den 16 mars men året lades upp från dagen då
/// aktiekapitalet sattes in. Rättningen når SIE-filen och insynen, och
/// bokföringen verifierar som förut.
#[test]
fn the_first_year_start_is_corrected_from_the_command_line() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    std::fs::create_dir_all(env.path("data")).unwrap();
    env.ok(&[
        "init",
        "--security",
        "mjukvara",
        "--company",
        "Testbolaget AB",
        "--orgnr",
        "559999-9991",
        "--year",
        "2026-03-02:2026-12-31",
    ]);
    let chart = env.path("konton.txt");
    std::fs::write(&chart, "1930;Företagskonto\n2081;Aktiekapital\n").unwrap();
    env.ok(&["konto", "importera", chart.to_str().unwrap()]);
    env.ok(&[
        "foresla",
        "--date",
        "2026-03-02",
        "--text",
        "Aktiekapital",
        "--line",
        "1930=25000",
        "--line",
        "2081=-25000",
        "--approve",
    ]);
    let before = env.ok(&["saldobalans"]);

    let err = env.fails(&["ar", "ratta-start", "2026-03-16"]);
    assert!(err.contains("--reason"), "{err}");
    let out = env.ok(&[
        "ar",
        "ratta-start",
        "2026-03-16",
        "--orsak",
        "Registreringsbevis från Bolagsverket",
    ]);
    assert!(
        out.contains("Daterade före 2026-03-16 men kvar i året, oförändrade: A1 (2026-03-02)."),
        "{out}"
    );
    assert!(
        out.contains("Räkenskapsår 2026 är nu 2026-03-16 – 2026-12-31."),
        "{out}"
    );
    let list = env.ok(&["ar", "lista"]);
    assert!(
        list.contains("2026-03-16 – 2026-12-31") && list.contains("(upplagt från 2026-03-02)"),
        "{list}"
    );
    env.ok(&["verifiera"]);

    // Samma saldon; aktiekapitalet är inte en ingående balans.
    let after = env.ok(&["saldobalans"]);
    assert_eq!(
        before.replace("2026-03-02", "2026-03-16"),
        after,
        "saldobalansen"
    );

    let sie = env.path("bok.se");
    env.ok(&["exportera", "sie", "--out", sie.to_str().unwrap()]);
    let sie = String::from_utf8_lossy(&std::fs::read(&sie).unwrap()).into_owned();
    assert!(sie.contains("#RAR 0 20260316 20261231"), "{sie}");
    assert!(sie.contains("20260302"), "A1 har kvar sitt datum: {sie}");

    // Räkenskapsårets början i deklarationen (fält 7011) är den rättade dagen.
    let ink2 = env.path("ink2");
    let out = env.ok(&[
        "deklaration",
        "ink2",
        ink2.to_str().unwrap(),
        "--year",
        "2026",
        "--postnr",
        "12345",
        "--postort",
        "Exempelstad",
    ]);
    assert!(out.contains("2026-03-16"), "{out}");
    let form = std::fs::read(ink2.join("BLANKETTER.SRU")).unwrap();
    let form = String::from_utf8_lossy(&form);
    assert!(form.contains("#UPPGIFT 7011 20260316"), "{form}");

    let pages = env.path("insyn");
    env.ok(&["insyn", "export", pages.to_str().unwrap(), "--year", "2026"]);
    let journal = std::fs::read_to_string(pages.join("ar-2026/grundbok.html")).unwrap();
    assert!(
        journal.contains("är rättat till 2026-03-16")
            && journal.contains("Registreringsbevis från Bolagsverket"),
        "{journal}"
    );
}
