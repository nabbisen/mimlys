//! Opening the store (REQ-PERS-001, REQ-PERS-002, REQ-SEC-008, REQ-WS-001):
//! data directory and files owner-only, the lock file, WAL with synchronous
//! FULL, foreign keys, a busy timeout of LIM-O3, forward-only migrations,
//! and a refusal of a newer schema.

use mimlys_core::guard::Guarded;
use mimlys_core::spi::PersistenceError;
use rusqlite::Connection;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The schema version this runtime writes and understands.
pub const SCHEMA_VERSION: u32 = 4;

/// LIM-O3: wait for the runtime lock before refusing to start, in milliseconds.
pub const LIM_O3_LOCK_WAIT_MS: u64 = 1000;

/// The file beside the lock in which the writer records who holds it
/// (REQ-PERS-013): `{"pid": N, "since": "<RFC 3339>"}`. The lock file itself
/// carries no content, because on Windows a held lock is mandatory and a
/// reader could not read it. The record is information for `status`; the lock
/// is the truth about whether it is held.
pub const HOLDER_FILE: &str = "mimlys.holder";

/// The runtime that holds the store's lock, as it recorded itself.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Holder {
    /// The holder's process id.
    pub pid: u32,
    /// When it took the lock (RFC 3339, UTC).
    pub since: String,
}

const MIGRATIONS: [(u32, &str); 4] = [
    (1, include_str!("migrations/001_initial.sql")),
    (2, include_str!("migrations/002_snapshots.sql")),
    (3, include_str!("migrations/003_rejection_detail.sql")),
    (4, include_str!("migrations/004_promotion_state.sql")),
];

/// The SQLite store. One per data directory; holds the runtime lock for its lifetime, or until it
/// is [released](Store::release_the_lock).
pub struct Store {
    /// Lock: recovered, through [`connection`]. Each write is one transaction, and a panic's
    /// unwinding rolls it back, so the connection holds no half of a write; one that still has
    /// a transaction open ends the process.
    pub(crate) conn: Mutex<Connection>,
    pub(crate) data_dir: PathBuf,
    lock: File,
    /// The store was given up ([`Store::release_the_lock`]).
    released: AtomicBool,
    /// Transactions committed through `Store::transaction`, for tests of REQ-PERS-003.
    #[cfg(test)]
    pub(crate) transactions: std::sync::atomic::AtomicUsize,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store")
            .field("data_dir", &self.data_dir)
            .finish_non_exhaustive()
    }
}

/// Opens or creates the store under `data_dir`, waiting up to LIM-O3 for its lock.
pub fn open(data_dir: &Path) -> Result<Store, PersistenceError> {
    open_unless(
        data_dir,
        Duration::from_millis(LIM_O3_LOCK_WAIT_MS),
        &mut |_| false,
        &mut || {},
    )
}

/// As [`open`], waiting up to `wait` for the lock, and giving the wait up as soon as `give_up`
/// says so (external design §19.5: a daemon does not wait for a store that a daemon holds).
/// `give_up` is asked each time the lock is found held, and is given what the holder recorded
/// about itself, `None` when there is no record to read. The record is information: a lock that
/// a reader's test holds for an instant has none, or one that a holder that has gone left, so
/// `give_up` decides on more than the record's presence. A wait given up is
/// [`PersistenceError::Locked`], as a wait that ran out is.
///
/// `locked` runs once the lock is this process's, before it records itself as the holder and
/// before the database is touched: what must be there whenever that record is.
pub fn open_unless(
    data_dir: &Path,
    wait: Duration,
    give_up: &mut dyn FnMut(Option<&Holder>) -> bool,
    locked: &mut dyn FnMut(),
) -> Result<Store, PersistenceError> {
    open_through(data_dir, wait, give_up, locked, open_database)
}

/// [`open_unless`], with the step that opens the database given, so that a test looks at what is
/// there when it runs.
pub(crate) fn open_through(
    data_dir: &Path,
    wait: Duration,
    give_up: &mut dyn FnMut(Option<&Holder>) -> bool,
    locked: &mut dyn FnMut(),
    database: impl FnOnce(&Path) -> Result<Connection, PersistenceError>,
) -> Result<Store, PersistenceError> {
    create_private_dir(data_dir)?;
    create_private_dir(&data_dir.join("blobs"))?;
    let lock = acquire_lock(&data_dir.join("mimlys.lock"), wait, &mut || {
        give_up(crate::reader::read_holder(data_dir).as_ref())
    })?;
    locked();
    // Before the database: a migration takes what it takes, and who holds the store is known
    // for all of it.
    record_holder(data_dir);
    let conn = database(data_dir).inspect_err(|_| {
        // A refusal leaves no record of a holder that is gone. The lock is still held.
        let _ = fs::remove_file(data_dir.join(HOLDER_FILE));
    })?;
    Ok(Store {
        conn: Mutex::new(conn),
        data_dir: data_dir.to_path_buf(),
        lock,
        released: AtomicBool::new(false),
        #[cfg(test)]
        transactions: std::sync::atomic::AtomicUsize::new(0),
    })
}

