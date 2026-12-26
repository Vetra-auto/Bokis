//! `bok profil` och `bok pagang`: uppgifter om företaget och det som ska
//! göras, med sista dag och lagrum.
//!
//! Båda ligger i `planering.db` bredvid bokföringen och är inte
//! räkenskapsinformation. Bokföringen läses men ändras aldrig härifrån, och
//! inget behöver signeras.

use std::collections::BTreeMap;

use anyhow::{Context, Result, bail};
use chrono::{Days, NaiveDate};
use clap::{Args, Subcommand};

use bok_planering::{
    Agenda, Deadline, KEYS, Kind, NewFact, PlanStore, Profile, VERIFIED_THROUGH, agenda, beside,
    is_working_day, key_def, weekday,
};
use bok_store::Store;

use crate::{Ctx, input, render};

/// Så långt fram listan alltid räknas, för raden om vad som kommer senare.
const YEAR: u64 = 366;

#[derive(Args)]
pub struct ProfileArgs {
    #[command(subcommand)]
    command: Option<ProfileCmd>,
}

#[derive(Subcommand)]
pub enum ProfileCmd {
    /// Visar uppgifterna med källa och datum.
    #[command(visible_alias = "visa")]
    Show,
    /// Lägger in en uppgift, till exempel `momsperiod helar --kalla "Verksamt"`. Den ersätter en
    /// uppgift med samma nyckel och samma första dag.
    #[command(visible_alias = "satt")]
    Set {
        /// Uppgiften, till exempel momsperiod (`bok profil` visar alla).
        #[arg(value_name = "NYCKEL")]
        fact: String,
        #[arg(value_name = "VÄRDE")]
        value: String,
        /// Var uppgiften står.
        #[arg(long, visible_alias = "kalla")]
        source: String,
        /// Dagen då uppgiften lästes i källan [standard: i dag].
        #[arg(long, visible_alias = "hamtad")]
        retrieved: Option<String>,
        /// Första dagen uppgiften gäller [standard: från början].
        #[arg(long, visible_alias = "fran")]
        from: Option<String>,
    },
}

#[derive(Args)]
pub struct AgendaArgs {
    /// Hur många dagar framåt.
    #[arg(long, visible_alias = "dagar", default_value_t = 120, value_parser = clap::value_parser!(u32).range(0..=3660))]
    days: u32,
    #[command(subcommand)]
    command: Option<AgendaCmd>,
}

#[derive(Subcommand)]
pub enum AgendaCmd {
    /// Markerar något som klart, med id:t ur listan.
    #[command(visible_alias = "klar")]
    Done {
        id: String,
        /// Dagen det gjordes, för årsstämman dagen den hölls [standard: i dag].
        #[arg(long, visible_alias = "datum")]
        date: Option<String>,
    },
    /// Tar bort markeringen, så att det visas igen.
    #[command(visible_alias = "oppna")]
    Reopen { id: String },
}

pub fn profile(ctx: &Ctx, args: ProfileArgs) -> Result<()> {
    let store = ctx.open()?;
    let path = beside(&ctx.db);
    match args.command.unwrap_or(ProfileCmd::Show) {
        ProfileCmd::Show => {
            let profile = match PlanStore::open(&path)? {
                Some(plan) => plan.profile()?,
                None => Profile::default(),
            };
            show_profile(&store, &profile)?;
        }
        ProfileCmd::Set {
            fact,
            value,
            source,
            retrieved,
            from,
        } => {
            let today = store.today();
            let retrieved = match retrieved {
                Some(d) => input::parse_date(&d)?,
                None => today,
            };
            if retrieved > today {
                bail!("uppgiften kan inte vara hämtad {retrieved}, som är efter i dag");
            }
            let from = from.as_deref().map(input::parse_date).transpose()?;
            PlanStore::open_or_create(&path, today)?.set_fact(&NewFact {
                key: &fact,
                value: &value,
                valid_from: from,
                source: &source,
                retrieved,
                added_by: &ctx.user,
            })?;
            println!(
                "{fact} är {value}{}.",
                from.map(|d| format!(" från och med {d}"))
                    .unwrap_or_default()
            );
        }
    }
    Ok(())
}

fn show_profile(store: &Store, profile: &Profile) -> Result<()> {
    println!("Profil – {}", crate::company_line(store)?);
    println!();
    for f in &profile.facts {
        let title = key_def(&f.key).map_or(f.key.as_str(), |k| k.title);
        let from = f
            .valid_from
            .map(|d| format!(", från och med {d}"))
            .unwrap_or_default();
        println!("{title}: {}{from}", render::safe(&f.value));
        println!(
            "    {}, hämtad {}, inlagd av {}",
            render::safe(&f.source),
            f.retrieved,
            render::safe(&f.added_by)
        );
    }
    let missing: Vec<&bok_planering::KeyDef> =
        KEYS.iter().filter(|k| !profile.has(k.key)).collect();
    if !missing.is_empty() {
        if !profile.facts.is_empty() {
            println!();
        }
        println!("Saknas:");
        for k in missing {
            println!("  {:<16} {} ({})", k.key, k.title, k.values.join(", "));
        }
        println!("Lägg in med: bok profil satt <nyckel> <värde> --kalla \"<var det står>\"");
    }
    Ok(())
}

