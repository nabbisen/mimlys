//! `mimlys`: the commands of external design §19.2 (REQ-CLI-001 … 005).
//! Exit codes: 0 success, 1 runtime or configuration error, 2 usage error.

// No direct print: the output is written in `mimlys::output` only, with its error handled
// (REQ-CLI-009; see `src/lib.rs` and `clippy.toml`).
#![cfg_attr(
    not(test),
    deny(clippy::print_stdout, clippy::print_stderr, clippy::disallowed_methods)
)]
#![cfg_attr(
    test,
    allow(clippy::print_stdout, clippy::print_stderr, clippy::disallowed_methods)
)]

use clap::Parser;
use mimlys::app::{App, AppError, Component, Fault, ReadApp};
use mimlys::cli::{
    Cli, Command, DaemonCommand, InterpretersCommand, ModelCommand, NewArgs, RuntimeCommand,
    TaskCommand, ToolchainCommand,
};
use mimlys::client::{NotSent, after_not_sent};
use mimlys::config::Config;
use mimlys::output::Output;
use mimlys::prompt::{StdinLines, Terminal};
use mimlys::{commands, logging};
use mimlys_core::runtime::RuntimeError;
use std::io::IsTerminal;
use std::process::ExitCode;

/// The stack of the thread that runs the command, in bytes.
///
/// The commands' futures are large and the runtime polls them on the calling
/// thread (`block_on`), and the parse of the command line is large too in a
/// debug build, so the stack the operating system gives the main thread (1 MiB
/// on Windows, usually 8 MiB on Linux and macOS) is not a bound the code should
/// rest on. Measured on Linux in a debug build, the heaviest path of the tests
/// (`m5_mcp`, the restarts of an MCP server) needs about 985 KiB: it fails at
/// 980 KiB and passes at 990. 8 MiB is more than eight times that. A stack is
/// address space reserved up front and committed page by page as it is used, so
/// the size costs nothing until it is touched. A debug build can run the
/// thread on less (`command_stack_bytes`), which the tests use to keep that
/// margin: they run at a quarter, 2 MiB.
const RUNTIME_STACK_BYTES: usize = 8 * 1024 * 1024;

/// The stack of the command thread as this process uses it.
///
/// A debug build reads `MIMLYS_DEBUG_STACK_DIVISOR` (a whole number from 1 to
/// 1024) and gives the thread `RUNTIME_STACK_BYTES` divided by it. The test
/// harness sets 4, so that a growth of the heaviest path past a quarter of the
/// stack fails in CI before it can fail anywhere else, and the stack itself
/// keeps a margin of four over what the tests accept. A release build does not
/// read the variable (the code is not compiled), and a value outside the range
/// is ignored: the full stack.
fn command_stack_bytes() -> usize {
    #[cfg(debug_assertions)]
    if let Some(divisor) = std::env::var("MIMLYS_DEBUG_STACK_DIVISOR")
        .ok()
        .and_then(|text| text.trim().parse::<usize>().ok())
        .filter(|n| (1..=1024).contains(n))
    {
        return RUNTIME_STACK_BYTES / divisor;
    }
    RUNTIME_STACK_BYTES
}

fn main() -> ExitCode {
    // REQ-CONF-012: first thing, before any thread exists (the async runtime
    // below starts them). Fail closed: the guarantee is stated in the book.
    if let Err(e) = mimlys_exec::confine::harden_process() {
        mimlys::output::diag(format!("mimlys: cannot mark the process non-dumpable: {e}"));
        return ExitCode::from(1);
    }
    // REQ-SEC-011: replaces the default hook, whose message goes to standard
    // error unredacted. The secrets are added once the configuration loaded.
    mimlys_exec::panic_hook::install("mimlys");
    // Everything else runs on a thread with the stack stated above, and `main`
    // returns its exit code. The thread is named `main`: it is the program's
    // main flow, and the panic hook's line names the thread that panicked.
    let spawned = std::thread::Builder::new()
        .name("main".into())
        .stack_size(command_stack_bytes())
        .spawn(run_process);
    match spawned {
        // The thread owns the runtime and everything the command opened: they
        // are dropped on it, before `join` returns, as they were in `main`.
        Ok(thread) => match thread.join() {
            Ok(code) => code,
            // A panic ended the thread; the hook has written its line. The
            // code is the one Rust gives a panic on the main thread.
            Err(_) => ExitCode::from(101),
        },
        Err(e) => {
            Output::new(false).error(&AppError::Io {
                detail: format!("cannot start the main thread: {e}"),
                fault: Fault::Internal,
            });
            ExitCode::from(1)
        }
    }
}

