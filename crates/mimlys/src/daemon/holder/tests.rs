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
    assert_eq!(
        is_daemon(&run, &data, &holder(7)),
        Some(false),
        "no registry yet"
    );
    let live = record(&run, &data, 7);
    assert_eq!(is_daemon(&run, &data, &holder(7)), Some(true));
    // The same directory, spelled otherwise.
    assert_eq!(
        is_daemon(&run, &data.join("..").join("data"), &holder(7)),
        Some(true)
    );
    assert_eq!(
        is_daemon(&run, &data, &holder(8)),
        Some(false),
        "another process"
    );
    assert_eq!(
        is_daemon(&run, &other, &holder(7)),
        Some(false),
        "another directory"
    );
    drop(live);
    assert_eq!(
        is_daemon(&run, &data, &holder(7)),
        Some(false),
        "its record is gone"
    );
}

/// External design §19.5 (018f-4): **a registry that cannot be read says nothing**, where one
/// that was read and names no daemon says "no". Here the registry's directory is a file, which
/// cannot be listed. (`mutation: a registry that cannot be read named no daemon`)
#[test]
fn ed_19_5_a_registry_that_cannot_be_read_names_no_daemon_and_no_other_either() {
    let dir = tempfile::tempdir().unwrap();
    let (run, data) = (dir.path().join("run"), dir.path().join("data"));
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(&run, b"not a directory").unwrap();
    assert_eq!(is_daemon(&run, &data, &holder(7)), None);
}

/// The record or the lock file (`extension`) of the one daemon in `run`, made unreadable for as
/// long as what is returned lives.
#[cfg(unix)]
fn unreadable(run: &Path, extension: &str) -> Box<dyn std::any::Any> {
    use std::os::unix::fs::PermissionsExt;
    struct Restored(std::path::PathBuf);
    impl Drop for Restored {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o600));
        }
    }
    let path = only(run, extension);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    Box::new(Restored(path))
}

#[cfg(windows)]
fn unreadable(run: &Path, extension: &str) -> Box<dyn std::any::Any> {
    use std::os::windows::fs::OpenOptionsExt;
    // Opened with no sharing: every other open fails until this one is closed.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(only(run, extension))
        .unwrap();
    Box::new(file)
}

fn only(run: &Path, extension: &str) -> std::path::PathBuf {
    std::fs::read_dir(run)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == extension))
        .expect("the daemon's file")
}

/// External design §19.5 (018f-4): **a record that cannot be read says nothing** of a holder that
/// no other record names, neither the record's own text nor its holder's probe; it takes nothing
/// from a record that does name the holder, and a daemon that records itself meanwhile does not
/// remove it. (`mutation: a record that cannot be read skipped`; `mutation: a record that cannot
/// be read removed`)
#[test]
fn ed_19_5_a_record_that_cannot_be_read_leaves_the_holder_untold() {
    #[cfg(unix)]
    if rustix::process::geteuid().is_root() {
        return; // The mode does not keep root out.
    }
    let dir = tempfile::tempdir().unwrap();
    let (run, data) = (dir.path().join("run"), dir.path().join("data"));
    std::fs::create_dir_all(&data).unwrap();
    // Windows keeps a lock file that is held from being opened with no sharing: the record's own
    // text is what is made unreadable there.
    let extensions: &[&str] = if cfg!(windows) {
        &["daemon"]
    } else {
        &["daemon", "lock"]
    };
    let live = record(&run, &data, 7);
    for extension in extensions {
        let held = unreadable(&run, extension);
        assert_eq!(is_daemon(&run, &data, &holder(7)), None, "{extension}");
        assert_eq!(is_daemon(&run, &data, &holder(8)), None, "{extension}");
        // A second record, which can be read and names the holder.
        let other = record(&run, &data, 9);
        assert_eq!(
            is_daemon(&run, &data, &holder(9)),
            Some(true),
            "{extension}"
        );
        drop(other);
        drop(held);
        assert_eq!(
            is_daemon(&run, &data, &holder(7)),
            Some(true),
            "{extension}"
        );
    }
    drop(live);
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
    assert_eq!(is_daemon(&run, &data, &holder(7)), Some(false));
}

