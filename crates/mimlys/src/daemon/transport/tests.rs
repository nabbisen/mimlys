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

/// A daemon that the test plays (Unix: the test makes the socket): what it does with each
/// connection it takes, after its hello.
#[cfg(unix)]
mod played {
    use super::*;
    use crate::daemon::wire::{ClientHello, DaemonHello, HelloAnswer, Refusal};
    use mimlys_core::runtime::Session;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;

    #[derive(Clone, Debug)]
    enum Then {
        /// Refuses the client in its hello.
        Refuses(RefusalKind),
        /// Takes the client, reads its request and closes without a word.
        ReadsAndCloses,
    }

    /// A transport to a daemon that comes to each of `script` in turn.
    fn to_a_daemon(script: Vec<Then>) -> (tempfile::TempDir, Arc<Socket>) {
        let base = tempfile::tempdir().unwrap();
        let (data, run) = (base.path().join("data"), base.path().join("run"));
        for dir in [&data, &run] {
            std::fs::create_dir(dir).unwrap();
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let path = plat::socket_path(&run, &data).unwrap().unwrap();
        let listener = UnixListener::bind(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::thread::spawn(move || {
            for then in script {
                let (mut stream, _) = listener.accept().unwrap();
                let hello = DaemonHello {
                    protocol: wire::PROTOCOL.to_owned(),
                    hello_version: wire::HELLO_VERSION,
                    runtime_version: wire::runtime_version().to_owned(),
                    config_hash: String::new(),
                    salt: wire::new_salt().unwrap(),
                };
                wire::write(&mut stream, &hello).unwrap();
                let _: ClientHello = wire::read(&mut stream).unwrap();
                let refusal = match &then {
                    Then::Refuses(kind) => Some(Refusal {
                        kind: kind.clone(),
                        message: "refused by the test".to_owned(),
                        reference: None,
                    }),
                    Then::ReadsAndCloses => None,
                };
                let answer = HelloAnswer {
                    accepted: refusal.is_none(),
                    refusal,
                    writes_refused: None,
                };
                wire::write(&mut stream, &answer).unwrap();
                if matches!(then, Then::ReadsAndCloses) {
                    let _: Request = wire::read(&mut stream).unwrap();
                }
            }
        });
        let socket = Socket::new(run, data, Config::load(None).unwrap());
        (base, socket)
    }

    fn pause() -> Envelope {
        Envelope {
            request_id: RequestId::new(&SystemIds),
            session: Session {
                id: "pid:1".into(),
                os_user: "tester".into(),
            },
            request: mimlys_core::api::Request::PauseTask {
                task_id: TaskId::new(&SystemIds),
            },
        }
    }

    fn reason_of(error: &crate::app::AppError) -> serde_json::Value {
        error.to_json()["error"]["detail"]["reason"].clone()
    }

    /// External design §19.5 (handoff 018g-4, item 4): **a control request that a daemon refuses
    /// in its hello because it is ending was not sent;** another refusal is the daemon's answer.
    /// One that was read and not answered was sent. (`mutation: an ending daemon's refusal taken
    /// for the answer`; `mutation: a read that failed counted as not sent`)
    #[test]
    fn ed_19_5_a_control_request_to_an_ending_daemon_is_not_sent() {
        let (_base, socket) = to_a_daemon(vec![
            Then::Refuses(RefusalKind::Stopping),
            Then::Refuses(RefusalKind::Version),
            Then::ReadsAndCloses,
        ]);
        let broken = socket.send(pause(), &|_| {}).unwrap_err();
        assert!(!broken.sent, "{broken:?}");
        let refused = socket.send(pause(), &|_| {}).unwrap();
        assert!(
            matches!(
                refused.outcome,
                Outcome::Failed(RuntimeError::DaemonUnusable { .. })
            ),
            "{refused:?}"
        );
        assert!(!socket.change_may_have_left());
        let broken = socket.send(pause(), &|_| {}).unwrap_err();
        assert!(broken.sent, "{broken:?}");
        assert!(socket.change_may_have_left());
    }

    /// External design §19.5: **a probe says whether it was sent:** refused by an ending daemon,
    /// `not_sent`; read and not answered, `answer_lost`, naming `mimlys status`. (`mutation: a
    /// probe's lost answer reported as not_sent`; `mutation: an ending daemon refuses the probe`)
    #[test]
    fn ed_19_5_a_probe_says_whether_it_was_sent() {
        for (then, reason) in [
            (Then::Refuses(RefusalKind::Stopping), "not_sent"),
            (Then::ReadsAndCloses, "answer_lost"),
        ] {
            let (_base, socket) = to_a_daemon(vec![then]);
            let error = socket
                .probe("default", &Stop::new())
                .expect("a transport to a daemon runs it there")
                .unwrap_err();
            assert_eq!(reason_of(&error), reason, "{error}");
            assert_eq!(
                error.to_string().contains("`mimlys status` shows"),
                reason == "answer_lost",
                "{error}"
            );
            assert_eq!(socket.change_may_have_left(), reason == "answer_lost");
        }
    }

    /// External design §19.5: **a `toolchain` request is `answer_lost` when either sending of it
    /// can have left,** a second refused or gone included; `not_sent` when neither did; and a
    /// refusal with nothing sent before it is the refusal. `revoke --all`, sent once, says how to
    /// run it again. (`mutation: a refused resend of a toolchain request taken for the answer`;
    /// `mutation: the second sending of a toolchain request alone decides`; `mutation: revoke
    /// --all's lost answer without its words`)
    #[test]
    fn ed_19_5_a_toolchain_request_says_whether_it_can_have_acted() {
        use RefusalKind::{OwnTree, Stopping};
        use Then::{ReadsAndCloses, Refuses};
        let grant = || ToolchainRequest::Grant {
            path: "tools".into(),
        };
        let asked = |script: Vec<Then>, request: ToolchainRequest| {
            let (_base, socket) = to_a_daemon(script);
            socket
                .toolchain(RequestId::new(&SystemIds), &request)
                .expect("a transport to a daemon runs it there")
                .unwrap_err()
        };
        for (script, reason) in [
            (vec![Refuses(Stopping), Refuses(Stopping)], "not_sent"),
            (vec![ReadsAndCloses, Refuses(OwnTree)], "answer_lost"),
            (vec![ReadsAndCloses, Refuses(Stopping)], "answer_lost"),
            (vec![Refuses(Stopping), ReadsAndCloses], "answer_lost"),
        ] {
            let error = asked(script.clone(), grant());
            assert_eq!(reason_of(&error), reason, "{script:?}: {error}");
            assert_eq!(
                error.to_string().contains("`mimlys toolchain list` shows"),
                reason == "answer_lost",
                "{error}"
            );
        }
        let refused = asked(vec![Refuses(OwnTree)], grant());
        assert_eq!(refused.kind(), "denied", "{refused}");
        // A refusal after a sending that did not leave is the refusal too.
        let refused = asked(vec![Refuses(Stopping), Refuses(OwnTree)], grant());
        assert_eq!(refused.kind(), "denied", "{refused}");

        let error = asked(vec![ReadsAndCloses], ToolchainRequest::RevokeAll);
        assert_eq!(reason_of(&error), "answer_lost", "{error}");
        assert!(
            error
                .to_string()
                .contains("run `mimlys toolchain revoke --all` again"),
            "{error}"
        );
        let error = asked(vec![Refuses(Stopping)], ToolchainRequest::RevokeAll);
        assert_eq!(reason_of(&error), "not_sent", "{error}");
    }

    /// External design §19.5: **the one request a `restart` sends for each task says the same,**
    /// naming the task. (`mutation: a restart's lost answer said as an unusable daemon`)
    #[test]
    fn ed_19_5_a_restarts_resumption_that_is_not_answered_names_the_task() {
        let (_base, socket) = to_a_daemon(vec![Then::ReadsAndCloses]);
        let Ok(Reach::Daemon(mut daemon)) =
            connect::reach(&socket.run_dir, &socket.data_dir, &socket.loaded)
        else {
            panic!("the played daemon greets");
        };
        let error = crate::daemon::command::control_once(
            &mut daemon,
            pause(),
            &|_| {},
            "mimlys task show T",
        )
        .unwrap_err();
        assert_eq!(reason_of(&error), "answer_lost", "{error}");
        assert!(
            error.to_string().contains("`mimlys task show T` shows"),
            "{error}"
        );
    }
}
