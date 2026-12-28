//! The process-wide panic hook of `mimlys` and `mimlys-worker` (REQ-SEC-011).
//!
//! Rust's default hook prints the panic message and its location on standard
//! error, unredacted: a model's text or a configured secret that reached a
//! panic message would leave the process there. This hook replaces it. It
//! writes **one** line, JSON like the log's lines, whose message passes
//! through the same bounding and redaction as the runtime's own log line of a
//! contained panic (`mimlys_core::panic_text::bounded_message`): redacted,
//! invisible and control characters removed, one line, at most LIM-I5
//! characters; no stack trace. The location is the panic's file from its last
//! `src/` component on (the file name when there is none) and the line,
//! `src/runtime/loop_.rs:412`: never the absolute path, which carries the
//! build machine's home directory.
//!
//! Until the configuration has loaded the configured secrets are not known,
//! so before [`set_secrets`] the hook can only bound the message and strip
//! control characters; it cannot redact. A panic that early cannot hold a
//! configured secret the process has not read yet; the line says nothing of
//! one. `mimlys-worker` never learns the secrets (it has none) and stays in
//! that mode.
//!
//! A panic the runtime contains and logs itself (a model backend or a tool
//! provider, one execution, one daemon request: `mimlys_core::guard::contain`) is not
//! written here again: the hook is silent while
//! `mimlys_core::panic_text::inside_containment` says so.
//!
//! **Any other panic ends the process, at once** (RFC 020, Amendment 1; external design §20.1):
//! what the panic may have left half-changed is never used again. The hook writes the panic's
//! line, then one line saying that mimlys ended after a defect of its own and what to do, and
//! exits with code 101. A daemon removes its socket first and writes both lines into its log
//! ([`set_at_end`]). `mimlys_core::guard`'s ending lock ends the process the same way
//! ([`end`]), even inside a containment, where a panic would be caught.
//!
//! **Ending cannot hang.** Every step that could wait on something another thread holds (the
//! standard streams' locks, a file) runs on a thread of its own that the ending waits for at most
//! [`END_STEP_WAIT`]; `std::process::exit` takes no lock of mimlys's (`std` flushes stdout with
//! `try_lock`); and a watchdog thread, started first, aborts the process after
//! [`END_WATCHDOG`] if anything still stands in the way (the process then ends by `SIGABRT`
//! instead of the code 101: the one case in which the code differs).

use mimlys_core::context::Redactor;
use mimlys_core::guard::EXIT_AFTER_A_DEFECT;
use mimlys_core::panic_text::{bounded_message, inside_containment, payload_text};
use std::io::Write;
use std::sync::OnceLock;
use std::time::Duration;

#[cfg(test)]
mod tests;

static REDACTOR: OnceLock<Redactor> = OnceLock::new();
static BINARY: OnceLock<&'static str> = OnceLock::new();

/// What a daemon does when the process ends after a defect, before the lines are written to
/// standard error: it is given the two lines (to append to its log) and removes its socket.
type AtEnd = Box<dyn Fn(&[String]) + Send + Sync>;
static AT_END: OnceLock<AtEnd> = OnceLock::new();

/// How long the ending waits for one step that another thread may hold up.
pub const END_STEP_WAIT: Duration = Duration::from_millis(1500);
/// After this long the watchdog aborts a process that is still ending.
pub const END_WATCHDOG: Duration = Duration::from_secs(5);

/// Installs the hook for `binary` (`mimlys` or `mimlys-worker`). Call it first
/// thing in `main`, after `harden_process`. A hook that itself failed would
/// abort the process, so it only formats, writes with its error ignored, and ends.
pub fn install(binary: &'static str) {
    let _ = BINARY.set(binary);
    mimlys_core::guard::set_ender(end_of_a_lock);
    std::panic::set_hook(Box::new(move |info| {
        if inside_containment() {
            return;
        }
        let thread = std::thread::current();
        let text = payload_text(info.payload());
        let location = info.location().map(|l| (l.file(), l.line()));
        let first = line(binary, thread.name(), &text, location, REDACTOR.get());
        end(binary, first);
    }));
}

/// Says on standard error that a panic was **contained** (one execution of the worker): the
/// containment is silent for the hook, so whoever contained it says it, in the hook's line.
pub fn report_contained(binary: &str, message: &str) {
    let thread = std::thread::current();
    let line = serde_json::json!({
        "level": "ERROR",
        "fields": {
            "message": "a panic was contained: the execution's outcome is a host fault",
            "binary": binary,
            "thread": bounded_message(thread.name().unwrap_or("unnamed"), REDACTOR.get()),
            "panic_message": bounded_message(message, REDACTOR.get()),
        },
    });
    let _ = writeln!(std::io::stderr().lock(), "{line}");
}

/// From now on a daemon's ending runs `at_end` first, with the two lines it ends with (it
/// appends them to its log and removes its socket). Once: a second call is ignored.
pub fn set_at_end(at_end: impl Fn(&[String]) + Send + Sync + 'static) {
    let _ = AT_END.set(Box::new(at_end));
}

