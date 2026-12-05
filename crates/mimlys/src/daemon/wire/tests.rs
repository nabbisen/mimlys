use super::*;
use serde_json::json;

/// Reads `value` as a frame of the daemon's protocol and writes `body` as one, and says whether
/// the two are the same JSON: the frame is `version` and the body's own fields.
fn same_on_the_wire<T>(body: &T, value: serde_json::Value)
where
    T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let mut framed = Vec::new();
    write(&mut framed, body).unwrap();
    let written: serde_json::Value = serde_json::from_slice(&framed[4..]).unwrap();
    assert_eq!(written, value, "what is written");
    let back: T = read(&mut std::io::Cursor::new(&framed)).unwrap();
    assert_eq!(&back, body, "what is read back");
    // And what an older release wrote, as it wrote it, is read.
    let mut text = Vec::new();
    let bytes = serde_json::to_vec(&value).unwrap();
    text.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    text.extend_from_slice(&bytes);
    let from_text: T = read(&mut std::io::Cursor::new(text)).unwrap();
    assert_eq!(&from_text, body);
}

/// REQ-SEC-016, external design §19.5: **the daemon's hello is fixed for every version.** A test
/// that fails when a field is renamed or removed: the frame is exactly these fields.
#[test]
fn req_sec_016_the_daemons_hello_has_a_fixed_shape() {
    same_on_the_wire(
        &DaemonHello {
            protocol: "mimlys-daemon".into(),
            hello_version: 1,
            runtime_version: "0.14.0".into(),
            config_hash: "ab".repeat(32),
            salt: "cd".repeat(32),
        },
        json!({
            "version": 1,
            "protocol": "mimlys-daemon",
            "hello_version": 1,
            "runtime_version": "0.14.0",
            "config_hash": "ab".repeat(32),
            "salt": "cd".repeat(32),
        }),
    );
    assert_eq!(PROTOCOL, "mimlys-daemon");
    assert_eq!((HELLO_VERSION, FRAME_VERSION), (1, 1));
}

/// REQ-SEC-016: **the client's hello is fixed for every version**, and carries no secret's value.
#[test]
fn req_sec_016_the_clients_hello_has_a_fixed_shape() {
    let mut secrets = BTreeMap::new();
    secrets.insert("backends.default.api_key".to_owned(), "ef".repeat(32));
    same_on_the_wire(
        &ClientHello {
            runtime_version: "0.14.0".into(),
            config_hash: "ab".repeat(32),
            secrets,
        },
        json!({
            "version": 1,
            "runtime_version": "0.14.0",
            "config_hash": "ab".repeat(32),
            "secrets": {"backends.default.api_key": "ef".repeat(32)},
        }),
    );
}

/// REQ-SEC-016: **the daemon's answer to the hello is fixed for every version**: accepted or not,
/// with the refusal's kind and words, and the refusal of writes beside an accepted connection.
#[test]
fn req_sec_016_the_answer_to_the_hello_has_a_fixed_shape() {
    same_on_the_wire(
        &HelloAnswer {
            accepted: true,
            refusal: None,
            writes_refused: None,
        },
        json!({"version": 1, "accepted": true}),
    );
    same_on_the_wire(
        &HelloAnswer {
            accepted: false,
            refusal: Some(Refusal {
                kind: RefusalKind::Version,
                message: "the daemon runs 0.14.0".into(),
                reference: None,
            }),
            writes_refused: None,
        },
        json!({
            "version": 1,
            "accepted": false,
            "refusal": {"kind": "version", "message": "the daemon runs 0.14.0"},
        }),
    );
    same_on_the_wire(
        &HelloAnswer {
            accepted: true,
            refusal: None,
            writes_refused: Some(Refusal {
                kind: RefusalKind::Secret,
                message: "m".into(),
                reference: Some("backends.default.api_key".into()),
            }),
        },
        json!({
            "version": 1,
            "accepted": true,
            "writes_refused": {
                "kind": "secret",
                "message": "m",
                "reference": "backends.default.api_key",
            },
        }),
    );
    // Every kind a refusal can have, by its word.
    for (kind, word) in [
        (RefusalKind::Version, "version"),
        (RefusalKind::Configuration, "configuration"),
        (RefusalKind::Secret, "secret"),
        (RefusalKind::OwnTree, "own_tree"),
        (RefusalKind::Stopping, "stopping"),
    ] {
        assert_eq!(serde_json::to_value(kind).unwrap(), json!(word));
    }
}

