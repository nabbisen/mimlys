use super::*;
use mimlys_exec::confine::dacl_wait::{Cause, Refusal};

fn refusals() -> [Refusal; 2] {
    [
        Refusal::new(Cause::Held, r"C:\tools\bin", ""),
        Refusal::new(
            Cause::LockUnavailable,
            r"C:\tools\bin",
            "Access is denied. (os error 5)",
        ),
    ]
}

/// REQ-CONF-008, external design §18: both refusals of a permission write
/// (the lock held past LIM-O7; the lock not obtainable) are the error kind
/// `unavailable` with `detail.component = "permissions"`, and the message
/// is the refusal's text, `acl_not_applied: ...`.
#[test]
fn req_conf_008_both_refusals_are_unavailable_permissions() {
    for refusal in refusals() {
        let text = refusal.to_string();
        let error = AppError::from(refusal);
        assert_eq!(error.kind(), "unavailable");
        let json = error.to_json();
        assert_eq!(json["error"]["kind"], "unavailable", "{json}");
        assert_eq!(
            json["error"]["detail"]["component"], "permissions",
            "{json}"
        );
        assert_eq!(json["error"]["message"], text, "{json}");
        assert!(text.starts_with("acl_not_applied: "), "{text}");
    }
}

/// REQ-CONF-008: the data directory's failure is recognized by the type of
/// the error it carries, never by its text: a refusal wrapped in an
/// `io::Error` is `unavailable`; the same words in another error are not;
/// any other failure carries the error's text, not only its kind.
#[test]
fn req_conf_008_data_directory_error_is_recognized_by_type() {
    let dir = Path::new("data");
    for refusal in refusals() {
        let text = refusal.to_string();
        let error = data_dir_error(dir, std::io::Error::other(refusal));
        assert!(matches!(error, AppError::Permissions(_)), "{error:?}");
        assert_eq!(error.kind(), "unavailable");
        assert_eq!(error.to_string(), text);
    }
    // The same text in a plain error is an ordinary failure.
    let lookalike = std::io::Error::other(Refusal::Held { dir: "d".into() }.to_string());
    let error = data_dir_error(dir, lookalike);
    assert!(matches!(error, AppError::Io { .. }), "{error:?}");
    assert_eq!(error.kind(), "internal");
    let denied = std::io::Error::from_raw_os_error(5);
    let text = denied.to_string();
    let error = data_dir_error(dir, denied);
    assert!(
        error.to_string().contains(&text),
        "the message carries the error's text: {error}"
    );
}

/// REQ-SBX-001 (external design §12 and §18): an interpreter download that
/// failed for good is `unavailable` with `component: "download"`, the URL and
/// the last status in the detail; the message names the `--from FILE` remedy.
/// It is typed, never recognized by its text: the same words in an ordinary
/// error are `internal`.
#[test]
fn req_sbx_001_a_failed_download_is_unavailable_download() {
    let error = AppError::Download(crate::download::DownloadError {
        url: "https://example.invalid/qjs.wasm".into(),
        language: "javascript".into(),
        last_status: Some(504),
        last: "HTTP status 504".into(),
        retries: 3,
    });
    assert_eq!(error.kind(), "unavailable");
    let value = error.to_json();
    assert_eq!(value["error"]["kind"], "unavailable");
    assert_eq!(value["error"]["detail"]["component"], "download");
    assert_eq!(value["error"]["detail"]["last_status"], 504);
    assert_eq!(
        value["error"]["detail"]["url"],
        "https://example.invalid/qjs.wasm"
    );
    let message = value["error"]["message"].as_str().unwrap();
    assert!(message.contains("--from FILE"), "{message}");
    let lookalike = AppError::Io {
        detail: error.to_string(),
        fault: Fault::Internal,
    };
    assert_eq!(lookalike.kind(), "internal");
}

