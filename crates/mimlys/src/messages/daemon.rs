//! The daemon's words (external design §19.5, §20; REQ-SEC-016, REQ-CLI-008): each line of §20's
//! rows for the daemon, and the lines of `mimlys daemon`. They name the thing and what to do next.

use crate::daemon::holder::Untold;
#[cfg(unix)]
use crate::daemon::socket::{Fault, SocketError};

/// A socket, its directory or its peer that cannot be used: refused before anything was sent or
/// read (§20: "a peer of another user, or a socket directory that is not the user's own, mode
/// 0700"; "a path past the platform's limit").
#[cfg(unix)]
pub fn daemon_socket_refused(error: &SocketError) -> String {
    let what = |fault: &Fault, thing: &str| match fault {
        Fault::Missing => format!("{thing} is not there"),
        Fault::Link => format!("{thing} is a symbolic link"),
        Fault::WrongKind => format!("{thing} is not what it should be (a directory, or a socket)"),
        Fault::OtherUser => format!("{thing} belongs to another user"),
        Fault::Mode(mode) => format!(
            "{thing} has mode {mode:04o}, not the {} the daemon's socket needs",
            if thing.starts_with("the socket's directory") {
                "0700"
            } else {
                "0600"
            }
        ),
    };
    match error {
        SocketError::PathTooLong { path, len } => format!(
            "the daemon's socket path {} is {len} bytes, past the {} this platform allows for a Unix socket; it is never shortened. Use a shorter runtime directory (`XDG_RUNTIME_DIR` on Linux)",
            path.display(),
            crate::daemon::socket::SUN_PATH_MAX
        ),
        SocketError::Directory { path, fault } => format!(
            "{}: {}; mimlys will not use it, and nothing was sent or read: remove it, or make it your own with mode 0700, then run the command again",
            path.display(),
            what(fault, "the socket's directory")
        ),
        SocketError::File { path, fault } => format!(
            "{}: {}; mimlys will not use it, and nothing was sent or read: remove the file (the daemon makes it again when it starts), then run the command again",
            path.display(),
            what(fault, "the socket")
        ),
        SocketError::Peer { uid } => format!(
            "the process at the other end of the daemon's socket belongs to another user (uid {uid}); nothing was sent or read"
        ),
        SocketError::Io { what, kind } => {
            format!("the daemon's socket cannot be used: {what} failed ({kind})")
        }
    }
}

/// A pipe or its peer that cannot be used: refused before anything was sent or read (§20: "a peer
/// of another user").
#[cfg(windows)]
pub fn daemon_socket_refused(error: &crate::daemon::pipe::SocketError) -> String {
    use crate::daemon::pipe::SocketError;
    match error {
        SocketError::Peer { user } => format!(
            "the process at the other end of the daemon's pipe belongs to another user ({user}); nothing was sent or read"
        ),
        SocketError::Io { what, kind } => {
            format!("the daemon's pipe cannot be used: {what} failed ({kind})")
        }
    }
}

/// What a client says of a process of another account at the daemon's address (§20: "a peer of another user"; handoff
/// 018a-5): mimlys refuses to talk to it, on purpose, and says who it is where the system says. It
/// names no command that would help: restarting the user's own daemon does not change who answers
/// at this address.
pub fn daemon_peer_refused(account: &str) -> String {
    format!(
        "a process of another account ({account}) is at this daemon's address, and mimlys will not talk to it; nothing was sent or read. It is not your own daemon, so nothing you start or stop changes it: ask whoever runs this machine which account that is"
    )
}

/// A client and a daemon of different runtime versions refuse each other at the hello (§20).
pub fn daemon_version_refused(client: &str, daemon: &str) -> String {
    format!(
        "this mimlys is {client} and the daemon runs {daemon}; they do not talk to each other: run `mimlys daemon restart` to restart it under this version"
    )
}

/// A client whose configuration file hashes differently: what changes state is refused (§20).
pub fn daemon_configuration_differs() -> String {
    "the daemon runs another configuration than this file: a request that changes state is refused until `mimlys daemon restart` makes it read this one; what only reads is not affected".to_owned()
}

