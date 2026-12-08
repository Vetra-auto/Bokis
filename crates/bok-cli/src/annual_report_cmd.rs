//! `bok arsredovisning`: årsredovisningen enligt K2 ur bokföringen.
//!
//! `text` lägger in styrelsens texter (JSON, mall:
//! `docs/arsredovisning-exempel.json`) för räkenskapsåret i
//! behandlingshistoriken. `skriv` tar fram årsredovisningen som en
//! fristående HTML-sida som går att skriva ut till PDF; en befintlig fil
//! skrivs aldrig över, och filen loggas med sin SHA-256. `kontroll` visar
//! kontrollerna: att balansräkningen balanserar, att årets resultat är
//! detsamma i resultat- och balansräkningen och att eget kapital går ihop.
//! `ixbrl` skriver samma årsredovisning som XHTML med inline-XBRL för
//! Bolagsverket, och fastställelseintyget som eget dokument när stämman har
//! hållits; filerna kontrolleras mot taxonomins elementlista först.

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
    /// Skriver årsredovisningen (och fastställelseintyget) som XHTML med
    /// inline-XBRL enligt Bolagsverkets K2-taxonomi, i en katalog.
    Ixbrl {
        /// Katalogen. Befintliga filer skrivs aldrig över.
        dir: PathBuf,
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
        println!("Obs: {}", crate::render::safe(&w));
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
        AnnualReportCmd::Ixbrl { dir, year } => ixbrl(ctx, &dir, year.as_deref())?,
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

fn ixbrl(ctx: &Ctx, dir: &Path, year: Option<&str>) -> Result<()> {
    use bok_arsredovisning::ixbrl_check::{check, check_sums};
    use bok_arsredovisning::taxonomy::{CERTIFICATE_ENTRY_POINT, ENTRY_POINT, Taxonomy};

    let mut store = ctx.open()?;
    let y = resolve_year(&store, year)?;
    let report = bok_bokslut::annual::annual_report(&store, &y)?;
    if !print_checks(&report) {
        bail!(
            "årsredovisningen för {} klarar inte kontrollerna; ingen iXBRL-fil skrivs",
            y.label()
        );
    }
    let undated = report.input.text.signing.undated();
    if !undated.is_empty() {
        bail!(
            "dag för underskriften saknas för {}; Bolagsverket kräver en dag för varje företrädare \
             (undertecknande.datum, eller datum per företrädare i texterna). Ingen iXBRL-fil skrivs",
            undated.join(", ")
        );
    }
    let taxonomy = Taxonomy::bundled();
    let label = y.label().replace('/', "-");
    let mut files = vec![(
        format!("arsredovisning-{label}.xhtml"),
        bok_arsredovisning::ixbrl::annual_report(&report),
        ENTRY_POINT,
    )];
    if let Some(c) = bok_arsredovisning::ixbrl::certificate(&report) {
        files.push((
            format!("faststallelseintyg-{label}.xhtml"),
            c,
            CERTIFICATE_ENTRY_POINT,
        ));
    }
    for (name, doc, schema) in &files {
        let mut c = check(doc, schema, &taxonomy);
        if *schema == ENTRY_POINT {
            check_sums(&mut c, &taxonomy);
        }
        if !c.is_ok() {
            for p in &c.problems {
                println!("FEL  {name}: {}", crate::render::safe(p));
            }
            bail!("{name} klarar inte kontrollen mot taxonomin; ingen fil skrivs");
        }
        println!(
            "OK   {name}: {} taggar finns i taxonomin och summorna stämmer",
            c.facts
        );
        if dir.join(name).exists() {
            bail!(
                "{} finns redan; välj en ny katalog",
                dir.join(name).display()
            );
        }
    }
    std::fs::create_dir_all(dir).with_context(|| format!("kan inte skapa {}", dir.display()))?;
    for (name, doc, _) in &files {
        let path = dir.join(name);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .with_context(|| format!("kan inte skapa {}", path.display()))?;
        std::io::Write::write_all(&mut file, doc.as_bytes())?;
        let sha = sha256_hex(doc.as_bytes());
        store.record_export(&ctx.actor(), "arsredovisning-ixbrl", y.id, name, &sha)?;
        println!("Skrev {} ({}).", path.display(), &sha[..12]);
    }
    if files.len() == 1 {
        println!(
            "Fastställelseintyget skrivs när årsstämman är angiven i texterna (faststallelse)."
        );
    }
    println!(
        "Filerna lämnas in hos Bolagsverket av företaget; Bokis skickar inget. \
         Bolagsverket validerar filerna vid inlämningen."
    );
    Ok(())
}