/// The ender `mimlys_core::guard` calls when an ending lock is found poisoned.
fn end_of_a_lock(what: &str, file: &str, line: u32) -> ! {
    let binary = BINARY.get().copied().unwrap_or("mimlys");
    let redactor = REDACTOR.get();
    let location = bounded_message(&format!("{}:{line}", crate_relative(file)), redactor);
    let first = serde_json::json!({
        "level": "ERROR",
        "fields": {
            "message": "a lock was left by a panic and mimlys will not use what it guards",
            "binary": binary,
            "thread": bounded_message(std::thread::current().name().unwrap_or("unnamed"), redactor),
            "location": location,
            "panic_message": bounded_message(what, redactor),
        },
    })
    .to_string();
    end(binary, first)
}

/// The second line: that mimlys ended after a defect of its own, and what to do. (It is not
/// covered; it must be true: §20.1.)
pub fn ending_line(binary: &str, daemon: bool) -> String {
    let what_to_do = if binary == "mimlys-worker" {
        "The program that started the worker sees it end and starts another; the execution it \
         was running is a host fault."
    } else if daemon {
        "The tasks it was running are recovered by the next mimlys command, or by `mimlys daemon \
         start`; `mimlys task list` shows them. Please report the line above."
    } else {
        "The tasks it was running are recovered by the next mimlys command; `mimlys task list` \
         shows them. Please report the line above."
    };
    serde_json::json!({
        "level": "ERROR",
        "fields": {
            "message": "mimlys ended after a defect of its own",
            "binary": binary,
            "what_to_do": what_to_do,
        },
    })
    .to_string()
}

/// Ends the process now, after a defect: a daemon's own step first (its socket, its log), the
/// panic's line and the second line on standard error, the exit code 101. See the module's
/// words on why it cannot hang.
pub fn end(binary: &str, first_line: String) -> ! {
    // The watchdog starts first: whatever stands in the way, the process ends.
    let _ = std::thread::Builder::new()
        .name("mimlys-end-watchdog".into())
        .spawn(|| {
            std::thread::sleep(END_WATCHDOG);
            std::process::abort();
        });
    let lines = vec![first_line, ending_line(binary, AT_END.get().is_some())];
    // Each step on a thread of its own, waited for a bounded time: a lock another thread holds
    // (standard error, the log) holds up that step and no other.
    let for_the_daemon = lines.clone();
    step(move || {
        if let Some(at_end) = AT_END.get() {
            at_end(&for_the_daemon);
        }
    });
    step(move || {
        let _ = write_lines_whole(&mut std::io::stderr().lock(), &lines);
    });
    std::process::exit(EXIT_AFTER_A_DEFECT)
}

/// Writes `lines` to `out` **in one call to `write`**: one buffer that holds each line with its
/// newline, and one `write_all` of it (handoff 020b-4). A line written as its text and then its
/// newline is two writes, and a line that another writer of the file appends in between lands
/// inside it, or between the two lines; one write of a file opened for appending is whole. The
/// ending writes its two lines to the daemon's log and to standard error this way.
pub fn write_lines_whole(out: &mut impl std::io::Write, lines: &[String]) -> std::io::Result<()> {
    let mut whole = String::with_capacity(lines.iter().map(|l| l.len() + 1).sum());
    for line in lines {
        whole.push_str(line);
        whole.push('\n');
    }
    out.write_all(whole.as_bytes())
}

/// Runs `f` on a thread of its own and waits for it at most [`END_STEP_WAIT`].
fn step(f: impl FnOnce() + Send + 'static) {
    let (done, finished) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("mimlys-end".into())
        .spawn(move || {
            f();
            let _ = done.send(());
        });
    if spawned.is_ok() {
        let _ = finished.recv_timeout(END_STEP_WAIT);
    }
}

/// From now on the hook redacts these configured secrets (`(name, value)`
/// pairs, as the log's redactor takes them). Once: a second call is ignored.
pub fn set_secrets(secrets: &[(String, String)]) {
    let _ = REDACTOR.set(Redactor::new(secrets));
}

/// A source file as the hook prints it: from the last `src` component on,
/// with `/` as the separator, or the file name when there is no `src`
/// component. Either separator splits (a Windows build's path has `\\`).
pub fn crate_relative(file: &str) -> String {
    let parts: Vec<&str> = file.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    match parts.iter().rposition(|p| *p == "src") {
        Some(i) if i + 1 < parts.len() => parts[i..].join("/"),
        _ => parts.last().copied().unwrap_or("").to_owned(),
    }
}

/// The hook's line for a panic with `message` in `thread` at `location`
/// (file and line): one JSON object, the shape of the log's lines.
pub fn line(
    binary: &str,
    thread: Option<&str>,
    message: &str,
    location: Option<(&str, u32)>,
    redactor: Option<&Redactor>,
) -> String {
    let location = location
        .map(|(file, line)| bounded_message(&format!("{}:{line}", crate_relative(file)), redactor));
    serde_json::json!({
        "level": "ERROR",
        "fields": {
            "message": "a panic of mimlys was not contained",
            "binary": binary,
            "thread": bounded_message(thread.unwrap_or("unnamed"), redactor),
            "location": location,
            "panic_message": bounded_message(message, redactor),
        },
    })
    .to_string()
}
