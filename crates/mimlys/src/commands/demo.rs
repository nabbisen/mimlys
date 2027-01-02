//! `mimlys demo [--yes] [--keep]` (REQ-CLI-011; external design §19.6; RFC 018, decision 5): a task
//! from start to finish, with no model, in a store and a sample project of its own.
//!
//! **It is the real thing, not a second implementation.** The demo makes a configuration, a script
//! of decisions for the fake backend and a sample project in `<data_dir>/demo/<id>/`, opens the
//! runtime on them as any command does ([`App::open`], embedded whether a daemon runs or not), and
//! runs the ordinary code of `run` ([`crate::commands::run::run_task`]), of the approval card
//! ([`crate::prompt`]), of `promote --patch` ([`crate::commands::promote::print_patch`]) and of
//! `promote` ([`crate::commands::promote::run`]). What it adds is one plain sentence before each
//! step, said by the [`Talk`] the follower calls before it prints each event, and the end.
//!
//! **It touches nothing of the person's.** It never opens the person's store, and reads of the
//! person's configuration only the data directory it names, and only when it loads. A directory a
//! killed demo left is removed by the next, found by its lock file: a demo holds
//! `<data_dir>/demo/<id>.lock` for its whole life, and a lock nobody holds is a demo that is gone.

use crate::app::{App, AppError, Fault};
use crate::commands::promote;
use crate::commands::run::{NewTask, run_task_from};
use crate::config::Config;
use crate::messages::first_hour as words;
use crate::output::Output;
use crate::prompt::{Decision, Interaction, PlanDecision, StdinLines, StopHandle, Terminal};
use mimlys_core::approval::ApprovalRequest;
use mimlys_core::ids::TaskId;
use mimlys_core::policy::OnReject;
use mimlys_core::question::Question;
use mimlys_core::runtime::Reader;
use mimlys_core::task::{PlanVersion, TaskState};
use std::fs::File;
use std::path::{Path, PathBuf};

/// What `mimlys demo` takes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    /// Approve the write and the promotion without asking, saying so.
    pub yes: bool,
    /// Keep the demo's directory.
    pub keep: bool,
    /// The person can be asked: a terminal on standard input and output, and not `--json`.
    pub interactive: bool,
}

/// The directory of demos under the data directory.
const DEMOS: &str = "demo";
/// The file that marks a directory the person asked to keep.
const KEPT: &str = "kept";
/// The length of a demo's id: twelve hex digits of a random part of a version 7 id.
const ID_CHARS: usize = 12;

/// How the demo ended, for `--json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Completed,
    Rejected,
    Halted,
    /// A stop signal ended the task: the person did not choose to halt, so the word is not `halted`.
    Stopped,
}

impl Outcome {
    fn word(self) -> &'static str {
        match self {
            Outcome::Completed => "completed",
            Outcome::Rejected => "rejected",
            Outcome::Halted => "halted",
            Outcome::Stopped => "stopped",
        }
    }
}

/// The demo's own directory: made private, held by a lock for as long as it lives, removed at the
/// end unless kept (and by the next demo if this process was killed first).
struct Dir {
    path: PathBuf,
    data_dir: PathBuf,
    lock_path: PathBuf,
    lock: Option<File>,
    removed: bool,
    /// The container profile of the demo's runtime could not be deleted: what the system said.
    profile_stays: Option<String>,
}

