//! RFC 3161-tidsstämplar för Bokis behandlingshistorik.
//!
//! Historiken är en hashkedja: varje händelse hashar den föregående. En
//! tidsstämpel från en betrodd tidsstämpeltjänst (TSA) på den senaste
//! händelsens hash visar att hela kedjan fram till den fanns vid en viss
//! tidpunkt, och att den inte har skrivits om efteråt, utan att man behöver
//! lita på datorns klocka eller på den som för bokföringen.
//!
//! Bara hashen lämnar maskinen: förfrågan (TimeStampReq) innehåller SHA-256
//! av händelsen och ett slumptal (nonce), inget annat. Svaret
//! (TimeStampResp med ett TimeStampToken) sparas oförändrat som en händelse i
//! historiken och kan kontrolleras utan nät mot tjänstens rotcertifikat.
//!
//! Förfrågan, tolkningen och verifieringen görs med `openssl ts` (OpenSSL 3),
//! på samma sätt som Bokis signerar med `ssh-keygen`. Svaret hämtas över
//! HTTP med en liten klient utan beroenden ([`http`]); svaret är signerat av
//! tjänsten, så transporten behöver inte vara krypterad.
//!
//! Ingen tjänst är förvald: vilka TSA:er bokföringen litar på är företagets
//! beslut. Med flera tjänster skickas samma hash till var och en och varje
//! svar sparas för sig; varje svar verifieras mot rotcertifikatet för den
//! tjänst som signerade det ([`verify_any`]).
//!
//! - [`openssl`] – förfrågan, tolkning och verifiering med `openssl ts`.
//! - [`http`] – POST till tjänsten.
//! - `test_tsa` (funktionen `test-tsa`) – en tidsstämpeltjänst med egen testrot för tester.

pub mod http;
pub mod openssl;
#[cfg(feature = "test-tsa")]
pub mod test_tsa;

use thiserror::Error;

pub use openssl::{TokenInfo, inspect, request, verify, verify_any};

/// Fel vid tidsstämpling.
#[derive(Debug, Error)]
pub enum StampError {
    /// `openssl` saknas eller misslyckades.
    #[error("openssl: {0}")]
    OpenSsl(String),
    /// Nätverket eller tjänsten svarade fel.
    #[error("tidsstämpeltjänsten: {0}")]
    Http(String),
    /// Svaret är ingen giltig tidsstämpel för hashen.
    #[error("tidsstämpeln: {0}")]
    Invalid(String),
    /// Fil- eller processfel.
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// En ny tidsstämpel: svaret från tjänsten och det som står i det.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    /// Svaret (TimeStampResp) i DER, som det kom.
    pub response: Vec<u8>,
    /// Det som står i tidsstämpeln.
    pub info: TokenInfo,
}

/// Begär en tidsstämpel på `digest_hex` (SHA-256 i hex) från tjänsten på
/// `url`. Svaret kontrolleras: status beviljad och samma hash. Finns
/// rotcertifikat i `cas` måste signaturen också verifieras mot ett av dem.
pub fn stamp(url: &str, digest_hex: &str, cas: &[std::path::PathBuf]) -> Result<Stamp, StampError> {
    let query = request(digest_hex)?;
    let response = http::post(url, "application/timestamp-query", &query)?;
    let info = inspect(&response)?;
    if !info.granted {
        return Err(StampError::Invalid(format!(
            "tjänsten beviljade inte tidsstämpeln: {}",
            info.status
        )));
    }
    if !info.digest_hex.eq_ignore_ascii_case(digest_hex) {
        return Err(StampError::Invalid(format!(
            "tidsstämpeln gäller {} men begärdes för {digest_hex}",
            info.digest_hex
        )));
    }
    if !cas.is_empty() {
        verify_any(&response, digest_hex, cas)?;
    }
    Ok(Stamp { response, info })
}