/// Every source of an error of the kind `unavailable`, each with the word its `detail.component`
/// must carry: the runtime's own names where it has them (the adapter whose call it contained:
/// `model_backend`, `tool_provider`), and `permissions` and `download`. A new source of the kind
/// is added here, or the test below fails (and `AppError::component` does not compile until the
/// source is decided).
fn unavailable_sources() -> Vec<(&'static str, AppError, &'static str)> {
    use mimlys_core::runtime::{MODEL_BACKEND, TOOL_PROVIDER};
    use mimlys_core::spi::{BackendError, WorkspaceError};
    let permissions = || WorkspaceError::PermissionsNotApplied {
        reason: "acl_not_applied: the permissions lock is held".into(),
    };
    let download = crate::download::DownloadError {
        url: "https://example.invalid/qjs.wasm".into(),
        language: "javascript".into(),
        last_status: Some(504),
        last: "HTTP status 504".into(),
        retries: 3,
    };
    let [held, locked] = refusals();
    vec![
        (
            "a contained panic of the model backend",
            AppError::Runtime(RuntimeError::Unavailable {
                component: MODEL_BACKEND.into(),
            }),
            "model_backend",
        ),
        (
            "a contained panic of the tool provider",
            AppError::Runtime(RuntimeError::Unavailable {
                component: TOOL_PROVIDER.into(),
            }),
            "tool_provider",
        ),
        (
            "an engine that does not answer at a task's creation or a probe (RFC 018)",
            AppError::Io {
                detail: "x".into(),
                fault: Fault::Unavailable(Component::ModelBackend),
            },
            "model_backend",
        ),
        (
            "a daemon that does not answer, a request it refuses, another version (handoff 018a-4)",
            AppError::Runtime(RuntimeError::DaemonUnusable { detail: "x".into() }),
            "daemon",
        ),
        (
            "a daemon this command cannot use, before any request (handoff 018a-4)",
            AppError::daemon_unusable("x"),
            "daemon",
        ),
        (
            "the backend, unreachable",
            AppError::Runtime(RuntimeError::Backend(BackendError::Unavailable {
                detail: "status:503".into(),
            })),
            "model_backend",
        ),
        (
            "the backend, past its deadline",
            AppError::Runtime(RuntimeError::Backend(BackendError::Timeout)),
            "model_backend",
        ),
        (
            "the backend, cancelled",
            AppError::Runtime(RuntimeError::Backend(BackendError::Cancelled)),
            "model_backend",
        ),
        (
            "a scripted backend with nothing left",
            AppError::Runtime(RuntimeError::Backend(BackendError::ScriptExhausted)),
            "model_backend",
        ),
        (
            "the permissions of a new workspace, through the runtime",
            AppError::Runtime(RuntimeError::Workspace(permissions())),
            "permissions",
        ),
        (
            "the permissions of a workspace",
            AppError::Workspace(permissions()),
            "permissions",
        ),
        (
            "the permission lock, held",
            AppError::Permissions(held),
            "permissions",
        ),
        (
            "the permission lock, not obtainable",
            AppError::Permissions(locked),
            "permissions",
        ),
        (
            "an `unavailable` that a daemon said, with its component (handoff 018a-5)",
            AppError::reported(
                Said {
                    kind: Some("unavailable".into()),
                    component: Some("model_backend".into()),
                    keys: None,
                },
                "x".into(),
            ),
            "model_backend",
        ),
        (
            "an interpreter download that failed",
            AppError::Download(download),
            "download",
        ),
    ]
}

/// Errors of every other kind: none of them is `unavailable`, none has a component.
fn other_errors() -> Vec<AppError> {
    use mimlys_core::spi::{PersistenceError, WorkspaceError};
    vec![
        AppError::Config(
            crate::config::Config::parse("config_version = 2\n[runtime]\nno_such_key = 1\n")
                .expect_err("an unknown key is refused"),
        ),
        AppError::Persistence(PersistenceError::Storage { detail: "x".into() }),
        AppError::Io {
            detail: "x".into(),
            fault: Fault::Internal,
        },
        AppError::Io {
            detail: "x".into(),
            fault: Fault::InvalidRequest,
        },
        AppError::Partial {
            message: "x".into(),
            report: serde_json::json!({}),
            fault: Fault::Internal,
        },
        AppError::Output {
            detail: "x".into(),
            kind: "state",
        },
        AppError::UntrustedPlace {
            detail: "x".into(),
            path: "/x".into(),
        },
        AppError::UntrustedPeer { detail: "x".into() },
        AppError::reported(
            Said {
                kind: Some("denied".into()),
                ..Said::default()
            },
            "x".into(),
        ),
        AppError::TaskRef {
            detail: "x".into(),
            not_found: true,
        },
        AppError::Workspace(WorkspaceError::NotFound { what: "x".into() }),
        AppError::Runtime(RuntimeError::InvalidRequest { detail: "x".into() }),
        AppError::Runtime(RuntimeError::NotFound { what: "x".into() }),
        AppError::Runtime(RuntimeError::Denied { detail: "x".into() }),
        AppError::Runtime(RuntimeError::Conflict {
            detail: "x".into(),
            with: None,
        }),
        AppError::Runtime(RuntimeError::Persistence(PersistenceError::Storage {
            detail: "x".into(),
        })),
        AppError::Runtime(RuntimeError::Workspace(WorkspaceError::Refused {
            reason: "x".into(),
        })),
    ]
}