/// REQ-SEC-016, REQ-CLI-008: **`stop` and its answer are fixed for every version**, so that a
/// client of any release can stop a daemon of any release.
#[test]
fn req_sec_016_stop_and_its_answer_have_a_fixed_shape() {
    same_on_the_wire(&Request::Stop, json!({"version": 1, "request": "stop"}));
    same_on_the_wire(
        &Reply::Stopped {
            pid: 4242,
            paused: vec!["task-a".into()],
            queued: vec![],
            stalled: vec![],
        },
        json!({
            "version": 1,
            "response": "stopped",
            "pid": 4242,
            "paused": ["task-a"],
            "queued": [],
        }),
    );
}

/// A frame of another `version` than the one that never changes is refused as that, whatever the
/// body holds: a daemon of a future framing is named, not misread.
#[test]
fn req_sec_016_a_frame_of_another_version_is_named() {
    let bytes = serde_json::to_vec(&json!({"version": 2, "request": "stop"})).unwrap();
    let mut framed = (bytes.len() as u32).to_be_bytes().to_vec();
    framed.extend_from_slice(&bytes);
    assert!(matches!(
        read::<Request>(&mut std::io::Cursor::new(framed)),
        Err(FrameError::Version(2))
    ));
}

/// The daemon's frames have a limit of their own, not the worker's.
#[test]
fn ed_19_5_the_daemons_frame_limit_is_its_own() {
    assert_eq!(FRAME_LIMIT, 16 * 1024 * 1024);
    let long = "x".repeat(FRAME_LIMIT);
    let mut out = Vec::new();
    assert!(matches!(
        write(&mut out, &json!({"word": long})),
        Err(FrameError::TooLarge { .. })
    ));
}

/// RFC 4231 test case 2: the keyed hash is HMAC-SHA-256.
#[test]
fn req_sec_016_the_keyed_hash_is_hmac_sha_256() {
    assert_eq!(
        hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?"),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
    // A key longer than a block is hashed first (RFC 4231 test case 6).
    assert_eq!(
        hmac_sha256_hex(
            &[0xaa; 131],
            b"Test Using Larger Than Block-Size Key - Hash Key First"
        ),
        "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
    );
}

/// REQ-SEC-016: a secret is compared by a keyed hash: the same value under the same salt and
/// reference gives the same hash, another value, salt or reference another, and the value is not
/// in it.
#[test]
fn req_sec_016_a_secret_is_compared_by_a_keyed_hash_and_never_sent() {
    let a = keyed_hash("salt-1", "backends.default.api_key", "sk-value-one");
    assert_eq!(
        a,
        keyed_hash("salt-1", "backends.default.api_key", "sk-value-one")
    );
    assert_ne!(
        a,
        keyed_hash("salt-1", "backends.default.api_key", "sk-value-two")
    );
    assert_ne!(
        a,
        keyed_hash("salt-2", "backends.default.api_key", "sk-value-one")
    );
    assert_ne!(
        a,
        keyed_hash("salt-1", "backends.other.api_key", "sk-value-one")
    );
    assert!(!a.contains("sk-value-one"));
    assert_eq!(a.len(), 64);
}

/// The configuration's hash is of the file's bytes; a configuration with no file, and a file that
/// cannot be read, are told from every file and from each other.
#[test]
fn ed_19_5_the_configuration_hash_is_of_the_files_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a.toml"), dir.path().join("b.toml"));
    std::fs::write(&a, "config_version = 1\n").unwrap();
    std::fs::write(&b, "config_version = 1\n# a comment\n").unwrap();
    let hash = |p: Option<&std::path::Path>| config_hash(p);
    assert_eq!(hash(Some(&a)), hash(Some(&a)));
    assert_ne!(hash(Some(&a)), hash(Some(&b)));
    assert_ne!(hash(None), hash(Some(&a)));
    assert_ne!(hash(Some(&dir.path().join("missing.toml"))), hash(None));
}