/// A client whose secret differs from the daemon's: the reference is named, never the value (§20).
pub fn daemon_secret_differs(reference: &str) -> String {
    format!(
        "the value of `{reference}` is not the one the daemon read at its start: a request that changes state is refused until `mimlys daemon restart` makes it read the current one; what only reads is not affected"
    )
}

/// A request from a process of the daemon's own tree (§20, INV-13).
pub fn daemon_own_tree_refused(pid: u32) -> String {
    format!(
        "refused: process {pid} is in the daemon's own tree (the worker, or a tool server it started); only a client outside it may approve, answer, grant or cancel"
    )
}

/// A client whose process id the system did not give (REQ-SEC-016): without it the daemon cannot
/// tell its own tree (the worker's session, a tool server's) from a client, so it serves none.
pub fn daemon_no_peer_pid_refused() -> String {
    "refused: the system gave no process id for this client, and the daemon cannot tell its own tree (the worker, or a tool server it started) from it; nothing was applied".to_owned()
}

/// A refusal whose word this client does not know (a newer daemon's): the daemon's own message,
/// and the word when it is one a person can read (a short word of letters, digits and `_`; the
/// daemon is the user's own, but what it sends is not echoed unclean).
pub fn daemon_refused_for_another_reason(word: &str, message: &str) -> String {
    let readable = !word.is_empty()
        && word.len() <= 40
        && word
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if readable {
        format!("{message} (the daemon's reason: {word})")
    } else {
        message.to_owned()
    }
}

/// The daemon is stopping, and takes no new request.
pub fn daemon_stopping() -> String {
    "the daemon is stopping and takes no new request, so nothing was done: wait for it to end (`mimlys daemon status` shows it), then run the command again".to_owned()
}

/// What a person does with a daemon that cannot be used, when the message has no step of its own.
pub const DAEMON_NEXT: &str = "`mimlys daemon status` shows what runs for this data directory, and `mimlys daemon restart` starts it again";

/// The words of a daemon that a client cannot use (`unavailable`, `component: "daemon"`; handoff
/// 018a-4): `detail` as it is when it names `mimlys daemon restart` or `mimlys daemon status`, else
/// with [`DAEMON_NEXT`] after it. The one place that makes the message, so that none is without a
/// next step.
pub fn daemon_unusable(detail: &str) -> String {
    if detail.contains("mimlys daemon restart") || detail.contains("mimlys daemon status") {
        detail.to_owned()
    } else {
        format!(
            "{}; {DAEMON_NEXT}",
            detail.trim_end().trim_end_matches(['.', ';', ':'])
        )
    }
}

/// A socket whose daemon is gone (§19.5, §20); said once per command. It does not say that the
/// socket was removed: only who holds the store's lock removes it.
pub const DAEMON_NOT_RUNNING: &str = "daemon not running (it left its socket behind)";

/// [`DAEMON_NOT_RUNNING`], for a command that runs tasks and goes on without a daemon.
pub const DAEMON_NOT_RUNNING_RUNS_EMBEDDED: &str =
    "daemon not running (it left its socket behind); this command runs embedded";

/// What answered at the socket did not greet as a daemon does.
pub fn daemon_hello_failed(why: &str) -> String {
    format!(
        "what answered at the daemon's socket did not greet as a mimlys daemon does ({why}); nothing was sent"
    )
}

/// `daemon start`: the daemon runs.
pub fn daemon_started(version: &str, pid: Option<u32>, socket: &str, was_running: bool) -> String {
    let who = pid.map_or_else(
        || "the daemon".to_owned(),
        |p| format!("the daemon (pid {p})"),
    );
    if was_running {
        format!("{who} is running already (mimlys {version}), at {socket}")
    } else {
        format!("{who} started (mimlys {version}), serving at {socket}")
    }
}

/// `daemon start`: the process ended before it answered.
pub fn daemon_did_not_start(code: Option<i32>, said: &str, log: &std::path::Path) -> String {
    let code = code.map_or_else(|| "a signal".to_owned(), |c| format!("code {c}"));
    if said.is_empty() {
        format!(
            "the daemon did not start: its process ended with {code}; its log is {}",
            log.display()
        )
    } else {
        format!("the daemon did not start: {said}")
    }
}