/// External design §18 (handoff 004d): every error of the kind `unavailable` carries
/// `detail.component`, one stable word, for each source of the kind; no other kind has one.
#[test]
fn req_cli_004_every_unavailable_source_names_its_component() {
    for (source, error, component) in unavailable_sources() {
        assert_eq!(error.kind(), "unavailable", "{source}");
        assert_eq!(error.component().as_deref(), Some(component), "{source}");
        let json = error.to_json();
        assert_eq!(json["error"]["kind"], "unavailable", "{source}: {json}");
        assert_eq!(
            json["error"]["detail"]["component"], component,
            "{source}: {json}"
        );
    }
    for error in other_errors() {
        assert_ne!(error.kind(), "unavailable", "{error:?}");
        assert_eq!(error.component(), None, "{error:?}");
        assert!(
            error.to_json()["error"]["detail"]
                .get("component")
                .is_none(),
            "{error:?}"
        );
    }
}

/// The words are a closed set, each one a lower-case word with underscores (a stable vocabulary
/// for a script to match on).
#[test]
fn req_cli_004_the_components_are_a_small_stable_set() {
    let mut words: Vec<&str> = unavailable_sources().iter().map(|(_, _, c)| *c).collect();
    words.sort();
    words.dedup();
    assert_eq!(
        words,
        [
            "daemon",
            "download",
            "model_backend",
            "permissions",
            "tool_provider"
        ]
    );
    for word in words {
        assert!(
            word.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
            "{word}"
        );
    }
}

/// The detail an `unavailable` error already had stays beside the component: the download's URL
/// and last status.
#[test]
fn req_cli_004_the_component_does_not_replace_the_rest_of_the_detail() {
    let (_, download, _) = unavailable_sources().pop().unwrap();
    let detail = &download.to_json()["error"]["detail"];
    assert_eq!(detail["component"], "download");
    assert_eq!(detail["last_status"], 504);
    assert_eq!(detail["url"], "https://example.invalid/qjs.wasm");
}

/// REQ-CLI-010 (RFC 018): the kind of a local failure is the one its construction chose, and the
/// words are §18's. `internal` is not what a construction falls into: it is one of three choices,
/// and only `unavailable` carries a component.
#[test]
fn req_cli_010_a_local_failure_has_the_kind_its_construction_chose() {
    for (fault, kind) in [
        (Fault::InvalidRequest, "invalid_request"),
        (Fault::Unavailable(Component::ModelBackend), "unavailable"),
        (Fault::Internal, "internal"),
    ] {
        let io = AppError::Io {
            detail: "x".into(),
            fault,
        };
        let partial = AppError::Partial {
            message: "x".into(),
            report: serde_json::json!({}),
            fault,
        };
        assert_eq!(io.kind(), kind);
        assert_eq!(partial.kind(), kind);
        let json = io.to_json();
        assert_eq!(json["error"]["kind"], kind, "{json}");
        assert_eq!(
            json["error"]["detail"].get("component").is_some(),
            kind == "unavailable",
            "{json}"
        );
    }
}

/// A refusal of a place that carries its type through an `io::Error`, as `create_private_dir` makes
/// one, and a plain error that says the very same words.
fn untrusted_io(detail: &str) -> (std::io::Error, std::io::Error) {
    let place = mimlys_exec::confine::UntrustedPlace {
        path: PathBuf::from("/the/place"),
        detail: detail.to_owned(),
    };
    (place.into_io(), std::io::Error::other(detail.to_owned()))
}

