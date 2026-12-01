//! `bok tidsstampel` mot en lokal tidsstämpeltjänst med egen testrot, och
//! att `bok verifiera` prövar de sparade tidsstämplarna.

use std::path::PathBuf;
use std::process::{Command, Output};

use bok_tidsstampel::test_tsa::TestTsa;

struct Env {
    dir: tempfile::TempDir,
}

impl Env {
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

    fn bok(&self, args: &[&str], extra: &[(&str, &str)]) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_bok"));
        c.args(args)
            .env("BOKIS_DB", self.path("data/bokis.db"))
            .env("BOKIS_KEY", self.path("nyckel"))
            .env("BOKIS_USER", "testare")
            .env_remove("BOKIS_TSA")
            .env_remove("BOKIS_TSA_CA")
            .current_dir(self.dir.path());
        for (k, v) in extra {
            c.env(k, v);
        }
        c.output().unwrap()
    }

    fn ok(&self, args: &[&str], extra: &[(&str, &str)]) -> String {
        let out = self.bok(args, extra);
        assert!(
            out.status.success(),
            "bok {args:?} misslyckades:\n{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
}

#[test]
fn every_service_gets_the_same_hash_and_each_answer_verifies() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    let (Some(a), Some(b)) = (TestTsa::start(), TestTsa::start()) else {
        eprintln!("openssl saknas; hoppar över testet");
        return;
    };
    std::fs::create_dir_all(env.path("data")).unwrap();
    env.ok(
        &[
            "init",
            "--security",
            "mjukvara",
            "--company",
            "Testbolaget AB",
            "--orgnr",
            "559999-9991",
        ],
        &[],
    );
    // Tom lista: avstängt, och inget händer.
    let off = env.ok(&["tidsstampel", "skapa"], &[]);
    assert!(off.contains("Tidsstämpling är avstängd"), "{off}");
    assert!(
        env.ok(&["tidsstampel", "lista"], &[])
            .contains("Inga tidsstämplar")
    );

    // Två tjänster och en som inte svarar, ur miljön som i /etc/environment.
    let dead = "http://127.0.0.1:9/tsr";
    let urls = format!("{} {},{dead}", a.url(), b.url());
    let ra = a.root_certificate();
    let rb = b.root_certificate();
    let roots = format!("{} {}", ra.display(), rb.display());
    let out = env.ok(
        &["tidsstampel", "skapa", "--schemalagd"],
        &[("BOKIS_TSA", &urls), ("BOKIS_TSA_CA", &roots)],
    );
    assert_eq!(out.matches("OK   ").count(), 2, "{out}");
    assert!(out.contains(&format!("Varning: {dead}")), "{out}");
    assert!(out.contains("2 av 3 tjänster gav en tidsstämpel"), "{out}");
    let listed = env.ok(&["tidsstampel", "lista"], &[]);
    assert_eq!(listed.lines().count(), 2, "{listed}");
    // Båda svaren gäller samma händelse.
    let stamped: Vec<&str> = listed
        .lines()
        .map(|l| l.split_whitespace().nth(2).unwrap())
        .collect();
    assert_eq!(stamped[0], stamped[1], "{listed}");
    let history = env.ok(&["historik"], &[]);
    assert!(history.contains("bok-tidsstampel (system"), "{history}");

    // bok verifiera prövar varje svar mot sin tjänsts rot.
    let verify = env.ok(&["verifiera"], &[("BOKIS_TSA_CA", &roots)]);
    assert!(
        verify
            .contains("Tidsstämplarna är signerade av sina tjänster och gäller kedjans hashar (2"),
        "{verify}"
    );
    // Med bara A:s rot håller B:s svar inte.
    let one = env.bok(
        &["tidsstampel", "kontrollera", "--ca", ra.to_str().unwrap()],
        &[],
    );
    assert!(!one.status.success());
    assert!(String::from_utf8_lossy(&one.stdout).contains("inget av rotcertifikaten godtar"));

    // Alla nere: ett fel, och inget sparas.
    let none = env.bok(&["tidsstampel", "skapa", "--tsa", dead], &[]);
    assert!(!none.status.success());
    assert!(String::from_utf8_lossy(&none.stderr).contains("ingen av de 1 tjänsterna"));
    assert_eq!(env.ok(&["tidsstampel", "lista"], &[]).lines().count(), 2);
}