impl Dir {
    /// Makes `<data_dir>/demo/<id>/` private, with its lock held.
    fn make(data_dir: &Path) -> Result<Self, AppError> {
        let made = |e: std::io::Error| crate::app::data_dir_error(data_dir, e);
        mimlys_exec::confine::create_private_dir(data_dir).map_err(made)?;
        let demos = data_dir.join(DEMOS);
        mimlys_exec::confine::create_private_subdir(&demos).map_err(made)?;
        for _ in 0..8 {
            let id: String = uuid::Uuid::now_v7()
                .simple()
                .to_string()
                .chars()
                .rev()
                .take(ID_CHARS)
                .collect();
            let lock_path = demos.join(format!("{id}.lock"));
            let path = demos.join(&id);
            // The lock first, so that a directory is never there without it: a scan finds a
            // lock nobody holds only when its demo is gone.
            let lock = match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock_path)
            {
                Ok(file) => file,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(made(e)),
            };
            if lock.try_lock().is_err() {
                continue;
            }
            let mut dir = Self {
                path,
                data_dir: data_dir.to_path_buf(),
                lock_path,
                lock: Some(lock),
                removed: false,
                profile_stays: None,
            };
            match mimlys_exec::confine::create_private_subdir(&dir.path) {
                Ok(()) => return Ok(dir),
                Err(e) => {
                    dir.discard();
                    return Err(made(e));
                }
            }
        }
        Err(AppError::Io {
            detail: format!(
                "cannot make a directory of its own for the demo under {}: it keeps meeting names that exist; try again",
                crate::messages::path_text(&demos)
            ),
            fault: Fault::Internal,
        })
    }

    /// Removes the directory and then the lock; the paths that stayed.
    fn discard(&mut self) -> Vec<String> {
        if self.removed {
            return Vec::new();
        }
        self.removed = true;
        // The container profile the demo made goes with its directory (Windows; REQ-CONF-008):
        // the runtime of a demo runs in the directory's `data`, which names the profile, so the
        // profile goes before the directory does.
        self.profile_stays = crate::toolchain::delete_profile_of(&self.path.join(DATA)).err();
        let stayed = crate::workspace::remove_made_dir(&self.path, &self.data_dir);
        // The lock goes last: a scan that finds the lock free finds the directory gone.
        drop(self.lock.take());
        let _ = std::fs::remove_file(&self.lock_path);
        stayed
    }

    /// Lets the directory stay: it is marked kept (a scan never takes a kept directory for one a
    /// stopped demo left), and the lock is released and its file removed.
    fn keep(&mut self) {
        let _ = std::fs::write(self.path.join(KEPT), "kept by `mimlys demo --keep`\n");
        self.removed = true;
        drop(self.lock.take());
        let _ = std::fs::remove_file(&self.lock_path);
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        // An error on the way out, or a panic: the directory goes with the process.
        let _ = self.discard();
    }
}

/// Removes the directories of demos that are gone (their lock is free, or there is none), and says
/// each.
fn sweep(data_dir: &Path, out: &Output) {
    let demos = data_dir.join(DEMOS);
    let Ok(entries) = std::fs::read_dir(&demos) else {
        return;
    };
    let mut ids: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let id = name.strip_suffix(".lock").unwrap_or(&name);
        if is_id(id) && !ids.iter().any(|i| i == id) {
            ids.push(id.to_owned());
        }
    }
    ids.sort();
    for id in ids {
        let lock_path = demos.join(format!("{id}.lock"));
        let path = demos.join(&id);
        if path.join(KEPT).is_file() {
            continue;
        }
        // A lock that is held is a demo that runs; one that is free (or not there) is gone.
        let held = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&lock_path)
            .ok()
            .map(|file| (file.try_lock().is_ok(), file));
        if matches!(&held, Some((false, _))) {
            continue;
        }
        if let Err(reason) = crate::toolchain::delete_profile_of(&path.join(DATA)) {
            out.line(words::demo_profile_stays(&reason));
        }
        let stayed = crate::workspace::remove_made_dir(&path, data_dir);
        drop(held);
        if stayed.is_empty() {
            let _ = std::fs::remove_file(&lock_path);
            out.line(words::demo_left_behind_removed(&path));
        } else {
            out.line(words::demo_left_behind_stays(&path, &stayed));
        }
    }
}

/// The data directory of a demo's runtime, inside the demo's directory.
const DATA: &str = "data";

/// A demo's id: twelve lower-case hex digits.
fn is_id(text: &str) -> bool {
    text.len() == ID_CHARS && text.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

/// The directories of demos that a stopped demo left, found as [`sweep`] finds them, for
/// `status --storage`: the path and the bytes it holds.
pub fn left_behind(data_dir: &Path) -> Vec<(PathBuf, u64)> {
    let demos = data_dir.join(DEMOS);
    let Ok(entries) = std::fs::read_dir(&demos) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !is_id(&name) || !entry.path().is_dir() || entry.path().join(KEPT).is_file() {
            continue;
        }
        let held = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(demos.join(format!("{name}.lock")))
            .ok()
            .is_some_and(|file| file.try_lock().is_err());
        if !held {
            found.push((entry.path(), crate::storage::dir_bytes(&entry.path())));
        }
    }
    found.sort();
    found
}

/// The directories of demos the person kept (`--keep`), for `status --storage`: the path and the
/// bytes it holds. A kept demo is marked by the file `kept`; nothing but the person removes it.
pub fn kept_demos(data_dir: &Path) -> Vec<(PathBuf, u64)> {
    let Ok(entries) = std::fs::read_dir(data_dir.join(DEMOS)) else {
        return Vec::new();
    };
    let mut found: Vec<(PathBuf, u64)> = entries
        .flatten()
        .filter(|entry| {
            is_id(&entry.file_name().to_string_lossy())
                && entry.path().is_dir()
                && entry.path().join(KEPT).is_file()
        })
        .map(|entry| (entry.path(), crate::storage::dir_bytes(&entry.path())))
        .collect();
    found.sort();
    found
}