/// External design §18 (handoff 018a-4): a place mimlys refuses on purpose is `denied`, with
/// `detail.reason: "untrusted_place"` and `detail.path`, and no component. This holds on every
/// platform: the typed refusal is made by the ownership check (Windows), the link check
/// (`refuse_link`) and the daemon's checks (Unix), and recognized here.
#[test]
fn req_cli_010_a_place_refused_on_purpose_is_denied_with_its_reason_and_path() {
    let (typed, _) = untrusted_io("this place cannot be kept private");
    let error = data_dir_error(Path::new("/the/data"), typed);
    assert_eq!(error.kind(), "denied");
    assert_eq!(error.component(), None);
    let json = error.to_json();
    assert_eq!(json["error"]["kind"], "denied", "{json}");
    assert_eq!(
        json["error"]["detail"],
        serde_json::json!({ "reason": "untrusted_place", "path": "/the/place" }),
        "{json}"
    );
    assert_eq!(
        json["error"]["message"], "this place cannot be kept private",
        "the words are the refusal's own"
    );
}

/// Handoff 018a-4: the refusal is recognized **by its type, never by its text**. A typed refusal
/// whose words are anything at all is `denied`; a plain failure whose words are exactly those of a
/// refusal is not (it is a failed write of the machine's own place: `internal`).
/// (`mutation: the ownership refusal recognized by its text`)
#[test]
fn req_cli_010_a_refusal_of_a_place_is_recognized_by_its_type_and_not_by_its_text() {
    // The words of Windows's ownership refusal, on a plain error: not a refusal of a place.
    let words = "the data directory C:\\x is owned by S-1-5-32-544, not by the current user (S-1-5-21-1); its owner can change who may reach it, so mimlys will not use it";
    let (typed, plain) = untrusted_io(words);
    assert_eq!(
        data_dir_error(Path::new("/d"), typed).kind(),
        "denied",
        "a typed refusal"
    );
    let error = data_dir_error(Path::new("/d"), plain);
    assert_eq!(
        error.kind(),
        "internal",
        "the same words, not typed: {error}"
    );
    // And a typed refusal with other words is still one.
    let (typed, _) = untrusted_io("words nobody has matched on");
    assert_eq!(data_dir_error(Path::new("/d"), typed).kind(), "denied");
}

/// External design §18 (handoff 018a-4): a command whose `--json` document is a report of its own
/// carries the error object beside it, `error: {kind, message, detail}`, whatever its kind; no
/// field of the report changes; a report that has an error object of its own keeps it.
#[test]
fn req_cli_010_a_report_of_its_own_carries_the_error_object_beside_it() {
    for (fault, kind, detail) in [
        (Fault::Internal, "internal", serde_json::json!({})),
        (
            Fault::Unavailable(Component::ModelBackend),
            "unavailable",
            serde_json::json!({ "component": "model_backend" }),
        ),
        (
            Fault::InvalidRequest,
            "invalid_request",
            serde_json::json!({}),
        ),
    ] {
        let report = serde_json::json!({ "deleted": [1], "left": [], "failed": null });
        let json = AppError::Partial {
            message: "two files are left".into(),
            report: report.clone(),
            fault,
        }
        .to_json();
        // The report's own fields are as they were.
        for (key, value) in report.as_object().unwrap() {
            assert_eq!(&json[key], value, "{kind}: {json}");
        }
        assert_eq!(
            json["error"],
            serde_json::json!({ "kind": kind, "message": "two files are left", "detail": detail }),
            "{json}"
        );
    }
    // `status` of a configuration that does not load builds its own, with the setting's name.
    let own = serde_json::json!({
        "error": { "kind": "invalid_request", "message": "m", "detail": { "parameter": "runtime.x" } },
        "ready": false,
    });
    let json = AppError::Partial {
        message: "m".into(),
        report: own.clone(),
        fault: Fault::InvalidRequest,
    }
    .to_json();
    assert_eq!(json, own);
}

