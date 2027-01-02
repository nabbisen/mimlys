//! The command line's grammar, as clap reads it (external design §19.2).
//!
//! It lives in the library, hidden from the documentation, so that a test can walk the same
//! `Cli::command()` the binary parses with (handoff 019c, item 4): every command of the book's
//! reference has an example that runs. Nothing here runs a command; `main.rs` does.

use crate::commands::run::NewTask;
use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "mimlys",
    version,
    about = "A local AI-agent execution and safety runtime: the model proposes, mimlys decides.",
    after_help = "Start here:\n  mimlys demo                          see it work, no model needed\n  mimlys init                          set up your model\n  mimlys run \"<goal>\" --scope <dir>    run a task on a private copy of a project"
)]
pub struct Cli {
    /// Configuration file (else `MIMLYS_CONFIG`, else `mimlys/config.toml` in your configuration
    /// directory when it exists: `~/.config` on Linux, `~/Library/Application Support` on macOS,
    /// `%APPDATA%` on Windows).
    #[arg(long, global = true, value_name = "FILE")]
    pub config: Option<PathBuf>,
    /// Print one JSON value instead of text.
    #[arg(long, global = true)]
    pub json: bool,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Args, Clone)]
pub struct NewArgs {
    /// What the task should achieve.
    pub goal: String,
    /// The project directory (the task works on a private copy); the current directory, or a fork's source scope, by default.
    #[arg(long, value_name = "DIR")]
    pub scope: Option<PathBuf>,
    /// Profile from the policy (default: the policy's default profile).
    #[arg(long, value_name = "NAME")]
    pub profile: Option<String>,
    /// Extra grant, e.g. `tool:write_file`, `host_tool:cargo_test` or `network:example.org:443`; repeatable.
    #[arg(long = "grant", value_name = "KIND:SCOPE")]
    pub grants: Vec<String>,
    /// Step budget within the ceiling.
    #[arg(long, value_name = "N")]
    pub steps: Option<u32>,
    /// Deadline from now, e.g. `30m`, `2h`.
    #[arg(long, value_name = "DURATION")]
    pub deadline: Option<String>,
    /// Completion check: `{"tool": NAME, "arguments": {...}}`.
    #[arg(long, value_name = "JSON")]
    pub completion_check: Option<String>,
    /// Fork: materialize the workspace from this task's snapshot (its scope by default).
    #[arg(long, value_name = "TASK")]
    pub from_task: Option<String>,
    /// Fork: the snapshot to start from (the source's latest by default).
    #[arg(long, value_name = "SNAPSHOT")]
    pub from_snapshot: Option<String>,
    /// The model must plan before it acts; you approve the plan before anything acts.
    #[arg(long)]
    pub plan_first: bool,
    /// The effort level: how much the task may spend (`quick`, `standard` or `deep`; without it,
    /// `standard`, or the level `effort_max` allows if lower; a fork takes its source's). A level
    /// is a budget, never a permission.
    #[arg(long, value_name = "LEVEL", value_parser = ["quick", "standard", "deep"])]
    pub effort: Option<String>,
    /// Return when the task is running, without following it (a daemon runs it; it needs one).
    #[arg(long)]
    pub detach: bool,
}

impl NewArgs {
    pub fn into_new_task(self, hold: bool) -> NewTask {
        NewTask {
            goal: self.goal,
            scope: self.scope.unwrap_or_default(),
            profile: self.profile,
            grants: self.grants,
            steps: self.steps,
            deadline: self.deadline,
            completion_check: self.completion_check,
            hold,
            from_task: self.from_task,
            from_snapshot: self.from_snapshot,
            plan_first: self.plan_first,
            effort: self
                .effort
                .as_deref()
                .and_then(mimlys_core::effort::EffortLevel::parse),
        }
    }
}