/// Parses the command line and runs the command on a new runtime, which this
/// thread drives. Returns the exit code.
fn run_process() -> ExitCode {
    // A usage error or `--help` ends the process here, as before.
    let cli = Cli::parse();
    let out = Output::new(cli.json);
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            out.error(&AppError::Io {
                detail: format!("cannot start the async runtime: {e}"),
                fault: Fault::Internal,
            });
            return ExitCode::from(1);
        }
    };
    let code = match runtime.block_on(run(cli, &out)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            out.error(&e);
            ExitCode::from(1)
        }
    };
    // A reader that has gone is not a failure (REQ-CLI-009): the exit code is the work's. A write
    // that failed for another reason (a full disk) is said once, on standard error, and a command
    // whose output did not arrive does not end in success.
    match mimlys::output::write_failure() {
        Some(detail) => {
            mimlys::output::diag(mimlys::messages::error_line(
                "internal",
                &mimlys::messages::cannot_write_output(&detail),
            ));
            ExitCode::from(1)
        }
        None => code,
    }
}

/// A configuration that does not load. `status` still opens with whether a task can run (REQ-CLI-010:
/// `ready: no`, `configuration_invalid`), then ends with the error as every command does, exit
/// code 1; in `--json` the one document is the error with the headline's three fields beside it.
fn invalid_configuration(
    command: &Command,
    path: Option<&std::path::Path>,
    error: mimlys::config::ConfigError,
    out: &Output,
) -> AppError {
    let error = AppError::from(error);
    if !matches!(command, Command::Status { storage: false }) {
        return error;
    }
    let headline = mimlys::readiness::invalid_configuration(path);
    for line in headline.lines() {
        out.line(line);
    }
    let mut report = error.to_json();
    if let (Some(report), Some(fields)) = (report.as_object_mut(), headline.fields().as_object()) {
        report.extend(fields.clone());
    }
    AppError::Partial {
        message: error.to_string(),
        report,
        fault: Fault::InvalidRequest,
    }
}

/// Whether the person can be asked a question: a terminal on standard input and output, and no
/// `--json` (which has no one to ask).
fn can_ask(json: bool) -> bool {
    !json && std::io::stdin().is_terminal() && mimlys::output::stdout_is_terminal()
}

/// The two commands that come before the configuration is read: `init` writes the file that does
/// not exist yet, or refuses the one that does, whether it loads or not; `demo` reads of the
/// configuration only the data directory it names, and works whatever else is wrong with it.
async fn first_hour(cli: &Cli) -> Option<Result<(), AppError>> {
    match &cli.command {
        Command::Demo { yes, keep } => Some(
            commands::demo::run(
                cli.config.as_deref(),
                commands::demo::Options {
                    yes: *yes,
                    keep: *keep,
                    interactive: can_ask(cli.json),
                },
                cli.json,
            )
            .await,
        ),
        Command::Init {
            engine,
            url,
            model,
            yes,
        } => {
            let engine = engine.as_deref().map(|word| match word {
                "llama-server" => commands::init::Engine::LlamaServer,
                "ollama" => commands::init::Engine::Ollama,
                _ => commands::init::Engine::Other,
            });
            Some(
                commands::init::run(
                    cli.config.as_deref(),
                    commands::init::Options {
                        engine,
                        url: url.clone(),
                        model: model.clone(),
                        yes: *yes,
                        interactive: can_ask(cli.json),
                    },
                    cli.json,
                )
                .await,
            )
        }
        _ => None,
    }
}

