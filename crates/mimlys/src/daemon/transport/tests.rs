//! The transport to the daemon, where no daemon answers (handoff 018a-4): a daemon that a client
//! cannot use is `unavailable`, `component: "daemon"`, naming the command that helps.

use super::*;
use crate::config::Config;
use mimlys_core::ids::SystemIds;

/// A transport to the daemon of a data directory where none runs.
fn none_runs() -> (tempfile::TempDir, Arc<Socket>) {
    let base = tempfile::tempdir().unwrap();
    let data = base.path().join("data");
    std::fs::create_dir(&data).unwrap();
    let run = base.path().join("run");
    let socket = Socket::new(run, data, Config::load(None).unwrap());
    (base, socket)
}

fn assert_daemon_unusable(error: &crate::app::AppError, context: &str) {
    assert_eq!(error.kind(), "unavailable", "{context}: {error}");
    assert_eq!(error.component().as_deref(), Some("daemon"), "{context}");
    let message = error.to_string();
    assert!(
        message.contains("`mimlys daemon status`") || message.contains("`mimlys daemon restart`"),
        "{context}: {message}"
    );
}

/// External design §18 (handoff 018a-4): a `toolchain` request to a daemon that does not answer,
/// asked twice, is `unavailable`/`daemon`; `revoke --all` is asked once and says how to run it
/// again. (`mutation: the daemon's lost connection classed internal again`)
#[test]
fn req_cli_010_a_toolchain_request_to_a_daemon_that_does_not_answer_is_unavailable_daemon() {
    let (_base, socket) = none_runs();
    let grant = ToolchainRequest::Grant {
        path: "tools".into(),
    };
    let error = socket
        .toolchain(RequestId::new(&SystemIds), &grant)
        .expect("a transport to a daemon runs it there")
        .unwrap_err();
    assert_daemon_unusable(&error, "grant");
    assert!(error.to_string().contains("no daemon answers"), "{error}");
    let error = socket
        .toolchain(RequestId::new(&SystemIds), &ToolchainRequest::RevokeAll)
        .expect("a transport to a daemon runs it there")
        .unwrap_err();
    assert_daemon_unusable(&error, "revoke --all");
    assert!(
        error
            .to_string()
            .contains("`mimlys toolchain revoke --all` again"),
        "{error}"
    );
}

/// External design §18 (handoff 018a-4): a probe asked of a daemon that does not answer is
/// `unavailable`/`daemon`.
#[test]
fn req_cli_010_a_probe_asked_of_a_daemon_that_does_not_answer_is_unavailable_daemon() {
    let (_base, socket) = none_runs();
    let error = socket
        .probe("default", &Stop::new())
        .expect("a transport to a daemon runs it there")
        .unwrap_err();
    assert_daemon_unusable(&error, "probe");
}
