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
fn the_chain_head_is_stamped_and_verified() {
    let Some(env) = Env::new() else {
        eprintln!("ssh-keygen saknas; hoppar över testet");
        return;
    };
    let Some(tsa) = TestTsa::start() else {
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
    // Ingen tjänst är förvald.
    let none = env.bok(&["tidsstampel", "skapa"], &[]);
    assert!(!none.status.success());
    assert!(String::from_utf8_lossy(&none.stderr).contains("ingen tidsstämpeltjänst är vald"));

    let root = tsa.root_certificate();
    let root = root.to_str().unwrap();
    let out = env.ok(
        &["tidsstampel", "skapa", "--tsa", tsa.url(), "--ca", root],
        &[],
    );
    assert!(out.contains("Tidsstämpeln är sparad som händelse"), "{out}");
    assert!(out.contains("Signaturen är verifierad"), "{out}");
    // Med BOKIS_TSA och utan rot sparas den också.
    env.ok(&["tidsstampel", "skapa"], &[("BOKIS_TSA", tsa.url())]);
    let listed = env.ok(&["tidsstampel", "lista"], &[]);
    assert_eq!(listed.lines().count(), 2, "{listed}");
    let checked = env.ok(&["tidsstampel", "kontrollera", "--ca", root], &[]);
    assert!(
        checked.contains("2 tidsstämplar gäller kedjans hashar och är signerade"),
        "{checked}"
    );

    let verify = env.ok(&["verifiera"], &[("BOKIS_TSA_CA", root)]);
    assert!(
        verify.contains("Tidsstämplarna är signerade av tjänsten och gäller kedjans hashar (2"),
        "{verify}"
    );
    // Mot en annan rot håller signaturen inte.
    let Some(other) = TestTsa::start() else {
        return;
    };
    let wrong = env.bok(
        &[
            "tidsstampel",
            "kontrollera",
            "--ca",
            other.root_certificate().to_str().unwrap(),
        ],
        &[],
    );
    assert!(!wrong.status.success());
    let history = env.ok(&["historik"], &[]);
    assert!(history.contains("tidsstampel.skapad"), "{history}");
}
