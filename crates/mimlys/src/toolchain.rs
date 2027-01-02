//! The directory permissions host tools need on Windows (RFC 011 §3, §7;
//! REQ-CONF-008), kept reversible: the worker runs in an AppContainer whose
//! SID must be granted read access to the toolchain paths and full access
//! to the workspaces and the temporary directory. mimlys applies the
//! entries for its own directories at startup and the user applies the
//! declared toolchain paths with `mimlys toolchain grant`; every entry is
//! recorded under the data directory (`toolchain-acls.json`) so that
//! `revoke` and an uninstall leave the directories as they were. Whether an
//! entry is in force is read back from the directory, never from the record.
//! The record is written by a replace (a temporary file, renamed over it),
//! never in place; a record that is corrupt or cannot be read stops the start
//! with the file and the remedy named, and is never rewritten.
//! On Linux and macOS nothing is applied: the kernel takes the paths from
//! the specification.

use crate::app::{AppError, Fault};
use std::path::{Path, PathBuf};

/// A directory's name as the record keeps it and the commands show it:
/// canonical where the directory exists (one spelling for the short and
/// the long forms of the same directory on Windows), without the verbatim
/// prefix. A path that cannot be canonicalized is kept as given.
pub fn normalized(path: &Path) -> String {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    strip_verbatim(&canonical.to_string_lossy())
}

/// Whether two names denote one directory: compared normalized, and without
/// regard to case on Windows, where the filesystem has none.
pub fn same_path(a: &str, b: &str) -> bool {
    let (a, b) = (normalized(Path::new(a)), normalized(Path::new(b)));
    if cfg!(windows) {
        a.eq_ignore_ascii_case(&b)
    } else {
        a == b
    }
}

/// What an entry grants (the exec crate's vocabulary, serialized the same).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    /// Read and execute.
    Read,
    /// Full access.
    Write,
}

/// Who asked for an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// mimlys's own directories, applied at startup.
    Runtime,
    /// A declared toolchain path, applied by `toolchain grant`.
    User,
}

/// One recorded entry.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    /// The directory.
    pub path: String,
    /// What was granted.
    pub access: Access,
    /// Who asked.
    pub source: Source,
    /// When (RFC 3339).
    pub applied_at: String,
}

/// The record file.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Record {
    /// The AppContainer profile name.
    pub profile: String,
    /// The container SID as text.
    pub sid: String,
    /// The entries applied.
    #[serde(default)]
    pub entries: Vec<Entry>,
    /// The one-time migration of 0.11 (handoff 011o) has finished: the
    /// container holds no entry on the workspaces, and each task's `tree` and
    /// `tmp` carry their own. A record of an earlier release reads as `false`.
    #[serde(default)]
    pub task_entries_migrated: bool,
}

#[cfg_attr(not(windows), allow(dead_code))]
const RECORD_FILE: &str = "toolchain-acls.json";

#[cfg_attr(not(windows), allow(dead_code))]
impl Record {
    /// The record on disk. A file that does not exist is a new installation
    /// (an empty record); a file that cannot be read or does not parse is an
    /// error and is left exactly as it is: it holds what `revoke` needs, and a
    /// record written over it would forget it (A-23).
    pub fn load(data_dir: &Path) -> Result<Self, RecordError> {
        let path = data_dir.join(RECORD_FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => {
                return Err(RecordError::Unreadable {
                    path,
                    reason: e.to_string(),
                });
            }
        };
        serde_json::from_str(&text).map_err(|e| RecordError::Corrupt {
            path,
            reason: e.to_string(),
        })
    }

    /// Writes the record by a replace: a temporary file beside it, flushed to
    /// disk, renamed over it, so that a crash leaves the old record or the new
    /// one, never half of either.
    pub fn save(&self, data_dir: &Path) -> Result<(), AppError> {
        let text = serde_json::to_string_pretty(self).expect("serializes");
        write_replacing(&data_dir.join(RECORD_FILE), text.as_bytes()).map_err(|e| AppError::Io {
            detail: format!("cannot write {}: {}", RECORD_FILE, e.kind()),
            fault: Fault::Internal,
        })
    }
}

/// Why the record cannot be used. Both stop the start (external design
/// §13.5); the text names the file and the remedy.
#[derive(Debug, PartialEq, Eq)]
pub enum RecordError {
    /// The file exists and cannot be read.
    Unreadable {
        /// The file.
        path: PathBuf,
        /// The system's reason.
        reason: String,
    },
    /// The file was read and is not a permission record.
    Corrupt {
        /// The file.
        path: PathBuf,
        /// What the parser found.
        reason: String,
    },
}

