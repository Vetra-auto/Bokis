//! `bok bokslut`: förslag om årets resultat, ingående balans, årets
//! avskrivningar, periodiseringar, överavskrivningar, periodiseringsfond och bolagsskatt.
//! Förslagen granskas och bokförs som alla andra, med `bok godkann` och
//! nyckeln. Avskrivningar, periodiseringar, periodiseringsfond och skatt
//! hanteras i [`crate::year_end_cmd`].

use anyhow::Result;
use clap::Subcommand;

use bok_store::Actor;
use bok_store::bok_core::AccountNumber;

use crate::{Ctx, render, resolve_year};

#[derive(Subcommand)]
pub enum ClosingCmd {
    /// Föreslår bokslutsverifikationen som för årets resultat till eget kapital (serie B).
    #[command(visible_alias = "resultat")]
    Result {
        /// Räkenskapsåret [standard: året som omfattar i dag].
        #[arg(long)]
        year: Option<String>,
        /// Resultatkontot som nollställs.
        #[arg(long, default_value = "8999")]
        result_account: AccountNumber,
        /// Kontot i eget kapital som tar emot resultatet (2019 för enskild firma).
        #[arg(long, default_value = "2099")]
        equity_account: AccountNumber,
    },
    /// Föreslår ingående balans för året efter (serie I) ur balanskontonas utgående saldon.
    #[command(visible_alias = "ib")]
    OpeningBalance {
        /// Året vars utgående balans förs över [standard: året som omfattar i dag].
        #[arg(long)]
        year: Option<String>,
    },
    /// Föreslår årets avskrivningar enligt plan ur inventarieregistret (serie B).
    #[command(visible_alias = "avskrivningar")]
    Depreciation {
        /// Räkenskapsåret [standard: året som omfattar i dag].
        #[arg(long)]
        year: Option<String>,
    },
    /// Föreslår överavskrivningar på maskiner och inventarier enligt 30- eller 20-regeln (serie B).
    #[command(visible_alias = "overavskrivningar")]
    Excess(crate::year_end_cmd::ExcessArgs),
    /// Föreslår en periodisering av en förutbetald eller upplupen kostnad eller intäkt (serie B).
    #[command(visible_alias = "periodisera")]
    Accrual(crate::year_end_cmd::AccrualArgs),
    /// Föreslår avsättning till periodiseringsfond, högst 25 % av överskottet (serie B).
    #[command(visible_alias = "periodiseringsfond")]
    Reserve(crate::year_end_cmd::ReserveArgs),
    /// Räknar bolagsskatten ur deklarationens överskott och föreslår den (serie B).
    #[command(visible_alias = "skatt")]
    Tax(crate::year_end_cmd::TaxArgs),
    /// Föreslår vinstdispositionen enligt årsstämman i det nya året: föregående års resultat
    /// från 2099 till balanserad vinst (2091) och en beslutad utdelning till 2898 (serie A).
    #[command(visible_alias = "vinstdisposition")]
    ProfitAllocation {
        /// Året dispositionen bokförs i, året efter det som avslutats [standard: året som
        /// omfattar stämmodagen].
        #[arg(long)]
        year: Option<String>,
        /// Årsstämmans datum.
        #[arg(long, visible_alias = "datum")]
        date: String,
        /// Utdelningen som stämman beslutat, i kronor: 10000 eller 10 000,00.
        #[arg(long, visible_alias = "utdelning", default_value = "0")]
        dividend: String,
        #[arg(long, default_value = "2099")]
        result_account: AccountNumber,
        #[arg(long, default_value = "2091")]
        retained_account: AccountNumber,
        #[arg(long, default_value = "2898")]
        dividend_account: AccountNumber,
    },
}

pub fn closing(ctx: &Ctx, cmd: ClosingCmd) -> Result<()> {
    let cmd = match cmd {
        ClosingCmd::Depreciation { year } => {
            return crate::year_end_cmd::depreciation(ctx, year.as_deref());
        }
        ClosingCmd::Accrual(args) => return crate::year_end_cmd::accrual(ctx, args),
        ClosingCmd::Tax(args) => return crate::year_end_cmd::tax(ctx, args),
        ClosingCmd::Reserve(args) => return crate::year_end_cmd::reserve(ctx, args),
        ClosingCmd::Excess(args) => return crate::year_end_cmd::excess(ctx, args),
        other => other,
    };
    let mut store = ctx.open()?;
    let actor = Actor::human(ctx.user.clone());
    let id = match cmd {
        ClosingCmd::Result {
            year,
            result_account,
            equity_account,
        } => {
            let y = resolve_year(&store, year.as_deref())?;
            let result = store.year_result(y.id)?;
            println!(
                "Årets resultat {}: {} ({}).",
                y.label(),
                render::amount(result),
                if result.is_negative() {
                    "förlust"
                } else {
                    "vinst"
                }
            );
            store.propose_year_result(&actor, y.id, result_account, equity_account)?
        }
        ClosingCmd::OpeningBalance { year } => {
            let y = resolve_year(&store, year.as_deref())?;
            store.propose_opening_balances(&actor, y.id)?
        }
        ClosingCmd::ProfitAllocation {
            year,
            date,
            dividend,
            result_account,
            retained_account,
            dividend_account,
        } => {
            let date = crate::input::parse_date(&date)?;
            let y = match year.as_deref() {
                Some(_) => resolve_year(&store, year.as_deref())?,
                None => store.fiscal_year_for_date(date)?.ok_or_else(|| {
                    anyhow::anyhow!("inget räkenskapsår omfattar stämmodagen {date}")
                })?,
            };
            let dividend = bok_store::bok_core::Money::parse(&dividend)?;
            store.propose_profit_allocation(
                &actor,
                y.id,
                date,
                dividend,
                result_account,
                retained_account,
                dividend_account,
            )?
        }
        ClosingCmd::Depreciation { .. }
        | ClosingCmd::Accrual(_)
        | ClosingCmd::Tax(_)
        | ClosingCmd::Reserve(_)
        | ClosingCmd::Excess(_) => {
            unreachable!("hanteras ovan")
        }
    };
    render::proposal(&store, &store.proposal(id)?)?;
    println!();
    println!("Förslag {id} väntar på beslut. Bokför det med `bok godkann {id}`.");
    Ok(())
}
