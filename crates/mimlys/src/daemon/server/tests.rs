use super::*;

/// LIM-O13: the idle time in force is the configured one; the test seam replaces it in a debug
/// build only.
#[test]
fn req_cli_008_the_idle_time_is_the_configured_one() {
    // The seam is a variable of the environment, which a test does not set (tests run in
    // parallel); the configured value passes through when it is not set.
    if std::env::var(IDLE_ENV).is_err() {
        assert_eq!(
            idle_in_force(Some(Duration::from_secs(60))),
            Some(Duration::from_secs(60))
        );
        assert_eq!(idle_in_force(None), None);
    }
}

/// REQ-CLI-008 (014c-5), external design §19.5: **the daemon counts client processes, by the peer's
/// pid**, and the connections they hold beside them: a process with several connections is one
/// client, and a connection that ends is no longer counted.
#[test]
fn req_cli_008_connections_are_counted_under_the_process_that_holds_them() {
    let open = Connections::default();
    assert_eq!(open.counts(), (0, 0));
    // One process: a follower's connection that stays, and a request's.
    let follower = open.open(Some(100));
    let request = open.open(Some(100));
    assert_eq!(open.counts(), (1, 2), "two connections, one client");
    // Another process.
    let other = open.open(Some(200));
    assert_eq!(open.counts(), (2, 3));
    drop(request);
    assert_eq!(
        open.counts(),
        (2, 2),
        "a connection that ended is not counted"
    );
    drop(follower);
    assert_eq!(
        open.counts(),
        (1, 1),
        "the last connection of a process ends it"
    );
    drop(other);
    assert_eq!(open.counts(), (0, 0));
}

/// External design §19.5, "A daemon met while it ends" (handoff 018g-3, item 5): **a daemon marks
/// itself ending only with no client's connection open and still quiet,** looked at under the
/// connections' lock. (`mutation: ends with a client connected`; `mutation: ends though a client
/// came since`; `mutation: the end is not marked`)
#[test]
fn ed_19_5_a_daemon_ends_for_idleness_only_with_no_connection_and_still_quiet() {
    let open = Connections::default();
    let ending = AtomicBool::new(false);
    let client = open.open(Some(100));
    assert!(!open.end_if_none(&ending, || true));
    drop(client);
    assert!(!open.end_if_none(&ending, || false));
    assert!(!ending.load(Ordering::SeqCst));
    assert!(open.end_if_none(&ending, || true));
    assert!(ending.load(Ordering::SeqCst));
}

/// REQ-CONF-008 (014d-5), external design §4: **a `toolchain` request sent once more under its id
/// is answered with the first answer, and nothing is applied twice.** A request that failed took no
/// effect that a repeat has to answer for: it is run again. Only the last few are kept.
/// (`mutation: the remembered answer not used` runs the second request again)
#[test]
fn req_conf_008_a_toolchain_request_sent_again_is_answered_with_the_first_answer() {
    use crate::daemon::wire::ToolchainAnswer;
    use mimlys_core::ids::SystemIds;
    let kept = RememberedToolchain::default();
    let id = RequestId::new(&SystemIds);
    let runs = std::cell::Cell::new(0);
    let revoke = || {
        runs.set(runs.get() + 1);
        // The first revoke finds an entry; a second, were it run, would find none.
        Ok(ToolchainAnswer::Revoked {
            held: runs.get() == 1,
        })
    };
    assert_eq!(
        kept.answer(id, revoke),
        Ok(ToolchainAnswer::Revoked { held: true })
    );
    assert_eq!(
        kept.answer(id, revoke),
        Ok(ToolchainAnswer::Revoked { held: true }),
        "the repeat is answered with what the first did"
    );
    assert_eq!(runs.get(), 1, "and applied once");
    // Another id is another request.
    let other = RequestId::new(&SystemIds);
    assert_eq!(
        kept.answer(other, revoke),
        Ok(ToolchainAnswer::Revoked { held: false })
    );
    // A failure is not kept: the repeat runs again, and may succeed.
    let failing = RequestId::new(&SystemIds);
    let held = ToolchainFailure::Held {
        dir: "d".to_owned(),
    };
    assert_eq!(kept.answer(failing, || Err(held.clone())), Err(held));
    assert_eq!(
        kept.answer(failing, || Ok(ToolchainAnswer::Granted)),
        Ok(ToolchainAnswer::Granted)
    );
    // Only the last few are kept.
    for _ in 0..RememberedToolchain::KEPT {
        let _ = kept.answer(RequestId::new(&SystemIds), || Ok(ToolchainAnswer::Granted));
    }
    let mut again = 0;
    let _ = kept.answer(id, || {
        again += 1;
        Ok(ToolchainAnswer::Granted)
    });
    assert_eq!(again, 1, "an answer past the bound is forgotten");
}

