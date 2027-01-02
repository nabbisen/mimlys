//! A request to the model backend never goes through a proxy (the configuration reference,
//! "Proxies": "Requests to a model backend never go through a proxy."; handoff 020a, item 9),
//! through the binary against a mock server on loopback.
//!
//! Every proxy variable the HTTP client reads names an address that refuses connections. A client
//! that honoured them would send the backend's request there and fail; the backend is reached, so
//! the request did not go through a proxy. (The same variables are honoured by a download, which
//! the book says too; that is held by the download's own tests.)
#![cfg(feature = "test-bins")]

use mimlys_model::mock::{MockConfig, MockServer};
use serde_json::Value;

mod common;
use common::run_bounded;

/// The variables a client may read for a proxy, in both spellings; each names a port that
/// refuses a connection.
const PROXY_VARIABLES: [&str; 8] = [
    "HTTP_PROXY",
    "http_proxy",
    "HTTPS_PROXY",
    "https_proxy",
    "ALL_PROXY",
    "all_proxy",
    "NO_PROXY",
    "no_proxy",
];

/// REQ-MDL-010 (reachability is read from the backend itself) and the threat register's THR-30
/// ("no proxy and no redirect"): with every proxy variable set to
/// an address that refuses, `status` reaches the backend on loopback and the mock server
/// received the request. `NO_PROXY` is set to an empty value, so that nothing excuses loopback.
#[test]
fn a_backend_is_reached_directly_whatever_the_proxy_variables_say() {
    let server = MockServer::start(MockConfig::default(), vec![]);
    let registry = common::Registry::new();
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.toml");
    std::fs::write(
        &config,
        format!(
            r#"config_version = 2
[runtime]
data_dir = {data:?}
[backends.default]
kind = "openai_compatible"
url = {url:?}
model = "test-model"
structured_output = "none"
decision_transport = "envelope"
"#,
            data = dir.path().join("data").to_string_lossy(),
            url = server.url(),
        ),
    )
    .unwrap();
    let mut cmd = common::mimlys_in(&registry);
    cmd.arg("--config")
        .arg(&config)
        .args(["--json", "status"])
        .env("MIMLYS_CONFIG", "")
        .env("MIMLYS_WORKER_BIN", env!("CARGO_BIN_EXE_mimlys-worker"));
    for name in PROXY_VARIABLES {
        cmd.env(
            name,
            if name.eq_ignore_ascii_case("NO_PROXY") {
                ""
            } else {
                "http://127.0.0.1:1"
            },
        );
    }
    let out = run_bounded(&mut cmd, dir.path());
    let value: Value = serde_json::from_str(out.stdout.trim())
        .unwrap_or_else(|e| panic!("not JSON ({e}): {}\n{}", out.stdout, out.stderr));
    let entry = &value["backends"][0];
    assert_eq!(entry["name"], "default", "{value}");
    assert_eq!(
        entry["reachable"], true,
        "the backend was not reached directly: {value}"
    );
    assert!(
        !server.requests().is_empty(),
        "the mock server received nothing"
    );
}