/// A client of `serve = "on_demand"` started a daemon, said once (external design §19.5): its
/// process, what it does, when it goes, and how to end it.
pub fn daemon_started_on_demand(pid: u32, idle: &str) -> String {
    format!(
        "started a daemon for this data directory (pid {pid}, `[runtime] serve = \"on_demand\"`): it runs the tasks of every command of yours, and ends by itself after {idle} with nothing to do (`mimlys daemon stop` ends it now)"
    )
}

/// A client of `serve = "on_demand"` waits for a store that another process holds (a daemon that
/// is starting, or a runtime of an embedded command), said once.
pub fn daemon_waiting_for_the_store(holder: &str) -> String {
    format!(
        "waiting for the store, which another process holds, to be served by a daemon ({holder}); this command does not run embedded under `serve = \"on_demand\"`"
    )
}

/// A client of `serve = "on_demand"` that waited for LIM-O23 and found the store still held by a
/// process that is not a daemon that answers: the command fails, and does not run embedded.
pub fn daemon_on_demand_store_held(holder: &str) -> String {
    format!(
        "the daemon did not start: the store is held by another process that is not a daemon ({holder}); under `serve = \"on_demand\"` this command does not run embedded: wait for it, or end it, and run the command again"
    )
}

/// `daemon start`: no answer within LIM-O23.
pub fn daemon_start_timed_out(ms: u64, log: &std::path::Path) -> String {
    format!(
        "the daemon did not answer within {} s and was stopped; its log is {}",
        ms / 1000,
        log.display()
    )
}

/// `daemon stop`: the daemon ended.
pub fn daemon_stopped(pid: u32) -> String {
    format!("the daemon (pid {pid}) stopped")
}

/// `daemon stop`: a daemon that took the store while the first one was stopping, stopped too.
pub fn daemon_also_stopped(pid: u32) -> String {
    format!(
        "the daemon (pid {pid}) had taken the store while that one was stopping, and is stopped too"
    )
}

/// The process that holds the store, as a stop names it.
fn the_holder(holder: Option<u32>) -> String {
    holder.map_or_else(
        || "a process whose id cannot be read".to_owned(),
        |pid| format!("process {pid}"),
    )
}

/// `daemon stop`: the store's lock was still held when the wait for it ran out (§19.5): the
/// daemons that answered `stop`, none when no daemon answered, and who holds the store, where
/// that can be read.
pub fn daemon_store_still_held(answered: &[u32], holder: Option<u32>) -> String {
    let holder = the_holder(holder);
    let after = if answered.is_empty() {
        "and no daemon answered `stop`".to_owned()
    } else {
        let answered = answered
            .iter()
            .map(|pid| format!("pid {pid}"))
            .collect::<Vec<_>>()
            .join(", ");
        format!("after `stop` was answered ({answered})")
    };
    format!(
        "the store is still held by {holder} {after}, so mimlys does not say that no daemon runs: wait for that process to end, or end it, and run `mimlys daemon status`"
    )
}

/// A command that met a daemon as it ends, or one that holds the store and answers nobody yet,
/// and waits for it (§19.5).
pub const DAEMON_WAITED_FOR: &str =
    "a daemon holds the store and takes no request now (it is starting or ending): waiting for it";

/// `daemon stop`: no daemon runs, and the store is held by something that is none (§19.5).
pub fn daemon_none_to_stop_store_held(holder: u32) -> String {
    format!(
        "{DAEMON_NONE_TO_STOP}; the store is held by {}, a command that runs embedded, which `daemon stop` does not end",
        the_holder(Some(holder))
    )
}

/// What could not be told of who holds the store (§19.5, "A holder that cannot be told is not
/// taken for something else").
fn untold_words(why: Untold) -> &'static str {
    match why {
        Untold::Lock => "the store's lock could not be tested",
        Untold::Record => "the record of the process that holds the store could not be read",
        Untold::Registry => "the registry of daemons could not be read",
    }
}

/// `daemon start` whose daemon lost the store to a holder that could not be told, past LIM-O23:
/// it was waited for as a daemon is, and the start does not say that something else holds the
/// store, which was not read.
pub fn daemon_start_holder_untold(ms: u64, why: Untold) -> String {
    format!(
        "the daemon did not start: the store is held, and for {} s it could not be told by what ({}), so it was waited for as a daemon is and is not said to be another process's; `mimlys daemon status` shows what runs for this data directory, and the command can be run again",
        ms / 1000,
        untold_words(why)
    )
}