impl std::fmt::Display for RecordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RecordError::Unreadable { path, reason } => write!(
                f,
                "the permission record {} cannot be read ({reason}); mimlys stops here and does not change it. Remedy: make it readable by the current user, or move it aside (rename it to {RECORD_FILE}.bad), then start again",
                path.display()
            ),
            RecordError::Corrupt { path, reason } => write!(
                f,
                "the permission record {} is corrupt ({reason}); mimlys stops here and does not change it. Remedy: move it aside (rename it to {RECORD_FILE}.bad) and start again; the permissions already on your directories stay as they are, the next start records mimlys's own directories again, and `mimlys toolchain list` shows which declared paths need `mimlys toolchain grant`",
                path.display()
            ),
        }
    }
}

impl std::error::Error for RecordError {}

/// The record for a start or a read command: the file, or the error that
/// stops it (nothing is written).
#[cfg_attr(not(windows), allow(dead_code))]
fn load_record(data_dir: &Path) -> Result<Record, AppError> {
    Record::load(data_dir).map_err(|e| AppError::Io {
        detail: e.to_string(),
        fault: Fault::Internal,
    })
}

/// Writes `bytes` to `target` by a replace: to a temporary file in the same
/// directory (named for the process, so two runtimes do not share one), flushed
/// to disk, then renamed over `target` (an atomic replace on every platform,
/// `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING` on Windows). The temporary
/// file is removed when any step fails, and `target` is then what it was.
pub fn write_replacing(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".tmp-{}", std::process::id()));
    let temp = target.with_file_name(name);
    let written = (|| {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, target)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

/// The installation's container and its record, on Windows; absent elsewhere.
#[derive(Clone, Debug)]
pub struct Container {
    /// The profile name (`mimlys-<hash>`).
    pub profile: String,
    /// The container SID.
    pub sid: Vec<u8>,
    /// The SID as text.
    pub sid_text: String,
    /// The entries on record.
    pub record: Record,
    /// A command that only reads found the migration of handoff 011o not
    /// finished (the container is still the earlier one, or the entries are not
    /// yet per task): the next start finishes it, and `status` says so.
    pub migration_pending: bool,
}

/// The directories mimlys itself needs the container to reach.
pub struct RuntimePaths<'a> {
    /// `<data>/workspaces`: full access.
    pub workspaces: &'a Path,
    /// `<data>/tmp`: full access.
    pub tmp: &'a Path,
    /// `<data>/interpreters` and the configured modules' directories: read.
    pub read: Vec<PathBuf>,
}

/// A failed write of a directory's permissions as the command's error: a
/// refused lock is the typed `AppError::Permissions` (kind `unavailable`,
/// retrying is the remedy), any other failure keeps its text.
#[cfg(windows)]
fn acl_error(e: mimlys_exec::confine::windows::acl::AclError) -> AppError {
    use mimlys_exec::confine::windows::acl::AclError;
    match e {
        AclError::Refused(refusal) => AppError::Permissions(refusal),
        // A directory of another owner is a place mimlys refuses on purpose (handoff 018a-4).
        AclError::Untrusted(place) => AppError::untrusted(&place),
        AclError::Failed(detail) => AppError::Io {
            detail,
            fault: Fault::Internal,
        },
    }
}

/// Prepares the container on Windows: the profile exists, mimlys's own
/// directories carry their entries (recorded as `runtime`), and the record
/// is loaded. Returns `None` on other platforms.
#[cfg(windows)]
pub fn prepare(data_dir: &Path, paths: &RuntimePaths<'_>) -> Result<Option<Container>, AppError> {
    use mimlys_exec::confine::windows::{acl, ensure_profile, profile_name, sid_string};
    // First: a record that cannot be used stops the start before anything is changed.
    let mut record = load_record(data_dir)?;
    let profile = profile_name(data_dir);
    let sid = ensure_profile(&profile).map_err(|e| AppError::Io {
        detail: format!("cannot prepare the AppContainer {profile}: {e}"),
        fault: Fault::Internal,
    })?;
    // D1 (handoff 011o): an installation of 0.10 or earlier has its container
    // under the name of the configured spelling. The entries move to the
    // container of the directory's identity, once, before the record says so.
    let mut changed = move_container(&mut record, &profile, &sid, paths)?;
    record.profile = profile.clone();
    record.sid = sid_string(&sid);
    // The container's own entries (handoff 011o): the temporary directory is
    // readable and nothing more, and `<data>/workspaces` and the task
    // directories hold none (each task's `tree` and `tmp` carry their task's
    // capability instead, [`task_entries`]).
    let mut wanted: Vec<(PathBuf, Access)> = vec![(paths.tmp.to_path_buf(), Access::Read)];
    wanted.extend(paths.read.iter().map(|p| (p.clone(), Access::Read)));
    for (path, access) in wanted {
        if !path.exists() {
            continue;
        }
        // The read, the decision and the write are one step under the path's
        // lock; an entry that is not the wanted one (the `GENERIC_ALL` of 0.10
        // and earlier on the workspaces) is replaced in the same write.
        let mode = match access {
            Access::Read => acl::Access::Read,
            Access::Write => acl::Access::Write,
        };
        acl::ensure_entry(&path, &sid, mode).map_err(acl_error)?;
        let text = normalized(&path);
        if !record.entries.iter().any(|e| same_path(&e.path, &text)) {
            record.entries.push(Entry {
                path: text,
                access,
                source: Source::Runtime,
                applied_at: now_text(),
            });
            changed = true;
        }
    }
    // The one-time migration (handoff 011o): the container's entry leaves the
    // workspaces, each existing task's `tree` and `tmp` get theirs, and only
    // then is it recorded; until it is, every start repeats what is left.
    if !record.task_entries_migrated {
        migrate_to_task_entries(&sid, paths, &mut record)?;
        record.task_entries_migrated = true;
        changed = true;
    }
    if changed || !data_dir.join(RECORD_FILE).exists() {
        record.save(data_dir)?;
    }
    Ok(Some(Container {
        profile,
        sid_text: record.sid.clone(),
        sid,
        record,
        migration_pending: false,
    }))
}

