use super::*;
use crate::registry::{DAEMON_ENTRY_VERSION, Handle};

fn holder(pid: u32) -> Holder {
    Holder {
        pid,
        since: "2026-12-05T00:00:00Z".into(),
    }
}

fn record(run_dir: &Path, data_dir: &Path, pid: u32) -> Handle {
    Registry::new(
        run_dir.to_path_buf(),
        Bounds::default(),
        Arc::new(SystemClock),
    )
    .register_daemon(DaemonEntry {
        v: DAEMON_ENTRY_VERSION,
        pid,
        data_dir: data_dir.to_string_lossy().into_owned(),
        socket: String::new(),
        version: "0".into(),
        since: mimlys_core::clock::Clock::now(&SystemClock),
    })
    .expect("the record is made")
}

/// External design §19.5: **a holder is a daemon when its process matches a daemon's record of
/// the same data directory**, and no record, a record of another process and a record of another
/// directory make it none. The record is a daemon's only while its holder lives: dropped, it
/// matches nothing, whatever process id the next holder has. (`mutation: any record of the
/// directory matched`; `mutation: any record of the process matched`)
#[test]
fn ed_19_5_a_holder_is_a_daemon_only_by_a_live_record_of_its_process_and_directory() {
    let dir = tempfile::tempdir().unwrap();
    let (run, data, other) = (
        dir.path().join("run"),
        dir.path().join("data"),
        dir.path().join("other"),
    );
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    assert!(!is_daemon(&run, &data, &holder(7)), "no registry yet");
    let live = record(&run, &data, 7);
    assert!(is_daemon(&run, &data, &holder(7)));
    // The same directory, spelled otherwise.
    assert!(is_daemon(&run, &data.join("..").join("data"), &holder(7)));
    assert!(!is_daemon(&run, &data, &holder(8)), "another process");
    assert!(!is_daemon(&run, &other, &holder(7)), "another directory");
    drop(live);
    assert!(!is_daemon(&run, &data, &holder(7)), "its record is gone");
}

/// External design §19.5: a record that a killed daemon left, whose lock nobody holds, matches
/// nothing, though its text names the holder's process.
#[test]
fn ed_19_5_a_record_that_nobody_holds_matches_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (run, data) = (dir.path().join("run"), dir.path().join("data"));
    std::fs::create_dir_all(&data).unwrap();
    let live = record(&run, &data, 7);
    // The text of the record, kept, and its lock released: what a killed daemon leaves.
    let kept: Vec<_> = std::fs::read_dir(&run)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "daemon" || x == "lock"))
        .map(|p| {
            let text = std::fs::read(&p).unwrap_or_default();
            (p, text)
        })
        .collect();
    drop(live);
    for (path, text) in &kept {
        std::fs::write(path, text).unwrap();
    }
    assert!(
        std::fs::read_dir(&run)
            .unwrap()
            .flatten()
            .any(|e| e.path().extension().is_some_and(|x| x == "daemon")),
        "the record is there"
    );
    assert!(!is_daemon(&run, &data, &holder(7)));
}

/// External design §19.5: what the lock's test says, and whose the holder is. A lock that is held
/// with no record to read (a reader's test of it, for an instant, or a holder that has not
/// written yet) is no daemon's, and one that cannot be tested is claimed by nobody.
#[test]
fn ed_19_5_who_holds_the_store_is_told_from_the_lock_and_the_record() {
    let yes = |_: &Holder| true;
    let no = |_: &Holder| false;
    assert_eq!(judge(LockState::Free, yes), Held::Free);
    assert_eq!(
        judge(LockState::Held(Some(holder(7))), yes),
        Held::Daemon(7)
    );
    assert_eq!(
        judge(LockState::Held(Some(holder(7))), no),
        Held::Other(Some(7))
    );
    assert_eq!(judge(LockState::Held(None), yes), Held::Other(None));
    assert_eq!(judge(LockState::Unknown, yes), Held::Unknown);
}

/// External design §19.5: **a store held with no daemon behind it is taken as another's only
/// once it has stayed so**, so that a reader's test of the lock, and a daemon between taking the
/// lock and recording itself, are not; anything else is taken at once, and a break starts the
/// time again. (`mutation: another's taken at once`; `mutation: the time not started again`)
#[test]
fn ed_19_5_a_store_is_another_s_only_once_it_has_stayed_so() {
    let start = Instant::now();
    let at = |ms: u64| start + Duration::from_millis(ms);
    let whole = u64::try_from(CONFIRM.as_millis()).unwrap();
    let other = Held::Other(Some(7));
    let mut confirm = Confirm::default();
    assert_eq!(confirm.look(other, at(0)), None);
    assert_eq!(confirm.look(other, at(whole - 1)), None);
    assert_eq!(confirm.look(other, at(whole)), Some(other));
    for seen in [Held::Free, Held::Daemon(7), Held::Unknown] {
        let mut confirm = Confirm::default();
        assert_eq!(confirm.look(other, at(0)), None);
        assert_eq!(confirm.look(seen, at(1)), Some(seen));
        assert_eq!(confirm.look(other, at(whole)), None, "after {seen:?}");
        assert_eq!(confirm.look(other, at(2 * whole)), Some(other));
    }
}
