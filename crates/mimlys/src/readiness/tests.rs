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
    let place = ConfigPlace::NoFile(Some(PathBuf::from("/home/u/.config/mimlys/config.toml")));
    decide(&Inputs {
        place: &place,
        default,
        store,
        served,
    })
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
    // no_backend: names the configuration's path and the book's page.
    for default in [DefaultBackend::NoScript, DefaultBackend::Absent] {
        let h = decide_with(default, &free(), false);
        assert_eq!(h.reason, Some(Reason::NoBackend));
        assert!(h.ready_line().starts_with("ready: no ("), "{h:?}");
        assert!(
            h.next.contains("/home/u/.config/mimlys/config.toml")
                && h.next.contains("A local model")
                && h.next.contains("configure a model"),
            "{h:?}"
        );
        assert_eq!(h.fields()["reason"], "no_backend");
    }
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
            "store_in_use"
        ]
    );
}