/// REQ-SEC-016 (014c-5): the refusal of a peer whose pid the system did not give has its own word,
/// added to the kinds (the others are as they were), and the probe's frames have theirs.
#[test]
fn req_sec_016_a_peer_with_no_pid_is_refused_in_a_word_of_its_own() {
    same_on_the_wire(
        &HelloAnswer {
            accepted: false,
            refusal: Some(Refusal {
                kind: RefusalKind::NoPeerPid,
                message: "the system gave no process id".into(),
                reference: None,
            }),
            writes_refused: None,
        },
        json!({
            "version": 1,
            "accepted": false,
            "refusal": {"kind": "no_peer_pid", "message": "the system gave no process id"},
        }),
    );
}

/// REQ-SEC-016, REQ-MAIN-006's rule (014c-6): **a refusal's word is read by any client.** A word
/// this release does not know is read whole, kept as the daemon wrote it, written back as it
/// came, and shown with the daemon's message; the words it knows are read as they were.
#[test]
fn req_sec_016_a_refusal_in_an_unknown_word_is_read_and_shown() {
    same_on_the_wire(
        &HelloAnswer {
            accepted: false,
            refusal: Some(Refusal {
                kind: RefusalKind::Unknown("a_word_of_a_later_release".into()),
                message: "the daemon says why".into(),
                reference: None,
            }),
            writes_refused: None,
        },
        json!({
            "version": 1,
            "accepted": false,
            "refusal": {"kind": "a_word_of_a_later_release", "message": "the daemon says why"},
        }),
    );
    // As a writes-refused one, beside an accepted connection.
    let answer: HelloAnswer = serde_json::from_value(json!({
        "accepted": true,
        "writes_refused": {"kind": "another_word", "message": "m", "reference": "r"},
    }))
    .unwrap();
    let refused = answer.writes_refused.unwrap();
    assert_eq!(refused.kind, RefusalKind::Unknown("another_word".into()));
    assert_eq!(refused.reference.as_deref(), Some("r"));
    // Shown: the message, and the word beside it when it is one a person can read.
    let shown = |word: &str| {
        Refusal {
            kind: RefusalKind::Unknown(word.into()),
            message: "the daemon says why".into(),
            reference: None,
        }
        .shown()
    };
    assert_eq!(
        shown("no_peer_pid_2"),
        "the daemon says why (the daemon's reason: no_peer_pid_2)"
    );
    assert_eq!(
        shown("a\u{1b}[31mb"),
        "the daemon says why",
        "no control bytes"
    );
    assert_eq!(shown(&"x".repeat(41)), "the daemon says why");
    // A word this release knows is its message alone, as before.
    for known in [
        RefusalKind::Version,
        RefusalKind::Configuration,
        RefusalKind::Secret,
        RefusalKind::OwnTree,
        RefusalKind::NoPeerPid,
        RefusalKind::Stopping,
    ] {
        assert_eq!(RefusalKind::from(known.word().to_owned()), known);
        let refusal = Refusal {
            kind: known,
            message: "m".into(),
            reference: None,
        };
        assert_eq!(refusal.shown(), "m");
    }
}

/// REQ-MDL-011 (014c-5): `model probe` through the daemon is two additive requests and two additive
/// answers, whose shapes are these.
#[test]
fn req_mdl_011_the_probes_frames_have_their_shapes() {
    same_on_the_wire(
        &Request::Probe {
            backend: "default".into(),
        },
        json!({"version": 1, "request": "probe", "backend": "default"}),
    );
    same_on_the_wire(
        &Request::StopProbe,
        json!({"version": 1, "request": "stop_probe"}),
    );
    same_on_the_wire(
        &Reply::Probed {
            ended: Box::new(crate::probe::run::Ended::Unreachable { left: vec![] }),
        },
        json!({"version": 1, "response": "probed", "ended": {"ended": "unreachable", "left": []}}),
    );
    same_on_the_wire(
        &Reply::ProbeFailed {
            failure: ProbeFailure::Other {
                message: "no scope".into(),
                said: crate::app::Said::default(),
            },
        },
        json!({
            "version": 1,
            "response": "probe_failed",
            "failure": {"failure": "other", "message": "no scope"},
        }),
    );
}

