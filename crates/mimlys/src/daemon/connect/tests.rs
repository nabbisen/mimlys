use super::*;
use crate::config::Config;
use crate::daemon::socket;
use std::os::unix::fs::PermissionsExt;

fn loaded() -> Loaded {
    Config::load(None).unwrap()
}

fn private(dir: &std::path::Path) {
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).unwrap();
}

/// REQ-CLI-008, external design §20: with no registry directory, or none of the daemon's sockets
/// in it, there is no daemon, and the command runs embedded.
#[test]
fn req_cli_008_without_a_socket_there_is_no_daemon() {
    let base = tempfile::tempdir().unwrap();
    let data = base.path().join("data");
    std::fs::create_dir(&data).unwrap();
    let run = base.path().join("run");
    assert!(matches!(reach(&run, &data, &loaded()), Ok(Reach::None)));
    std::fs::create_dir(&run).unwrap();
    private(&run);
    assert!(matches!(reach(&run, &data, &loaded()), Ok(Reach::None)));
}

/// REQ-SEC-016: a registry directory that is not 0700 is refused before anything is sent, when a
/// socket is in it; a directory with no socket holds no daemon, and is no reason to refuse a
/// command.
#[test]
fn req_sec_016_a_client_refuses_a_directory_that_is_not_0700() {
    let base = tempfile::tempdir().unwrap();
    let data = base.path().join("data");
    std::fs::create_dir(&data).unwrap();
    let run = base.path().join("run");
    std::fs::create_dir(&run).unwrap();
    std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(reach(&run, &data, &loaded()), Ok(Reach::None)));
    let path = socket::socket_path(&run, &data).unwrap().unwrap();
    let _listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let refused = reach(&run, &data, &loaded()).err().unwrap();
    assert!(matches!(
        &refused,
        ReachError::Socket(SocketError::Directory {
            fault: socket::Fault::Mode(0o755),
            ..
        })
    ));
    // Handoff 018a-4: a registry directory that fails the client's own check is a place that
    // mimlys refuses on purpose: `denied`, `untrusted_place`, naming the directory (Linux, macOS).
    let error = AppError::from(refused);
    assert_eq!(error.kind(), "denied", "{error}");
    let json = error.to_json();
    assert_eq!(
        json["error"]["detail"]["reason"], "untrusted_place",
        "{json}"
    );
    assert_eq!(
        json["error"]["detail"]["path"],
        run.to_string_lossy().as_ref(),
        "{json}"
    );
    assert!(
        json["error"]["message"]
            .as_str()
            .unwrap()
            .contains("mode 0700")
    );
}

/// Handoff 018a-4: a socket's file that fails the client's own check (another mode) is a place
/// refused on purpose too; a failure of the system at the socket, and a peer that is another
/// user's, are a daemon this client cannot use (`unavailable`, `daemon`), not a place.
#[test]
fn req_sec_016_what_a_client_refuses_of_a_socket_is_a_place_or_a_daemon_it_cannot_use() {
    let base = tempfile::tempdir().unwrap();
    let file = base.path().join("d-0.sock");
    let place = AppError::from(ReachError::Socket(SocketError::File {
        path: file.clone(),
        fault: socket::Fault::OtherUser,
    }));
    assert_eq!(place.kind(), "denied", "{place}");
    assert_eq!(
        place.to_json()["error"]["detail"]["reason"],
        "untrusted_place"
    );
    assert_eq!(
        place.to_json()["error"]["detail"]["path"],
        file.to_string_lossy().as_ref()
    );
    // A process of another account is refused on purpose too, but it is a process and no place
    // (handoff 018a-5): `denied`, `untrusted_peer`, with no path.
    let peer = AppError::from(ReachError::Socket(SocketError::Peer { uid: 4242 }));
    assert_eq!(peer.kind(), "denied", "{peer}");
    assert_eq!(
        peer.to_json()["error"]["detail"],
        serde_json::json!({ "reason": "untrusted_peer" })
    );
    for other in [
        ReachError::Socket(SocketError::Io {
            what: "connecting to the daemon",
            kind: std::io::ErrorKind::PermissionDenied,
        }),
        ReachError::Socket(SocketError::Directory {
            path: base.path().to_owned(),
            fault: socket::Fault::Missing,
        }),
        ReachError::Hello("it says other 9, not mimlys 1".into()),
    ] {
        let error = AppError::from(other);
        assert_eq!(error.kind(), "unavailable", "{error}");
        assert_eq!(error.component().as_deref(), Some("daemon"), "{error}");
    }
}