/// `daemon stop` (and `restart`) that found no daemon answering, with the store held by what
/// could not be told: it does not say that no daemon runs.
pub fn daemon_stop_holder_untold(why: Untold) -> String {
    format!(
        "whether a daemon holds the store could not be told ({}), so mimlys does not say that no daemon runs: run `mimlys daemon status`, then `mimlys daemon stop` again",
        untold_words(why)
    )
}

/// `daemon stop`: a task it paused, and how to resume it.
pub fn daemon_paused(task_id: &str) -> String {
    format!("paused task {task_id} at its boundary; resume it with `mimlys task resume {task_id}`")
}

/// `daemon stop`: a task that waited in line and did not start.
pub fn daemon_queued_not_started(task_id: &str) -> String {
    format!(
        "task {task_id} waited in line and did not start; start it with `mimlys task resume {task_id}`"
    )
}

/// `daemon stop` and `daemon status`: a task that no step runs, which the stop could not pause
/// (external design §19; handoffs 018b-8 and 018b-9). It is `running` in the store, with the
/// failure of its step.
pub fn daemon_stalled(task_id: &str, error: &str) -> String {
    format!(
        "task {task_id} is stalled: no step runs it ({error}); it stays `running`, and the next start recovers it"
    )
}

/// `daemon restart`: what the new daemon's start made of a task the stop found stalled, after the
/// start's line (external design §19; handoff 018b-10). `state` is the words `task show` uses,
/// read from the store after the start.
pub fn daemon_stalled_now(task_id: &str, state: &str) -> String {
    format!("task {task_id}, stalled before the restart, is now {state}")
}

/// `daemon restart`: the start drove the task it recovered, and its step failed again: it is
/// `running` in the store and no step runs it (handoff 018b-11). `state` is the words `task show`
/// uses, and the clause is the one its `stalled` line says.
pub fn daemon_stalled_again_now(task_id: &str, state: &str, error: &str) -> String {
    format!(
        "task {task_id}, stalled before the restart, is now {state}, and stalled again: no step runs it ({error}); it stays `running`, and the next start recovers it"
    )
}

/// `daemon restart`, on standard error: the state of a task the stop found stalled could not be
/// read after the start. The restart goes on.
pub fn daemon_stalled_unread(task_id: &str, why: &str) -> String {
    format!(
        "task {task_id}, stalled before the restart, could not be read after the start: {why}; see `mimlys task show {task_id}`"
    )
}

/// `daemon stop` waits for an action that cannot be undone (external design §19.5): which action
/// of which task, why it is waited for, and until when at the latest (its own deadline, within the
/// stop's own limit).
pub fn daemon_stop_waits(
    task_id: &str,
    tool: &str,
    effect: mimlys_core::action::EffectKind,
    until: &str,
) -> String {
    let why = super::why_it_cannot_be_undone(effect)
        .unwrap_or("mimlys cannot tell whether it can be undone");
    format!(
        "the daemon is stopping and waits for {tool}, an action of task {task_id}, to finish: {why}; it waits until {until} at the latest, and the task pauses when it is done"
    )
}

/// `daemon stop`: the wait for an action that cannot be undone ended, and the action finished.
pub fn daemon_stop_wait_finished(task_id: &str, tool: &str) -> String {
    format!("the wait for {tool}, an action of task {task_id}, is over: it finished")
}

/// `daemon stop`: the wait ended and the action did not finish: the daemon ended at its limit, so
/// what the action did is unknown (REQ-CLI-005).
pub fn daemon_stop_wait_gave_up(task_id: &str, tool: &str) -> String {
    format!(
        "the wait for {tool}, an action of task {task_id}, is over: it had not finished when the daemon ended, so what it did is unknown; check before you resume (`mimlys task show {task_id}`)"
    )
}

/// `model probe` through a daemon that runs a task: one task runs at a time (LIM-X1), the probe's
/// own included, so it is refused, naming the task that runs and what to do.
pub fn daemon_probe_refused_for_task(task_id: &str) -> String {
    format!(
        "task {task_id} is running in the daemon, and one task runs at a time (LIM-X1), the probe's included: run the probe when it has stopped (`mimlys task pause {task_id}` pauses it at its next boundary)"
    )
}