/// External design §18 (handoff 018a-5): **the kind crosses the connection, additively within
/// frame version 1.** An error answer that carries an `AppError` as words (`ProbeFailure::Other`,
/// `ToolchainFailure::Other`) has `kind`, `component` and `keys` beside its words, each only when
/// there is one; an answer without them (a daemon that said none) is read, whole, as the default,
/// which the client makes `internal`; fields this release does not know are ignored.
#[test]
fn req_cli_010_an_error_answer_carries_its_kind_beside_its_words() {
    let said = crate::app::Said {
        kind: Some("unavailable".into()),
        component: Some("model_backend".into()),
        keys: json!({"url": "http://127.0.0.1:1/v1"}).as_object().cloned(),
    };
    same_on_the_wire(
        &Reply::ProbeFailed {
            failure: ProbeFailure::Other {
                message: "the engine does not answer".into(),
                said: said.clone(),
            },
        },
        json!({
            "version": 1,
            "response": "probe_failed",
            "failure": {
                "failure": "other",
                "message": "the engine does not answer",
                "kind": "unavailable",
                "component": "model_backend",
                "keys": {"url": "http://127.0.0.1:1/v1"},
            },
        }),
    );
    same_on_the_wire(
        &Reply::ToolchainFailed {
            failure: ToolchainFailure::Other {
                detail: "not a directory".into(),
                said: crate::app::Said {
                    kind: Some("invalid_request".into()),
                    ..crate::app::Said::default()
                },
            },
        },
        json!({
            "version": 1,
            "response": "toolchain_failed",
            "failure": {"failure": "other", "detail": "not a directory", "kind": "invalid_request"},
        }),
    );
    // An answer that says no kind is read whole, and the client makes it `internal`; and a field
    // of a later release is ignored.
    let bytes = serde_json::to_vec(&json!({
        "version": 1,
        "response": "toolchain_failed",
        "failure": {"failure": "other", "detail": "words only", "a_field_of_a_later_release": 1},
    }))
    .unwrap();
    let mut framed = (bytes.len() as u32).to_be_bytes().to_vec();
    framed.extend_from_slice(&bytes);
    let Reply::ToolchainFailed {
        failure: ToolchainFailure::Other { detail, said },
    } = read::<Reply>(&mut std::io::Cursor::new(framed)).unwrap()
    else {
        panic!("not the failure that was written");
    };
    assert_eq!(said, crate::app::Said::default());
    assert_eq!(
        crate::app::AppError::reported(said, detail).kind(),
        "internal"
    );
}

/// REQ-CLI-008 (014c-5): `daemon status` counts client processes and says how many connections they
/// hold; a status written by a build that had no `connections` is read as none.
#[test]
fn req_cli_008_the_status_counts_processes_and_connections_apart() {
    let status = DaemonStatus {
        pid: 1,
        runtime_version: "0.14.0".into(),
        started_at: "2026-11-28T00:00:00.000Z".into(),
        uptime_secs: 3,
        socket: "/run/d.sock".into(),
        config_hash: "ab".repeat(32),
        clients: 2,
        connections: 5,
        running: vec![],
        queued: vec![],
        waiting_user: vec![],
        stalled: vec![],
        log: "/data/logs/daemon.log".into(),
        idle_secs: None,
    };
    let mut value = serde_json::to_value(&status).unwrap();
    assert_eq!(value["clients"], 2);
    assert_eq!(value["connections"], 5);
    value.as_object_mut().unwrap().remove("connections");
    let older: DaemonStatus = serde_json::from_value(value).unwrap();
    assert_eq!(older.connections, 0);

    // Handoff 018b-8: a status written by a build that had no `stalled` reads as none stalled, and
    // the one of this build names them.
    let mut value = serde_json::to_value(&status).unwrap();
    assert_eq!(value["stalled"], json!([]));
    value.as_object_mut().unwrap().remove("stalled");
    let older: DaemonStatus = serde_json::from_value(value).unwrap();
    assert!(older.stalled.is_empty());
}