/// Handoff 018a-4: every message of a daemon that a client cannot use names `mimlys daemon status`
/// or `mimlys daemon restart` (one place makes them: a message that names neither is given the
/// pair, one that names its own step is left as it is).
#[test]
fn req_cli_010_a_daemon_that_cannot_be_used_names_the_command_that_helps() {
    for detail in [
        "the daemon does not answer",
        "the daemon answered Stopped to a probe.",
        "what answered did not greet as a mimlys daemon does (x); nothing was sent",
    ] {
        let error = AppError::daemon_unusable(detail);
        assert_eq!(error.kind(), "unavailable");
        assert_eq!(error.component().as_deref(), Some("daemon"));
        let message = error.to_string();
        assert!(
            message.contains("`mimlys daemon status`")
                && message.contains("`mimlys daemon restart`"),
            "{message}"
        );
        assert!(
            message.starts_with(detail.trim_end_matches('.')),
            "{message}"
        );
    }
    // A message that names its own step is not given another.
    let own = "this mimlys is 0.15.0 and the daemon runs 0.14.0: run `mimlys daemon restart` to restart it";
    assert_eq!(AppError::daemon_unusable(own).to_string(), own);
}

/// The words of a peer refusal, for every platform: what a client says of a process of another
/// account at the daemon's address.
fn untrusted_peer_error() -> AppError {
    AppError::UntrustedPeer {
        detail: crate::messages::daemon_peer_refused("uid 4242"),
    }
}

/// External design §18 (handoff 018a-5): a process of another account at the daemon's address is
/// `denied`, `detail.reason: "untrusted_peer"`, no component; its words say that mimlys will not
/// talk to it, name the account, and **do not offer `mimlys daemon restart`** (nor `status`), which
/// cannot help. (`mutation: untrusted_peer offered daemon restart`)
#[test]
fn req_cli_010_a_peer_of_another_account_is_denied_untrusted_peer_and_offers_no_restart() {
    let error = untrusted_peer_error();
    assert_eq!(error.kind(), "denied");
    assert_eq!(error.component(), None);
    let json = error.to_json();
    assert_eq!(json["error"]["kind"], "denied", "{json}");
    assert_eq!(
        json["error"]["detail"],
        serde_json::json!({ "reason": "untrusted_peer" }),
        "{json}"
    );
    let message = error.to_string();
    assert!(
        message.contains("another account")
            && message.contains("uid 4242")
            && message.contains("will not talk to it")
            && message.contains("nothing was sent"),
        "{message}"
    );
    assert!(
        !message.contains("daemon restart") && !message.contains("daemon status"),
        "no command of the daemon can change who answers: {message}"
    );
}

/// Handoff 018a-5: an error that crossed the daemon's connection is rebuilt from the kind the
/// daemon gave, with its component and the keys of its detail: nothing is read from the words.
/// An answer with no kind, or a kind this release does not know, is `internal`; an `unavailable`
/// that names no component names `daemon`.
/// (`mutation: the kind read from the words on the client`)
#[test]
fn req_cli_010_an_error_that_crossed_keeps_the_kind_it_was_sent_with() {
    let words = "error (internal): words that name another kind, invalid_request, and a component";
    let said =
        |kind: Option<&str>, component: Option<&str>, keys: Option<serde_json::Value>| Said {
            kind: kind.map(str::to_owned),
            component: component.map(str::to_owned),
            keys: keys.and_then(|k| k.as_object().cloned()),
        };
    for (said, kind, component, detail) in [
        (
            said(Some("invalid_request"), None, None),
            "invalid_request",
            None,
            serde_json::json!({}),
        ),
        (
            said(
                Some("denied"),
                None,
                Some(serde_json::json!({ "reason": "untrusted_place", "path": "/p" })),
            ),
            "denied",
            None,
            serde_json::json!({ "reason": "untrusted_place", "path": "/p" }),
        ),
        (
            said(Some("unavailable"), Some("model_backend"), None),
            "unavailable",
            Some("model_backend"),
            serde_json::json!({ "component": "model_backend" }),
        ),
        (
            said(Some("unavailable"), None, None),
            "unavailable",
            Some("daemon"),
            serde_json::json!({ "component": "daemon" }),
        ),
        // No kind said, and a kind of a newer release: `internal`, as every one was.
        (
            said(None, None, None),
            "internal",
            None,
            serde_json::json!({}),
        ),
        (
            said(Some("a_kind_of_a_later_release"), Some("x"), None),
            "internal",
            None,
            serde_json::json!({}),
        ),
    ] {
        let error = AppError::reported(said.clone(), words.to_owned());
        assert_eq!(error.kind(), kind, "{said:?}");
        assert_eq!(error.component().as_deref(), component, "{said:?}");
        assert_eq!(error.to_string(), words, "{said:?}");
        let json = error.to_json();
        assert_eq!(json["error"]["kind"], kind, "{json}");
        assert_eq!(json["error"]["detail"], detail, "{json}");
    }
}

