//! Bokslut: förslag om årets resultat (serie B) och ingående balans för
//! nästa år (serie I). Båda är vanliga förslag; de bokförs först när en
//! människa godkänner dem med sin nyckel.

use bok_core::voucher::Line;
use bok_core::{AccountNumber, Money, PeriodStatus, Series};
use chrono::NaiveDate;
use rusqlite::params;

use super::fiscal_year_by_id;
use crate::model::*;
use crate::write::Actor;
use crate::{Result, Store, StoreError};

impl Store {
    /// Årets resultat enligt resultatkontona (klass 3–8): positivt är vinst.
    /// När resultatet är bokfört mot eget kapital (serie B) är det noll.
    pub fn year_result(&self, fiscal_year_id: i64) -> Result<Money> {
        let net: i64 = self
            .trial_balance(fiscal_year_id)?
            .iter()
            .filter(|r| r.account.is_result_account())
            .map(|r| r.closing.ore())
            .sum();
        Ok(Money::from_ore(-net))
    }

    /// Föreslår bokslutsverifikationen som för årets resultat från
    /// `result_account` (normalt 8999) till `equity_account` (normalt 2099),
    /// daterad räkenskapsårets sista dag.
    /// Förslag daterade `from`–`to` som ännu inte är beslutade, utom de vars
    /// idempotensnyckel börjar med `except` (samma slags bokslutsförslag, som
    /// får läggas om). Id och beskrivning.
    pub fn undecided_proposals(
        &self,
        from: NaiveDate,
        to: NaiveDate,
        except: &str,
    ) -> Result<Vec<(i64, String)>> {
        let mut stmt = self.conn().prepare(
            "SELECT f.id, f.beskrivning FROM forslag f
             WHERE f.datum BETWEEN ?1 AND ?2
               AND NOT EXISTS (SELECT 1 FROM beslut b WHERE b.forslag_id = f.id)
               AND (?3 = '' OR f.idempotensnyckel IS NULL OR substr(f.idempotensnyckel, 1, length(?3)) <> ?3)
             ORDER BY f.id",
        )?;
        let rows = stmt
            .query_map(params![from.to_string(), to.to_string(), except], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Ett fel som räknar upp obeslutade förslag i året, om det finns några.
    /// Bokslutet följer en ordning: avskrivningar och periodiseringar,
    /// periodiseringsfond, skatt, årets resultat. Varje steg räknar på det
    /// som är bokfört, så det som väntar ska beslutas först.
    pub fn require_decided(&self, year: &FiscalYear, except: &str, step: &str) -> Result<()> {
        let pending = self.undecided_proposals(year.original_start, year.end, except)?;
        if pending.is_empty() {
            return Ok(());
        }
        Err(StoreError::Invalid(format!(
            "{step} räknas på det bokförda, men {} i {} väntar på beslut: {}; godkänn eller avslå dem först",
            if pending.len() == 1 {
                "ett förslag"
            } else {
                "förslag"
            },
            year.label(),
            pending
                .iter()
                .map(|(id, text)| format!("{id} ({text})"))
                .collect::<Vec<_>>()
                .join(", ")
        )))
    }

    pub fn propose_year_result(
        &mut self,
        actor: &Actor,
        fiscal_year_id: i64,
        result_account: AccountNumber,
        equity_account: AccountNumber,
    ) -> Result<i64> {
        let year = fiscal_year_by_id(self.conn(), fiscal_year_id)?;
        self.require_decided(&year, "bokslut:resultat:", "Årets resultat")?;
        if !result_account.is_result_account() || !equity_account.is_balance_account() {
            return Err(StoreError::Invalid(format!(
                "resultatet förs från ett resultatkonto till ett balanskonto, inte från {result_account} till {equity_account}"
            )));
        }
        let result = self.year_result(fiscal_year_id)?;
        if result.is_zero() {
            return Err(StoreError::Invalid(format!(
                "årets resultat för {} är noll; det är redan bokfört eller året saknar resultatposter",
                year.label()
            )));
        }
        // Vinst: debet resultatkontot, kredit eget kapital. Förlust: tvärtom.
        let lines = vec![
            Line::from_signed(result_account, result),
            Line::from_signed(equity_account, -result),
        ];
        let proposal = NewProposal {
            series: Series::B,
            date: year.end,
            description: format!("Årets resultat {}", year.label()),
            counterparty: None,
            lines,
            attachments: vec![],
            idempotency_key: Some(format!(
                "bokslut:resultat:{fiscal_year_id}:{}",
                result.ore()
            )),
            provenance: Provenance::default(),
        };
        self.create_proposal(actor, &proposal)
    }

    /// Föreslår ingående balans för räkenskapsåret efter `fiscal_year_id`:
    /// varje balanskontos utgående saldo, daterat nya årets första dag, i
    /// serie I. Balanskontona måste gå jämnt ut, det vill säga årets resultat
    /// måste vara bokfört, och nästa år får inte redan ha en ingående balans.
    pub fn propose_opening_balances(&mut self, actor: &Actor, fiscal_year_id: i64) -> Result<i64> {
        let conn = self.conn();
        let from = fiscal_year_by_id(conn, fiscal_year_id)?;
        let next = self
            .fiscal_years()?
            .into_iter()
            .find(|y| from.end.succ_opt() == Some(y.start))
            .ok_or_else(|| {
                StoreError::Invalid(format!(
                    "det finns inget räkenskapsår som börjar dagen efter {}; lägg till det först",
                    from.end
                ))
            })?;
        let posted: i64 = conn.query_row(
            "SELECT COUNT(*) FROM verifikationer WHERE rakenskapsar_id = ?1 AND serie = 'I'",
            params![next.id],
            |r| r.get(0),
        )?;
        if posted > 0 {
            return Err(StoreError::Invalid(format!(
                "räkenskapsåret {} har redan en bokförd ingående balans",
                next.label()
            )));
        }
        let balances: Vec<(AccountNumber, Money)> = self
            .trial_balance(fiscal_year_id)?
            .into_iter()
            .filter(|r| r.account.is_balance_account() && !r.closing.is_zero())
            .map(|r| (r.account, r.closing))
            .collect();
        let sum: i64 = balances.iter().map(|(_, m)| m.ore()).sum();
        if sum != 0 {
            return Err(StoreError::Invalid(format!(
                "balanskontona för {} går inte jämnt ut (skillnad {}); bokför årets resultat ({}) i serie B först",
                from.label(),
                Money::from_ore(sum),
                self.year_result(fiscal_year_id)?
            )));
        }
        if balances.is_empty() {
            return Err(StoreError::Invalid(format!(
                "inga balanskonton har saldo vid utgången av {}",
                from.label()
            )));
        }
        let open: Vec<String> = self
            .periods(fiscal_year_id)?
            .into_iter()
            .filter(|p| !matches!(p.status, PeriodStatus::Closed | PeriodStatus::Locked))
            .map(|p| p.label())
            .collect();
        if !open.is_empty() {
            return Err(StoreError::Invalid(format!(
                "räkenskapsåret {} är inte stängt ({} öppna: {}); ingående balans för nästa år \
                 föreslås när året är avslutat och alla perioder stängda",
                from.label(),
                if open.len() == 1 {
                    "en period är"
                } else {
                    "perioder är"
                },
                open.join(", ")
            )));
        }
        let fingerprint: String = balances
            .iter()
            .map(|(a, m)| format!("{a}={}", m.ore()))
            .collect::<Vec<_>>()
            .join(",");
        let proposal = NewProposal {
            series: Series::I,
            date: next.start,
            description: format!("Ingående balans {} från {}", next.label(), from.label()),
            counterparty: None,
            lines: balances
                .iter()
                .map(|(a, m)| Line::from_signed(*a, *m))
                .collect(),
            attachments: vec![],
            idempotency_key: Some(format!(
                "bokslut:ib:{fiscal_year_id}:{}",
                bok_core::canonical::sha256_hex(fingerprint.as_bytes())
            )),
            provenance: Provenance::default(),
        };
        self.create_proposal(actor, &proposal)
    }

    /// Föreslår vinstdispositionen i det nya året: årets resultat, som står
    /// som ingående balans på `result_account` (normalt 2099), förs till
    /// `retained_account` (normalt 2091 Balanserad vinst eller förlust), och
    /// en utdelning som stämman beslutat till `dividend_account` (normalt
    /// 2898 Outtagen vinstutdelning). Daterad stämmodagen, i serie A.
    #[allow(clippy::too_many_arguments)]
    pub fn propose_profit_allocation(
        &mut self,
        actor: &Actor,
        fiscal_year_id: i64,
        date: NaiveDate,
        dividend: Money,
        result_account: AccountNumber,
        retained_account: AccountNumber,
        dividend_account: AccountNumber,
    ) -> Result<i64> {
        let year = fiscal_year_by_id(self.conn(), fiscal_year_id)?;
        if !year.contains(date) {
            return Err(StoreError::Invalid(format!(
                "stämmodagen {date} ligger inte i räkenskapsåret {}; dispositionen bokförs i året efter det som avslutats",
                year.label()
            )));
        }
        if dividend.is_negative() {
            return Err(StoreError::Invalid(format!(
                "utdelningen kan inte vara negativ, inte {dividend}"
            )));
        }
        let opening = self
            .trial_balance(fiscal_year_id)?
            .into_iter()
            .find(|r| r.account == result_account)
            .map(|r| r.opening)
            .unwrap_or(Money::ZERO);
        if opening.is_zero() {
            return Err(StoreError::Invalid(format!(
                "{result_account} har ingen ingående balans i {}; bokför ingående balans för året först",
                year.label()
            )));
        }
        let moved: i64 = self.conn().query_row(
            "SELECT COUNT(*) FROM verifikationer v JOIN rader r ON r.verifikation_id = v.id
             WHERE v.rakenskapsar_id = ?1 AND v.serie <> 'I' AND r.konto = ?2",
            params![fiscal_year_id, i64::from(result_account)],
            |r| r.get(0),
        )?;
        if moved > 0 {
            return Err(StoreError::Invalid(format!(
                "{result_account} har redan bokförda rader i {} utöver den ingående balansen; dispositionen är troligen gjord",
                year.label()
            )));
        }
        // Vinst står i kredit (negativ). Förlust kan inte delas ut.
        let profit = -opening.ore();
        if profit < 0 && !dividend.is_zero() {
            return Err(StoreError::Invalid(format!(
                "föregående år gav förlust ({}); ingen utdelning ur årets resultat",
                Money::from_ore(profit)
            )));
        }
        let mut lines = vec![Line::from_signed(result_account, Money::from_ore(profit))];
        let retained = profit - dividend.ore();
        if retained != 0 {
            lines.push(Line::from_signed(
                retained_account,
                Money::from_ore(-retained),
            ));
        }
        if !dividend.is_zero() {
            lines.push(Line::from_signed(dividend_account, -dividend));
        }
        let proposal = NewProposal {
            series: Series::A,
            date,
            description: if dividend.is_zero() {
                "Vinstdisposition enligt årsstämman".to_string()
            } else {
                format!("Vinstdisposition enligt årsstämman, utdelning {dividend}")
            },
            counterparty: None,
            lines,
            attachments: vec![],
            idempotency_key: Some(format!(
                "vinstdisposition:{fiscal_year_id}:{profit}:{}",
                dividend.ore()
            )),
            provenance: Provenance::default(),
        };
        self.create_proposal(actor, &proposal)
    }
}
