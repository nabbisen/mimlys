use super::*;
use crate::app::HolderView;
use std::path::PathBuf;

fn free() -> StoreView {
    StoreView {
        state: StoreState::Free,
        holder: None,
    }
}

fn held() -> StoreView {
    StoreView {
        state: StoreState::InUse,
        holder: Some(HolderView {
            pid: 4242,
            since: "2026-11-30T10:00:00Z".to_owned(),
        }),
    }
}

fn engine<'a>(
    reachable: bool,
    model_listed: Option<bool>,
    listed: &'a [String],
) -> DefaultBackend<'a> {
    DefaultBackend::Probed {
        url: Some("http://127.0.0.1:8080/v1"),
        model: Some("small"),
        reachable,
        model_listed,
        listed,
    }
}

fn decide_with(default: DefaultBackend<'_>, store: &StoreView, served: bool) -> Headline {
    decide_differing(default, store, served, None)
}

fn decide_differing(
    default: DefaultBackend<'_>,
    store: &StoreView,
    served: bool,
    daemon_differs: Option<&DaemonDiffers>,
) -> Headline {
    let place = ConfigPlace::NoFile(Some(PathBuf::from("/home/u/.config/mimlys/config.toml")));
    decide(&Inputs {
        place: &place,
        default,
        store,
        daemon_differs,
        served,
    })
}

fn differs(difference: Difference) -> DaemonDiffers {
    DaemonDiffers {
        pid: Some(777),
        difference,
    }
}

/// REQ-CLI-010: a backend that answers with its model, and a free store, is ready, and says what
/// to run.
#[test]
fn req_cli_010_a_backend_that_answers_with_a_free_store_is_ready() {
    let listed = ["small".to_owned()];
    let headline = decide_with(engine(true, Some(true), &listed), &free(), false);
    assert!(headline.ready());
    assert_eq!(headline.reason, None);
    assert_eq!(headline.ready_line(), "ready: yes");
    assert!(headline.next_line().contains("mimlys run"), "{headline:?}");
    let fields = headline.fields();
    assert_eq!(fields["ready"], true);
    assert!(fields.get("reason").is_none(), "{fields}");
    assert!(fields["next"].as_str().unwrap().contains("mimlys run"));
    // A fake backend with its script has no address, and nothing to list: it is ready too.
    let scripted = DefaultBackend::Probed {
        url: None,
        model: None,
        reachable: true,
        model_listed: None,
        listed: &[],
    };
    assert!(decide_with(scripted, &free(), false).ready());
}