/// REQ-CLI-008, external design §19.5 (handoff 018g-2): **looking for a daemon removes nothing.**
/// A socket whose daemon is gone is `Dead` with the store's lock free and `Unready` with the lock
/// held (by the test), and it is there after either: the one who takes the store's lock removes it
/// ([`remove_stale_socket`]), because a daemon may take the lock the moment after this client has
/// looked at it. (`mutation: the removal back before the lock is taken`)
#[test]
fn req_cli_008_looking_for_a_daemon_never_removes_a_stale_socket() {
    let base = tempfile::tempdir().unwrap();
    let data = base.path().join("data");
    std::fs::create_dir(&data).unwrap();
    let run = base.path().join("run");
    std::fs::create_dir(&run).unwrap();
    private(&run);
    let path = socket::socket_path(&run, &data).unwrap().unwrap();
    // A socket file that nobody listens on: bound and dropped.
    drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    for _ in 0..2 {
        assert!(matches!(reach(&run, &data, &loaded()), Ok(Reach::Dead)));
        assert!(path.exists(), "left where it is");
    }
    {
        let _store = mimlys_persist::open(&data).unwrap();
        assert!(matches!(reach(&run, &data, &loaded()), Ok(Reach::Unready)));
        assert!(path.exists(), "left while another holds the store");
    }
    // The holder of the lock removes it, and only from a directory that passes the check.
    let _store = mimlys_persist::open(&data).unwrap();
    std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o755)).unwrap();
    remove_stale_socket(&run, &data);
    assert!(path.exists(), "a directory that is not 0700 is not used");
    private(&run);
    remove_stale_socket(&run, &data);
    assert!(!path.exists(), "the stale socket was removed");
    assert!(matches!(reach(&run, &data, &loaded()), Ok(Reach::None)));
}

/// REQ-SEC-016, external design §19.5 (014c-6): **a client reads the answer of a daemon that
/// refused it in a word it does not know**, whole, whatever the word, and the daemon has closed
/// its end by the time the client has finished reading (the options of the socket are set after
/// the peer has gone, which macOS answers with `EINVAL`: the answer is read all the same). Many
/// times, since the order of the two ends is the system's.
#[test]
fn req_sec_016_a_client_reads_a_refusal_in_a_word_it_does_not_know_from_a_daemon_that_has_gone() {
    let base = tempfile::tempdir().unwrap();
    let data = base.path().join("data");
    std::fs::create_dir(&data).unwrap();
    let run = base.path().join("run");
    std::fs::create_dir(&run).unwrap();
    private(&run);
    let path = socket::socket_path(&run, &data).unwrap().unwrap();
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    const TIMES: usize = 200;
    let daemon = std::thread::spawn(move || {
        for _ in 0..TIMES {
            let (mut stream, _) = listener.accept().unwrap();
            let hello = DaemonHello {
                protocol: wire::PROTOCOL.to_owned(),
                hello_version: wire::HELLO_VERSION,
                runtime_version: wire::runtime_version().to_owned(),
                config_hash: "x".into(),
                salt: "ab".repeat(16),
            };
            wire::write(&mut stream, &hello).unwrap();
            let _: ClientHello = wire::read(&mut stream).unwrap();
            wire::write(
                &mut stream,
                &serde_json::json!({
                    "accepted": false,
                    "refusal": {"kind": "a_word_of_a_later_release", "message": "go away"},
                }),
            )
            .unwrap();
            // Closed at once: the client finds nobody there.
        }
    });
    for _ in 0..TIMES {
        let Ok(Reach::Daemon(daemon)) = reach(&run, &data, &loaded()) else {
            panic!("a daemon that refused: its answer is read")
        };
        assert!(!daemon.usable());
        let refusal = daemon.answer.refusal.expect("the refusal");
        assert_eq!(
            refusal.kind,
            wire::RefusalKind::Unknown("a_word_of_a_later_release".into())
        );
        let shown = refusal.shown();
        assert!(
            shown.contains("go away") && shown.contains("a_word_of_a_later_release"),
            "{shown}"
        );
    }
    daemon.join().unwrap();
}

/// REQ-SEC-016: a socket of mode 0660 is refused, and one that is not a socket.
#[test]
fn req_sec_016_a_client_refuses_a_socket_that_is_not_0600() {
    let base = tempfile::tempdir().unwrap();
    let data = base.path().join("data");
    std::fs::create_dir(&data).unwrap();
    let run = base.path().join("run");
    std::fs::create_dir(&run).unwrap();
    private(&run);
    let path = socket::socket_path(&run, &data).unwrap().unwrap();
    let _listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o660)).unwrap();
    assert!(matches!(
        reach(&run, &data, &loaded()).err().unwrap(),
        ReachError::Socket(SocketError::File {
            fault: socket::Fault::Mode(0o660),
            ..
        })
    ));
}

