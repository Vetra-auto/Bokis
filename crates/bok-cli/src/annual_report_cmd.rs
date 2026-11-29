//! `bok arsredovisning`: årsredovisningen enligt K2 ur bokföringen.
//!
//! `text` lägger in styrelsens texter (JSON, mall:
//! `docs/arsredovisning-exempel.json`) för räkenskapsåret i
//! behandlingshistoriken. `skriv` tar fram årsredovisningen som en
//! fristående HTML-sida som går att skriva ut till PDF; en befintlig fil
//! skrivs aldrig över, och filen loggas med sin SHA-256. `kontroll` visar
//! kontrollerna: att balansräkningen balanserar, att årets resultat är
//! detsamma i resultat- och balansräkningen och att eget kapital går ihop.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::Subcommand;

use bok_arsredovisning::{AnnualReport, ReportText};
use bok_store::bok_core::canonical::sha256_hex;

use crate::{Ctx, resolve_year};

#[derive(Subcommand)]
pub enum AnnualReportCmd {
    /// Lägger in styrelsens texter för räkenskapsåret ur en JSON-fil.
    Text {
        file: PathBuf,
        /// Räkenskapsåret [standard: året som omfattar i dag].
        #[arg(long)]
        year: Option<String>,
    },
    /// Skriver årsredovisningen som fristående HTML till en ny fil.
    #[command(visible_alias = "skriv")]
    Write {
        out: PathBuf,
        /// Räkenskapsåret [standard: året som omfattar i dag].
        #[arg(long)]
        year: Option<String>,
    },
    /// Visar årsredovisningens kontroller.
    #[command(visible_alias = "kontroll")]
    Check {
        /// Räkenskapsåret [standard: året som omfattar i dag].
        #[arg(long)]
        year: Option<String>,
    },
}

/// Skriver kontrollerna; sant om alla gick igenom.
fn print_checks(report: &AnnualReport) -> bool {
    for c in &report.checks {
        match &c.problem {
            None => println!("OK   {}", c.name),
            Some(p) => println!("FEL  {}: {}", c.name, crate::render::safe(p)),
        }
    }
    for w in report.warnings() {
        println!("Obs: {}", crate::render::safe(w));
    }
    report.is_ok()
}

/// Kör ett `bok arsredovisning`-kommando.
pub fn annual_report(ctx: &Ctx, cmd: AnnualReportCmd) -> Result<()> {
    match cmd {
        AnnualReportCmd::Text { file, year } => {
            let raw = std::fs::read_to_string(&file)
                .with_context(|| format!("kan inte läsa {}", file.display()))?;
            let text = ReportText::from_json(&raw)?;
            let mut store = ctx.open()?;
            let y = resolve_year(&store, year.as_deref())?;
            let value = serde_json::to_value(&text)?;
            let seq = store.set_annual_report_text(&ctx.actor(), y.id, &value)?;
            println!(
                "Årsredovisningens texter för {} är inlagda (händelse {seq}).",
                y.label()
            );
        }
        AnnualReportCmd::Write { out, year } => write(ctx, &out, year.as_deref())?,
        AnnualReportCmd::Check { year } => {
            let store = ctx.open()?;
            let y = resolve_year(&store, year.as_deref())?;
            let report = bok_bokslut::annual::annual_report(&store, &y)?;
            if !print_checks(&report) {
                bail!(
                    "årsredovisningen för {} klarar inte kontrollerna",
                    y.label()
                );
            }
        }
    }
    Ok(())
}

fn write(ctx: &Ctx, out: &Path, year: Option<&str>) -> Result<()> {
    if out.exists() {
        bail!("{} finns redan; välj ett nytt filnamn", out.display());
    }
    let mut store = ctx.open()?;
    let y = resolve_year(&store, year)?;
    let report = bok_bokslut::annual::annual_report(&store, &y)?;
    let ok = print_checks(&report);
    let page = bok_arsredovisning::html::page(&report);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(out)
        .with_context(|| format!("kan inte skapa {}", out.display()))?;
    std::io::Write::write_all(&mut file, page.as_bytes())?;
    let sha = sha256_hex(page.as_bytes());
    store.record_export(
        &ctx.actor(),
        "arsredovisning",
        y.id,
        &out.display().to_string(),
        &sha,
    )?;
    println!(
        "Årsredovisningen för {} är skriven till {} ({}).{}",
        y.label(),
        out.display(),
        &sha[..12],
        if ok {
            " Skriv ut den till PDF från webbläsaren."
        } else {
            " Den är märkt som utkast tills kontrollerna går igenom."
        }
    );
    Ok(())
}