async fn run(cli: Cli, out: &Output) -> Result<(), AppError> {
    if let Some(result) = first_hour(&cli).await {
        return result;
    }
    let located = Config::locate(cli.config.as_deref());
    let loaded = match Config::load(located.as_deref()) {
        Ok(loaded) => loaded,
        Err(e) => {
            return Err(invalid_configuration(
                &cli.command,
                located.as_deref(),
                e,
                out,
            ));
        }
    };
    mimlys_exec::panic_hook::set_secrets(&loaded.secrets);
    // Debug builds only (REQ-SEC-011's test): a panic after the configuration
    // loaded, whose message is the variable's text.
    #[cfg(debug_assertions)]
    if let Ok(text) = std::env::var("MIMLYS_DEBUG_PANIC_AFTER_CONFIG") {
        panic!("{text}");
    }
    // The daemon's own process logs to its file, which it opens itself.
    let daemon_process = matches!(
        &cli.command,
        Command::Daemon(DaemonCommand::Start {
            foreground: true,
            ..
        })
    );
    if !daemon_process && let Some(warning) = logging::init(&loaded.config.logging, &loaded.secrets)
    {
        mimlys::output::diag(warning);
    }
    if let Command::Check = &cli.command {
        return commands::check::run(&loaded, out);
    }
    if let Command::Daemon(daemon) = cli.command {
        return run_daemon(daemon, loaded, out).await;
    }
    // The registry of the user's runtimes belongs to no store: no app is opened for it.
    if let Command::Runtime(RuntimeCommand::Reap) = &cli.command {
        return commands::runtime::reap(out);
    }
    // REQ-PERS-013: a command that only reads opens the store as a reader,
    // without the lock, and runs no recovery, reaping or migration. It cannot
    // call a writing method: its handle has none.
    if let Some(read) = ReadCommand::of(&cli.command) {
        let app = ReadApp::open(loaded)?;
        // `promote --patch` plans a promotion: of a task that holds a word this release does not
        // know, it refuses as the commands that change the task do (REQ-MAIN-006).
        if let Some(task) = changes_task(&cli.command) {
            let id = app.resolve_task(task)?;
            mimlys_core::newer::refuse_if_newer(app.reader.persistence(), id)?;
        }
        return dispatch_read(&app, read, out).await;
    }
    // **A command whose request was never sent did nothing** (§19.5, "What a command says when the
    // daemon goes away under it"): the daemon it was to go to went away first. It is then run as it
    // would have been with no daemon, embedded under `manual`, or with a daemon started under
    // `on_demand`; once, and only while nothing that may change something has left. Under
    // `on_demand`, a daemon that this command started and that went away too is a `daemon stop` in
    // progress: the command fails `not_sent`. A request that was sent is never run again.
    let mut terminal = None;
    let mut again = true;
    loop {
        let routed = route(&loaded, &cli.command)?;
        let started = routed.as_ref().is_some_and(|r| r.started);
        let transport = routed.map(|r| r.transport);
        let result = run_routed(&cli, loaded.clone(), transport.clone(), &mut terminal, out).await;
        let Some(words) = result.as_ref().err().and_then(not_sent) else {
            return result;
        };
        let change_left = transport.is_some_and(|t| t.change_may_have_left());
        match after_not_sent(change_left, started, !again) {
            NotSent::RunAgain => again = false,
            NotSent::Fail => return result,
            NotSent::FailAfterAChange => {
                return Err(AppError::Runtime(RuntimeError::DaemonLost {
                    reason: "not_sent".to_owned(),
                    detail: mimlys::messages::daemon_not_sent_after_a_change(&words),
                }));
            }
        }
    }
}

/// The words of a failure whose request never left for the daemon.
fn not_sent(error: &AppError) -> Option<String> {
    match error {
        AppError::Runtime(RuntimeError::DaemonLost { reason, detail }) if reason == "not_sent" => {
            Some(detail.clone())
        }
        _ => None,
    }
}