/// The directory of the demos of a person's data directory: the one their configuration names when
/// it loads, and otherwise the platform's. Nothing else of the configuration is read.
fn data_dir_of(explicit: Option<&Path>) -> Result<PathBuf, AppError> {
    let located = Config::locate(explicit);
    let named = Config::load(located.as_deref()).ok();
    match named {
        Some(loaded) => Ok(loaded.config.data_dir()?),
        None => Ok(Config::default().data_dir()?),
    }
}

/// The text of the demo's `config.toml`: its own data directory, the fake backend and its script,
/// and a profile of the built-in file tools that asks before `write_file`.
fn config_text(data: &Path, script: &Path) -> String {
    let quoted = |p: &Path| toml::Value::String(p.to_string_lossy().into_owned()).to_string();
    format!(
        "# Written by `mimlys demo`: a configuration of its own, which reads nothing of yours.\n\
         config_version = 2\n\
         \n\
         [runtime]\n\
         data_dir = {data}\n\
         \n\
         [backends.default]\n\
         kind = \"fake\"\n\
         script = {script}\n\
         \n\
         [policy.profiles.workspace]\n\
         tools = [\"read_file\", \"write_file\"]\n\
         approval_tools = [\"write_file\"]\n\
         on_reject = \"halt\"\n",
        data = quoted(data),
        script = quoted(script),
    )
}

/// The decisions of the fake backend: a plan, a read, a write, and the end.
fn script_text() -> String {
    serde_json::to_string_pretty(&serde_json::json!([
        {"decision": "plan", "steps": ["read greeting.txt", "fix the spelling in it"]},
        {"decision": "act", "tool": "read_file", "arguments": {"path": words::DEMO_FILE},
         "reason": "see what the file says"},
        {"decision": "act", "tool": "write_file",
         "arguments": {"path": words::DEMO_FILE, "content": words::DEMO_AFTER},
         "reason": "correct the spelling"},
        {"decision": "complete", "summary": "greeting.txt is corrected"},
    ]))
    .unwrap_or_default()
}

/// What the demo says before each step, and what it records of the person's decisions. The
/// follower calls [`Interaction::before_event`] before it prints each event of the task; a step
/// begins at `step.started`, and the approval and the confirmation are asked here, as the
/// terminal asks them, or answered for `--yes` with `(approved by --yes)`.
struct Talk<'a> {
    /// The terminal that asks the person, when the demo asks.
    terminal: Terminal<StdinLines, std::io::Stdout>,
    yes: bool,
    /// Where the demo writes (nothing, for `--json`).
    shown: Output,
    reader: &'a Reader,
    steps: u32,
    /// The sentence that says what the lines with a time are was said.
    events_explained: bool,
    /// The approval was answered: the next event is the first of what it set going.
    approved_just_now: bool,
    /// What the person decided at the card.
    decision: Option<Decision>,
}

impl Talk<'_> {
    fn say(out: &Output, sentence: &str) {
        out.line("");
        out.line(format!("* {sentence}"));
    }

    /// The plan of the demo's one task, as `task show` lists its steps.
    fn current_plan(&self) -> Option<PlanVersion> {
        let task = self.reader.list_tasks().ok()?.into_iter().next()?;
        self.reader.get_task(task.task_id).ok()?.plan
    }
}