/// REQ-CLI-010 (external design §19.2): the reasons, each with its words and its next step.
#[test]
fn req_cli_010_each_reason_says_why_and_the_next_step() {
    let none: [String; 0] = [];
    // no_backend, with no configuration file: the step is `mimlys init` (external design §19.6,
    // "What names them"), and only that: nothing to edit exists yet.
    for default in [DefaultBackend::NoScript, DefaultBackend::Absent] {
        let h = decide_with(default, &free(), false);
        assert_eq!(h.reason, Some(Reason::NoBackend));
        assert!(h.ready_line().starts_with("ready: no ("), "{h:?}");
        assert_eq!(
            h.next_line(),
            "next: run `mimlys init`: it writes a configuration for your model"
        );
        assert_eq!(h.fields()["reason"], "no_backend");
    }
    // no_backend, with a file: `init` never edits one, so the step names the file's path and the
    // book's page; `mimlys init` is not offered.
    let place = ConfigPlace::File(PathBuf::from("/home/u/.config/mimlys/config.toml"));
    for default in [DefaultBackend::NoScript, DefaultBackend::Absent] {
        let h = decide(&Inputs {
            place: &place,
            default,
            store: &free(),
            daemon_differs: None,
            served: false,
        });
        assert_eq!(h.reason, Some(Reason::NoBackend));
        assert!(
            h.next.contains("/home/u/.config/mimlys/config.toml")
                && h.next.contains("A local model")
                && h.next.contains("configure a model")
                && !h.next.contains("mimlys init"),
            "{h:?}"
        );
    }
    // The system names no configuration directory: `init` needs the place said.
    let place = ConfigPlace::NoFile(None);
    let h = decide(&Inputs {
        place: &place,
        default: DefaultBackend::NoScript,
        store: &free(),
        daemon_differs: None,
        served: false,
    });
    assert!(h.next.contains("mimlys init --config FILE"), "{h:?}");
    // A default backend that cannot be used as configured: the step is to fix it, not to add one.
    let h = decide_with(
        DefaultBackend::Unusable("cannot read the script"),
        &free(),
        false,
    );
    assert_eq!(h.reason, Some(Reason::NoBackend));
    assert!(
        h.why.as_deref().unwrap().contains("cannot read the script")
            && h.next.contains("fix `[backends.default]`")
            && h.next.contains("/home/u/.config/mimlys/config.toml"),
        "{h:?}"
    );
    // backend_unavailable: the URL it tried.
    let h = decide_with(engine(false, None, &none), &free(), false);
    assert_eq!(h.reason, Some(Reason::BackendUnavailable));
    assert_eq!(
        h.ready_line(),
        "ready: no (the engine at http://127.0.0.1:8080/v1 does not answer)"
    );
    assert_eq!(
        h.next_line(),
        "next: start the engine, or correct `url` in [backends.default] (`mimlys check` shows the file)"
    );
    // model_not_listed: the models it lists.
    let listed = ["alpha".to_owned(), "beta:7b".to_owned()];
    let h = decide_with(engine(true, Some(false), &listed), &free(), false);
    assert_eq!(h.reason, Some(Reason::ModelNotListed));
    assert!(h.ready_line().contains("`small`"), "{h:?}");
    assert!(h.next.contains("alpha, beta:7b"), "{h:?}");
    let h = decide_with(engine(true, Some(false), &none), &free(), false);
    assert!(h.next.contains("lists no model"), "{h:?}");
    // store_in_use: the pid of the holder.
    let h = decide_with(engine(true, Some(true), &listed), &held(), false);
    assert_eq!(h.reason, Some(Reason::StoreInUse));
    assert!(
        h.ready_line().contains("4242") && h.next.contains("4242"),
        "{h:?}"
    );
    // configuration_invalid: the file, and the step.
    let h = invalid_configuration(Some(std::path::Path::new("/x/mimlys.toml")));
    assert_eq!(h.reason, Some(Reason::ConfigurationInvalid));
    assert_eq!(
        h.ready_line(),
        "ready: no (the configuration at /x/mimlys.toml does not load)"
    );
    assert!(h.next.contains("mimlys check"), "{h:?}");
    // One sentence, true in the text and in `--json`, where nothing is below it (handoff 018a-4).
    assert!(!h.next.contains("below"), "{h:?}");
    assert_eq!(
        h.next,
        "correct /x/mimlys.toml as the error says (`mimlys check` shows it again)"
    );
}

/// REQ-CLI-010 (external design §19.2, handoff 018a-4): a daemon that serves this data directory
/// and would refuse this client's requests that change state is the sixth reason, each way it
/// differs said in words, with `mimlys daemon restart` as the step, and no value of a secret.
#[test]
fn req_cli_010_a_daemon_that_would_refuse_this_client_is_a_reason_with_its_step() {
    let listed = ["small".to_owned()];
    for (difference, says) in [
        (
            Difference::Version {
                daemon: "0.14.0".into(),
                this: "0.15.0".into(),
            },
            "runs mimlys 0.14.0, and this is 0.15.0",
        ),
        (
            Difference::Configuration,
            "runs another configuration than this file",
        ),
        (
            Difference::Secret {
                reference: Some("backends.default.api_key".into()),
            },
            "another value of `backends.default.api_key`",
        ),
    ] {
        let found = differs(difference);
        let h = decide_differing(
            engine(true, Some(true), &listed),
            &free(),
            true,
            Some(&found),
        );
        assert_eq!(h.reason, Some(Reason::DaemonDiffers), "{says}");
        assert!(
            h.ready_line().contains("pid 777") && h.ready_line().contains(says),
            "{h:?}"
        );
        assert!(h.next.contains("`mimlys daemon restart`"), "{h:?}");
        assert_eq!(h.fields()["reason"], "daemon_differs");
        assert_eq!(h.fields()["ready"], false);
    }
}