/// A command that changes or runs tasks, over the daemon of `served` or, with none, embedded.
/// `terminal` is made at its first use and kept: standard input is read by one thread.
async fn run_routed(
    cli: &Cli,
    loaded: mimlys::config::Loaded,
    served: Option<std::sync::Arc<dyn mimlys::client::Transport>>,
    terminal: &mut Option<Terminal<StdinLines, std::io::Stdout>>,
    out: &Output,
) -> Result<(), AppError> {
    let detach = detach_of(&cli.command);
    if detach && served.is_none() {
        return Err(AppError::Io {
            detail: mimlys::messages::DETACH_NEEDS_A_DAEMON.to_owned(),
            fault: Fault::InvalidRequest,
        });
    }
    // Every writer is refused while another process holds the store, naming it (LIM-O3): the
    // refusal is made where the store is opened (`App::open`), by one function.
    let mut app = match served {
        Some(transport) => App::open_served(loaded, transport, None)?,
        None => {
            let app = App::open(loaded)?;
            // The store's lock is ours: a dead daemon's socket can be removed (§19.5). A command
            // that fails to take the lock leaves it.
            app.remove_stale_socket();
            app
        }
    };
    app.detach = detach;
    // A task runs on the backend named `default`, and no command picks another when there is
    // none (REQ-CFG-007; RFC 015, Amendment 1): this is said before anything is created or run.
    // Every command that can lead to a step says it, `grant` and `revoke` included (`Steps`).
    let steps = Steps::of(&cli.command);
    if steps.needs_default() {
        app.loaded.config.default_backend()?;
    }
    // A command that would change or run a task refuses a task that holds a word a newer release
    // wrote and this one does not know, before it asks, contacts a backend or writes anything
    // (REQ-MAIN-006; external design §22). The commands are those of `changes_task`. It follows the
    // check that a backend named `default` exists, which is the configuration's, and comes before
    // the one that it can answer, which is not a reason to answer for a task that is refused.
    if let Some(task) = changes_task(&cli.command) {
        let id = app.resolve_task(task)?;
        mimlys_core::newer::refuse_if_newer(app.reader.persistence(), id)?;
    }
    // The backend the task of this command runs on: the one its level's envelope names, found by
    // that name (REQ-TASK-013). A command opens a connection to that backend and to no other.
    let target = target_of(&app, &cli.command);
    let backend = target
        .as_ref()
        .map_or(mimlys::backends::DEFAULT, |t| t.backend.as_str());
    if steps.starts_a_task() {
        app.backend_ready()?;
        if backend != mimlys::backends::DEFAULT {
            app.backend_ready_for(backend)?;
        }
    }
    // REQ-SEC-010: a backend that the start of this command's task is refused is not contacted,
    // not even to be probed; the command goes on and says why (the creation is refused, or the
    // task halts `policy`).
    let forbidden = start_is_forbidden(&app, &cli.command, backend);
    if steps.contacts_backend()
        && !forbidden
        && let Some(notice) = app.probe_backend_named(backend).await?
    {
        out.line(notice);
    }
    // A creation that starts a task, at any level and with or without `--effort`, is refused
    // when its backend does not answer, before anything is made (REQ-MDL-010; external design
    // §20).
    if steps.contacts_backend()
        && !forbidden
        && let Some(target) = &target
        && target.refuses_unreachable()
        && let Some(probe) = app.backend_probe_of(backend)
        && !probe.reachable
        && let Some(creation) = target.creation
    {
        return Err(AppError::Io {
            detail: mimlys::messages::level_backend_unreachable(
                creation
                    .backend_chosen_by_level
                    .then(|| creation.level.name()),
                backend,
                app.loaded
                    .config
                    .backend(backend)
                    .ok()
                    .and_then(|section| section.url.as_deref()),
                probe.detail.as_deref().unwrap_or("no answer"),
            ),
            fault: Fault::Unavailable(Component::ModelBackend),
        });
    }
    // A context below the need is a warning on standard error, never an error:
    // the run goes on (REQ-MDL-003).
    if steps.contacts_backend()
        && let Some(warning) = app.context_warning_for(backend)
    {
        mimlys::output::diag(warning);
    }
    // A backend that serves another model than the task last ran with: the task goes on, and
    // the start says both models (external design §20).
    if let Some(task) = target.as_ref().and_then(|t| t.task.as_ref())
        && let Ok(Some(change)) = app.client.model_change(task.task_id)
    {
        // Said once per command (external design §20): the follower says it from the event only
        // when this did not.
        mimlys::output::model_changed_notice(&change.backend, &change.was, &change.now);
    }
    let interactive =
        !cli.json && std::io::stdin().is_terminal() && mimlys::output::stdout_is_terminal();
    // Standard input is read on a thread of its own, so that a stop signal at a
    // prompt ends the wait (REQ-CLI-005).
    let terminal = terminal.get_or_insert_with(|| Terminal::on_standard_streams(interactive));
    let result = dispatch(&app, cli.command.clone(), terminal, out).await;
    let closed = app.close();
    result.and(closed)
}

/// `--detach`: return when the task is running, without following it.
fn detach_of(command: &Command) -> bool {
    match command {
        Command::Run(args) => args.detach,
        Command::Task(TaskCommand::New { args, .. }) => args.detach,
        Command::Task(TaskCommand::Resume { detach, .. })
        | Command::Approve { detach, .. }
        | Command::Reject { detach, .. }
        | Command::Answer { detach, .. } => *detach,
        _ => false,
    }
}

/// Whether a command that finds no daemon starts one under `serve = "on_demand"`: every one that
/// goes through the control API, and `model probe`. Not `toolchain grant` and `toolchain revoke`:
/// they are requests a daemon runs when one holds the store (REQ-PERS-014; handoff 014d-5), but
/// a chore on the machine's permissions is no reason to start a process that stays; with no
/// daemon they run embedded, as ever.
fn starts_a_daemon(command: &Command) -> bool {
    !matches!(
        command,
        Command::Toolchain(ToolchainCommand::Grant { .. } | ToolchainCommand::Revoke { .. })
    )
}

