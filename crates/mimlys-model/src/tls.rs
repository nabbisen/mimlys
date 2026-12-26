//! The TLS configuration of every HTTP client of the program (RFC 020, decision 1; handoff
//! 020a-2): one function, [`client_config`], read against this list. Both clients (a model's
//! backend, and a download) take its result whole, through `ClientBuilder::tls_backend_preconfigured`,
//! so that the HTTP library chooses neither the encryption provider nor the verifier, and the
//! operating system's trust store and proxy settings are never consulted.
//!
//! - **The provider is ring,** given explicitly. A process-wide default is never read.
//! - **The protocol versions** are rustls's safe defaults: TLS 1.2 and TLS 1.3.
//! - **The roots are `webpki_roots::TLS_SERVER_ROOTS`, and only those** (the Mozilla roots,
//!   built in). Nothing is read from the machine: not `SSL_CERT_FILE`, not the system's store.
//! - **There is no client certificate.**
//! - **ALPN is `http/1.1` only** (no HTTP/2 feature is built).
//! - **SNI is on.**
//!
//! A test holds each of these by state (`tests`), and a test through the binary holds that the
//! verifier is this one (`crates/mimlys/tests/tls_roots.rs`).

use std::sync::Arc;

/// The built-in roots, and only them.
pub fn roots() -> rustls::RootCertStore {
    rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    }
}

/// ring's provider: its cipher suites, key exchange groups and signature algorithms, as the
/// feature of the HTTP library built them until 0.16.0.
///
/// `rustls` marks `ring::default_provider` deprecated from 0.23.48 ("no support for post-quantum
/// algorithms"). The program keeps it: the move of the HTTP library changes nothing that is
/// sent on the wire (RFC 020, decision 1), and a key exchange with post-quantum groups would.
/// (Reported to the architect in the request of 020a-2.)
#[allow(deprecated)]
pub fn provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

/// The configuration both HTTP clients use; see the module's list.
pub fn client_config() -> rustls::ClientConfig {
    let provider = Arc::new(provider());
    let mut config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("ring supports TLS 1.2 and 1.3")
        .with_root_certificates(roots())
        .with_no_client_auth();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    config.enable_sni = true;
    config
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The configuration is the one the module's doc comment lists, by state.
    #[test]
    fn the_client_configuration_is_ring_the_built_in_roots_and_http_1_1() {
        let config = client_config();
        let ring = provider();
        let suites = |p: &rustls::crypto::CryptoProvider| {
            p.cipher_suites
                .iter()
                .map(|s| s.suite())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            suites(config.crypto_provider()),
            suites(&ring),
            "ring's suites"
        );
        assert_eq!(roots().roots.len(), webpki_roots::TLS_SERVER_ROOTS.len());
        assert!(!roots().roots.is_empty());
        assert_eq!(config.alpn_protocols, vec![b"http/1.1".to_vec()]);
        assert!(config.enable_sni);
        assert!(!config.client_auth_cert_resolver.has_certs());
    }

    /// The versions offered are TLS 1.3 and TLS 1.2, read from the ClientHello that the
    /// configuration makes: its `supported_versions` extension (type 43) lists `0x0304` and
    /// `0x0303`, and nothing else.
    #[test]
    fn the_client_hello_offers_tls_1_3_and_1_2_only_with_http_1_1() {
        let name = rustls::pki_types::ServerName::try_from("example.com").unwrap();
        let mut conn = rustls::ClientConnection::new(Arc::new(client_config()), name).unwrap();
        let mut hello = Vec::new();
        conn.write_tls(&mut hello).unwrap();
        let find = |needle: &[u8]| hello.windows(needle.len()).any(|w| w == needle);
        // supported_versions: type 0x002b, extension length 5, list length 4, then the two versions.
        assert!(
            find(&[0x00, 0x2b, 0x00, 0x05, 0x04, 0x03, 0x04, 0x03, 0x03]),
            "{hello:02x?}"
        );
        // ALPN: type 0x0010, one protocol, `http/1.1`.
        let alpn = [&[0x00, 0x10, 0x00, 0x0b, 0x00, 0x09, 0x08][..], b"http/1.1"].concat();
        assert!(find(&alpn), "{hello:02x?}");
        // SNI: the host name travels.
        assert!(find(b"example.com"));
    }
}
