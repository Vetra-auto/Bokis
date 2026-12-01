//! `bok tidsstampel`: RFC 3161-tidsstämplar på behandlingshistorikens hash.
//!
//! `skapa` skickar hashen för kedjans senaste händelse till en
//! tidsstämpeltjänst (TSA), kontrollerar svaret och sparar det som en
//! händelse. `lista` visar de sparade, och `kontrollera` prövar varje svar
//! mot den stämplade hashen och, med ett rotcertifikat, tjänstens signatur.
//!
//! Ingen tjänst är förvald. Adressen anges med `--tsa` eller `BOKIS_TSA`, och
//! rotcertifikatet med `--ca` eller `BOKIS_TSA_CA`. Bara hashen lämnar datorn.

use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::Subcommand;

use crate::Ctx;

#[derive(Subcommand)]
pub enum TimestampCmd {
    /// Tidsstämplar kedjans senaste händelse och sparar svaret i historiken.
    #[command(visible_alias = "skapa")]
    Create {
        /// Tidsstämpeltjänstens http-adress [standard: BOKIS_TSA; ingen är förvald].
        #[arg(long)]
        tsa: Option<String>,
        /// Tjänstens rotcertifikat (PEM); svaret verifieras innan det sparas [standard: BOKIS_TSA_CA].
        #[arg(long)]
        ca: Option<PathBuf>,
    },
    /// Listar de sparade tidsstämplarna.
    #[command(visible_alias = "lista")]
    List,
    /// Kontrollerar de sparade tidsstämplarna mot kedjan och, med ett rotcertifikat, signaturen.
    #[command(visible_alias = "kontrollera")]
    Check {
        /// Tjänstens rotcertifikat (PEM) [standard: BOKIS_TSA_CA].
        #[arg(long)]
        ca: Option<PathBuf>,
    },
}

/// Rotcertifikatet ur flaggan eller `BOKIS_TSA_CA`.
pub fn ca_path(flag: Option<PathBuf>) -> Option<PathBuf> {
    flag.or_else(|| std::env::var_os("BOKIS_TSA_CA").map(PathBuf::from))
        .filter(|p| !p.as_os_str().is_empty())
}

/// Kontrollerar de sparade tidsstämplarna: hashen i svaret är den
/// stämplade, och med `ca` också signaturen. Ger antal och problem.
pub fn check_all(
    store: &bok_store::Store,
    ca: Option<&std::path::Path>,
) -> Result<(usize, Vec<String>)> {
    let mut problems = Vec::new();
    let all = store.timestamps()?;
    for t in &all {
        let label = format!("tidsstämpel {} (händelse {})", t.event_seq, t.stamped_seq);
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
        if let Some(ca) = ca
            && let Err(e) = bok_tidsstampel::verify(&t.response, &t.hash, ca)
        {
            problems.push(format!("{label}: {e}"));
        }
    }
    Ok((all.len(), problems))
}

/// Kör ett `bok tidsstampel`-kommando.
pub fn timestamp(ctx: &Ctx, cmd: TimestampCmd) -> Result<()> {
    match cmd {
        TimestampCmd::Create { tsa, ca } => {
            let Some(url) = tsa
                .or_else(|| std::env::var("BOKIS_TSA").ok())
                .filter(|u| !u.trim().is_empty())
            else {
                bail!(
                    "ingen tidsstämpeltjänst är vald; ange --tsa <http-adress> eller BOKIS_TSA \
                     (se docs/anvandning.md, Tidsstämplar)"
                );
            };
            let ca = ca_path(ca);
            let mut store = ctx.open()?;
            let (seq, hash) = store.chain_head()?;
            println!(
                "Skickar hashen för händelse {seq} ({}…) till {url}.",
                &hash[..12]
            );
            let s = bok_tidsstampel::stamp(&url, &hash, ca.as_deref())?;
            let id = store.record_timestamp(
                &ctx.actor(),
                seq,
                &hash,
                &url,
                &s.info.time,
                &s.response,
            )?;
            println!(
                "Tidsstämpeln är sparad som händelse {id}: händelse {seq} fanns {} (serienummer {}).{}",
                s.info.time,
                s.info.serial,
                if ca.is_some() {
                    " Signaturen är verifierad mot rotcertifikatet."
                } else {
                    " Ange --ca för att verifiera signaturen."
                }
            );
        }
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
            let ca = ca_path(ca);
            let (n, problems) = check_all(&store, ca.as_deref())?;
            for p in &problems {
                println!("FEL  {}", crate::render::safe(p));
            }
            if !problems.is_empty() {
                bail!(
                    "{} av {n} tidsstämplar klarar inte kontrollen",
                    problems.len()
                );
            }
            println!(
                "{n} tidsstämplar gäller kedjans hashar{}.",
                if ca.is_some() {
                    " och är signerade av tjänsten"
                } else {
                    "; ange --ca för att pröva signaturerna"
                }
            );
        }
    }
    Ok(())
}