/// Where a command's requests go: the transport to the daemon, and whether this command started
/// that daemon.
struct Routed {
    transport: std::sync::Arc<dyn mimlys::client::Transport>,
    started: bool,
}

/// The transport to the daemon of this store, when one runs and serves the command; an error
/// when one runs and refuses this client (another version).
fn route(loaded: &mimlys::config::Loaded, command: &Command) -> Result<Option<Routed>, AppError> {
    use mimlys::daemon::command as lifecycle;
    let on_demand = loaded.config.runtime.serve == mimlys::config::ServeMode::OnDemand
        && starts_a_daemon(command);
    // A dead daemon's socket is said, with "runs embedded" only for a command that goes on so.
    let gone = if on_demand || detach_of(command) {
        lifecycle::Gone::Say
    } else {
        lifecycle::Gone::SayRunsEmbedded
    };
    // A daemon met while it ends is no failure (§19.5): under `on_demand` another is started,
    // whose start waits for the store; otherwise this command waits for it to end, and goes on as
    // with no daemon.
    let mut met_ending = false;
    let found = if on_demand {
        lifecycle::find(loaded, gone)?.filter(|daemon| {
            met_ending = lifecycle::is_ending(daemon);
            !met_ending
        })
    } else {
        lifecycle::find_past_an_ending_one(loaded, gone)?
    };
    let mut started = false;
    let daemon = match found {
        Some(daemon) => daemon,
        // No daemon: `manual` (the default) runs embedded; `on_demand` starts one, and a start
        // that fails is the command's failure, never a silent run of another mode (§19.5).
        None if on_demand => {
            let made = lifecycle::start_on_demand(loaded, met_ending)?;
            started = made.by_this_command;
            made.daemon
        }
        None => return Ok(None),
    };
    if !daemon.usable() {
        // A daemon that is there and that this client cannot use (another version, or a request
        // it refuses): `unavailable`, `component: "daemon"` (handoff 018a-4); a refusal that the
        // daemon makes on purpose, for safety (its own tree, a peer with no process id), is
        // `denied` (handoff 018a-5).
        return Err(daemon.refusal().error());
    }
    drop(daemon);
    let (run_dir, data_dir) = lifecycle::places(loaded)?;
    Ok(Some(Routed {
        transport: mimlys::daemon::transport::Socket::new(run_dir, data_dir, loaded.clone()),
        started,
    }))
}

/// The task a command would change or run, as the user named it (REQ-MAIN-006; handoff 004e,
/// item 2): `resume`, `pause`, `cancel`, `delete`, `approve`, `reject`, `answer`, `grant`,
/// `revoke`, `rollback`, `promote`, and a fork's source (`--from-task`). The list is not kept by
/// hand: this matches **every** command, with no wildcard, so that a command that is added does
/// not compile until it says whether it acts on a task. `prune` acts on many and refuses each
/// task of them that holds such a word itself (`commands::prune`); recovery at the start is the
/// store's (`recover_all_reporting`).
fn changes_task(command: &Command) -> Option<&str> {
    match command {
        Command::Run(args) => args.from_task.as_deref(),
        Command::Task(task) => match task {
            TaskCommand::New { args, .. } => args.from_task.as_deref(),
            TaskCommand::Resume { task, .. }
            | TaskCommand::Pause { task }
            | TaskCommand::Cancel { task }
            | TaskCommand::Delete { task, .. } => Some(task),
            TaskCommand::Show { .. }
            | TaskCommand::List
            | TaskCommand::Prune { .. }
            | TaskCommand::Output { .. } => None,
        },
        Command::Approve { task, .. }
        | Command::Reject { task, .. }
        | Command::Answer { task, .. }
        | Command::Grant { task, .. }
        | Command::Revoke { task, .. }
        | Command::Rollback { task, .. }
        | Command::Promote { task, .. } => Some(task),
        Command::Events { .. }
        | Command::Metrics { .. }
        | Command::Status { .. }
        | Command::Check
        | Command::Demo { .. }
        | Command::Init { .. }
        | Command::Runtime(_)
        | Command::Daemon(_)
        | Command::Model(_)
        | Command::Interpreters(_)
        | Command::Toolchain(_) => None,
    }
}