/// One task's directories under `<data>/workspaces`, as found on disk.
#[cfg(windows)]
struct TaskDirs {
    /// The directory's name, the task's identifier.
    name: String,
    tree: PathBuf,
    tmp: PathBuf,
}

/// The tasks found under `workspaces`: a directory whose name is a plain
/// name and that is not a link, with the `tree` and `tmp` it holds (a missing
/// one is left out). Nothing is followed.
#[cfg(windows)]
fn task_dirs(workspaces: &Path) -> Vec<TaskDirs> {
    use mimlys_exec::confine::task_paths::is_plain_name;
    use std::os::windows::fs::MetadataExt;
    let Ok(listing) = std::fs::read_dir(workspaces) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in listing.flatten() {
        let name = entry.file_name();
        let dir = entry.path();
        // A link is not a task's directory: nothing is followed.
        let Ok(meta) = std::fs::symlink_metadata(&dir) else {
            continue;
        };
        if !is_plain_name(&name)
            || meta.file_type().is_symlink()
            || meta.file_attributes() & 0x400 != 0
            || !meta.is_dir()
        {
            continue;
        }
        let Some(name) = name.to_str().map(str::to_owned) else {
            continue;
        };
        found.push(TaskDirs {
            tree: dir.join("tree"),
            tmp: dir.join("tmp"),
            name,
        });
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// The migration of handoff 011o (item 4), in the order that is safe to stop
/// anywhere in: (1) the container's entry on `<data>/workspaces` is removed
/// (the one write that propagates to every file; nothing else runs yet);
/// (2) each existing task's `tree` and `tmp` receive the task's entry, a task
/// at a time, skipping the ones that already have it (the entries on a
/// directory full of files reach them by the same propagation, measured at
/// 0.04 s per 1 000 files in spike W1); the record's stale entry for the
/// workspaces goes, and the temporary directory's reads as read. The caller
/// records the migration after this returns, so a start that stops anywhere in
/// it is repeated, and each step skips what is already done.
#[cfg(windows)]
fn migrate_to_task_entries(
    container: &[u8],
    paths: &RuntimePaths<'_>,
    record: &mut Record,
) -> Result<(), AppError> {
    use mimlys_exec::confine::windows::acl;
    if paths.workspaces.exists()
        && acl::has_any_entry(paths.workspaces, container).map_err(|detail| AppError::Io {
            detail,
            fault: Fault::Internal,
        })?
    {
        tracing::info!(
            "removing the container's permission from {} (every task's tool could reach every other task); this changes every file beneath it and may take a while",
            paths.workspaces.display()
        );
        acl::revoke(paths.workspaces, container).map_err(acl_error)?;
    }
    let tasks = task_dirs(paths.workspaces);
    for (done, task) in tasks.iter().enumerate() {
        tracing::info!(
            "giving task {} its own permission ({} of {})",
            task.name,
            done + 1,
            tasks.len()
        );
        // A directory that is not there (a task whose creation stopped) is left
        // alone: it holds nothing to reach, and must not stop every start.
        for dir in [&task.tree, &task.tmp] {
            if dir.is_dir() {
                give_task_entry(&task.name, dir).map_err(|detail| AppError::Io {
                    detail: format!("task {}: {detail}", task.name),
                    fault: Fault::Internal,
                })?;
            }
        }
    }
    let workspaces = normalized(paths.workspaces);
    record.entries.retain(|e| !same_path(&e.path, &workspaces));
    let tmp = normalized(paths.tmp);
    for e in &mut record.entries {
        if same_path(&e.path, &tmp) {
            e.access = Access::Read;
        }
    }
    Ok(())
}

/// Gives a task's `tree` and `tmp` the entry of the task's capability (handoff
/// 011o, item 2): one inheritable entry each, with the write mask, written
/// under the directory's lock through its handle. At the creation of a
/// workspace the directories are empty, so the system's propagation has
/// nothing to walk (spike W1: the entry first costs the copy alone). `Err` is
/// the reason, beginning `acl_not_applied:`. Nothing on other platforms.
#[cfg(windows)]
pub fn task_entries(task: &str, tree: &Path, tmp: &Path) -> Result<(), String> {
    for dir in [tree, tmp] {
        give_task_entry(task, dir)?;
    }
    Ok(())
}

/// One directory's entry for a task (see [`task_entries`]): a directory that
/// already has it is not written again.
#[cfg(windows)]
fn give_task_entry(task: &str, dir: &Path) -> Result<(), String> {
    use mimlys_exec::confine::windows::{acl, task_capability};
    let reason = |e: &dyn std::fmt::Display| {
        let text = e.to_string();
        if text.starts_with("acl_not_applied") {
            text
        } else {
            format!("acl_not_applied: {text}")
        }
    };
    let capability = task_capability(task).map_err(|e| reason(&e))?;
    acl::ensure_entry(dir, &capability, acl::Access::Write).map_err(|e| reason(&e))?;
    Ok(())
}

/// Nothing to give: Landlock and Seatbelt take the task's paths from its worker.
#[cfg(not(windows))]
pub fn task_entries(_task: &str, _tree: &Path, _tmp: &Path) -> Result<(), String> {
    Ok(())
}

/// How many tasks carry their capability's entry on their `tree` now, read
/// from the directories (`toolchain list`, Windows); `None` elsewhere.
#[cfg(windows)]
pub fn task_entry_count(data_dir: &Path) -> Option<usize> {
    use mimlys_exec::confine::windows::{acl, task_capability};
    let tasks = task_dirs(&data_dir.join("workspaces"));
    Some(
        tasks
            .iter()
            .filter(|t| {
                task_capability(&t.name)
                    .ok()
                    .and_then(|cap| acl::has_any_entry(&t.tree, &cap).ok())
                    .unwrap_or(false)
            })
            .count(),
    )
}

/// No per-task entries on this platform.
#[cfg(not(windows))]
pub fn task_entry_count(_data_dir: &Path) -> Option<usize> {
    None
}

/// What `toolchain revoke --all` did to the per-task entries.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TaskRevoke {
    /// Tasks that had an entry and no longer do.
    pub removed: usize,
    /// Directories whose entry could not be removed, with the reason.
    pub failed: Vec<(String, String)>,
}

/// Removes every task's entry from its `tree` and `tmp` (Windows), finding the
/// tasks on disk: the record holds none of them (a task's entry is written with
/// its workspace, never recorded, so the creation of a task is one write).
#[cfg(windows)]
pub fn revoke_task_entries(data_dir: &Path) -> TaskRevoke {
    use mimlys_exec::confine::windows::{acl, task_capability};
    let mut outcome = TaskRevoke::default();
    for task in task_dirs(&data_dir.join("workspaces")) {
        let Ok(cap) = task_capability(&task.name) else {
            continue;
        };
        let mut had = false;
        for dir in [&task.tree, &task.tmp] {
            if !dir.exists() || !acl::has_any_entry(dir, &cap).unwrap_or(false) {
                continue;
            }
            had = true;
            if let Err(e) = acl::revoke(dir, &cap) {
                outcome
                    .failed
                    .push((dir.to_string_lossy().into_owned(), e.to_string()));
            }
        }
        if had {
            outcome.removed += 1;
        }
    }
    outcome
}

/// No per-task entries on this platform.
#[cfg(not(windows))]
pub fn revoke_task_entries(_data_dir: &Path) -> TaskRevoke {
    TaskRevoke::default()
}

/// D1 (handoff 011o): the record names the container an earlier release made
/// (the hash of the configured spelling of the data directory). When it is not
/// the container of the directory's identity, every entry the old container
/// holds on the directories named in the record, and on mimlys's own
/// directories, is removed; the administrator's granted paths (the record's
/// `user` entries) are given to the new container first. mimlys's own
/// directories are given theirs by the ordinary start that follows. The old
/// profile is then deleted. Nothing is recorded here: the record still names
/// the old container until the whole start has finished, so an interrupted
/// move is repeated, and every step of it is state-based (an entry that is not
/// there is not removed again). Returns whether anything was done.
#[cfg(windows)]
fn move_container(
    record: &mut Record,
    new_profile: &str,
    new_sid: &[u8],
    paths: &RuntimePaths<'_>,
) -> Result<bool, AppError> {
    use mimlys_exec::confine::windows::{acl, delete_profile, derive_sid};
    let old = record.profile.clone();
    if old.is_empty() || old == new_profile {
        return Ok(false);
    }
    let old_sid = derive_sid(&old).map_err(|e| AppError::Io {
        detail: format!("cannot derive the earlier container {old}: {e}"),
        fault: Fault::Internal,
    })?;
    tracing::info!(
        "moving the container's permissions from {old} (named after the spelling of the data directory) to {new_profile} (named after the directory itself); this happens once"
    );
    let mut places: Vec<PathBuf> = vec![paths.workspaces.to_path_buf(), paths.tmp.to_path_buf()];
    places.extend(paths.read.iter().cloned());
    places.extend(record.entries.iter().map(|e| PathBuf::from(&e.path)));
    let mut done: Vec<String> = Vec::new();
    for place in places {
        let key = normalized(&place);
        if done.iter().any(|d| same_path(d, &key)) || !place.exists() {
            continue;
        }
        done.push(key.clone());
        if !acl::has_any_entry(&place, &old_sid).map_err(|detail| AppError::Io {
            detail,
            fault: Fault::Internal,
        })? {
            continue;
        }
        if let Some(granted) = record
            .entries
            .iter()
            .find(|e| e.source == Source::User && same_path(&e.path, &key))
        {
            let mode = match granted.access {
                Access::Read => acl::Access::Read,
                Access::Write => acl::Access::Write,
            };
            acl::ensure_entry(&place, new_sid, mode).map_err(acl_error)?;
        }
        acl::revoke(&place, &old_sid).map_err(acl_error)?;
    }
    if let Err(e) = delete_profile(&old) {
        tracing::warn!("the earlier container {old} could not be deleted: {e}");
    }
    Ok(true)
}

/// The container as `toolchain list` and `status` show it, for a command that
/// only reads (REQ-PERS-013): the profile's name, its SID derived from the name
/// (the profile is not created) and the record file as it is. No directory's
/// permissions are read or changed here; `applied` reads them back one by one.
/// A record that cannot be used is the error that stops the start, here too.
/// Returns `None` on other platforms.
#[cfg(windows)]
pub fn inspect(data_dir: &Path) -> Result<Option<Container>, AppError> {
    use mimlys_exec::confine::windows::{derive_sid, profile_name, sid_string};
    let mut record = load_record(data_dir)?;
    let profile = profile_name(data_dir);
    let Ok(sid) = derive_sid(&profile) else {
        return Ok(None);
    };
    // A record that names another container, or says the migration is not done,
    // belongs to a start that has not happened yet (or did not finish).
    let migration_pending =
        !record.profile.is_empty() && (!record.task_entries_migrated || record.profile != profile);
    record.profile = profile.clone();
    record.sid = sid_string(&sid);
    Ok(Some(Container {
        profile,
        sid_text: record.sid.clone(),
        sid,
        record,
        migration_pending,
    }))
}

/// Nothing to inspect: Landlock and Seatbelt take the paths from the specification.
#[cfg(not(windows))]
pub fn inspect(_data_dir: &Path) -> Result<Option<Container>, AppError> {
    Ok(None)
}

/// Nothing to prepare: Landlock and Seatbelt take the paths from the specification.
#[cfg(not(windows))]
pub fn prepare(_data_dir: &Path, _paths: &RuntimePaths<'_>) -> Result<Option<Container>, AppError> {
    Ok(None)
}

/// Whether the directory carries the container's read entry now (read back
/// from the directory): an entry of its own with the wanted mask, not one
/// inherited. `None` where no entry is needed (not Windows).
#[cfg(windows)]
pub fn applied(container: &Container, path: &Path) -> Option<bool> {
    use mimlys_exec::confine::windows::acl;
    acl::has_entry(path, &container.sid, acl::Access::Read).ok()
}

/// No entry is needed on this platform.
#[cfg(not(windows))]
pub fn applied(_container: &Container, _path: &Path) -> Option<bool> {
    None
}

/// Whether the directory carries any entry of its own for the container,
/// whatever its mask: what `revoke --all` has to find, the old wide entry of
/// 0.10 and earlier included. `None` where no entry is needed (not Windows).
#[cfg(windows)]
pub fn entry_in_force(container: &Container, path: &Path) -> Option<bool> {
    mimlys_exec::confine::windows::acl::has_any_entry(path, &container.sid).ok()
}

/// No entry is needed on this platform.
#[cfg(not(windows))]
pub fn entry_in_force(_container: &Container, _path: &Path) -> Option<bool> {
    None
}

/// Grants the container read access to a toolchain path and records it (`toolchain grant`).
#[cfg(windows)]
pub fn grant(container: &mut Container, data_dir: &Path, path: &Path) -> Result<(), AppError> {
    use mimlys_exec::confine::windows::acl;
    acl::grant(path, &container.sid, acl::Access::Read).map_err(acl_error)?;
    let text = normalized(path);
    if !container
        .record
        .entries
        .iter()
        .any(|e| same_path(&e.path, &text))
    {
        container.record.entries.push(Entry {
            path: text,
            access: Access::Read,
            source: Source::User,
            applied_at: now_text(),
        });
    }
    container.record.save(data_dir)
}

/// Removes the container's entries from a path and the record (`toolchain
/// revoke`). Returns whether the path held an entry of the container: when it
/// held none, nothing is written to it (`acl::revoke`), and the record, if it
/// listed the path, no longer does.
#[cfg(windows)]
pub fn revoke(container: &mut Container, data_dir: &Path, path: &Path) -> Result<bool, AppError> {
    use mimlys_exec::confine::windows::acl;
    let held = acl::revoke(path, &container.sid).map_err(acl_error)? == acl::Revoked::Removed;
    let text = normalized(path);
    container
        .record
        .entries
        .retain(|e| !same_path(&e.path, &text));
    container.record.save(data_dir)?;
    Ok(held)
}

/// Nothing to apply on this platform.
#[cfg(not(windows))]
pub fn grant(_container: &mut Container, _data_dir: &Path, _path: &Path) -> Result<(), AppError> {
    Ok(())
}

/// Nothing to remove on this platform.
#[cfg(not(windows))]
pub fn revoke(
    _container: &mut Container,
    _data_dir: &Path,
    _path: &Path,
) -> Result<bool, AppError> {
    Ok(false)
}

/// How an entry reached the list of `toolchain revoke --all`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FoundBy {
    /// It is in the record file.
    Record,
    /// It is not in the record; the scan found it in the directory.
    Scan,
}

