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

/// External design §18, §19.5 (handoffs 018a-4, 018g-4): a `toolchain` request to a daemon that
/// does not answer is `unavailable`/`daemon`; with nothing sent, it says so (`not_sent`), of
/// `revoke --all` too. (`mutation: the daemon's lost connection classed internal again`;
/// `mutation: a request that never left reported as a lost answer`)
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
    assert_not_sent(&error);
    assert!(error.to_string().contains("no daemon answers"), "{error}");
    let error = socket
        .toolchain(RequestId::new(&SystemIds), &ToolchainRequest::RevokeAll)
        .expect("a transport to a daemon runs it there")
        .unwrap_err();
    assert_daemon_unusable(&error, "revoke --all");
    assert_not_sent(&error);
}

fn assert_not_sent(error: &crate::app::AppError) {
    let json = error.to_json();
    assert_eq!(json["error"]["detail"]["reason"], "not_sent", "{json}");
    assert!(error.to_string().contains("nothing was done"), "{error}");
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
    assert_not_sent(&error);
    assert!(!socket.change_may_have_left(), "nothing left");
}

/// A writer that comes to each of `script` in turn: so many bytes taken, or a failure.
struct Scripted(std::collections::VecDeque<Result<usize, std::io::ErrorKind>>);

impl std::io::Write for Scripted {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self.0.pop_front() {
            Some(Ok(n)) => Ok(n.min(buf.len())),
            Some(Err(kind)) => Err(kind.into()),
            None => Ok(buf.len()),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// External design §19.5 (handoff 018g-4, item 4): **a request is said not to have left only when
/// that is certain:** nothing was taken, and the failure is one that takes nothing (the other end
/// gone before, an interrupted call). A part taken, or any other failure, may have left.
/// (`mutation: a partial write counted as not sent`; `mutation: any failed write counted as not
/// sent`; `mutation: a write that takes nothing counted as sent`)
#[test]
fn ed_19_5_a_request_is_not_sent_only_when_no_byte_of_it_can_have_left() {
    use std::io::ErrorKind::{
        BrokenPipe, ConnectionAborted, ConnectionReset, Interrupted, NotConnected, Other, TimedOut,
        WouldBlock,
    };
    let request = Request::Probe {
        backend: "default".into(),
    };
    let sent = |script: Vec<Result<usize, std::io::ErrorKind>>| {
        write_request(&mut Scripted(script.into()), &request).map_err(|broken| broken.sent)
    };
    for nothing in [BrokenPipe, NotConnected] {
        assert_eq!(sent(vec![Err(nothing)]), Err(false), "{nothing:?}");
        // The call is made again after an interruption, and nothing left by it.
        assert_eq!(sent(vec![Err(Interrupted), Err(nothing)]), Err(false));
        // A part of the length, or all of it, and then the end: some of the request left.
        for taken in [1, 4] {
            assert_eq!(sent(vec![Ok(taken), Err(nothing)]), Err(true), "{taken}");
        }
    }
    for doubtful in [
        ConnectionReset,
        ConnectionAborted,
        TimedOut,
        WouldBlock,
        Other,
    ] {
        assert_eq!(sent(vec![Err(doubtful)]), Err(true), "{doubtful:?}");
    }
    // A write that takes nothing is no byte gone.
    assert_eq!(sent(vec![Ok(0)]), Err(false));
    assert_eq!(sent(vec![]), Ok(()));
}