/// What a command can lead to, as far as the model backend goes (REQ-CFG-007; handoff 015a-5,
/// item 3). A step is driven only by the commands that end in `commands::finish`, which follows a
/// task that is running: `run`, `task new` (without `--hold`), `task resume`, `approve`, `reject`,
/// `answer`, and `grant` and `revoke` (a grant or a revocation that invalidates a pending approval
/// sets the task running). **A task the start's recovery set running (`recovery.auto_resume`) is
/// driven by the daemon at its start** (handoff 018b-11), and by nothing else: `recovery.auto_resume`
/// is a daemon's, and an embedded command's recovery halts the task `recovered` (handoff 018b-12,
/// item 4), so no command meets a recovered task `running`. That is the list of starts of handoff
/// 015a (item 3, and item 3 of 015a-5); it is
/// not kept by hand here: [`Steps::of`] matches **every** command, with no wildcard, so that a command
/// that is added does not compile until it says which it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Steps {
    /// It creates no task and sets none running.
    Never,
    /// It can drive a step (it may set a task running, and it follows one that runs), without
    /// being a start of its own: it needs the backend a task runs on to exist, and contacts none
    /// (`grant`, `revoke`).
    May,
    /// It creates a task and runs no step (`task new --hold`): no backend is contacted, not even
    /// to be probed (external design §20), and the task is created whether or not its backend
    /// answers.
    Creates,
    /// It creates a task and runs it, or sets one running (`run`, `task new`, `task resume`,
    /// `approve`, `reject`, `answer`): the backend is made sure to be able to answer, and probed
    /// first (RFC 008 §4).
    Starts,
}

impl Steps {
    /// What `command` can lead to. No wildcard: see the type.
    fn of(command: &Command) -> Self {
        match command {
            Command::Run(_) => Steps::Starts,
            Command::Task(task) => match task {
                TaskCommand::New { hold: false, .. } | TaskCommand::Resume { .. } => Steps::Starts,
                TaskCommand::New { hold: true, .. } => Steps::Creates,
                TaskCommand::Show { .. }
                | TaskCommand::List
                | TaskCommand::Pause { .. }
                | TaskCommand::Cancel { .. }
                | TaskCommand::Prune { .. }
                | TaskCommand::Output { .. }
                | TaskCommand::Delete { .. } => Steps::Never,
            },
            Command::Approve { .. } | Command::Reject { .. } | Command::Answer { .. } => {
                Steps::Starts
            }
            Command::Grant { .. } | Command::Revoke { .. } => Steps::May,
            Command::Rollback { .. }
            | Command::Promote { .. }
            | Command::Events { .. }
            | Command::Metrics { .. }
            | Command::Status { .. }
            | Command::Check
            | Command::Demo { .. }
            | Command::Init { .. }
            | Command::Runtime(_)
            | Command::Daemon(_)
            | Command::Model(_)
            | Command::Interpreters(_)
            | Command::Toolchain(_) => Steps::Never,
        }
    }

    /// The backend named `default` must exist: a task runs on it, and none other is picked.
    fn needs_default(self) -> bool {
        self != Steps::Never
    }

    /// The backend is probed first, and its context warning is printed. A creation that starts
    /// the task is refused when the backend does not answer; `task new --hold` contacts none.
    fn contacts_backend(self) -> bool {
        self == Steps::Starts
    }

    /// The backend must be able to answer (a fake one needs a script): said here, not at the first
    /// step (CLR-1, CLR-5).
    fn starts_a_task(self) -> bool {
        self == Steps::Starts
    }
}

/// Whether the task this command creates or starts is one the profile forbids the backend for
/// (REQ-SEC-010). An error, or a task that is not there, is "no": the command reports it itself.
fn start_is_forbidden(app: &App, command: &Command, backend: &str) -> bool {
    let named = match command {
        Command::Task(TaskCommand::Resume { task, .. })
        | Command::Approve { task, .. }
        | Command::Reject { task, .. }
        | Command::Answer { task, .. } => Some(task),
        _ => None,
    };
    let forbidden = match named {
        Some(task) => app
            .resolve_task(task)
            .and_then(|id| Ok(app.client.start_refusal(id)?.is_some())),
        None => {
            let profile = match command {
                Command::Run(args) => args.profile.as_deref(),
                Command::Task(TaskCommand::New { args, .. }) => args.profile.as_deref(),
                _ => return false,
            };
            Ok(app
                .client
                .creation_forbidden(profile, backend)
                .unwrap_or(false))
        }
    };
    forbidden.unwrap_or(false)
}