/// One entry to remove.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Planned {
    /// The directory.
    pub path: String,
    /// Whose entry it is.
    pub source: Source,
    /// Where the list got it from.
    pub found_by: FoundBy,
}

impl Planned {
    fn to_json(&self) -> serde_json::Value {
        serde_json::json!({ "path": self.path, "source": self.source, "found_by": self.found_by })
    }

    /// The words of the plan lines.
    pub fn words(&self) -> (&'static str, &'static str) {
        (
            match self.source {
                Source::Runtime => "runtime",
                Source::User => "user",
            },
            match self.found_by {
                FoundBy::Record => "recorded",
                FoundBy::Scan => "found by scan",
            },
        )
    }
}

/// The list of `toolchain revoke --all` (REQ-CONF-008): every entry of the
/// record, and every candidate directory that carries the container's entry
/// now (`in_force`, read from the directory) although the record does not
/// list it. The candidates are a bounded set named by the caller, never a
/// walk of the disk. A directory appears once.
pub fn plan_revoke_all(
    record: &Record,
    candidates: &[(String, Source)],
    in_force: impl Fn(&str) -> bool,
) -> Vec<Planned> {
    let mut plan: Vec<Planned> = Vec::new();
    let listed = |plan: &[Planned], path: &str| plan.iter().any(|p| same_path(&p.path, path));
    for e in &record.entries {
        if !listed(&plan, &e.path) {
            plan.push(Planned {
                path: e.path.clone(),
                source: e.source,
                found_by: FoundBy::Record,
            });
        }
    }
    for (path, source) in candidates {
        if !listed(&plan, path) && in_force(path) {
            plan.push(Planned {
                path: path.clone(),
                source: *source,
                found_by: FoundBy::Scan,
            });
        }
    }
    plan
}