/// REQ-CONF-008 (014d-5): a refusal of the permissions' lock keeps its kind on the wire, so that
/// the client shows it as the embedded command does (`unavailable`, retrying is the remedy).
#[test]
fn req_conf_008_the_locks_refusals_keep_their_kind_on_the_wire() {
    use mimlys_exec::confine::dacl_wait::Refusal;
    assert_eq!(
        toolchain_failure(&AppError::Permissions(Refusal::Held { dir: "d".into() })),
        ToolchainFailure::Held { dir: "d".into() }
    );
    assert_eq!(
        toolchain_failure(&AppError::Permissions(Refusal::LockUnavailable {
            dir: "d".into(),
            system_error: "e".into()
        })),
        ToolchainFailure::LockUnavailable {
            dir: "d".into(),
            system_error: "e".into()
        }
    );
    assert_eq!(
        toolchain_failure(&AppError::Io {
            detail: "words".into(),
            fault: crate::app::Fault::Internal,
        }),
        ToolchainFailure::Other {
            detail: "words".into(),
            said: crate::app::Said {
                kind: Some("internal".into()),
                ..crate::app::Said::default()
            },
        }
    );
}

/// External design §18 (handoff 018a-5): a failure of a request that the daemon answers in words
/// carries its kind, its component and the keys of its detail beside them, for a probe and for a
/// toolchain request alike, and the client's error is the daemon's own.
/// (`mutation: the kind read from the words on the client`)
#[test]
fn req_cli_010_a_failure_in_words_carries_its_kind_beside_them() {
    let errors = [
        AppError::Io {
            detail: "a setting to fix".into(),
            fault: crate::app::Fault::InvalidRequest,
        },
        AppError::Io {
            detail: "the engine does not answer".into(),
            fault: crate::app::Fault::Unavailable(crate::app::Component::ModelBackend),
        },
        AppError::UntrustedPlace {
            detail: "a place".into(),
            path: "/the/place".into(),
        },
        AppError::StoreInUse {
            detail: "held".into(),
            pid: Some(5),
        },
    ];
    for error in errors {
        let ToolchainFailure::Other { detail, said } = toolchain_failure(&error) else {
            panic!("not in words: {error:?}");
        };
        let back = AppError::reported(said, detail);
        assert_eq!(back.kind(), error.kind(), "{error:?}");
        assert_eq!(back.component(), error.component(), "{error:?}");
        assert_eq!(
            back.to_json()["error"]["detail"],
            error.to_json()["error"]["detail"],
            "{error:?}"
        );
        assert_eq!(back.to_string(), error.to_string());
    }
}

/// Handoff 018b-8, item 4 (the stop must hold in **both orders**): a stop does not ask a stalled
/// task to pause, and does not wait for one, **whichever side of its first look the step failed.**
/// - The step failed before the stop looked: the task is in the stop's first list of `running`
///   tasks and in the stalled ones, and is left out of the tasks it asks (`to_pause`).
/// - The step was in flight when the stop looked, was asked, and failed after: the task is in
///   what the stop asked, is `running` still, and is stalled by now: it is left out of the wait
///   (`still_to_wait_for`).
///
/// Mutations: asking the stalled task, and waiting for it, each fail one assertion below.
#[test]
fn req_cli_005_a_stop_leaves_a_stalled_task_out_whichever_side_of_its_first_look_it_stalled() {
    use mimlys_core::ids::{ScriptedIds, TaskId};
    let ids = ScriptedIds::default();
    let (a, b, c) = (TaskId::new(&ids), TaskId::new(&ids), TaskId::new(&ids));
    // Before: `b` is stalled when the stop looks; `a` and `c` are paused as they always were.
    assert_eq!(to_pause(vec![a, b, c], &[b]), vec![a, c]);
    assert_eq!(to_pause(vec![a, b, c], &[]), vec![a, b, c]);
    // After: asked (`a`, `b`, `c`), `b`'s step fails while the stop waits.
    let asked = [a, b, c];
    assert_eq!(
        still_to_wait_for(vec![a, b, c], &asked, &[]),
        vec![a, b, c],
        "before it failed, `b` is waited for"
    );
    assert_eq!(
        still_to_wait_for(vec![a, b, c], &asked, &[b]),
        vec![a, c],
        "once it failed, it is not"
    );
    // A task that is running and was not asked (it started after the stop's look) is never waited
    // for, and one that paused is gone from `running`.
    assert_eq!(still_to_wait_for(vec![a, b], &[a], &[]), vec![a]);
    assert_eq!(still_to_wait_for(vec![b], &asked, &[]), vec![b]);
}

