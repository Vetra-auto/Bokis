//! `openssl ts`: förfrågan, tolkning och verifiering av tidsstämplar.
//!
//! - `openssl ts -query -digest <hex> -sha256 -cert` ger förfrågan, med ett
//!   slumptal och en begäran om att tjänsten tar med sitt certifikat.
//! - `openssl ts -reply -in <svar> -text` visar status, hash, serienummer och
//!   tidpunkt.
//! - `openssl ts -verify -digest <hex> -in <svar> -CAfile <rot>` prövar att
//!   tidsstämpeln gäller hashen och är signerad av en tjänst som rotcertifikatet
//!   har utfärdat för tidsstämpling.

use std::path::Path;
use std::process::Command;

use crate::StampError;

/// Det som står i en tidsstämpel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenInfo {
    /// Beviljad (status granted eller grantedWithMods).
    pub granted: bool,
    /// Statusraden som openssl visar den.
    pub status: String,
    /// Hashalgoritmen, till exempel `sha256`.
    pub hash_algorithm: String,
    /// Den stämplade hashen i hex (gemener).
    pub digest_hex: String,
    /// Tjänstens serienummer för tidsstämpeln.
    pub serial: String,
    /// Tidpunkten som tjänsten anger, som openssl skriver den.
    pub time: String,
    /// Tjänstens policy (OID).
    pub policy: String,
}

fn run(args: &[&str]) -> Result<std::process::Output, StampError> {
    Command::new("openssl").args(args).output().map_err(|e| {
        StampError::OpenSsl(format!(
            "kan inte starta openssl ({e}); installera OpenSSL 3 (paketet openssl)"
        ))
    })
}

fn check_digest(digest_hex: &str) -> Result<(), StampError> {
    if digest_hex.len() != 64 || !digest_hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(StampError::Invalid(format!(
            "{digest_hex:?} är ingen SHA-256 i hex"
        )));
    }
    Ok(())
}

/// En förfrågan (TimeStampReq, DER) på SHA-256-hashen `digest_hex`.
pub fn request(digest_hex: &str) -> Result<Vec<u8>, StampError> {
    check_digest(digest_hex)?;
    let dir = tempfile::tempdir()?;
    let out = dir.path().join("fraga.tsq");
    let path = out.to_string_lossy();
    let o = run(&[
        "ts", "-query", "-digest", digest_hex, "-sha256", "-cert", "-out", &path,
    ])?;
    if !o.status.success() {
        return Err(StampError::OpenSsl(
            String::from_utf8_lossy(&o.stderr).trim().to_string(),
        ));
    }
    Ok(std::fs::read(&out)?)
}

/// Läser hex-dumpen som `openssl ts -reply -text` skriver under "Message data".
fn hex_dump(lines: &[&str]) -> String {
    let mut out = String::new();
    for l in lines {
        let Some((_, rest)) = l.split_once(" - ") else {
            break;
        };
        // Fältet med bytes slutar där de tre mellanslagen före ASCII-kolumnen börjar.
        let bytes = rest.split("   ").next().unwrap_or("");
        for b in bytes.split([' ', '-']).filter(|b| b.len() == 2) {
            out.push_str(&b.to_lowercase());
        }
    }
    out
}

/// Tolkar texten från `openssl ts -reply -text`.
pub fn parse_text(text: &str) -> TokenInfo {
    let lines: Vec<&str> = text.lines().collect();
    let value = |key: &str| {
        lines
            .iter()
            .find_map(|l| l.trim().strip_prefix(key))
            .map(|v| v.trim().to_string())
            .unwrap_or_default()
    };
    let status = value("Status:");
    let digest_hex = lines
        .iter()
        .position(|l| l.trim() == "Message data:")
        .map(|i| hex_dump(&lines[i + 1..]))
        .unwrap_or_default();
    TokenInfo {
        granted: status.starts_with("Granted"),
        status,
        hash_algorithm: value("Hash Algorithm:"),
        digest_hex,
        serial: value("Serial number:"),
        time: value("Time stamp:"),
        policy: value("Policy OID:"),
    }
}

/// Tolkar ett svar (TimeStampResp, DER).
pub fn inspect(response: &[u8]) -> Result<TokenInfo, StampError> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("svar.tsr");
    std::fs::write(&file, response)?;
    let o = run(&["ts", "-reply", "-in", &file.to_string_lossy(), "-text"])?;
    if !o.status.success() {
        return Err(StampError::Invalid(format!(
            "svaret går inte att läsa: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        )));
    }
    Ok(parse_text(&String::from_utf8_lossy(&o.stdout)))
}

/// Verifierar att svaret är en tidsstämpel på `digest_hex`, signerad av en
/// tjänst som rotcertifikatet i `ca` (PEM) har utfärdat.
pub fn verify(response: &[u8], digest_hex: &str, ca: &Path) -> Result<(), StampError> {
    check_digest(digest_hex)?;
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("svar.tsr");
    std::fs::write(&file, response)?;
    let o = run(&[
        "ts",
        "-verify",
        "-digest",
        digest_hex,
        "-in",
        &file.to_string_lossy(),
        "-CAfile",
        &ca.to_string_lossy(),
    ])?;
    if o.status.success() {
        Ok(())
    } else {
        let mut why = String::from_utf8_lossy(&o.stderr).trim().to_string();
        if why.is_empty() {
            why = String::from_utf8_lossy(&o.stdout).trim().to_string();
        }
        Err(StampError::Invalid(format!(
            "verifieringen misslyckades: {why}"
        )))
    }
}

/// Verifierar svaret mot vart och ett av rotcertifikaten i `cas` och ger
/// det som det signerade svaret kedjar till: varje tjänst har sitt eget.
/// Fel om inget av dem godtar svaret.
pub fn verify_any(
    response: &[u8],
    digest_hex: &str,
    cas: &[std::path::PathBuf],
) -> Result<std::path::PathBuf, StampError> {
    let mut last = None;
    for ca in cas {
        match verify(response, digest_hex, ca) {
            Ok(()) => return Ok(ca.clone()),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| StampError::Invalid("inget rotcertifikat att verifiera mot".into())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reply_text_is_read() {
        let text = "Status info:\nStatus: Granted.\nStatus description: unspecified\n\nTST info:\n\
            Version: 1\nPolicy OID: 1.2.3.4.1\nHash Algorithm: sha256\nMessage data:\n\
            \x20   0000 - 9f 86 d0 81 88 4c 7d 65-9a 2f ea a0 c5 5a d0 15   .....L}e./...Z..\n\
            \x20   0010 - a3 bf 4f 1b 2b 0b 82 2c-d1 5d 6c 15 b0 f0 0a 08   ..O.+..,.]l.....\n\
            Serial number: 0x01\nTime stamp: Dec  1 10:00:00 2026 GMT\nAccuracy: unspecified\n";
        let info = parse_text(text);
        assert!(info.granted);
        assert_eq!(info.hash_algorithm, "sha256");
        assert_eq!(
            info.digest_hex,
            "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
        );
        assert_eq!(info.serial, "0x01");
        assert_eq!(info.time, "Dec  1 10:00:00 2026 GMT");
        assert_eq!(info.policy, "1.2.3.4.1");
    }

    #[test]
    fn only_sha256_hex_is_stamped() {
        assert!(request("abc").is_err());
        assert!(request(&"g".repeat(64)).is_err());
    }
}