impl Interaction for Talk<'_> {
    fn interactive(&self) -> bool {
        // `--yes` answers the card and the confirmation itself, so the follower asks.
        self.yes || self.terminal.interactive()
    }

    fn stop_handle(&self) -> Option<StopHandle> {
        self.terminal.stop_handle()
    }

    fn says_stop_at_prompt(&self) -> bool {
        // The demo's task goes with its directory: it says that the task was stopped itself.
        false
    }

    fn approve(
        &mut self,
        request: &ApprovalRequest,
        step_index: Option<u32>,
        on_reject: Option<OnReject>,
    ) -> Decision {
        let decision = if self.yes {
            // The card as the terminal prints it, and the answer on the prompt's line.
            self.shown.raw(&crate::prompt::approval_text(
                request, step_index, on_reject,
            ));
            self.shown.raw(&format!(
                "{}a {}\n",
                crate::messages::PROMPT,
                words::APPROVED_BY_YES
            ));
            Decision::Approve
        } else {
            self.terminal.approve(request, step_index, on_reject)
        };
        self.approved_just_now = decision == Decision::Approve;
        // The decision goes to the follower as it was made: the profile says `on_reject = "halt"`,
        // so the card's `r` halts by the ordinary path, and `h` halts by itself.
        self.decision = Some(decision.clone());
        decision
    }

    fn plan(
        &mut self,
        task_id: &str,
        plan: &PlanVersion,
        on_reject: Option<OnReject>,
    ) -> PlanDecision {
        self.terminal.plan(task_id, plan, on_reject)
    }

    fn answer(&mut self, question: &Question) -> Option<String> {
        self.terminal.answer(question)
    }

    fn confirm(&mut self, question: &str) -> bool {
        if self.yes {
            self.shown
                .raw(&format!("{question} [y/N] y {}\n", words::APPROVED_BY_YES));
            return true;
        }
        self.terminal.confirm(question)
    }

    fn before_event(&mut self, name: &str, out: &Output) {
        if !self.events_explained {
            // Once, before the first line that begins with a time.
            self.events_explained = true;
            Self::say(out, words::DEMO_EVENTS);
        }
        if self.approved_just_now {
            self.approved_just_now = false;
            Self::say(out, words::DEMO_DONE);
        }
        if name != "step.started" {
            return;
        }
        self.steps += 1;
        match self.steps {
            1 => Self::say(out, words::DEMO_PLAN),
            2 => {
                if let Some(plan) = self.current_plan() {
                    Self::say(out, words::DEMO_PLAN_IS);
                    for line in crate::messages::plan_step_lines(&plan) {
                        out.line(line);
                    }
                }
                Self::say(out, words::DEMO_READ);
            }
            3 => Self::say(
                out,
                if self.yes {
                    words::DEMO_CARD_YES
                } else {
                    words::DEMO_CARD
                },
            ),
            _ => {}
        }
    }
}

/// `mimlys demo`.
pub async fn run(
    explicit_config: Option<&Path>,
    options: Options,
    json: bool,
) -> Result<(), AppError> {
    // Asked twice, so it must be able to ask: refused before anything is made.
    if !options.yes && !options.interactive {
        return Err(AppError::Io {
            detail: words::DEMO_ASKS_TWICE.to_owned(),
            fault: Fault::InvalidRequest,
        });
    }
    // The one document of `--json` is the demo's own; the ordinary code it runs writes nothing.
    let shown = if json {
        Output::muted()
    } else {
        Output::new(false)
    };
    let data_dir = data_dir_of(explicit_config)?;
    mimlys_exec::confine::create_private_dir(&data_dir)
        .map_err(|e| crate::app::data_dir_error(&data_dir, e))?;
    sweep(&data_dir, &shown);
    let mut dir = Dir::make(&data_dir)?;
    let result = run_in(&mut dir, &shown, options, json).await;
    // The directory goes unless it is kept, on every way out (an error too), and it is said.
    let kept = options.keep && result.is_ok();
    let finished = result.as_ref().ok().map(|done| done.task);
    if kept {
        dir.keep();
    } else {
        let stayed = dir.discard();
        if let (true, Some(reason)) = (result.is_ok(), &dir.profile_stays) {
            shown.line(words::demo_profile_stays(reason));
        }
        if result.is_ok() {
            if stayed.is_empty() {
                shown.line(words::demo_removed(&dir.path));
            } else {
                shown.line(words::demo_not_removed(&dir.path, &stayed));
            }
        }
    }
    let done = result?;
    if kept && let Some(task) = finished {
        for line in words::demo_kept(&dir.path, &dir.path.join("config.toml"), &task.to_string()) {
            shown.line(line);
        }
    }
    shown.line("");
    shown.line(words::DEMO_NEXT);
    Output::new(json).value(&serde_json::json!({
        "demo_dir": dir.path.to_string_lossy(),
        "kept": kept,
        "task_id": done.task,
        "outcome": done.outcome.word(),
        "promoted": done.promoted,
        "patch": done.patch,
    }));
    Ok(())
}

/// What the demo's run found.
struct Done {
    task: TaskId,
    outcome: Outcome,
    promoted: bool,
    patch: String,
}