/// The database of the store, opened and migrated. For the holder of the lock.
pub(crate) fn open_database(data_dir: &Path) -> Result<Connection, PersistenceError> {
    let db_path = data_dir.join("mimlys.db");
    let conn = Connection::open(&db_path).map_err(storage("open"))?;
    restrict_file(&db_path)?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = FULL;
         PRAGMA foreign_keys = ON;",
    )
    .map_err(storage("pragmas"))?;
    conn.busy_timeout(Duration::from_millis(LIM_O3_LOCK_WAIT_MS))
        .map_err(storage("busy_timeout"))?;
    migrate(&conn)?;
    Ok(conn)
}

impl Drop for Store {
    /// A store that was not given up is given up as [`Store::release_the_lock`] does it, in its
    /// order: the database closes, the holder record goes, and then the lock is released. The
    /// record goes while the lock is still held, so a new holder's record is never removed, and
    /// it goes after the close, which can be long (a WAL checkpoint), so that the store is not
    /// held without a record for that time. A store that was released did all of it then: what
    /// is there now is another's.
    fn drop(&mut self) {
        let conn = self.conn.recovered();
        if self.give_up(conn).is_err() && !self.released.load(Ordering::SeqCst) {
            // No database could be put in its place: the record still goes, as the lock does.
            let _ = fs::remove_file(self.data_dir.join(HOLDER_FILE));
        }
    }
}

/// Records this process as the holder, atomically; failing to is not an error
/// (the record is information for readers, the lock is the guard).
fn record_holder(data_dir: &Path) {
    let holder = Holder {
        pid: std::process::id(),
        since: mimlys_core::clock::Clock::now(&mimlys_core::clock::SystemClock).to_rfc3339(),
    };
    let Ok(text) = serde_json::to_string(&holder) else {
        return;
    };
    let tmp = data_dir.join(format!("{HOLDER_FILE}.tmp"));
    let target = data_dir.join(HOLDER_FILE);
    if fs::write(&tmp, text).is_ok() && restrict_file(&tmp).is_ok() {
        let _ = fs::rename(&tmp, &target);
    }
}

impl Store {
    /// The data directory.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Gives the store up while this handle still lives, for a process whose handle is shared
    /// with threads that outlive what it was opened for (external design §19.5, the daemon's end):
    /// the database is closed, the holder record removed and the lock released, in that order, and
    /// every later call that needs the database fails. Waits for the call that has the connection
    /// now, so that no transaction is cut. A second call does nothing.
    pub fn release_the_lock(&self) -> Result<(), PersistenceError> {
        // Held for all of it: nothing uses the database between its close and the lock's release.
        let conn = connection(&self.conn);
        self.give_up(conn)
    }

    /// The end of a store, for [`Store::release_the_lock`] and for `drop`, so that both do it in
    /// one order: the database closes, the holder record is removed, the lock is released. Does
    /// nothing for a store already given up.
    fn give_up(&self, mut conn: MutexGuard<'_, Connection>) -> Result<(), PersistenceError> {
        if self.released.load(Ordering::SeqCst) {
            return Ok(());
        }
        // In its place, one with nothing in it; the store's own closes, still under the lock.
        *conn = Connection::open_in_memory().map_err(storage("release"))?;
        #[cfg(test)]
        tests::after_the_close(&self.data_dir);
        let _ = fs::remove_file(self.data_dir.join(HOLDER_FILE));
        self.released.store(true, Ordering::SeqCst);
        self.lock.unlock().map_err(|e| PersistenceError::Storage {
            detail: format!("cannot release the store's lock: {}", e.kind()),
        })
    }

    /// The journal mode and synchronous setting in force, for tests and `status`.
    pub fn pragmas(&self) -> Result<(String, i64), PersistenceError> {
        let conn = connection(&self.conn);
        let journal: String = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .map_err(storage("pragma"))?;
        let sync: i64 = conn
            .query_row("PRAGMA synchronous", [], |r| r.get(0))
            .map_err(storage("pragma"))?;
        Ok((journal, sync))
    }

    /// Runs `f` with the raw connection (tests and integrity rules).
    pub(crate) fn with_conn<R>(
        &self,
        f: impl FnOnce(&mut Connection) -> R,
    ) -> Result<R, PersistenceError> {
        let mut conn = connection(&self.conn);
        Ok(f(&mut conn))
    }

