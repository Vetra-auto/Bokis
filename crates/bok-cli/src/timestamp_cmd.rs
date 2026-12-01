//! `bok tidsstampel`: RFC 3161-tidsstämplar på behandlingshistorikens hash.
//!
//! `skapa` skickar hashen för kedjans senaste händelse till varje
//! tidsstämpeltjänst (TSA) i listan, kontrollerar svaren och sparar vart och
//! ett som en egen händelse. En tjänst som inte svarar blir en varning så
//! länge minst en har lyckats. `lista` visar de sparade, och `kontrollera`
//! prövar varje svar mot den stämplade hashen och, med rotcertifikat, mot
//! rotcertifikatet för den tjänst som signerade det.
//!
//! Listan är tom från början, alltså avstängd. Tjänsterna anges med `--tsa`
//! (flera gånger) eller `BOKIS_TSA` (adresser åtskilda med mellanslag eller
//! komma), och rotcertifikaten med `--ca` eller `BOKIS_TSA_CA` (en PEM-fil per
//! tjänst). Bara hashen lämnar datorn.

use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::Subcommand;

use bok_store::Actor;

use crate::Ctx;

#[derive(Subcommand)]
pub enum TimestampCmd {
    /// Tidsstämplar kedjans senaste händelse hos varje tjänst och sparar svaren i historiken.
    #[command(visible_alias = "skapa")]
    Create {
        /// En tidsstämpeltjänsts http-adress; ange flera gånger för flera [standard: BOKIS_TSA, tom = avstängd].
        #[arg(long)]
        tsa: Vec<String>,
        /// Rotcertifikat (PEM), en fil per tjänst; svaren verifieras innan de sparas [standard: BOKIS_TSA_CA].
        #[arg(long)]
        ca: Vec<PathBuf>,
        /// Körs av ett schemalagt jobb: händelserna loggas som system, inte som en person.
        #[arg(long, visible_alias = "schemalagd")]
        scheduled: bool,
    },
    /// Listar de sparade tidsstämplarna.
    #[command(visible_alias = "lista")]
    List,
    /// Kontrollerar de sparade tidsstämplarna mot kedjan och, med rotcertifikat, signaturerna.
    #[command(visible_alias = "kontrollera")]
    Check {
        /// Rotcertifikat (PEM), en fil per tjänst [standard: BOKIS_TSA_CA].
        #[arg(long)]
        ca: Vec<PathBuf>,
    },
}