/// Which of the things a look can come to this is, in a word.
fn came_to(found: &Result<Reach, ReachError>) -> &'static str {
    match found {
        Ok(Reach::None) => "none",
        Ok(Reach::Dead) => "dead",
        Ok(Reach::Unready) => "unready",
        Ok(Reach::Daemon(_)) => "daemon",
        Err(ReachError::Socket(_)) => "socket",
        Err(ReachError::Hello(_)) => "hello",
        Err(ReachError::NoAnswer(_)) => "no answer",
    }
}

/// External design §19.5, "A daemon met while it ends" (handoff 018g-3, item 5): **a look that
/// failed, with the daemon's socket gone from its path, met a daemon that ended, and there is no
/// daemon:** a connection ended or reset before the hello, a socket that cannot be used, a refused
/// connection read as a dead or a starting daemon. With the socket still there each stays as it
/// was found; a refusal made on purpose stays, whatever became of the socket.
/// (`mutation: an ended connection is read as did not greet`; `mutation: a dead socket that is
/// gone is still said`; `mutation: a refusal on purpose is forgotten with the socket`)
#[test]
fn ed_19_5_a_look_that_failed_with_the_socket_gone_met_no_daemon() {
    let failures: [fn() -> Result<Reach, ReachError>; 4] = [
        || Err(ReachError::Hello("end of stream".into())),
        || {
            Err(ReachError::Socket(SocketError::Io {
                what: "connecting to the daemon",
                kind: std::io::ErrorKind::ConnectionReset,
            }))
        },
        || Ok(Reach::Dead),
        || Ok(Reach::Unready),
    ];
    for failure in failures {
        assert!(matches!(
            unless_it_has_gone(failure(), || true),
            Ok(Reach::None)
        ));
        let kept = unless_it_has_gone(failure(), || false);
        assert_eq!(came_to(&kept), came_to(&failure()));
    }
    let on_purpose = [
        SocketError::Peer { uid: 1 },
        SocketError::File {
            path: "/x".into(),
            fault: socket::Fault::Mode(0o660),
        },
    ];
    for refusal in on_purpose {
        assert!(matches!(
            unless_it_has_gone(Err(ReachError::Socket(refusal)), || true),
            Err(ReachError::Socket(_))
        ));
    }
}

/// External design §19.5 (handoff 018g-3, item 5): **a socket removed between the look for it and
/// its check is no daemon,** not a file that mimlys will not use; one that fails the check is
/// refused as before. (`mutation: a socket that went is refused`)
#[test]
fn ed_19_5_a_socket_removed_before_its_check_is_no_daemon() {
    let base = tempfile::tempdir().unwrap();
    let path = base.path().join("gone.sock");
    assert!(matches!(
        still_there(socket::check_socket_file(&path), path.clone()),
        Ok(None)
    ));
    std::fs::write(&path, "not a socket").unwrap();
    assert!(matches!(
        still_there(socket::check_socket_file(&path), path.clone()),
        Err(ReachError::Socket(SocketError::File { .. }))
    ));
}

/// External design §19.5 (handoff 018g-3, item 5): **another socket placed at the path is not the
/// one that was met:** the daemon that was starting there is not asked to answer for the one that
/// ended. (`mutation: any file at the path is the same socket`)
#[test]
fn ed_19_5_a_socket_placed_anew_is_not_the_one_that_was_met() {
    let base = tempfile::tempdir().unwrap();
    let path = base.path().join("d.sock");
    let _first = std::os::unix::net::UnixListener::bind(&path).unwrap();
    let was = socket_file(&path);
    assert_eq!(socket_file(&path), was);
    assert!(!has_gone(socket_file(&path), &was));
    // Placed as a daemon places it: bound beside, then renamed over the path, while the first is
    // held, so that its inode is not given again.
    let beside = base.path().join("n.sock");
    let _second = std::os::unix::net::UnixListener::bind(&beside).unwrap();
    let kept = base.path().join("kept.sock");
    std::fs::hard_link(&path, &kept).unwrap();
    std::fs::rename(&beside, &path).unwrap();
    assert!(socket_file(&path).is_some() && socket_file(&path) != was);
    // So the one that was met has gone, with another in its place as with none.
    // (`mutation: only a missing socket has gone`)
    assert!(has_gone(socket_file(&path), &was));
    std::fs::remove_file(&path).unwrap();
    assert_eq!(socket_file(&path), None);
    assert!(has_gone(socket_file(&path), &was));
}