/// Planeringen som den är nu: profilen, det som är klart och dagen den
/// började användas.
fn load(ctx: &Ctx, today: NaiveDate) -> Result<(Profile, BTreeMap<String, NaiveDate>, NaiveDate)> {
    Ok(match PlanStore::open(&beside(&ctx.db))? {
        Some(plan) => (plan.profile()?, plan.done()?, plan.created()?),
        None => (Profile::default(), BTreeMap::new(), today),
    })
}

pub fn upcoming(ctx: &Ctx, args: AgendaArgs) -> Result<()> {
    let store = ctx.open()?;
    let today = store.today();
    let (profile, done, since) = load(ctx, today)?;
    let ahead = |days: u64| {
        today
            .checked_add_days(Days::new(days))
            .context("datumet är för långt fram")
    };
    match args.command {
        None => {
            let until = ahead(args.days.into())?;
            let far = until.max(ahead(YEAR)?);
            let all = agenda(&profile, &store, &done, since, today, far)?;
            println!(
                "På gång till och med {until} – {}",
                crate::company_line(&store)?
            );
            println!();
            print_agenda(&all, today, until);
        }
        Some(AgendaCmd::Done { id, date }) => {
            let day = match date {
                Some(d) => input::parse_date(&d)?,
                None => today,
            };
            if day > today {
                bail!("{day} är efter i dag; markera det när det är gjort");
            }
            // Allt upp till två år fram kan markeras, även det som är klart
            // i förväg.
            let all = agenda(&profile, &store, &done, since, today, ahead(2 * YEAR)?)?;
            let Some(item) = all.items.iter().find(|i| i.id == id) else {
                bail!("{id} finns inte i listan (se bok pagang --dagar 366)");
            };
            if !item.kind.done_by_hand() {
                bail!(
                    "momsen är klar när deklarationen är registrerad: bok moms {} --deklarerad",
                    vat_period_arg(item)
                );
            }
            if day < item.period.0 {
                bail!("{day} är före perioden, som börjar {}", item.period.0);
            }
            if item.kind == Kind::AnnualMeeting && day <= item.period.1 {
                bail!(
                    "årsstämman hålls efter räkenskapsårets slut {}, inte {day}",
                    item.period.1
                );
            }
            PlanStore::open_or_create(&beside(&ctx.db), today)?.mark_done(&id, day, &ctx.user)?;
            println!("{} är markerad klar {day}.", item.title);
        }
        Some(AgendaCmd::Reopen { id }) => {
            let Some(mut plan) = PlanStore::open(&beside(&ctx.db))? else {
                bail!("inget är markerat klart");
            };
            plan.reopen(&id)?;
            println!("{id} visas igen.");
        }
    }
    Ok(())
}

/// Perioden som `bok moms` skriver den: ett år, eller en eller flera månader.
fn vat_period_arg(item: &Deadline) -> String {
    let (from, to) = item.period;
    let (from, to) = (from.format("%Y-%m").to_string(), to.format("%Y-%m"));
    if from == to.to_string() {
        from
    } else {
        format!("{from}:{to}")
    }
}

/// "om 3 dagar", "i dag" eller "försenad 2 dagar".
fn distance(item: &Deadline, today: NaiveDate) -> String {
    let days = |n: i64| if n == 1 { "dag" } else { "dagar" };
    let left = (item.statutory - today).num_days();
    let late = (today - item.last_day).num_days();
    if late > 0 {
        format!("FÖRSENAD {late} {}", days(late))
    } else if left > 0 {
        format!("om {left} {}", days(left))
    } else {
        "SISTA DAGEN".into()
    }
}

fn print_agenda(all: &Agenda, today: NaiveDate, until: NaiveDate) {
    let (near, later): (Vec<&Deadline>, Vec<&Deadline>) =
        all.items.iter().partition(|i| i.statutory <= until);
    if near.is_empty() {
        println!("Inget i listan.");
        println!();
    }
    for item in near {
        println!(
            "{} {}, {}: {}",
            item.statutory,
            weekday(item.statutory),
            distance(item, today),
            item.title
        );
        if item.last_day != item.statutory {
            println!(
                "    Får göras {} {} enligt helgregeln (lagen 1930:173, 2 §).",
                weekday(item.last_day),
                item.last_day
            );
        } else if !is_working_day(item.statutory) {
            println!("    Dagen är ingen vardag. Räkna inte med att nästa vardag räcker.");
        }
        for r in &item.reasons {
            println!("    {r}");
        }
        if !item.verified() {
            println!(
                "    Inte kontrollerat för {}: reglerna är kontrollerade till och med {VERIFIED_THROUGH}.",
                item.statutory.format("%Y")
            );
        }
        println!("    {}  {}", item.law, item.url);
        if item.kind.done_by_hand() {
            println!("    Klart: bok pagang klar {}", item.id);
        } else {
            println!(
                "    Klart: bok moms {} --deklarerad, när deklarationen är lämnad",
                vat_period_arg(item)
            );
        }
        println!();
    }
    if !later.is_empty() {
        println!("Senare (visa mer med --dagar):");
        for item in later.iter().take(6) {
            println!("  {}  {}", item.statutory, item.title);
        }
        if later.len() > 6 {
            println!("  och {} till", later.len() - 6);
        }
        println!();
    }
    for m in &all.missing {
        println!("OBS: {m}");
    }
    if all.missing.iter().any(|m| m.contains("i profilen")) {
        println!("Lägg in med: bok profil satt <nyckel> <värde> --kalla \"<var det står>\"");
    }
}
