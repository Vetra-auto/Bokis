//! En liten HTTP/1.1-klient för att skicka förfrågan till tidsstämpeltjänsten.
//!
//! Bara `http://` stöds. Svaret är signerat av tjänsten och kontrolleras
//! efteråt, så krypterad transport behövs inte för äktheten, och förfrågan
//! innehåller bara en hash och ett slumptal. De flesta tidsstämpeltjänster tar
//! emot förfrågningar över vanlig HTTP enligt RFC 3161 avsnitt 3.4.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use crate::StampError;

/// Största svar som tas emot.
const MAX_RESPONSE: usize = 1024 * 1024;

/// Delar `http://värd[:port]/sökväg` i värd, port och sökväg.
pub fn parse_url(url: &str) -> Result<(String, u16, String), StampError> {
    let rest = url.strip_prefix("http://").ok_or_else(|| {
        StampError::Http(format!(
            "{url}: bara http:// stöds (svaret är signerat; ange tjänstens http-adress)"
        ))
    })?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (
            h,
            p.parse()
                .map_err(|_| StampError::Http(format!("{url}: ogiltig port")))?,
        ),
        None => (authority, 80),
    };
    if host.is_empty() || host.contains(['@', ' ']) {
        return Err(StampError::Http(format!("{url}: ogiltig värd")));
    }
    Ok((host.to_string(), port, path.to_string()))
}

fn dechunk(mut body: &[u8]) -> Result<Vec<u8>, StampError> {
    let mut out = Vec::new();
    loop {
        let end = body
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| StampError::Http("trasigt chunkat svar".into()))?;
        let size_text = String::from_utf8_lossy(&body[..end]);
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|_| StampError::Http("trasigt chunkat svar".into()))?;
        body = &body[end + 2..];
        if size == 0 {
            return Ok(out);
        }
        if body.len() < size + 2 {
            return Err(StampError::Http("chunkat svar är för kort".into()));
        }
        out.extend_from_slice(&body[..size]);
        body = &body[size + 2..];
    }
}

/// Tolkar ett HTTP-svar: kräver status 200 och ger kroppen.
pub fn parse_response(raw: &[u8]) -> Result<Vec<u8>, StampError> {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| StampError::Http("svaret saknar huvud".into()))?;
    let head = String::from_utf8_lossy(&raw[..split]);
    let body = &raw[split + 4..];
    let mut lines = head.lines();
    let status = lines.next().unwrap_or("");
    let code = status.split_whitespace().nth(1).unwrap_or("");
    if code != "200" {
        return Err(StampError::Http(format!("svarade {status:?}")));
    }
    let header = |name: &str| {
        head.lines().skip(1).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case(name)
                .then(|| v.trim().to_string())
        })
    };
    if header("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) {
        return dechunk(body);
    }
    match header("content-length").and_then(|v| v.parse::<usize>().ok()) {
        Some(n) if body.len() >= n => Ok(body[..n].to_vec()),
        Some(_) => Err(StampError::Http(
            "svaret är kortare än Content-Length".into(),
        )),
        None => Ok(body.to_vec()),
    }
}

/// Skickar `body` med POST och ger svarets kropp.
pub fn post(url: &str, content_type: &str, body: &[u8]) -> Result<Vec<u8>, StampError> {
    let (host, port, path) = parse_url(url)?;
    let addr = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| StampError::Http(format!("{host}: {e}")))?
        .next()
        .ok_or_else(|| StampError::Http(format!("{host}: ingen adress")))?;
    let timeout = Duration::from_secs(30);
    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|e| StampError::Http(format!("{host}:{port}: {e}")))?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    let host_header = if port == 80 {
        host.clone()
    } else {
        format!("{host}:{port}")
    };
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: bok-tidsstampel\r\n\
         Content-Type: {content_type}\r\nAccept: application/timestamp-reply\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()?;
    let mut raw = Vec::new();
    stream
        .take(MAX_RESPONSE as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|e| StampError::Http(e.to_string()))?;
    if raw.len() > MAX_RESPONSE {
        return Err(StampError::Http("svaret är för stort".into()));
    }
    parse_response(&raw)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(
            parse_url("http://tsa.example/tsr").unwrap(),
            ("tsa.example".into(), 80, "/tsr".into())
        );
        assert_eq!(
            parse_url("http://127.0.0.1:8318").unwrap(),
            ("127.0.0.1".into(), 8318, "/".into())
        );
        assert!(parse_url("https://tsa.example/").is_err());
        assert!(parse_url("http://user@tsa.example/").is_err());
    }

    #[test]
    fn responses() {
        let ok = b"HTTP/1.1 200 OK\r\nContent-Type: application/timestamp-reply\r\nContent-Length: 3\r\n\r\nabcdef";
        assert_eq!(parse_response(ok).unwrap(), b"abc");
        let chunked =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nab\r\n1\r\nc\r\n0\r\n\r\n";
        assert_eq!(parse_response(chunked).unwrap(), b"abc");
        let bad = b"HTTP/1.1 500 Internal Server Error\r\n\r\n";
        assert!(parse_response(bad).is_err());
    }
}