/// `daemon restart`: a task that waited in line, put back in it.
pub fn daemon_back_in_line(task_id: &str, behind: Option<&str>) -> String {
    match behind {
        Some(behind) => format!("task {task_id} is back in line, behind task {behind}"),
        None => format!("task {task_id} is back in line and starts now"),
    }
}

/// `daemon restart`: a task that waited in line that could not be put back.
pub fn daemon_not_back_in_line(task_id: &str, why: &str) -> String {
    format!(
        "task {task_id} was not put back in line: {why}; start it with `mimlys task resume {task_id}`"
    )
}

/// `daemon stop` with no daemon.
pub const DAEMON_NONE_TO_STOP: &str = "no daemon is running";

/// `daemon restart`: a task the stop paused, resumed.
pub fn daemon_resumed(task_id: &str) -> String {
    format!("resumed task {task_id}")
}

/// `daemon restart`: a task the stop paused that could not be resumed.
pub fn daemon_not_resumed(task_id: &str, why: &str) -> String {
    format!("task {task_id} was not resumed: {why}; resume it with `mimlys task resume {task_id}`")
}

/// `daemon status` with no daemon.
pub fn daemon_none_for(data_dir: &str) -> String {
    format!("no daemon is running for {data_dir}")
}

/// `daemon status` beside a daemon that holds the store and gives no status (§19.5, "What
/// reports, never waits").
pub fn daemon_silent(pid: u32, data_dir: &str) -> String {
    format!("a daemon (pid {pid}) holds {data_dir} and does not answer: it is starting or ending")
}

/// `status`'s mode line for the same.
pub fn mode_silent(pid: u32) -> String {
    format!("mode: served by a daemon (pid {pid}) that does not answer: it is starting or ending")
}

/// `daemon status`: the lines, and, in `status`, the first of them.
pub fn daemon_status_lines(
    status: &crate::daemon::wire::DaemonStatus,
    same_configuration: bool,
) -> Vec<String> {
    let mut lines = vec![
        format!(
            "daemon: pid {}, mimlys {}, up {} s (since {})",
            status.pid, status.runtime_version, status.uptime_secs, status.started_at
        ),
        format!(
            "{}: {}",
            if cfg!(windows) { "pipe" } else { "socket" },
            status.socket
        ),
        format!(
            "configuration: {}{}",
            &status.config_hash[..12.min(status.config_hash.len())],
            if same_configuration {
                ""
            } else {
                " (this file differs: `mimlys daemon restart` applies it)"
            }
        ),
        format!(
            "clients: {} (processes, counted by the peer's pid; {} connections open)",
            status.clients, status.connections
        ),
        format!(
            "tasks: {} running, {} queued, {} waiting for you",
            status.running.len(),
            status.queued.len(),
            status.waiting_user.len()
        ),
    ];
    for id in &status.running {
        lines.push(format!("  running {id}"));
    }
    for (id, line) in &status.queued {
        lines.push(format!(
            "  {}",
            daemon_queued_line(
                &id.to_string(),
                &line.behind.to_string(),
                &line.running_since.to_rfc3339()
            )
        ));
    }
    for id in &status.waiting_user {
        lines.push(format!("  waiting for you {id}"));
    }
    // A task no step runs: the words of `daemon stop` (handoff 018b-9).
    for task in &status.stalled {
        lines.push(format!("  {}", daemon_stalled(&task.task_id, &task.error)));
    }
    lines.push(format!(
        "idle exit: {}",
        status.idle_secs.map_or_else(
            || "never".to_owned(),
            |s| format!("after {s} s with nothing to do")
        )
    ));
    lines.push(format!("log: {}", status.log));
    lines
}

/// A task that waits in line (external design §19.5): what it waits behind.
pub fn daemon_queued_line(task_id: &str, behind: &str, since: &str) -> String {
    format!("task {task_id}: queued behind task {behind}, running since {since}")
}

/// `status`: the mode in force, served by a daemon.
pub fn mode_served(pid: u32, version: &str, socket: &str) -> String {
    format!("mode: served by the daemon (pid {pid}, mimlys {version}) at {socket}")
}