/// En lista ur en miljövariabel: värden åtskilda med mellanslag eller komma.
fn env_list(name: &str) -> Vec<String> {
    std::env::var(name)
        .unwrap_or_default()
        .split([' ', ',', '\n', '\t'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Tjänsterna ur flaggorna, annars ur `BOKIS_TSA`. Tom lista = avstängt.
pub fn tsa_list(flags: Vec<String>) -> Vec<String> {
    let flags: Vec<String> = flags
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if flags.is_empty() {
        env_list("BOKIS_TSA")
    } else {
        flags
    }
}

/// Rotcertifikaten ur flaggorna, annars ur `BOKIS_TSA_CA`.
pub fn ca_list(flags: Vec<PathBuf>) -> Vec<PathBuf> {
    if flags.is_empty() {
        env_list("BOKIS_TSA_CA")
            .into_iter()
            .map(PathBuf::from)
            .collect()
    } else {
        flags
    }
}

/// Kontrollerar de sparade tidsstämplarna: hashen i varje svar är den
/// stämplade, och med rotcertifikat är varje svar signerat av en tjänst som
/// ett av dem har utfärdat. Ger antal och problem.
pub fn check_all(store: &bok_store::Store, cas: &[PathBuf]) -> Result<(usize, Vec<String>)> {
    let mut problems = Vec::new();
    let all = store.timestamps()?;
    for t in &all {
        let label = format!(
            "tidsstämpel {} (händelse {}, {})",
            t.event_seq,
            t.stamped_seq,
            crate::render::safe(&t.tsa)
        );
        match bok_tidsstampel::inspect(&t.response) {
            Err(e) => problems.push(format!("{label}: {e}")),
            Ok(info) if !info.granted => {
                problems.push(format!("{label}: inte beviljad ({})", info.status))
            }
            Ok(info) if !info.digest_hex.eq_ignore_ascii_case(&t.hash) => {
                problems.push(format!("{label}: gäller en annan hash än händelsens"))
            }
            Ok(_) => {}
        }
        if !cas.is_empty()
            && let Err(e) = bok_tidsstampel::verify_any(&t.response, &t.hash, cas)
        {
            problems.push(format!(
                "{label}: inget av rotcertifikaten godtar svaret ({e})"
            ));
        }
    }
    Ok((all.len(), problems))
}

fn create(ctx: &Ctx, tsa: Vec<String>, ca: Vec<PathBuf>, scheduled: bool) -> Result<()> {
    let urls = tsa_list(tsa);
    if urls.is_empty() {
        println!(
            "Tidsstämpling är avstängd: ingen tjänst i --tsa eller BOKIS_TSA \
             (se Tidsstämplar i docs/anvandning.md)."
        );
        return Ok(());
    }
    let cas = ca_list(ca);
    let actor = if scheduled {
        Actor::system("bok-tidsstampel")
    } else {
        ctx.actor()
    };
    let mut store = ctx.open()?;
    // Samma hash till alla tjänster: kedjans topp före den första sparade stämpeln.
    let (seq, hash) = store.chain_head()?;
    println!(
        "Tidsstämplar händelse {seq} ({}…) hos {} tjänster.",
        &hash[..12],
        urls.len()
    );
    let mut saved = 0;
    for url in &urls {
        match bok_tidsstampel::stamp(url, &hash, &cas) {
            Ok(s) => {
                let id =
                    store.record_timestamp(&actor, seq, &hash, url, &s.info.time, &s.response)?;
                saved += 1;
                println!(
                    "OK   {}: {} (serienummer {}), sparad som händelse {id}{}",
                    crate::render::safe(url),
                    crate::render::safe(&s.info.time),
                    crate::render::safe(&s.info.serial),
                    if cas.is_empty() {
                        ""
                    } else {
                        ", signaturen verifierad"
                    }
                );
            }
            Err(e) => println!(
                "Varning: {}: {}",
                crate::render::safe(url),
                crate::render::safe(&e.to_string())
            ),
        }
    }
    if saved == 0 {
        bail!("ingen av de {} tjänsterna gav en tidsstämpel", urls.len());
    }
    println!(
        "{saved} av {} tjänster gav en tidsstämpel på händelse {seq}.{}",
        urls.len(),
        if cas.is_empty() {
            " Ange rotcertifikat med --ca eller BOKIS_TSA_CA för att verifiera signaturerna."
        } else {
            ""
        }
    );
    Ok(())
}

/// Kör ett `bok tidsstampel`-kommando.
pub fn timestamp(ctx: &Ctx, cmd: TimestampCmd) -> Result<()> {
    match cmd {
        TimestampCmd::Create { tsa, ca, scheduled } => create(ctx, tsa, ca, scheduled)?,
        TimestampCmd::List => {
            let store = ctx.open()?;
            let all = store.timestamps()?;
            if all.is_empty() {
                println!("Inga tidsstämplar. Skapa en med `bok tidsstampel skapa --tsa <adress>`.");
            }
            for t in all {
                println!(
                    "{:>5}  händelse {:>5}  {}  {}  {}",
                    t.event_seq,
                    t.stamped_seq,
                    crate::render::safe(&t.tsa_time),
                    &t.hash[..t.hash.len().min(16)],
                    crate::render::safe(&t.tsa)
                );
            }
        }
        TimestampCmd::Check { ca } => {
            let store = ctx.open()?;
            let cas = ca_list(ca);
            let (n, problems) = check_all(&store, &cas)?;
            for p in &problems {
                println!("FEL  {p}");
            }
            if !problems.is_empty() {
                bail!("{} problem i {n} tidsstämplar", problems.len());
            }
            println!(
                "{n} tidsstämplar gäller kedjans hashar{}.",
                if cas.is_empty() {
                    "; ange --ca eller BOKIS_TSA_CA för att pröva signaturerna"
                } else {
                    " och är signerade av sina tjänster"
                }
            );
        }
    }
    Ok(())
}
