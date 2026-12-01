//! Aktiebolagets eget kapital enligt K2 punkt 4.12, post för post ur
//! kontona.
//!
//! INK2R har bara bundet (2.27) och fritt (2.28) eget kapital. Årsredovisningen
//! visar posterna, så de räknas ur kontona i 2080–2099 med kopplingen i
//! `data/k2-eget-kapital-bas.txt` (BAS 2026). Ett obokfört resultat läggs till
//! posten Årets resultat, så att balansräkningen visar läget före
//! resultatdispositionen.

use bok_core::AccountNumber;
use bok_deklaration::AccountBalance;

use crate::ReportError;

/// Kopplingen mellan K2:s poster och BAS-kontona, inbyggd.
pub const BAS: &str = include_str!("../data/k2-eget-kapital-bas.txt");

/// Posterna i bundet eget kapital, i uppställningens ordning.
pub const RESTRICTED: [&str; 5] = [
    "Aktiekapital",
    "Ej registrerat aktiekapital",
    "Bunden överkursfond",
    "Uppskrivningsfond",
    "Reservfond",
];
/// Posterna i fritt eget kapital, i uppställningens ordning.
pub const UNRESTRICTED: [&str; 3] = ["Fri överkursfond", "Balanserat resultat", "Årets resultat"];
/// Platsen för Årets resultat bland alla eget kapital-poster.
pub const YEAR_RESULT: usize = RESTRICTED.len() + UNRESTRICTED.len() - 1;

/// Alla poster: bundet först, sedan fritt.
pub fn posts() -> impl Iterator<Item = &'static str> {
    RESTRICTED.iter().chain(UNRESTRICTED.iter()).copied()
}

/// Kopplingen: kontonumren för varje post, i postordning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquityMap {
    accounts: Vec<Vec<u16>>,
}

impl EquityMap {
    /// Den inbyggda kopplingen för BAS.
    pub fn bas() -> Result<EquityMap, ReportError> {
        EquityMap::parse(BAS)
    }

    /// Läser kopplingen. Varje post i uppställningen måste stå med en gång.
    pub fn parse(text: &str) -> Result<EquityMap, ReportError> {
        let names: Vec<&str> = posts().collect();
        let mut accounts: Vec<Option<Vec<u16>>> = vec![None; names.len()];
        for (i, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let bad = |what: &str| ReportError::Data(format!("rad {}: {what}: {line}", i + 1));
            let (post, list) = line.split_once(';').ok_or_else(|| bad("saknar ;"))?;
            let index = names
                .iter()
                .position(|n| *n == post.trim())
                .ok_or_else(|| bad("okänd post"))?;
            let numbers = list
                .split(',')
                .map(|n| n.trim().parse::<u16>().map_err(|_| bad("felaktigt konto")))
                .collect::<Result<Vec<_>, _>>()?;
            if numbers.iter().any(|n| !(2080..=2099).contains(n)) {
                return Err(bad("kontot ligger inte i 2080–2099"));
            }
            if accounts[index].replace(numbers).is_some() {
                return Err(bad("posten står två gånger"));
            }
        }
        let accounts = accounts
            .into_iter()
            .zip(names)
            .map(|(a, n)| a.ok_or_else(|| ReportError::Data(format!("posten {n} saknas"))))
            .collect::<Result<_, _>>()?;
        Ok(EquityMap { accounts })
    }

    fn post_of(&self, account: AccountNumber) -> Option<usize> {
        self.post_of_number(i64::from(account))
    }

    /// Posten (plats i [`posts`]) som kontot hör till, om något.
    pub fn post_of_number(&self, account: i64) -> Option<usize> {
        let n = u16::try_from(account).ok()?;
        self.accounts.iter().position(|list| list.contains(&n))
    }

    /// Eget kapital per post i öre, med kreditsaldo positivt. `unbooked`
    /// (årets resultat som inte är bokfört mot eget kapital) läggs till
    /// Årets resultat. Ett konto i 2080–2099 med saldo utan post är ett fel.
    pub fn amounts(
        &self,
        balances: &[AccountBalance],
        unbooked: i64,
    ) -> Result<Vec<i64>, ReportError> {
        let mut out = vec![0_i64; self.accounts.len()];
        let mut unmapped = Vec::new();
        for b in balances {
            let n = i64::from(b.account);
            if !(2080..=2099).contains(&n) || b.balance.is_zero() {
                continue;
            }
            match self.post_of(b.account) {
                Some(i) => out[i] -= b.balance.ore(),
                None => unmapped.push(format!("{} {}", b.account, b.name)),
            }
        }
        if !unmapped.is_empty() {
            return Err(ReportError::Data(format!(
                "kontona {} hör inte till någon post i eget kapital enligt K2 punkt 4.12",
                unmapped.join(", ")
            )));
        }
        out[YEAR_RESULT] += unbooked;
        Ok(out)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use bok_core::Money;

    fn bal(n: i64, ore: i64) -> AccountBalance {
        AccountBalance {
            account: AccountNumber::new(n).unwrap(),
            name: format!("konto {n}"),
            balance: Money::from_ore(ore),
            sru: None,
        }
    }

    #[test]
    fn posts_from_the_accounts() {
        let map = EquityMap::bas().unwrap();
        let amounts = map
            .amounts(
                &[
                    bal(2081, -2_500_000),
                    bal(2093, -100_000),
                    bal(2098, 50_000),
                    bal(1930, 10),
                ],
                1_234,
            )
            .unwrap();
        assert_eq!(amounts[0], 2_500_000, "aktiekapital");
        assert_eq!(
            amounts[6], 50_000,
            "balanserat resultat: tillskott minus förlust"
        );
        assert_eq!(amounts[YEAR_RESULT], 1_234);
    }

    #[test]
    fn an_account_without_a_post_stops_the_report() {
        let map = EquityMap::bas().unwrap();
        let err = map.amounts(&[bal(2094, 10_000)], 0).unwrap_err();
        assert!(err.to_string().contains("2094"), "{err}");
    }

    #[test]
    fn the_mapping_must_be_complete() {
        assert!(EquityMap::parse("Aktiekapital;2081").is_err());
        let doubled = format!("{BAS}\nAktiekapital;2081");
        assert!(EquityMap::parse(&doubled).is_err());
        let outside = BAS.replace("Aktiekapital;2081", "Aktiekapital;1930");
        assert!(EquityMap::parse(&outside).is_err());
    }
}