/// External design §19.5 (018f-4, "A holder that cannot be told is not taken for something
/// else"): what the lock's test says, and whose the holder is. **Only a holder that was read, and
/// that a registry that was read names no daemon of, is another's;** a lock that cannot be tested,
/// a lock that is held with no record to read (a holder that has not written yet, or whose record
/// is not whole), and a registry that cannot be read, are each told as what could not be told.
/// (`mutation: Unknown acted on as Other again`; `mutation: a registry that cannot be read named
/// no daemon`)
#[test]
fn ed_19_5_who_holds_the_store_is_told_from_the_lock_and_the_record() {
    let yes = |_: &Holder| Some(true);
    let no = |_: &Holder| Some(false);
    let cannot = |_: &Holder| None;
    let never = |_: &Holder| -> Option<bool> { panic!("no holder was read: no registry is asked") };
    assert_eq!(judge(LockState::Free, never), Held::Free);
    assert_eq!(
        judge(LockState::Held(Some(holder(7))), yes),
        Held::Daemon(7)
    );
    assert_eq!(judge(LockState::Held(Some(holder(7))), no), Held::Other(7));
    assert_eq!(
        judge(LockState::Held(Some(holder(7))), cannot),
        Held::Unknown(Untold::Registry)
    );
    assert_eq!(
        judge(LockState::Held(None), never),
        Held::Unknown(Untold::Record)
    );
    assert_eq!(
        judge(LockState::Unknown, never),
        Held::Unknown(Untold::Lock)
    );
}

/// External design §19.5: **a store held with no daemon behind it, or by what cannot be told, is
/// acted on only once it has stayed so**, so that a reader's test of the lock, a daemon between
/// taking the lock and recording itself, and a look that fails once, are not; anything else is
/// taken at once, and a break starts the time again. (`mutation: another's taken at once`;
/// `mutation: the time not started again`)
#[test]
fn ed_19_5_a_store_is_another_s_only_once_it_has_stayed_so() {
    let start = Instant::now();
    let at = |ms: u64| start + Duration::from_millis(ms);
    let whole = u64::try_from(CONFIRM.as_millis()).unwrap();
    let other = Held::Other(7);
    let mut confirm = Confirm::default();
    assert_eq!(confirm.look(other, at(0)), None);
    assert_eq!(confirm.look(other, at(whole - 1)), None);
    assert_eq!(confirm.look(other, at(whole)), Some(other));
    // What cannot be told is waited out as what is read to be no daemon's is.
    let untold = Held::Unknown(Untold::Registry);
    let mut confirm = Confirm::default();
    assert_eq!(confirm.look(untold, at(0)), None);
    assert_eq!(confirm.look(untold, at(whole - 1)), None);
    assert_eq!(confirm.look(untold, at(whole)), Some(untold));
    // A look that could not tell counts for nothing towards "read, and no daemon" (018f-4): one
    // such reading after many that could not tell is not yet confirmed.
    let mut confirm = Confirm::default();
    assert_eq!(confirm.look(untold, at(0)), None);
    assert_eq!(confirm.look(other, at(whole)), None, "read once");
    assert_eq!(confirm.look(other, at(2 * whole - 1)), None);
    assert_eq!(confirm.look(other, at(2 * whole)), Some(other));
    // Looks that alternate still come to an answer, which is that it cannot be told.
    let mut confirm = Confirm::default();
    assert_eq!(confirm.look(other, at(0)), None);
    assert_eq!(confirm.look(untold, at(whole / 2)), None);
    assert_eq!(confirm.look(other, at(whole)), None);
    assert_eq!(confirm.look(untold, at(whole + 1)), Some(untold));
    for seen in [Held::Free, Held::Daemon(7)] {
        for first in [other, untold] {
            let mut confirm = Confirm::default();
            assert_eq!(confirm.look(first, at(0)), None);
            assert_eq!(confirm.look(seen, at(1)), Some(seen));
            assert_eq!(confirm.look(first, at(whole)), None, "after {seen:?}");
            assert_eq!(confirm.look(first, at(2 * whole)), Some(first));
        }
    }
}