/// What a run of `toolchain revoke --all` did.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Outcome {
    /// Removed (a directory that no longer exists counts: nothing is left to undo).
    pub removed: Vec<Planned>,
    /// Not removed, with the reason.
    pub failed: Vec<(Planned, String)>,
    /// The container profile was deleted.
    pub profile_deleted: bool,
    /// The profiles other data directories made (a demo's, a directory tried once), deleted too
    /// (REQ-CONF-008, RFC 022 decision 13). Windows.
    #[serde(default)]
    pub other_profiles: Vec<String>,
    /// Those that could not be deleted, with the reason.
    #[serde(default)]
    pub other_profiles_failed: Vec<(String, String)>,
    /// The record file was deleted.
    pub record_deleted: bool,
    /// The per-task entries (handoff 011o), found on disk and removed.
    pub tasks: TaskRevoke,
}

impl Outcome {
    /// Everything on the list was removed.
    pub fn complete(&self) -> bool {
        self.failed.is_empty()
            && self.tasks.failed.is_empty()
            && self.other_profiles_failed.is_empty()
    }

    /// The documented JSON shape. `per_task_entries` is there only when there
    /// were per-task entries to remove (Windows), so the shape elsewhere is the
    /// one of 0.10.
    pub fn to_json(&self) -> serde_json::Value {
        let mut value = serde_json::json!({
            "removed": self.removed.iter().map(Planned::to_json).collect::<Vec<_>>(),
            "failed": self.failed.iter().map(|(p, reason)| serde_json::json!({ "path": p.path, "reason": reason })).collect::<Vec<_>>(),
            "profile_deleted": self.profile_deleted,
            "record_deleted": self.record_deleted,
        });
        if self.tasks != TaskRevoke::default() {
            value["per_task_entries"] = serde_json::json!({
                "removed": self.tasks.removed,
                "failed": self.tasks.failed.iter().map(|(path, reason)| serde_json::json!({ "path": path, "reason": reason })).collect::<Vec<_>>(),
            });
        }
        value
    }
}

