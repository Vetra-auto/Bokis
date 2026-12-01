//! En tidsstämpeltjänst för tester, med en egen testrot.
//!
//! Skapar med `openssl` en rotnyckel och ett rotcertifikat, ett
//! TSA-certifikat med utökad nyckelanvändning för tidsstämpling och en
//! konfiguration för `openssl ts -reply`, och svarar på förfrågningar på en
//! lokal port. Används av Bokis tester och e2e-skript; ingenting här lämnar
//! datorn. Finns bara med funktionen `test-tsa`.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

/// En körande testtjänst.
pub struct TestTsa {
    dir: tempfile::TempDir,
    url: String,
}

fn openssl(dir: &Path, args: &[&str]) -> bool {
    Command::new("openssl")
        .args(args)
        .current_dir(dir)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

impl TestTsa {
    /// Startar en testtjänst, eller `None` om openssl saknas.
    pub fn start() -> Option<TestTsa> {
        let dir = tempfile::tempdir().ok()?;
        let d = dir.path();
        let ec = [
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:P-256",
            "-nodes",
        ];
        let mut ca = vec!["req", "-x509"];
        ca.extend(ec);
        ca.extend([
            "-keyout",
            "rot.key",
            "-out",
            "rot.pem",
            "-subj",
            "/CN=Bokis testrot",
            "-days",
            "3",
            "-addext",
            "basicConstraints=critical,CA:TRUE",
            "-addext",
            "keyUsage=critical,keyCertSign,cRLSign",
        ]);
        let mut csr = vec!["req"];
        csr.extend(ec);
        csr.extend([
            "-keyout",
            "tsa.key",
            "-out",
            "tsa.csr",
            "-subj",
            "/CN=Bokis test-TSA",
        ]);
        std::fs::write(
            d.join("ext.cnf"),
            "basicConstraints=CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=critical,timeStamping\n",
        )
        .ok()?;
        std::fs::write(d.join("serial"), "01\n").ok()?;
        std::fs::write(
            d.join("tsa.cnf"),
            format!(
                "[ tsa ]\ndefault_tsa = tsa1\n[ tsa1 ]\ndir = {}\nserial = $dir/serial\n\
                 crypto_device = builtin\nsigner_cert = $dir/tsa.pem\ncerts = $dir/tsa.pem\n\
                 signer_key = $dir/tsa.key\nsigner_digest = sha256\ndefault_policy = 1.2.3.4.1\n\
                 digests = sha256\naccuracy = secs:1\nordering = yes\ntsa_name = yes\n\
                 ess_cert_id_chain = no\ness_cert_id_alg = sha256\n",
                d.display()
            ),
        )
        .ok()?;
        let ok = openssl(d, &ca)
            && openssl(d, &csr)
            && openssl(
                d,
                &[
                    "x509",
                    "-req",
                    "-in",
                    "tsa.csr",
                    "-CA",
                    "rot.pem",
                    "-CAkey",
                    "rot.key",
                    "-CAcreateserial",
                    "-out",
                    "tsa.pem",
                    "-days",
                    "3",
                    "-extfile",
                    "ext.cnf",
                ],
            );
        if !ok {
            return None;
        }
        let listener = TcpListener::bind("127.0.0.1:0").ok()?;
        let url = format!("http://{}/tsr", listener.local_addr().ok()?);
        let root = d.to_path_buf();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = answer(stream, &root);
            }
        });
        Some(TestTsa { dir, url })
    }

    /// Tjänstens adress, till exempel `http://127.0.0.1:41234/tsr`.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Testrotens certifikat (PEM), att verifiera mot.
    pub fn root_certificate(&self) -> PathBuf {
        self.dir.path().join("rot.pem")
    }
}

fn answer(mut stream: TcpStream, dir: &Path) -> std::io::Result<()> {
    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    let body = loop {
        let n = stream.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        raw.extend_from_slice(&buf[..n]);
        if let Some(i) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&raw[..i]).to_lowercase();
            let len: usize = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(0);
            while raw.len() < i + 4 + len {
                let n = stream.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&buf[..n]);
            }
            break raw[i + 4..].to_vec();
        }
    };
    let work = tempfile::tempdir_in(dir)?;
    let q = work.path().join("fraga.tsq");
    let r = work.path().join("svar.tsr");
    std::fs::write(&q, body)?;
    let ok = Command::new("openssl")
        .args(["ts", "-reply", "-config"])
        .arg(dir.join("tsa.cnf"))
        .arg("-queryfile")
        .arg(&q)
        .arg("-out")
        .arg(&r)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !ok {
        stream.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\n\r\n")?;
        return Ok(());
    }
    let reply = std::fs::read(&r)?;
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: application/timestamp-reply\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        reply.len()
    )?;
    stream.write_all(&reply)
}