/// Everything between the directory's making and its removal.
async fn run_in(
    dir: &mut Dir,
    out: &Output,
    options: Options,
    json: bool,
) -> Result<Done, AppError> {
    let io = |what: &str, p: &Path, e: std::io::Error| AppError::Io {
        detail: format!("cannot write {what} {}: {e}", crate::messages::path_text(p)),
        fault: Fault::Internal,
    };
    let project = dir.path.join("project");
    let script = dir.path.join("script.json");
    let config = dir.path.join("config.toml");
    let data = dir.path.join(DATA);
    mimlys_exec::confine::create_private_subdir(&project)
        .map_err(|e| io("the sample project", &project, e))?;
    std::fs::write(project.join(words::DEMO_FILE), words::DEMO_BEFORE)
        .map_err(|e| io("the sample project's file", &project, e))?;
    std::fs::write(&script, script_text()).map_err(|e| io("the script", &script, e))?;
    std::fs::write(&config, config_text(&data, &script))
        .map_err(|e| io("the configuration", &config, e))?;
    for line in words::demo_intro(&dir.path) {
        out.line(line);
    }
    let loaded = Config::load(Some(&config))?;
    // Embedded, whatever runs for the person's data directory: this store is the demo's own.
    let app = App::open(loaded)?;
    let outcome = drive(&app, &project, out, options, json).await;
    let closed = app.close();
    let done = outcome?;
    closed?;
    Ok(done)
}

async fn drive(
    app: &App,
    project: &Path,
    out: &Output,
    options: Options,
    json: bool,
) -> Result<Done, AppError> {
    let mut talk = Talk {
        terminal: Terminal::on_standard_streams(options.interactive),
        yes: options.yes,
        shown: *out,
        reader: &app.reader,
        steps: 0,
        events_explained: false,
        approved_just_now: false,
        decision: None,
    };
    Talk::say(out, words::DEMO_COPY);
    // Every event of the task is shown, the ones its creation made too: the steps are scripted and
    // quick, and the follower would otherwise begin after some of them.
    let from = crate::follow::position_now(app)?;
    let task = run_task_from(
        app,
        &NewTask {
            goal: words::DEMO_GOAL.to_owned(),
            scope: project.to_path_buf(),
            ..NewTask::default()
        },
        Some(from),
        &mut talk,
        out,
    )
    .await?;
    let state = app.reader.get_task(task)?.task.state;
    let id = task.to_string();
    if !matches!(state, TaskState::Completed { .. }) {
        // At the card the person rejected or halted, or a stop signal came, or the script met
        // something it did not plan for: nothing was written, and the demo ends.
        let (outcome, sentence) = match (&state, &talk.decision) {
            // The card's `r`: the profile's `on_reject = "halt"` ended the task.
            (TaskState::Halted { .. }, Some(Decision::Reject { halt: None, .. })) => {
                (Outcome::Rejected, words::DEMO_REJECTED.to_owned())
            }
            // The card's `h`.
            (
                TaskState::Halted { .. },
                Some(Decision::Reject {
                    halt: Some(true), ..
                }),
            ) => (Outcome::Halted, words::DEMO_HALTED_AT_CARD.to_owned()),
            (TaskState::Halted { .. } | TaskState::Failed { .. }, _) => (
                Outcome::Halted,
                words::demo_halted(&crate::messages::state_text(&state)),
            ),
            _ => (Outcome::Stopped, words::DEMO_STOPPED.to_owned()),
        };
        Talk::say(out, &sentence);
        return Ok(Done {
            task,
            outcome,
            promoted: false,
            patch: String::new(),
        });
    }
    // The diff, as `promote --patch` prints it.
    Talk::say(out, &words::demo_patch(&id));
    let plan = promote::print_patch(&app.reader, task, out)?;
    let patch: String = plan
        .text_diffs
        .iter()
        .map(|(_, diff)| format!("{}\n", diff.trim_end_matches('\n')))
        .collect();
    // The confirmation, as `promote` asks it: `--json` has no terminal, and `--yes` has said it.
    Talk::say(out, &words::demo_promote(&id));
    promote::run(app, &id, json, false, &mut talk, out)?;
    let promoted = !app.reader.get_task(task)?.promotions.is_empty();
    if promoted {
        Talk::say(out, words::DEMO_FILE_NOW);
        let now = std::fs::read_to_string(project.join(words::DEMO_FILE)).unwrap_or_default();
        for line in now.lines() {
            out.line(format!("  {line}"));
        }
        Talk::say(out, words::DEMO_YOURS);
    } else {
        Talk::say(out, words::DEMO_NOT_PROMOTED);
    }
    Ok(Done {
        task,
        outcome: Outcome::Completed,
        promoted,
        patch,
    })
}