    /// The schema version stored in the database.
    pub fn schema_version(&self) -> Result<u32, PersistenceError> {
        let conn = connection(&self.conn);
        read_version(&conn)
    }
}

pub(crate) fn migrate(conn: &Connection) -> Result<(), PersistenceError> {
    let exists: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'schema_version'",
            [],
            |r| r.get(0),
        )
        .map_err(storage("schema_lookup"))?;
    let mut current = if exists == 0 { 0 } else { read_version(conn)? };
    if current > SCHEMA_VERSION {
        return Err(PersistenceError::NewerSchema {
            found: current,
            supported: SCHEMA_VERSION,
        });
    }
    for (version, sql) in MIGRATIONS {
        if version > current {
            let tx = conn
                .unchecked_transaction()
                .map_err(storage("migration_begin"))?;
            tx.execute_batch(sql).map_err(storage("migration"))?;
            if version > 1 {
                tx.execute("UPDATE schema_version SET version = ?1", [version])
                    .map_err(storage("migration_version"))?;
            }
            tx.commit().map_err(storage("migration_commit"))?;
            current = version;
        }
    }
    Ok(())
}

pub(crate) fn read_version(conn: &Connection) -> Result<u32, PersistenceError> {
    conn.query_row("SELECT version FROM schema_version", [], |r| {
        r.get::<_, i64>(0)
    })
    .map(|v| v as u32)
    .map_err(storage("schema_version"))
}

/// How often a wait for the store's lock tries it again, in milliseconds.
const LOCK_RETRY_MS: u64 = 25;

fn acquire_lock(
    path: &Path,
    wait: Duration,
    give_up: &mut dyn FnMut() -> bool,
) -> Result<File, PersistenceError> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .map_err(io("lock_open"))?;
    restrict_file(path)?;
    let deadline = Instant::now() + wait;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) => {
                if give_up() || Instant::now() >= deadline {
                    return Err(PersistenceError::Locked);
                }
                std::thread::sleep(Duration::from_millis(LOCK_RETRY_MS));
            }
            Err(std::fs::TryLockError::Error(_)) => return Err(PersistenceError::Locked),
        }
    }
}

/// Creates a directory readable and writable by its owner only (REQ-WS-001).
pub(crate) fn create_private_dir(path: &Path) -> Result<(), PersistenceError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path)
            .map_err(io("create_dir"))?;
        fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .map_err(io("chmod_dir"))?;
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(path).map_err(io("create_dir"))?;
    }
    Ok(())
}

/// Makes a file readable and writable by its owner only (REQ-SEC-008).
pub(crate) fn restrict_file(path: &Path) -> Result<(), PersistenceError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(io("chmod_file"))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

pub(crate) fn storage(detail: &'static str) -> impl Fn(rusqlite::Error) -> PersistenceError {
    move |_| PersistenceError::Storage {
        detail: detail.to_owned(),
    }
}

pub(crate) fn io(detail: &'static str) -> impl Fn(std::io::Error) -> PersistenceError {
    move |_| PersistenceError::Storage {
        detail: detail.to_owned(),
    }
}

/// The store's connection, for one use (the panic rule: RFC 020, Amendment 1; external design
/// §20.1). **A poisoned lock is recovered**, because each write is one transaction that a
/// panic's unwinding rolls back (`rusqlite::Transaction` rolls back when it is dropped), so
/// that no half of a write is left in the database. **A recovered connection with a transaction
/// still open ends the process** (`is_autocommit()` is false): that is a state this rule does
/// not know how to leave, and nothing is used again that it may have changed.
#[track_caller]
pub(crate) fn connection(conn: &Mutex<Connection>) -> MutexGuard<'_, Connection> {
    conn.recovered_if(|connection| connection.is_autocommit())
}

/// What a test looks at as a store's database has closed and nothing else of its end is done.
#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;
    use std::path::Path;

    type Look = Box<dyn Fn(&Path)>;

    thread_local! {
        static AFTER_THE_CLOSE: RefCell<Option<Look>> = const { RefCell::new(None) };
    }

    /// Runs `look` once the database of a store ended on this thread has closed, and before its
    /// holder record is removed.
    pub(crate) fn look_after_the_close(look: impl Fn(&Path) + 'static) {
        AFTER_THE_CLOSE.with(|hook| *hook.borrow_mut() = Some(Box::new(look)));
    }

    pub(super) fn after_the_close(data_dir: &Path) {
        AFTER_THE_CLOSE.with(|hook| {
            if let Some(look) = hook.borrow().as_ref() {
                look(data_dir);
            }
        });
    }
}