/// Handoff 018b-8: the stalled tasks are an additive field of `stop`'s answer and of the status.
/// `stop`'s answer has none of it when no task is stalled (the frame is what it always was); one of
/// an earlier daemon, without the field, reads as none; and an earlier client, which does not know
/// the field, reads the answer of this daemon all the same.
#[test]
fn req_sec_016_the_stalled_tasks_are_an_additive_field() {
    let stalled = StalledTask {
        task_id: "task-s".into(),
        error: "no workspace for the task".into(),
    };
    same_on_the_wire(
        &Reply::Stopped {
            pid: 7,
            paused: vec![],
            queued: vec![],
            stalled: vec![stalled.clone()],
        },
        json!({
            "version": 1, "response": "stopped", "pid": 7, "paused": [], "queued": [],
            "stalled": [{"task_id": "task-s", "error": "no workspace for the task"}],
        }),
    );
    // An earlier daemon's answer.
    let older: Reply = serde_json::from_value(
        json!({"response": "stopped", "pid": 7, "paused": ["a"], "queued": []}),
    )
    .unwrap();
    assert_eq!(
        older,
        Reply::Stopped {
            pid: 7,
            paused: vec!["a".into()],
            queued: vec![],
            stalled: vec![],
        }
    );
    // An earlier client's reading: the fields it knows, with the new one beside them.
    #[derive(serde::Deserialize)]
    struct EarlierStopped {
        pid: u32,
        paused: Vec<String>,
        queued: Vec<String>,
    }
    let value = serde_json::to_value(Reply::Stopped {
        pid: 7,
        paused: vec!["a".into()],
        queued: vec![],
        stalled: vec![stalled],
    })
    .unwrap();
    let earlier: EarlierStopped = serde_json::from_value(value).unwrap();
    assert_eq!(
        (earlier.pid, earlier.paused, earlier.queued.len()),
        (7, vec!["a".to_owned()], 0)
    );
}

/// REQ-CONF-008 (014d-5): `toolchain grant|revoke` through the daemon is one additive request and
/// two additive answers, whose shapes are these.
#[test]
fn req_conf_008_the_toolchain_frames_have_their_shapes() {
    let id: RequestId =
        serde_json::from_value(json!("0198c3b5-6a3e-7d52-8d0e-0a8f5e5c1b11")).unwrap();
    same_on_the_wire(
        &Request::Toolchain {
            request_id: id,
            what: ToolchainRequest::Grant { path: "p".into() },
        },
        json!({"version": 1, "request": "toolchain", "request_id": id.to_string(),
               "what": {"verb": "grant", "path": "p"}}),
    );
    same_on_the_wire(
        &Request::Toolchain {
            request_id: id,
            what: ToolchainRequest::RevokeAll,
        },
        json!({"version": 1, "request": "toolchain", "request_id": id.to_string(),
               "what": {"verb": "revoke_all"}}),
    );
    same_on_the_wire(
        &Reply::Toolchain {
            answer: Box::new(ToolchainAnswer::Revoked { held: false }),
        },
        json!({"version": 1, "response": "toolchain", "answer": {"result": "revoked", "held": false}}),
    );
    same_on_the_wire(
        &Reply::Toolchain {
            answer: Box::new(ToolchainAnswer::NotNeeded),
        },
        json!({"version": 1, "response": "toolchain", "answer": {"result": "not_needed"}}),
    );
    same_on_the_wire(
        &Reply::ToolchainFailed {
            failure: ToolchainFailure::Held { dir: "d".into() },
        },
        json!({"version": 1, "response": "toolchain_failed", "failure": {"failure": "held", "dir": "d"}}),
    );
}
