//! The HTTP clients of the program trust the built-in roots and nothing else (RFC 020, decision
//! 1; handoff 020a-2, item 2), through the binary: a server on loopback with a certificate issued
//! by a test authority, and `SSL_CERT_FILE` (and `SSL_CERT_DIR`) naming that authority, on the
//! child process only.
//!
//! Why Linux only (`cfg(all(unix, not(target_vendor = "apple")))`): on Linux the platform verifier
//! of a client that is NOT given a configuration reads its roots through `rustls-native-certs`,
//! which honours `SSL_CERT_FILE`, so this test can tell the two verifiers apart. On macOS the
//! platform verifier asks the system's keychain and on Windows its certificate store; neither reads
//! the variable, so the test could not tell. (The configuration itself is held by state, on every
//! platform, in `mimlys-model/src/tls.rs`.)
//!
//! The path is a model backend whose `url` is `https`: `status` lists the backend's models, so a
//! refused certificate is a backend that is unreachable. The download goes through the same
//! function (`mimlys_model::tls::client_config`), and `mimlys interpreters install` is the one
//! command that makes it, which needs a network; the backend is the one path a test can reach.
#![cfg(all(unix, not(target_vendor = "apple"), feature = "test-bins"))]

use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

mod common;
use common::run_bounded;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/tls")
        .join(name)
}

fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(mimlys_model::tls::provider())
}

/// A TLS server on loopback that answers every request with a model listing. It returns its port
/// and the number of requests it answered (a handshake that failed answers none).
fn start_server() -> (u16, Arc<AtomicUsize>) {
    let chain = CertificateDer::pem_file_iter(fixture("server.pem"))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let key = PrivateKeyDer::from_pem_file(fixture("server.key")).unwrap();
    let config = Arc::new(
        rustls::ServerConfig::builder_with_provider(provider())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(chain, key)
            .unwrap(),
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let served = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&served);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let (config, count) = (Arc::clone(&config), Arc::clone(&count));
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(10)));
                let Ok(conn) = rustls::ServerConnection::new(config) else {
                    return;
                };
                let mut tls = rustls::StreamOwned::new(conn, stream);
                let mut seen = Vec::new();
                let mut buf = [0u8; 2048];
                while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                    match tls.read(&mut buf) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => seen.extend_from_slice(&buf[..n]),
                    }
                }
                let body = r#"{"object":"list","data":[{"id":"test-model","object":"model"}]}"#;
                let answer = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                if tls.write_all(answer.as_bytes()).is_ok() {
                    count.fetch_add(1, Ordering::SeqCst);
                    let _ = tls.flush();
                    tls.conn.send_close_notify();
                    let _ = tls.flush();
                }
            });
        }
    });
    (port, served)
}

/// The positive control: a client that trusts the test authority completes a handshake with the
/// server and is answered. Without it, a server that never worked would pass the test below.
fn control_client_trusts_the_authority(port: u16) {
    let mut roots = rustls::RootCertStore::empty();
    for cert in CertificateDer::pem_file_iter(fixture("ca.pem")).unwrap() {
        roots.add(cert.unwrap()).unwrap();
    }
    let config = rustls::ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let name = rustls::pki_types::ServerName::try_from("127.0.0.1").unwrap();
    let conn = rustls::ClientConnection::new(Arc::new(config), name).unwrap();
    let tcp = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    tcp.set_read_timeout(Some(std::time::Duration::from_secs(10)))
        .unwrap();
    let mut tls = rustls::StreamOwned::new(conn, tcp);
    tls.write_all(b"GET /v1/models HTTP/1.1\r\nhost: 127.0.0.1\r\nconnection: close\r\n\r\n")
        .unwrap();
    let mut answer = String::new();
    let _ = tls.read_to_string(&mut answer);
    assert!(
        answer.starts_with("HTTP/1.1 200 OK"),
        "the control client was not answered: {answer:?}"
    );
}

/// REQ-MDL-010 (reachability is read from the backend itself) and RFC 020: a backend whose
/// certificate is issued by an authority that is not among the built-in roots is unreachable, even
/// when the environment names that authority as a root (`SSL_CERT_FILE`, `SSL_CERT_DIR`): the
/// program trusts the built-in roots and only those.
#[test]
fn a_certificate_from_an_authority_outside_the_built_in_roots_is_refused() {
    let (port, served) = start_server();
    control_client_trusts_the_authority(port);
    assert_eq!(
        served.load(Ordering::SeqCst),
        1,
        "the control was answered once"
    );

    let registry = common::Registry::new();
    let dir = tempfile::tempdir().unwrap();
    let certs = dir.path().join("certs");
    std::fs::create_dir_all(&certs).unwrap();
    std::fs::copy(fixture("ca.pem"), certs.join("ca.pem")).unwrap();
    let config = dir.path().join("config.toml");
    std::fs::write(
        &config,
        format!(
            r#"config_version = 2
[runtime]
data_dir = {data:?}
[backends.default]
kind = "openai_compatible"
url = "https://127.0.0.1:{port}/v1"
model = "test-model"
structured_output = "none"
decision_transport = "envelope"
"#,
            data = dir.path().join("data").to_string_lossy(),
        ),
    )
    .unwrap();
    let mut cmd = common::mimlys_in(&registry);
    cmd.arg("--config")
        .arg(&config)
        .args(["--json", "status"])
        .env("MIMLYS_CONFIG", "")
        .env("MIMLYS_WORKER_BIN", env!("CARGO_BIN_EXE_mimlys-worker"))
        .env("SSL_CERT_FILE", fixture("ca.pem"))
        .env("SSL_CERT_DIR", &certs);
    let out = run_bounded(&mut cmd, dir.path());
    let value: Value = serde_json::from_str(out.stdout.trim())
        .unwrap_or_else(|e| panic!("not JSON ({e}): {}\n{}", out.stdout, out.stderr));
    let entry = &value["backends"][0];
    assert_eq!(entry["name"], "default", "{value}");
    assert_eq!(
        entry["reachable"], false,
        "the backend trusted the authority the environment named: {value}"
    );
    assert_eq!(
        served.load(Ordering::SeqCst),
        1,
        "the server answered a request of the program: {value}"
    );
    println!("{value}");
}