/// The backend the task of this command runs on (REQ-TASK-013): the level's, for a command that
/// creates a task, and the task's own, for a command that sets one running. `None` for any other
/// command, and when the creation is refused already or the task is not there: the command says
/// so itself.
fn target_of(app: &App, command: &Command) -> Option<mimlys::target::Target> {
    use mimlys::target::Target;
    let new = |args: &NewArgs| {
        Target::for_new(
            app,
            args.profile.as_deref(),
            args.effort
                .as_deref()
                .and_then(mimlys_core::effort::EffortLevel::parse),
            args.from_task.as_deref(),
        )
    };
    match command {
        Command::Run(args) => new(args),
        Command::Task(TaskCommand::New { args, .. }) => new(args),
        Command::Task(TaskCommand::Resume { task, .. })
        | Command::Approve { task, .. }
        | Command::Reject { task, .. }
        | Command::Answer { task, .. } => Target::for_task(app, task),
        _ => None,
    }
}

/// The commands that only read (REQ-PERS-013), and what each needs of the
/// command line. `promote --patch` and `rollback --dry-run` are read-only
/// "where they only read": `promote --patch` plans and prints and writes
/// nothing, so it is here; `rollback` has no dry run and always restores, so
/// it is not.
enum ReadCommand {
    Status,
    Storage,
    Events {
        task: Option<String>,
        follow: bool,
        since: u64,
    },
    Metrics {
        task: Option<String>,
    },
    TaskShow {
        task: String,
        arguments: bool,
    },
    TaskList,
    TaskOutput {
        task: String,
        action: Option<String>,
        attempt: Option<u32>,
        which: Option<commands::task_output::Which>,
    },
    ToolchainList,
    PromotePatch {
        task: String,
    },
}

impl ReadCommand {
    /// The read command a parsed command is, if it is one.
    fn of(command: &Command) -> Option<Self> {
        match command {
            Command::Status { storage: false } => Some(Self::Status),
            Command::Status { storage: true } => Some(Self::Storage),
            Command::Events {
                task,
                follow,
                since,
            } => Some(Self::Events {
                task: task.clone(),
                follow: *follow,
                since: *since,
            }),
            Command::Metrics { task } => Some(Self::Metrics { task: task.clone() }),
            Command::Task(TaskCommand::Show { task, arguments }) => Some(Self::TaskShow {
                task: task.clone(),
                arguments: *arguments,
            }),
            Command::Task(TaskCommand::List) => Some(Self::TaskList),
            Command::Task(TaskCommand::Output {
                task,
                action,
                attempt,
                stdout,
                stderr,
                result,
            }) => Some(Self::TaskOutput {
                task: task.clone(),
                action: action.clone(),
                attempt: *attempt,
                which: match (*stdout, *stderr, *result) {
                    (true, _, _) => Some(commands::task_output::Which::Stdout),
                    (_, true, _) => Some(commands::task_output::Which::Stderr),
                    (_, _, true) => Some(commands::task_output::Which::Result),
                    _ => None,
                },
            }),
            Command::Toolchain(ToolchainCommand::List) => Some(Self::ToolchainList),
            Command::Promote {
                task, patch: true, ..
            } => Some(Self::PromotePatch { task: task.clone() }),
            _ => None,
        }
    }
}

async fn dispatch_read(app: &ReadApp, command: ReadCommand, out: &Output) -> Result<(), AppError> {
    match command {
        ReadCommand::Status => commands::status::run(app, out).await,
        ReadCommand::Storage => commands::storage::run(app, out),
        ReadCommand::Events {
            task,
            follow,
            since,
        } => commands::events::run(app, task.as_deref(), since, follow, out).await,
        ReadCommand::Metrics { task } => commands::metrics::run(app, task.as_deref(), out),
        ReadCommand::TaskShow { task, arguments } => {
            commands::task::show(app, &task, arguments, out)
        }
        ReadCommand::TaskList => commands::task::list(app, out),
        ReadCommand::TaskOutput {
            task,
            action,
            attempt,
            which,
        } => commands::task_output::run(
            app,
            &task,
            action.as_deref(),
            attempt,
            which,
            mimlys::output::stdout_is_terminal(),
            out,
        ),
        ReadCommand::ToolchainList => commands::toolchain::list(app, out),
        ReadCommand::PromotePatch { task } => commands::promote::patch(app, &task, out),
    }
}