/// REQ-CLI-010 (external design §19.2, handoff 018a-4): `daemon_differs` comes after
/// `model_not_listed` and before `store_in_use`, which the differing daemon holds.
/// (`mutation: daemon_differs decided after store_in_use`)
#[test]
fn req_cli_010_daemon_differs_is_decided_after_the_model_and_before_the_store() {
    let listed = ["other".to_owned()];
    let found = differs(Difference::Configuration);
    // The daemon of another version holds the store (the client is not served by it): the store
    // is held, and the daemon is the reason.
    let h = decide_differing(
        engine(true, Some(true), &listed),
        &held(),
        false,
        Some(&found),
    );
    assert_eq!(h.reason, Some(Reason::DaemonDiffers), "{h:?}");
    // A model the engine does not list comes first.
    let h = decide_differing(
        engine(true, Some(false), &listed),
        &held(),
        false,
        Some(&found),
    );
    assert_eq!(h.reason, Some(Reason::ModelNotListed), "{h:?}");
    // And an engine that does not answer, and no model at all.
    let h = decide_differing(engine(false, None, &listed), &held(), false, Some(&found));
    assert_eq!(h.reason, Some(Reason::BackendUnavailable), "{h:?}");
    let h = decide_differing(DefaultBackend::NoScript, &held(), false, Some(&found));
    assert_eq!(h.reason, Some(Reason::NoBackend), "{h:?}");
    // No daemon that differs: the store is the reason again.
    let h = decide_differing(engine(true, Some(true), &listed), &held(), false, None);
    assert_eq!(h.reason, Some(Reason::StoreInUse), "{h:?}");
}

/// REQ-CLI-010 (external design §19.2): the reasons are decided in the order the design gives:
/// `no_backend` before `backend_unavailable` before `model_not_listed` before `store_in_use`.
/// Several can hold at once, and the first is the answer.
#[test]
fn req_cli_010_the_reasons_are_decided_in_the_designs_order() {
    let listed = ["other".to_owned()];
    // No script and a held store: no_backend.
    assert_eq!(
        decide_with(DefaultBackend::NoScript, &held(), false).reason,
        Some(Reason::NoBackend)
    );
    // An engine that does not answer (its listing says nothing of the model) and a held store.
    assert_eq!(
        decide_with(engine(false, Some(false), &listed), &held(), false).reason,
        Some(Reason::BackendUnavailable)
    );
    // A model that is not listed and a held store.
    assert_eq!(
        decide_with(engine(true, Some(false), &listed), &held(), false).reason,
        Some(Reason::ModelNotListed)
    );
    // Only the store.
    assert_eq!(
        decide_with(engine(true, Some(true), &listed), &held(), false).reason,
        Some(Reason::StoreInUse)
    );
}

/// REQ-CLI-010 (external design §19.2): in served mode the daemon holds the store, which is how it
/// is meant to be held, and is not a reason; the daemon's other reasons stay.
#[test]
fn req_cli_010_a_store_held_by_the_daemon_that_serves_is_not_a_reason() {
    let listed = ["small".to_owned()];
    assert!(decide_with(engine(true, Some(true), &listed), &held(), true).ready());
    assert_eq!(
        decide_with(engine(false, None, &listed), &held(), true).reason,
        Some(Reason::BackendUnavailable)
    );
}

/// The words are a closed set that a script can match on.
#[test]
fn req_cli_010_the_reasons_are_a_closed_set_of_words() {
    let words: Vec<&str> = [
        Reason::ConfigurationInvalid,
        Reason::NoBackend,
        Reason::BackendUnavailable,
        Reason::ModelNotListed,
        Reason::DaemonDiffers,
        Reason::StoreInUse,
    ]
    .iter()
    .map(|r| r.word())
    .collect();
    assert_eq!(
        words,
        [
            "configuration_invalid",
            "no_backend",
            "backend_unavailable",
            "model_not_listed",
            "daemon_differs",
            "store_in_use"
        ]
    );
}