/// A request that never left for the daemon, which was gone (external design §19.5): nothing was
/// done.
pub fn daemon_not_sent(detail: &str) -> String {
    format!(
        "the request was not sent to the daemon ({detail}), so nothing was done by it: it can be run again; {DAEMON_NEXT}"
    )
}

/// The same, of a later request of a command that had sent a change already: the command did
/// something, and running it again would do it again.
pub fn daemon_not_sent_after_a_change(first: &str) -> String {
    format!(
        "{first}\nwhat the command had done before that request stands: `mimlys task list` shows it, so look before you run the command again"
    )
}

/// A request that was sent and whose answer was lost (external design §19.5): it may have taken
/// effect, `shows` tells, and it is not run again by itself.
pub fn daemon_answer_lost(detail: &str, shows: &str) -> String {
    format!(
        "the request was sent to the daemon and its answer was lost ({detail}): it may have taken effect, and it is not run again by itself; `{shows}` shows whether it did; {DAEMON_NEXT}"
    )
}

/// A command that follows a task of a daemon, and the daemon ended while the store still has the
/// task `running` (RFC 020, Amendment 1: a daemon ends at once after a defect of mimlys; a
/// daemon that was killed is the same): the follower is told, and does not wait for a daemon that
/// is not there.
pub fn daemon_ended_under_a_follower(shows: &str) -> String {
    format!(
        "the daemon ended while this command followed the task, which the store still has `running`; `{shows}` shows it; the next mimlys command, or `mimlys daemon start`, recovers it"
    )
}

/// What `daemon_not_sent` says of a daemon that `serve = "on_demand"` started for this command
/// and that was gone before the command could use it.
pub const DAEMON_STARTED_AND_GONE: &str = "the daemon this command started ended before it could be used, as a `mimlys daemon stop` in progress ends it";

/// `toolchain revoke --all` through a daemon, and the connection broke before the answer. It is
/// not sent again (the daemon stops as it runs it), and it is safe to run again: it removes
/// exactly what is left.
pub fn toolchain_revoke_all_connection_lost(detail: &str) -> String {
    format!(
        "the connection to the daemon was lost while it ran `mimlys toolchain revoke --all` ({detail}); the permissions may or may not be removed: run `mimlys toolchain revoke --all` again, which removes exactly what is left (`mimlys daemon status` shows whether the daemon runs)"
    )
}

/// `--detach` without a daemon (external design §19.5): refused before anything is created.
pub const DETACH_NEEDS_A_DAEMON: &str = "--detach needs a daemon, and none runs for this data directory: start one with `mimlys daemon start`, or leave the command to follow the task";

/// `--detach`: the task goes on in the daemon.
pub fn detached_from(task_id: &str) -> String {
    format!(
        "task {task_id} goes on in the daemon: follow it with `mimlys events {task_id} --follow`, pause it with `mimlys task pause {task_id}`, cancel it with `mimlys task cancel {task_id}`"
    )
}

/// A request that took effect before, and whose task has been deleted since (external design §4).
pub fn applied_earlier_gone(verb: &str, task_id: &str) -> String {
    format!("{verb}: it took effect earlier, and task {task_id} has been deleted since")
}

/// A command that needs the store itself, in a process that does not hold it, reached while the
/// daemon holds it.
pub const NEEDS_THE_STORE_ITSELF: &str =
    "this command needs the store itself, which the daemon holds: run `mimlys daemon stop` first";

/// `status`: the mode in force, embedded.
pub const MODE_EMBEDDED: &str = "mode: embedded (no daemon runs for this data directory)";

/// A command that writes, while a daemon holds the store (REQ-PERS-014): the holder is named as
/// the daemon, and what to do.
pub fn store_in_use_by_daemon(pid: u32, since: &str) -> String {
    format!(
        "the store is in use by the daemon (pid {pid}) since {since}: this command does not run beside it; the commands that run tasks go through it, and for this one run `mimlys daemon stop` first"
    )
}

/// `status`: a daemon that is there and cannot be used by this client.
pub fn daemon_unreachable(why: &str) -> String {
    format!("daemon: not used ({why})")
}