/// External design §18 (handoff 018a-4), Linux and macOS: the daemon's own check of its registry
/// directory is a place that mimlys refuses on purpose: `denied`, `untrusted_place`, naming the
/// directory, and the daemon makes no socket in it. What the daemon process itself fails at (a
/// path past the system's limit, a failure of the system) stays `internal`.
#[cfg(unix)]
#[test]
fn req_sec_016_the_daemons_own_check_of_its_directory_is_a_place_it_refuses() {
    use std::os::unix::fs::PermissionsExt;
    let base = tempfile::tempdir().unwrap();
    let data = base.path().join("data");
    std::fs::create_dir(&data).unwrap();
    let real = base.path().join("real");
    std::fs::create_dir(&real).unwrap();
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o700)).unwrap();
    // A link where the registry's directory must be, and a directory of another mode.
    let link = base.path().join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let open = base.path().join("open");
    std::fs::create_dir(&open).unwrap();
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755)).unwrap();
    for dir in [&link, &open] {
        let error = match bind(dir, &data) {
            Err(error) => error,
            Ok(_) => panic!("{}: a daemon must not bind there", dir.display()),
        };
        assert_eq!(error.kind(), "denied", "{error}");
        let json = error.to_json();
        assert_eq!(
            json["error"]["detail"]["reason"], "untrusted_place",
            "{json}"
        );
        assert_eq!(
            json["error"]["detail"]["path"],
            dir.to_string_lossy().as_ref(),
            "{json}"
        );
    }
    assert!(
        std::fs::read_dir(&real).unwrap().next().is_none(),
        "no socket was made"
    );
    // A path past the system's limit is `invalid_request` (the remedy is the person's: a shorter
    // runtime directory), and its words do not end with an `internal` error's "report it"
    // (handoff 018a-5); the daemon's own failures stay `internal`.
    let long = plat::SocketError::PathTooLong {
        path: base.path().join("x"),
        len: 200,
    };
    let too_long = socket_fault(long);
    assert_eq!(too_long.kind(), "invalid_request", "{too_long}");
    assert_eq!(too_long.component(), None);
    assert!(
        too_long.to_string().contains("shorter runtime directory"),
        "{too_long}"
    );
    assert!(
        !crate::messages::error_line(too_long.kind(), &too_long.to_string()).contains("report it"),
        "no tail of an internal error"
    );
    let system = plat::SocketError::Io {
        what: "looking at the socket",
        kind: std::io::ErrorKind::PermissionDenied,
    };
    assert_eq!(socket_fault(system).kind(), "internal");
}

/// 020b-4: the daemon's step of an ending writes the two lines to its log **in one call to
/// `write`**, each with its newline, whatever else appends to the log. A pair of writes (the text,
/// then the newline) lets a line of the daemon's own log land inside the second line. (`mutation:
/// one writeln! for each line`, here or in `mimlys_exec::panic_hook::write_lines_whole`, fails
/// this.)
#[test]
fn the_endings_step_writes_both_lines_to_the_log_in_one_call() {
    use std::sync::{Arc, Mutex};
    struct Shared(Arc<Mutex<Vec<Vec<u8>>>>);
    impl std::io::Write for Shared {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().push(buf.to_vec());
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let calls = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&calls);
    let step = ending_step(PathBuf::from("no-such-socket"), move || {
        Ok(Shared(Arc::clone(&seen)))
    });
    step(&["one".to_owned(), "two".to_owned()]);
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0], b"one\ntwo\n");
}