/// The record after a run: exactly what was not removed, so that a second
/// run retries exactly that. `None` when nothing is left.
pub fn record_after(record: &Record, outcome: &Outcome) -> Option<Record> {
    if outcome.complete() {
        return None;
    }
    let mut kept = Record {
        profile: record.profile.clone(),
        sid: record.sid.clone(),
        entries: Vec::new(),
        task_entries_migrated: record.task_entries_migrated,
    };
    for (planned, _) in &outcome.failed {
        let entry = record
            .entries
            .iter()
            .find(|e| same_path(&e.path, &planned.path))
            .cloned()
            .unwrap_or_else(|| Entry {
                path: planned.path.clone(),
                access: Access::Read,
                source: planned.source,
                applied_at: now_text(),
            });
        kept.entries.push(entry);
    }
    Some(kept)
}

/// Removes every entry of the plan, then the container profile, then the
/// record file (Windows). A failure of one entry does not stop the others;
/// the record is rewritten to hold what failed, and the profile stays while
/// anything failed.
#[cfg(windows)]
pub fn revoke_all(container: &Container, data_dir: &Path, plan: &[Planned]) -> Outcome {
    use mimlys_exec::confine::windows::{acl, delete_profile};
    let mut outcome = Outcome::default();
    for planned in plan {
        let path = Path::new(&planned.path);
        if !path.exists() {
            outcome.removed.push(planned.clone());
            continue;
        }
        match acl::revoke(path, &container.sid) {
            Ok(_) => outcome.removed.push(planned.clone()),
            Err(reason) => outcome.failed.push((planned.clone(), reason.to_string())),
        }
    }
    // The tasks' own entries are on their directories, not in the record.
    outcome.tasks = revoke_task_entries(data_dir);
    // The profiles of other data directories (a demo's, one tried once): found by the name's
    // fixed part, not by this directory's record, which never held them.
    for name in other_profiles(&container.profile) {
        match delete_profile(&name) {
            Ok(()) => outcome.other_profiles.push(name),
            Err(reason) => outcome.other_profiles_failed.push((name, reason)),
        }
    }
    match record_after(&container.record, &outcome) {
        Some(kept) => {
            let _ = kept.save(data_dir);
        }
        None => {
            outcome.profile_deleted = delete_profile(&container.profile).is_ok();
            outcome.record_deleted = match std::fs::remove_file(data_dir.join(RECORD_FILE)) {
                Ok(()) => true,
                Err(e) => e.kind() == std::io::ErrorKind::NotFound,
            };
        }
    }
    outcome
}