#[derive(Subcommand, Clone)]
pub enum Command {
    /// Create and start a task, follow its events, prompt when it waits.
    #[command(
        after_help = "Example:\n  mimlys run \"fix the failing test\" --scope ~/work/myproject"
    )]
    Run(NewArgs),
    /// Task control.
    #[command(subcommand)]
    Task(TaskCommand),
    /// Approve the pending action, or the plan a plan-first task waits for; it goes ahead at once.
    #[command(after_help = "Example:\n  mimlys approve 01a233e5")]
    Approve {
        /// Task id or a unique prefix.
        task: String,
        /// A note for the model, in your own words.
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
        /// Answer only this approval request (its id, or a prefix of four characters or more, as
        /// `task show --json` gives it); refused, deciding nothing, if it is no longer pending.
        #[arg(long, value_name = "ID", conflicts_with = "plan")]
        approval: Option<String>,
        /// Answer only this version of a plan-first task's plan; refused, deciding nothing, if it
        /// is no longer the plan that waits.
        #[arg(long, value_name = "VERSION", conflicts_with = "approval")]
        plan: Option<u32>,
        /// Return when the task is running, without following it (a daemon runs it; it needs one).
        #[arg(long)]
        detach: bool,
    },
    /// Reject the pending action, or the plan a plan-first task waits for.
    Reject {
        /// Task id or a unique prefix.
        task: String,
        /// A note for the model.
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
        /// Halt the task instead of continuing.
        #[arg(long)]
        halt: bool,
        /// Answer only this approval request (its id, or a prefix of four characters or more, as
        /// `task show --json` gives it); refused, deciding nothing, if it is no longer pending.
        #[arg(long, value_name = "ID", conflicts_with = "plan")]
        approval: Option<String>,
        /// Answer only this version of a plan-first task's plan; refused, deciding nothing, if it
        /// is no longer the plan that waits.
        #[arg(long, value_name = "VERSION", conflicts_with = "approval")]
        plan: Option<u32>,
        /// Return when the task is running, without following it (a daemon runs it; it needs one).
        #[arg(long)]
        detach: bool,
    },
    /// Answer the pending question.
    Answer {
        /// Task id or a unique prefix.
        task: String,
        /// The answer.
        text: String,
        /// Return when the task is running, without following it (a daemon runs it; it needs one).
        #[arg(long)]
        detach: bool,
    },
    /// Issue a grant within the ceiling: `tool NAME`, `host_tool NAME`, `network DOMAIN[:PORT]`.
    Grant {
        /// Task id or a unique prefix.
        task: String,
        /// The grant's kind and scope.
        #[arg(required = true, num_args = 1..)]
        kind: Vec<String>,
    },
    /// Revoke a grant.
    Revoke {
        /// Task id or a unique prefix.
        task: String,
        /// Grant id or a unique prefix.
        grant: String,
    },
    /// Restore the workspace to a snapshot (the latest by default), or reverse a promotion.
    Rollback {
        /// Task id or a unique prefix.
        task: String,
        /// Snapshot id or prefix.
        #[arg(long, value_name = "SNAPSHOT")]
        snapshot: Option<String>,
        /// Reverse this promotion from its backup instead.
        #[arg(long, value_name = "PROMOTION", conflicts_with = "snapshot")]
        promotion: Option<String>,
        /// Reverse the promotion without asking (the only way without a terminal).
        #[arg(long, requires = "promotion")]
        yes: bool,
        /// Also overwrite paths edited since the promotion (otherwise they refuse the reversal).
        #[arg(long, requires = "promotion")]
        overwrite_edited: bool,
    },
    /// Write the workspace's changes to the project after showing the diff and asking.
    #[command(
        after_help = "Examples:\n  mimlys promote 01a233e5 --patch    show the change, write nothing\n  mimlys promote 01a233e5            show it, ask, then write it to the project"
    )]
    Promote {
        /// Task id or a unique prefix.
        task: String,
        /// Apply without asking (the only way without a terminal).
        #[arg(long)]
        yes: bool,
        /// List the changes without the text diffs.
        #[arg(long)]
        summary: bool,
        /// Print a unified patch and write nothing.
        #[arg(long, conflicts_with = "yes")]
        patch: bool,
    },
    /// Show events.
    Events {
        /// Task id or a unique prefix; all tasks when absent.
        task: Option<String>,
        /// Keep printing new events.
        #[arg(long)]
        follow: bool,
        /// Start after this position.
        #[arg(long, default_value_t = 0, value_name = "N")]
        since: u64,
    },
    /// Show derived metrics.
    Metrics {
        /// One task only.
        #[arg(long, value_name = "TASK")]
        task: Option<String>,
    },
    /// Show whether a task can run now (`ready:` and `next:`), then the runtime's status; with --storage, what the data directory holds instead.
    #[command(after_help = "Example:\n  mimlys status")]
    Status {
        /// Show the store's path, its filesystem, the bytes by kind and the tasks that hold the most.
        #[arg(long)]
        storage: bool,
    },
    /// Validate the configuration and print it.
    Check,
    /// See mimlys work in a minute, with no model: a task from start to finish in a directory of its own.
    ///
    /// The demo makes a sample project of one file with a spelling mistake, and a store of its own,
    /// under `demo/` in your data directory. A script stands in for the model: it makes a plan,
    /// reads the file, and proposes the corrected file, which stops at the approval card: the demo's
    /// profile asks before a write (yours asks for the tools you list in `approval_tools`). Then
    /// `promote --patch` shows the change and `promote`
    /// writes it into the demo's own project. It reads nothing of your configuration but the data
    /// directory it names, and never your store, your project or your tasks, and it needs no model,
    /// interpreter or network. It removes its directory at the end and says so; `--keep` keeps it
    /// and prints the commands that look at it. It asks you twice (the approval and the promotion):
    /// without a terminal, or with `--json`, add `--yes`, which approves for you and says so.
    #[command(after_help = "Example:\n  mimlys demo\n  mimlys demo --yes --keep")]
    Demo {
        /// Approve the write and the promotion without asking (each says `(approved by --yes)`).
        #[arg(long)]
        yes: bool,
        /// Keep the demo's directory, and print the commands that look at it.
        #[arg(long)]
        keep: bool,
    },
    /// Write a first configuration for a model on this machine.
    ///
    /// With a terminal it asks which engine you run (llama-server, Ollama or another server on
    /// this machine, or none yet), whether to look for it at its address, which model it lists,
    /// whether to install the JavaScript interpreter, and whether to check that the model acts
    /// (`mimlys model probe`). It looks only at loopback addresses, never downloads a model and
    /// never changes a file: one that exists where it would write is named and left alone. The file
    /// is commented, with `config_version = 2`, at the path `check` reads (`--config FILE`, else
    /// `MIMLYS_CONFIG`, else your configuration directory), and mode 0600 on Linux and macOS.
    /// Without a terminal the flags answer: `--engine` (with `--url` for another server or
    /// another port), `--model`, and `--yes` for the rest (looking at the engine, the interpreter,
    /// the probe). With no flags it writes the commented template and says what to fill in.
    #[command(
        after_help = "Examples:\n  mimlys init\n  mimlys init --engine ollama --model qwen2.5:7b --yes"
    )]
    Init {
        /// The engine that runs your model.
        #[arg(long, value_name = "ENGINE", value_parser = ["llama-server", "ollama", "other"])]
        engine: Option<String>,
        /// The engine's address on this machine; the usual one of `--engine llama-server` (port 8080) or `ollama` (port 11434) by default.
        #[arg(long, value_name = "URL")]
        url: Option<String>,
        /// The model's name, as the engine names it (else the one the engine lists).
        #[arg(long, value_name = "NAME")]
        model: Option<String>,
        /// Answer yes to the questions the flags do not answer: looking at the engine, installing the interpreter, checking the model.
        #[arg(long)]
        yes: bool,
    },
    /// The user's runtimes.
    #[command(subcommand)]
    Runtime(RuntimeCommand),
    /// The local daemon: one process per user and data directory that serves its clients over a
    /// Unix socket (Linux and macOS) or a named pipe (Windows).
    #[command(subcommand)]
    Daemon(DaemonCommand),
    /// The models: whether one acts on this machine.
    #[command(subcommand)]
    Model(ModelCommand),
    /// Interpreter builds for `run_script`.
    #[command(subcommand)]
    Interpreters(InterpretersCommand),
    /// The toolchain paths host tools may read (RFC 011).
    #[command(subcommand)]
    Toolchain(ToolchainCommand),
}