async fn dispatch(
    app: &App,
    command: Command,
    terminal: &mut dyn mimlys::prompt::Interaction,
    out: &Output,
) -> Result<(), AppError> {
    match command {
        Command::Run(args) => {
            commands::run::run(app, &args.into_new_task(false), terminal, out).await
        }
        Command::Task(task) => match task {
            TaskCommand::New { args, hold } => {
                commands::run::run(app, &args.into_new_task(hold), terminal, out).await
            }
            TaskCommand::Show { .. } | TaskCommand::List | TaskCommand::Output { .. } => {
                unreachable!("routed to the reader by ReadCommand::of")
            }
            TaskCommand::Resume {
                task,
                extend_steps,
                extend_deadline,
                ..
            } => {
                commands::task::resume(
                    app,
                    &task,
                    extend_steps,
                    extend_deadline.as_deref(),
                    terminal,
                    out,
                )
                .await
            }
            TaskCommand::Pause { task } => commands::task::pause(app, &task, out),
            TaskCommand::Cancel { task } => commands::task::cancel(app, &task, out),
            TaskCommand::Prune {
                state,
                older_than,
                audit,
                yes,
            } => commands::prune::run(
                app,
                &state,
                older_than.as_deref(),
                audit,
                yes,
                terminal,
                out,
            ),
            TaskCommand::Delete { task, audit, yes } => {
                commands::task::delete(app, &task, audit, yes, terminal, out)
            }
        },
        Command::Rollback {
            task,
            snapshot,
            promotion,
            yes,
            overwrite_edited,
        } => commands::rollback::run(
            app,
            &task,
            snapshot.as_deref(),
            promotion.as_deref(),
            yes,
            overwrite_edited,
            terminal,
            out,
        ),
        Command::Promote {
            task,
            yes,
            summary,
            patch: false,
        } => commands::promote::run(app, &task, yes, summary, terminal, out),
        Command::Promote { patch: true, .. } => {
            unreachable!("routed to the reader by ReadCommand::of")
        }
        Command::Approve {
            task,
            note,
            approval,
            plan,
            ..
        } => commands::approve::run(app, &task, note, (approval, plan), terminal, out).await,
        Command::Reject {
            task,
            note,
            halt,
            approval,
            plan,
            ..
        } => commands::reject::run(app, &task, note, halt, (approval, plan), terminal, out).await,
        Command::Answer { task, text, .. } => {
            commands::answer::run(app, &task, &text, terminal, out).await
        }
        Command::Grant { task, kind } => {
            commands::grant::run(app, &task, &kind, terminal, out).await
        }
        Command::Revoke { task, grant } => {
            commands::revoke::run(app, &task, &grant, terminal, out).await
        }
        Command::Events { .. }
        | Command::Metrics { .. }
        | Command::Status { .. }
        | Command::Toolchain(ToolchainCommand::List) => {
            unreachable!("routed to the reader by ReadCommand::of")
        }
        Command::Toolchain(ToolchainCommand::Grant { path, yes }) => {
            commands::toolchain::grant(app, &path, yes, terminal, out)
        }
        Command::Toolchain(ToolchainCommand::Revoke { all: true, yes, .. }) => {
            commands::toolchain::revoke_all(app, yes, terminal, out)
        }
        Command::Toolchain(ToolchainCommand::Revoke { path, yes, .. }) => {
            // clap guarantees a path when `--all` is absent.
            commands::toolchain::revoke(app, &path.unwrap_or_default(), yes, terminal, out)
        }
        Command::Interpreters(cmd) => match cmd {
            InterpretersCommand::List => commands::interpreters::list(app, out),
            InterpretersCommand::Install { language, from } => {
                commands::interpreters::install_cmd(app, &language, from.as_deref(), out)
            }
        },
        Command::Model(ModelCommand::Probe { backend }) => {
            commands::model::probe(app, backend.as_deref(), out).await
        }
        Command::Check
        | Command::Demo { .. }
        | Command::Init { .. }
        | Command::Runtime(_)
        | Command::Daemon(_) => {
            unreachable!("handled before the app opens")
        }
    }
}

/// `mimlys daemon …` (RFC 014; external design §19.5): the lifecycle of the daemon, on every
/// platform (a Unix socket on Linux and macOS, a named pipe on Windows).
async fn run_daemon(
    command: DaemonCommand,
    loaded: mimlys::config::Loaded,
    out: &Output,
) -> Result<(), AppError> {
    use mimlys::daemon::command as lifecycle;
    match command {
        DaemonCommand::Start {
            foreground: true,
            detached,
        } => lifecycle::serve_here(loaded, detached).await,
        // These block on the daemon's answers, so they run apart from the executor's threads.
        DaemonCommand::Start { .. } => {
            tokio::task::block_in_place(|| lifecycle::start(&loaded, out))
        }
        DaemonCommand::Stop => tokio::task::block_in_place(|| lifecycle::stop(&loaded, out)),
        DaemonCommand::Restart => tokio::task::block_in_place(|| lifecycle::restart(&loaded, out)),
        DaemonCommand::Status { log } => {
            tokio::task::block_in_place(|| lifecycle::status(&loaded, log, out))
        }
    }
}