/// Handoff 018a-5: what an error says of itself (`said`) and what the other end makes of it
/// (`reported`) agree for every kind of error that a daemon's request can fail with: the kind, the
/// component and the detail survive the trip, through the JSON the frame carries.
#[test]
fn req_cli_010_the_kind_component_and_detail_of_an_error_survive_the_trip() {
    let errors = [
        AppError::Io {
            detail: "x".into(),
            fault: Fault::InvalidRequest,
        },
        AppError::Io {
            detail: "x".into(),
            fault: Fault::Internal,
        },
        AppError::Io {
            detail: "x".into(),
            fault: Fault::Unavailable(Component::Download),
        },
        AppError::daemon_unusable("x"),
        AppError::UntrustedPlace {
            detail: "x".into(),
            path: "/the/place".into(),
        },
        untrusted_peer_error(),
        AppError::StoreInUse {
            detail: "x".into(),
            pid: Some(77),
        },
        AppError::Runtime(RuntimeError::DaemonRefused {
            reason: "own_tree".into(),
            detail: "x".into(),
        }),
    ];
    for error in errors {
        let sent = serde_json::to_value(error.said()).unwrap();
        let said: Said = serde_json::from_value(sent).unwrap();
        let back = AppError::reported(said, error.to_string());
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

/// Handoff 018a-5: a daemon's refusal of its own tree, or of a client with no process id, is
/// `denied` with the reason `daemon.refused` records, and its words carry no `mimlys daemon
/// restart` or `status`; every other refusal is a daemon this client cannot use. Decided by the
/// refusal's kind, never by its words.
#[test]
fn req_sec_016_a_refusal_made_on_purpose_is_denied_with_its_reason_and_the_others_are_unavailable()
{
    use crate::daemon::wire::{Refusal, RefusalKind};
    let refusal = |kind: RefusalKind, message: &str| Refusal {
        kind,
        message: message.to_owned(),
        reference: None,
    };
    for (kind, reason) in [
        (RefusalKind::OwnTree, "own_tree"),
        (RefusalKind::NoPeerPid, "no_peer_pid"),
    ] {
        // The words say that a restart helps; the kind decides.
        let error = refusal(kind, "refused: run `mimlys daemon restart`").error();
        assert_eq!(error.kind(), "denied", "{error}");
        assert_eq!(error.component(), None);
        assert_eq!(
            error.to_json()["error"]["detail"],
            serde_json::json!({ "reason": reason })
        );
    }
    for kind in [
        RefusalKind::Version,
        RefusalKind::Configuration,
        RefusalKind::Secret,
        RefusalKind::Stopping,
        RefusalKind::Unknown("a_word_of_a_later_release".into()),
    ] {
        // The words say that it is denied; the kind decides.
        let error = refusal(kind, "denied: own_tree").error();
        assert_eq!(error.kind(), "unavailable", "{error}");
        assert_eq!(error.component().as_deref(), Some("daemon"));
    }
    // The words of the daemon's own refusals name no command of the daemon.
    for words in [
        crate::messages::daemon_own_tree_refused(4242),
        crate::messages::daemon_no_peer_pid_refused(),
    ] {
        assert!(
            !words.contains("daemon restart") && !words.contains("daemon status"),
            "{words}"
        );
    }
}

/// External design §22 (019e-2): `MIMLYS_WORKER_BIN` is a test seam. A debug build takes the file
/// it names (when it names one), and a release build never does: it runs the worker beside its own
/// executable (`cargo test --release` runs this test with the other expectation). The source's
/// gate is held by `tests/contract_page.rs`.
#[test]
fn req_main_002_the_worker_bin_variable_is_a_debug_build_seam() {
    let named = Some(std::ffi::OsString::from("/somewhere/else/mimlys-worker"));
    assert_eq!(worker_binary_seam(None), None);
    assert_eq!(worker_binary_seam(Some(std::ffi::OsString::new())), None);
    if cfg!(debug_assertions) {
        assert_eq!(
            worker_binary_seam(named),
            Some(PathBuf::from("/somewhere/else/mimlys-worker"))
        );
    } else {
        assert_eq!(
            worker_binary_seam(named),
            None,
            "a release build ignores {WORKER_BIN_ENV}"
        );
    }
}