#[derive(Subcommand, Clone)]
pub enum DaemonCommand {
    /// Start the daemon, detached: it leads a session of its own and returns once the daemon answers.
    ///
    /// A client that finds a daemon of its data directory sends its requests through it; without
    /// one it runs embedded, as before. The daemon owns the store and runs every client's tasks
    /// in one line. It exits by itself after `[runtime] daemon_idle` with nothing to do.
    Start {
        /// Stay attached to this terminal (for a service manager, or a test).
        #[arg(long)]
        foreground: bool,
        /// What `start` runs in the process it makes: a new session, and the standard streams closed once it listens.
        #[arg(long, hide = true, requires = "foreground")]
        detached: bool,
    },
    /// Stop the daemon: running tasks pause at their next boundary, and are listed with how to resume them.
    Stop,
    /// Stop the daemon, start it again, and resume exactly the tasks the stop paused.
    Restart,
    /// What the daemon is: its process, its socket (a named pipe on Windows), its clients and tasks.
    Status {
        /// Also the last lines of its log.
        #[arg(long, value_name = "LINES", num_args = 0..=1, default_missing_value = "20")]
        log: Option<usize>,
    },
}

#[derive(Subcommand, Clone)]
pub enum RuntimeCommand {
    /// Remove the registry's stale entries (a runtime of yours that ended without returning its slot) and list what was removed.
    ///
    /// Every runtime that takes a slot removes them first, so this is for seeing what a crash left, or for tidying when no runtime is about to start. It opens no store and works while other runtimes run.
    Reap,
}

