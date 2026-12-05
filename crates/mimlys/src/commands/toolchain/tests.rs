use super::revoke_report;

/// REQ-CONF-008 (handoff 011o-4, item 3): `toolchain revoke` of a path that
/// held no entry of the container says so, and the JSON says `applied: false`
/// with the reason `no_entry`; of a path that held one, it says the permission
/// was removed. (Whether the path was written is the Windows job's test of
/// `acl::revoke`.)
#[test]
fn req_conf_008_revoke_of_a_path_without_an_entry_says_it_held_none() {
    let (line, value) = revoke_report("C:\\tools", false);
    assert!(line.contains("held no permission"), "{line}");
    assert!(line.contains("C:\\tools"), "{line}");
    assert!(!line.contains("removed"), "{line}");
    assert_eq!(
        value,
        serde_json::json!({"applied": false, "reason": "no_entry", "path": "C:\\tools"})
    );
    let (line, value) = revoke_report("C:\\tools", true);
    assert_eq!(line, "permission removed from C:\\tools");
    assert_eq!(
        value,
        serde_json::json!({"applied": true, "path": "C:\\tools"})
    );
}

/// REQ-CONF-008 (014d-5), external design §19.5: `toolchain revoke --all --json` keeps its
/// documented shape, and says, only when a daemon ran it and stopped to do so, what that stop
/// came to (`daemon`). A report of an embedded run has no such key. **A store still held after the
/// stop fails the command** as `daemon stop` fails (`unavailable`, the daemon), beside permissions
/// that could not be removed, both said; those alone are `internal`. (`mutation: a held store
/// reported as success`; `mutation: one of the two failures not said`)
#[test]
fn req_conf_008_the_revoke_all_report_names_the_daemon_that_stopped_to_run_it() {
    use super::StoppedForRequest;
    use crate::app::{Component, Fault};
    let outcome = crate::toolchain::Outcome::default();
    let (plain, failure) = super::revoke_all_end(&outcome, None, None);
    assert_eq!(plain, outcome.to_json());
    assert!(plain.get("daemon").is_none(), "{plain}");
    assert!(failure.is_none());
    let daemon = serde_json::json!({"stopped": true, "pid": 7, "paused": ["t1"], "queued": ["t2"]});
    let stopped = |still_held: Option<&str>| StoppedForRequest {
        daemon: daemon.clone(),
        still_held: still_held.map(str::to_owned),
    };
    let (served, failure) = super::revoke_all_end(&outcome, Some(stopped(None)), None);
    assert_eq!(served["daemon"], daemon);
    assert!(failure.is_none());
    for key in ["removed", "failed", "profile_deleted", "record_deleted"] {
        assert!(served.get(key).is_some(), "{key} in {served}");
    }
    let unavailable = Fault::Unavailable(Component::Daemon);
    let (_, failure) = super::revoke_all_end(&outcome, Some(stopped(Some("held"))), None);
    assert_eq!(failure, Some(("held".to_owned(), unavailable)));
    let (_, failure) =
        super::revoke_all_end(&outcome, Some(stopped(Some("held"))), Some("left".into()));
    assert_eq!(failure, Some(("held; left".to_owned(), unavailable)));
    let (_, failure) = super::revoke_all_end(&outcome, Some(stopped(None)), Some("left".into()));
    assert_eq!(failure, Some(("left".to_owned(), Fault::Internal)));
}

/// REQ-CLI-010 (RFC 018): a path the person gave that is not there, or is not a directory, is
/// theirs to fix: `invalid_request`. The commands that check it run where the container exists
/// (Windows), but the check itself is plain.
#[test]
fn req_cli_010_a_path_that_is_not_a_directory_is_invalid_request() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file");
    std::fs::write(&file, "x").unwrap();
    let missing = dir.path().join("missing");
    for error in [
        super::existing_dir(&missing.to_string_lossy()).unwrap_err(),
        super::existing_dir(&file.to_string_lossy()).unwrap_err(),
        super::existing_path(&missing.to_string_lossy()).unwrap_err(),
    ] {
        assert_eq!(error.kind(), "invalid_request", "{error}");
    }
}