/// The AppContainer profiles of mimlys's other than `own` that exist for this user (Windows): what
/// the directories of demos and of every data directory tried once left (REQ-CONF-008).
#[cfg(windows)]
pub fn other_profiles(own: &str) -> Vec<String> {
    mimlys_exec::confine::windows::mimlys_profiles()
        .into_iter()
        .filter(|name| name != own)
        .collect()
}

/// No profile on this platform.
#[cfg(not(windows))]
pub fn other_profiles(_own: &str) -> Vec<String> {
    Vec::new()
}

/// Deletes the AppContainer profile the directory `dir` made, when it made one (Windows): a
/// directory that is removed for good, as a demo's, takes its profile with it. Called before the
/// directory goes, since the profile's name comes from the directory's identity.
#[cfg(windows)]
pub fn delete_profile_of(dir: &Path) -> Result<(), String> {
    let name = mimlys_exec::confine::windows::profile_name(dir);
    // A program that ran in the container has only just ended: the system may still hold the
    // profile for a moment, so it is asked again a few times before it is given up (and said).
    let mut last = Ok(());
    for _ in 0..10 {
        last = mimlys_exec::confine::windows::delete_profile(&name);
        if last.is_ok() {
            tracing::debug!(profile = %name, "the container profile of a removed directory is deleted");
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    last.inspect_err(|reason| {
        tracing::warn!(profile = %name, %reason, "the container profile of a removed directory stays");
    })
    .map_err(|reason| format!("{name}: {reason}"))
}

/// No profile on this platform.
#[cfg(not(windows))]
pub fn delete_profile_of(_dir: &Path) -> Result<(), String> {
    Ok(())
}

/// Nothing to remove on this platform (the command says so before it gets here).
#[cfg(not(windows))]
pub fn revoke_all(_container: &Container, _data_dir: &Path, _plan: &[Planned]) -> Outcome {
    Outcome::default()
}

/// The reason a declared host tool is unavailable on this machine, when a
/// declared read path lacks its entry: `acl_not_applied: <path>`.
pub fn unavailable_reason(
    container: Option<&Container>,
    declaration: &mimlys_core::host_tool::HostToolDeclaration,
) -> Option<String> {
    let container = container?;
    declaration
        .read_paths
        .iter()
        .find(|p| applied(container, Path::new(p)) == Some(false))
        .map(|p| format!("acl_not_applied: {p}"))
}

/// Whether a declared read path (`read_paths`, `toolchain grant`) may join
/// the read set (REQ-CONF-011, LIM-H5, REQ-CONF-006): `None` when it may,
/// else the reason, naming the path as written, what was found and the
/// narrower path to declare. The one decision is
/// `mimlys_core::host_tool::check_read_path` (pure); this lists the
/// directory's entries (depth one) and resolves the path, the home directory
/// and the data directory the way the commands show them. `data_dir` is the
/// data directory the runtime uses: a read path may not cover it (A-06).
pub fn read_path_refusal(written: &str, data_dir: Option<&Path>) -> Option<String> {
    let home = directories::BaseDirs::new().map(|b| b.home_dir().to_path_buf());
    read_path_refusal_with(written, home.as_deref(), data_dir)
}

/// As [`read_path_refusal`], with the home directory given (tests).
pub fn read_path_refusal_with(
    written: &str,
    home: Option<&Path>,
    data_dir: Option<&Path>,
) -> Option<String> {
    let path = resolved(Path::new(&crate::config::expand_home(written)));
    let home = home.map(|h| PathBuf::from(normalized(h)));
    // Both by their longest existing ancestor, so that a data directory not
    // made yet, or a link on the way to it, does not hide the overlap.
    let shown_data_dir = data_dir.map(|d| d.to_string_lossy().into_owned());
    let data_dir = data_dir.map(resolved);
    let entries: Vec<String> = std::fs::read_dir(&path)
        .map(|dir| {
            dir.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    mimlys_core::host_tool::check_read_path(
        &path,
        home.as_deref(),
        data_dir.as_deref(),
        &entries,
        cfg!(any(windows, target_os = "macos")),
    )
    .err()
    .map(|refusal| match (refusal, shown_data_dir) {
        // The data directory as the configuration (or the command) spells it,
        // not as it resolved: the one the administrator can find.
        (
            mimlys_core::host_tool::ReadPathRefusal::DataDirectory { relation, .. },
            Some(data_dir),
        ) => mimlys_core::host_tool::ReadPathRefusal::DataDirectory { relation, data_dir }
            .reason(written),
        (refusal, _) => refusal.reason(written),
    })
}

/// The path as the filesystem sees it: absolute, its links followed as far as
/// it exists, without the verbatim prefix of Windows.
fn resolved(path: &Path) -> PathBuf {
    PathBuf::from(strip_verbatim(
        &crate::config::canonical_lenient(path).to_string_lossy(),
    ))
}

/// The text without Windows' verbatim prefix (`\\?\`, `\\?\UNC\`).
fn strip_verbatim(text: &str) -> String {
    text.strip_prefix(r"\\?\UNC\")
        .map(|rest| format!(r"\\{rest}"))
        .unwrap_or_else(|| text.strip_prefix(r"\\?\").unwrap_or(text).to_owned())
}

/// Whether a host tool's `command` may join the read set (REQ-CONF-011,
/// external design §13.5): `None` when its canonical target, after its
/// links, lies under the fixed read paths or the tool's declared ones (or
/// when the command cannot be resolved here: the run says so then), else the
/// reason, naming the resolved path and the directory to declare. A
/// confinement matches the resolved path (Seatbelt, Landlock): a command that
/// links out of the read paths (Homebrew's `rustup` links into
/// `/opt/homebrew/Cellar/…`) would fail later with a bare permission error.
/// The same on every platform.
pub fn command_refusal(
    declaration: &mimlys_core::host_tool::HostToolDeclaration,
    fixed: &[PathBuf],
) -> Option<String> {
    let program = mimlys_exec::host_tool::resolve_command(declaration).ok()?;
    let target = std::fs::canonicalize(&program).ok()?;
    // REQ-CONF-006: a command that resolves, by name or through a link, to a
    // batch script is refused where the declaration is read, as a command
    // written with the extension is (`HostToolDeclaration::check`).
    for resolved in [&program, &target] {
        if mimlys_core::host_tool::is_batch_script(&resolved.to_string_lossy()) {
            return Some(mimlys_core::host_tool::batch_script_refusal(
                &resolved.to_string_lossy(),
            ));
        }
    }
    let allowed: Vec<String> = fixed
        .iter()
        .map(PathBuf::as_path)
        .chain(declaration.read_paths.iter().map(Path::new))
        .map(normalized)
        .collect();
    command_leaves_read_paths(&program, &target, &allowed)
}

/// The decision of [`command_refusal`] (pure): `target` is the command's
/// canonical target and `allowed` the read paths, both normalized.
pub fn command_leaves_read_paths(
    program: &Path,
    target: &Path,
    allowed: &[String],
) -> Option<String> {
    let fold = |text: String| {
        if cfg!(windows) {
            text.to_ascii_lowercase()
        } else {
            text
        }
    };
    let target_text = normalized(target);
    let inside = allowed
        .iter()
        .any(|a| Path::new(&fold(target_text.clone())).starts_with(fold(a.clone())));
    if inside {
        return None;
    }
    let directory = target.parent().unwrap_or(target);
    Some(format!(
        "the command {} resolves to {}, which is outside the read paths; declare {} in read_paths",
        program.display(),
        target_text,
        normalized(directory)
    ))
}

#[cfg_attr(not(windows), allow(dead_code))]
fn now_text() -> String {
    mimlys_core::clock::Clock::now(&mimlys_core::clock::SystemClock).to_rfc3339()
}

#[cfg(test)]
mod tests;