#[derive(Subcommand, Clone)]
pub enum ModelCommand {
    /// Run one small scripted task against a model and record whether it acts on this machine.
    ///
    /// The probe makes a scope of its own under the data directory with one small file, asks the
    /// model for one small edit with three built-in tools and nothing else, and judges the file
    /// itself: the model's word that it is done is never the verdict. The class is `acts`,
    /// `incomplete` (it proposed an action but did not get there), `plans_only` (it never
    /// proposed one) or `no_structured_call`; `incomplete` and `plans_only` come with how it
    /// ended (`not_finished`, `not_verified`, `asked_user`, `gave_up`). The class is recorded per
    /// backend and shown by `status`. An
    /// engine that cannot be reached is said (`unreachable`), exits 1 and is not recorded. The
    /// probe's task and scope are deleted when it ends. Without a name, every local backend is
    /// probed, one after the other; a remote backend is probed only when you name it, and then
    /// only a fixed mini-task is sent, nothing of yours. It writes, so another runtime that holds
    /// this data directory's store refuses it, naming the holder; a daemon that holds it runs it.
    Probe {
        /// The backend (a name in `[backends]`); every local backend by default.
        backend: Option<String>,
    },
}

#[derive(Subcommand, Clone)]
pub enum ToolchainCommand {
    /// Show the worker's read set and each declared host tool's paths (on Windows: whether each carries the container's permission).
    List,
    /// Windows: grant the worker's AppContainer read access to a toolchain directory, reversibly.
    Grant {
        /// The directory.
        path: String,
        /// Apply without asking.
        #[arg(long)]
        yes: bool,
    },
    /// Windows: remove the permission `toolchain grant` applied to a directory, or with `--all` every permission mimlys or the user added and the container profile (before an uninstall).
    Revoke {
        /// The directory (not with `--all`).
        #[arg(required_unless_present = "all", conflicts_with = "all")]
        path: Option<String>,
        /// Remove every entry of the container (mimlys's own directories included) and delete the profile.
        #[arg(long)]
        all: bool,
        /// Remove without asking.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand, Clone)]
pub enum InterpretersCommand {
    /// Show the configured interpreters and whether they are installed.
    List,
    /// Verify and install an interpreter module (downloads the shipped build without --from).
    Install {
        /// The language, e.g. `javascript`.
        language: String,
        /// A local module file instead of the download.
        #[arg(long, value_name = "FILE")]
        from: Option<PathBuf>,
    },
}

#[derive(Subcommand, Clone)]
pub enum TaskCommand {
    /// Create a task (started unless --hold).
    New {
        #[command(flatten)]
        args: NewArgs,
        /// Create only; start later with `task resume`.
        #[arg(long)]
        hold: bool,
    },
    /// Show a task.
    Show {
        /// Task id or a unique prefix.
        task: String,
        /// Also print every argument of the action waiting for approval, in full.
        #[arg(long)]
        arguments: bool,
    },
    /// List tasks.
    List,
    /// Resume a created, paused or halted task.
    Resume {
        /// Task id or a unique prefix.
        task: String,
        /// The new step limit, above the current one (after a budget halt).
        #[arg(long, value_name = "N")]
        extend_steps: Option<u32>,
        /// The deadline becomes this long from now, e.g. `30m` (after a budget halt).
        #[arg(long, value_name = "DURATION")]
        extend_deadline: Option<String>,
        /// Return when the task is running, without following it (a daemon runs it; it needs one).
        #[arg(long)]
        detach: bool,
    },
    /// Request a pause at the next step boundary.
    Pause {
        /// Task id or a unique prefix.
        task: String,
    },
    /// Cancel a task.
    Cancel {
        /// Task id or a unique prefix.
        task: String,
    },
    /// Delete terminal tasks in bulk: lists them with their footprints, asks once, then deletes each as `task delete` does.
    Prune {
        /// Only these terminal states (comma-separated: completed, failed, cancelled); all three by default.
        #[arg(long, value_delimiter = ',', value_name = "STATES")]
        state: Vec<String>,
        /// Only tasks whose last change is at least this long ago, e.g. `7d`, `12h`.
        #[arg(long, value_name = "DURATION")]
        older_than: Option<String>,
        /// Remove the tasks' events and records too.
        #[arg(long)]
        audit: bool,
        /// Delete without asking (the only way without a terminal).
        #[arg(long)]
        yes: bool,
    },
    /// Show what an action produced, whole: its result, what it printed and what it printed as an error.
    ///
    /// The model reads a cut of a long result and of a long output; mimlys keeps the whole of
    /// each for you, and this command shows it. Without a flag it says what the action has (its
    /// result, its standard output, its standard error) with the size of each, whether the model
    /// read a cut of it, and the flag that shows the whole. A tool that printed more than mimlys
    /// keeps (a script's `output_bytes`, 1 MiB by default; a host tool's 4 MiB) has a whole copy
    /// that is itself a cut of what it printed, the first bytes: the index says so and says how
    /// many it kept; and a copy whose text a redaction made longer than mimlys stores (a secret
    /// printed over and over) is cut at its bound, and the index says that the stored copy is
    /// itself cut. With a flag it prints that copy
    /// alone, exactly as stored (the result as JSON), so that it can be piped; on a terminal a
    /// carriage return that ends no line is shown as `\r`, so that no text can hide what
    /// precedes it on its line, and the last line is ended. The action is the task's latest action that
    /// ran unless you name it (an id, or at least four characters of it); the copy is that of its
    /// latest execution unless you give `--attempt N`, and the index names the attempts the action
    /// has, each as it ended, when it has more than one, so that what an earlier attempt printed can be shown. It is a reader: it works while another mimlys process runs a task. It
    /// refuses, with the reason, an action that never ran, an external tool's standard output or
    /// error (it has none), an attempt the action does not have (`not_found`), and a stream the
    /// model read a cut of whose whole copy is not there (the action ran before 0.12, or
    /// `task delete` removed it).
    Output {
        /// Task id or a unique prefix.
        task: String,
        /// Action id or a unique prefix; the task's latest action that ran by default.
        action: Option<String>,
        /// The attempt (execution) to show, from 1; the latest by default. The index lists them.
        #[arg(long, value_name = "N")]
        attempt: Option<u32>,
        /// Print the whole standard output.
        #[arg(long, group = "copy")]
        stdout: bool,
        /// Print the whole standard error.
        #[arg(long, group = "copy")]
        stderr: bool,
        /// Print the whole result, as JSON.
        #[arg(long, group = "copy")]
        result: bool,
    },
    /// Delete a terminal task's workspace, snapshots and blobs; the audit stays unless --audit.
    Delete {
        /// Task id or a unique prefix.
        task: String,
        /// Remove the task's events and records too.
        #[arg(long)]
        audit: bool,
        /// Delete without asking (the only way without a terminal).
        #[arg(long)]
        yes: bool,
    },
}
