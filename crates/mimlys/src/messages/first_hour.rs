//! The words of `mimlys demo` and `mimlys init` (REQ-CLI-011, REQ-CLI-012; external design §19.6;
//! RFC 018, decisions 5 and 6). Both commands are contract at 1.0: every sentence here is a promise,
//! and each says what is true of what the command does.

use std::path::Path;

fn path(p: &Path) -> String {
    super::path_text(p)
}

// ---------------------------------------------------------------------------------------------
// `mimlys demo`
// ---------------------------------------------------------------------------------------------

/// Without a terminal, or with `--json`, and without `--yes`: the demo asks twice, and cannot.
pub const DEMO_ASKS_TWICE: &str = "mimlys demo asks you twice: run it in a terminal, or add --yes";

/// The first lines: what this is, and where it works.
pub fn demo_intro(dir: &Path) -> [String; 2] {
    [
        "mimlys demo: one task from start to finish, with no model.".to_owned(),
        format!(
            "It works in {}, in a store and a sample project of its own: nothing of your project, your tasks or your configuration is touched.",
            path(dir)
        ),
    ]
}

/// A directory an earlier demo left, removed by this one.
pub fn demo_left_behind_removed(dir: &Path) -> String {
    format!(
        "removed {}, which an earlier demo that was stopped left behind",
        path(dir)
    )
}

/// A directory an earlier demo left, which could not be removed.
pub fn demo_left_behind_stays(dir: &Path, paths: &[String]) -> String {
    format!(
        "could not remove all of {}, which an earlier demo that was stopped left behind (still there: {}); remove it yourself",
        path(dir),
        super::bounded(&paths.join(", "))
    )
}

/// The sample project's file, its content before the demo and the content the script writes.
pub const DEMO_FILE: &str = "greeting.txt";
/// What the sample file says before the demo: a spelling mistake to fix.
pub const DEMO_BEFORE: &str = "Hello, wrold!\n";
/// What the script writes.
pub const DEMO_AFTER: &str = "Hello, world!\n";
/// The goal of the demo's task.
pub const DEMO_GOAL: &str = "fix the spelling in greeting.txt";

/// Step 1: the copy of the sample project into a private workspace.
pub const DEMO_COPY: &str = "mimlys copies the sample project into a private workspace. The task works on that copy; your files stay as they are until you promote.";
/// Before the first line that begins with a time: what those lines are.
pub const DEMO_EVENTS: &str = "The lines that begin with a time are mimlys's own record of the task, one for each thing that happens, as `mimlys run` prints them:";
/// Step 2: the plan.
pub const DEMO_PLAN: &str = "A model decides each step. Here a script of decisions stands in for it, so no model is needed. It begins with a plan:";
/// Step 2, after the events: what the plan says.
pub const DEMO_PLAN_IS: &str = "The plan, as mimlys keeps it:";
/// Step 3: the read.
pub const DEMO_READ: &str = "Then it reads the file it is to fix:";
/// Step 4: the approval card, asked of the person.
pub const DEMO_CARD: &str = "Then it proposes to write the corrected file. This profile asks before any write, so mimlys stops and shows exactly what would happen. Nothing is written until you approve:";
/// Step 4 with `--yes`.
pub const DEMO_CARD_YES: &str = "Then it proposes to write the corrected file. This profile asks before any write, so mimlys stops and shows exactly what would happen. With --yes it approves for you, and says so:";
/// What follows the approval of `--yes`, on the prompt's line.
pub const APPROVED_BY_YES: &str = "(approved by --yes)";
/// Step 5: the completion.
pub const DEMO_DONE: &str = "Approved: the write runs in the workspace, not in your project. The model then says it is done, and mimlys ends the task:";
/// Step 6: the patch.
pub fn demo_patch(task: &str) -> String {
    format!(
        "Nothing has reached the project yet. `mimlys promote {task} --patch` shows what the task changed as a patch, and writes nothing:"
    )
}
/// Step 7: the promotion.
pub fn demo_promote(task: &str) -> String {
    format!(
        "`mimlys promote {task}` shows the same changes and asks before it writes them to the project. Here the project is the demo's own project/ folder:"
    )
}
/// Step 8: the file as it now reads.
pub const DEMO_FILE_NOW: &str = "project/greeting.txt now reads:";
/// The end: what it means for the person's own project.
pub const DEMO_YOURS: &str =
    "On your own project it is the same: nothing reaches it until you run `mimlys promote`.";
/// Rejected at the card.
pub const DEMO_REJECTED: &str = "You rejected the write, so nothing was written: project/greeting.txt is as it was. The demo ends here.";
/// Halted at the card.
pub const DEMO_HALTED_AT_CARD: &str = "You halted the task at the approval, so nothing was written: project/greeting.txt is as it was. The demo ends here.";
/// The task ended in a way the script did not plan for.
pub fn demo_halted(state: &str) -> String {
    format!("The task is {state}, so nothing reached project/greeting.txt. The demo ends here.")
}
/// A stop signal ended the demo's wait.
pub const DEMO_STOPPED: &str = "The task was stopped before it ended, so nothing reached project/greeting.txt. The demo ends here.";
/// The promotion was not confirmed.
pub const DEMO_NOT_PROMOTED: &str =
    "You did not promote, so project/greeting.txt is as it was. The demo ends here.";
/// The directory was removed.
pub fn demo_removed(dir: &Path) -> String {
    format!("The demo removed {}.", path(dir))
}
/// The directory could not be removed completely.
pub fn demo_not_removed(dir: &Path, paths: &[String]) -> String {
    format!(
        "The demo could not remove all of {} (still there: {}); remove it yourself.",
        path(dir),
        super::bounded(&paths.join(", "))
    )
}
/// The container profile of the demo's runtime (Windows) could not be deleted: what the system said.
pub fn demo_profile_stays(reason: &str) -> String {
    format!(
        "The demo's sandbox profile stays ({}); `mimlys toolchain revoke --all` removes it.",
        super::bounded(reason)
    )
}
/// With `--keep`: where it is and the commands that look at it.
pub fn demo_kept(dir: &Path, config: &Path, task: &str) -> Vec<String> {
    vec![
        format!("The demo kept {}. Look at its task with:", path(dir)),
        format!("  mimlys --config {} task show {task}", path(config)),
        format!("  mimlys --config {} events {task}", path(config)),
        "Remove the directory when you are done: the next demo does not remove a kept one."
            .to_owned(),
    ]
}
/// Where to go next.
pub const DEMO_NEXT: &str = "To use mimlys with your own model, run `mimlys init`.";

// ---------------------------------------------------------------------------------------------
// `mimlys init`
// ---------------------------------------------------------------------------------------------

/// llama-server's address.
pub const LLAMA_SERVER_URL: &str = "http://127.0.0.1:8080/v1";
/// Ollama's address.
pub const OLLAMA_URL: &str = "http://127.0.0.1:11434/v1";

/// A file exists where init would write.
pub fn init_file_exists(p: &Path) -> String {
    format!(
        "there is already a configuration file at {}, and init never changes a file: run `mimlys check` to see what it holds, edit it yourself, or write a new one elsewhere with `mimlys init --config FILE`",
        path(p)
    )
}
/// The system names no place for the configuration.
pub const INIT_NO_PLACE: &str = "this user has no configuration directory: say where to write the file with `mimlys init --config FILE`";
/// An address that is not on this machine.
pub fn init_not_loopback(url: &str, host: &str) -> String {
    format!(
        "{} is not on this machine (its host is {}): init looks only at this machine (localhost, 127.0.0.0/8 or ::1) and never writes an engine elsewhere; for one, see the book: Configuration, \"Where a backend is: locality\"",
        super::url_shown(url),
        super::bounded(host)
    )
}
/// An address init cannot read.
pub fn init_bad_url(why: &str) -> String {
    format!("the engine's address {why}: give `--url` as http://127.0.0.1:8080/v1")
}
/// `--engine other` or a typed engine with no address.
pub const INIT_OTHER_NEEDS_URL: &str = "an engine of another kind needs its address: add --url ADDRESS (for example http://127.0.0.1:9000/v1)";
/// `--model` with nothing to put it on.
pub const INIT_MODEL_NEEDS_ENGINE: &str =
    "--model names a model of an engine: add --engine llama-server, ollama or other";
/// Without a terminal, the engine named, and neither the model nor the permission to look.
pub fn init_needs_model_or_yes(url: &str) -> String {
    format!(
        "init cannot choose the model without a terminal: name it with --model NAME, or add --yes to let init list the models the engine at {} serves",
        super::url_shown(url)
    )
}
/// The engine did not answer and no model was named.
pub fn init_not_reached_no_model(url: &str) -> String {
    format!(
        "the engine at {} did not answer, so there is no model to choose from: start it and run `mimlys init` again, or name the model with --model NAME",
        super::url_shown(url)
    )
}
/// The engine lists nothing and no model was named.
pub fn init_lists_nothing(url: &str) -> String {
    format!(
        "the engine at {} lists no model: load one in it and run `mimlys init` again, or name the model with --model NAME",
        super::url_shown(url)
    )
}
/// The engine lists several, and none was named.
pub fn init_several_models(url: &str, models: &[String]) -> String {
    format!(
        "the engine at {} lists several models ({}): name the one to use with --model NAME",
        super::url_shown(url),
        models
            .iter()
            .map(|m| super::bounded(m))
            .collect::<Vec<_>>()
            .join(", ")
    )
}
/// The file appeared while init was making it.
pub fn init_file_appeared(p: &Path) -> String {
    format!(
        "a configuration file appeared at {} while init was writing: init never changes a file, so it wrote nothing; run `mimlys check` to see it",
        path(p)
    )
}

/// The first lines of the questions.
pub fn init_intro(p: &Path) -> [String; 2] {
    [
        "mimlys init writes a first configuration for a model on this machine.".to_owned(),
        format!(
            "It writes {}, never changes a file that exists and never downloads a model.",
            path(p)
        ),
    ]
}
/// Question 1: the engine.
pub fn init_which_engine() -> Vec<String> {
    vec![
        String::new(),
        "Which engine runs your model?".to_owned(),
        format!("  1  llama-server (llama.cpp), usually at {LLAMA_SERVER_URL}"),
        format!("  2  Ollama, usually at {OLLAMA_URL}"),
        "  3  another server with the OpenAI-compatible API, on this machine".to_owned(),
        "  4  none yet: write a file to fill in later".to_owned(),
    ]
}
/// Question 1's prompt.
pub const INIT_CHOOSE_ENGINE: &str = "Choose 1 to 4: ";
/// Question 1: not understood.
pub const INIT_CHOOSE_ENGINE_AGAIN: &str = "type 1, 2, 3 or 4";
/// Question 2 for another server: its address.
pub const INIT_TYPE_URL: &str = "Address of the server (for example http://127.0.0.1:9000/v1): ";
/// Question 2: whether to look.
pub fn init_look_for_it(url: &str) -> String {
    format!(
        "Look for the engine at {} now? One request asks which models it serves; nothing else is sent, and only to that address.",
        super::url_shown(url)
    )
}
/// Question 3: one model listed.
pub fn init_use_the_one(model: &str) -> String {
    format!(
        "The engine lists one model: {}. Use it?",
        super::bounded(model)
    )
}
/// Question 3: several models listed.
pub fn init_pick_a_model(models: &[String]) -> Vec<String> {
    let mut lines = vec![String::new(), "The engine lists these models:".to_owned()];
    for (i, m) in models.iter().enumerate() {
        lines.push(format!("  {:>2}  {}", i + 1, super::bounded(m)));
    }
    lines
}
/// Question 3: the choice among several.
pub fn init_choose_model(count: usize) -> String {
    format!("Choose 1 to {count}, or type a name: ")
}
/// Question 3: the name, when none can be chosen.
pub const INIT_TYPE_MODEL: &str = "Model name, as the engine names it: ";
/// Question 3: the engine was not reached.
pub fn init_not_reached(url: &str) -> String {
    format!(
        "The engine at {} did not answer, so its models cannot be listed. Start it later; the file is written either way.",
        super::url_shown(url)
    )
}
/// Question 3: asked again for a name that is empty.
pub const INIT_MODEL_EMPTY: &str = "a model name cannot be empty";
/// Question 4: the interpreter.
pub fn init_install_interpreter(url: &str, sha: &str) -> String {
    format!(
        "Install the JavaScript interpreter now? Only the run_script tool needs it. It is downloaded from {url} and checked against the SHA-256 this release pins ({sha}); nothing is installed if it differs."
    )
}
/// Question 5: the probe.
pub fn init_run_probe(steps: u32, seconds: i64, model: &str) -> String {
    format!(
        "Check that the model acts? `mimlys model probe` gives {} one small scripted task (at most {steps} steps and {seconds} seconds) and judges the file it leaves; it can take that long.",
        super::bounded(model)
    )
}

/// The file is written.
pub fn init_written(p: &Path) -> String {
    format!("wrote {}", path(p))
}
/// What the file holds, for an engine.
pub fn init_engine_line(engine: &str, url: &str, model: &str) -> String {
    format!(
        "engine    {engine} at {}, model {}",
        super::url_shown(url),
        super::bounded(model)
    )
}
/// The engine answered and lists the model.
pub fn init_detected(models: usize) -> String {
    match models {
        1 => "          the engine answered and lists this model".to_owned(),
        n => format!("          the engine answered and lists {n} models, this one among them"),
    }
}
/// The engine answered and does not list the model that was named.
pub fn init_not_listed(model: &str) -> String {
    format!(
        "          the engine answered but does not list {}: `mimlys status` will say so until `model` in [backends.default] is one it lists",
        super::bounded(model)
    )
}
/// The engine did not answer.
pub fn init_was_not_reached() -> String {
    "          the engine did not answer, so the model name was not checked".to_owned()
}
/// The engine was not looked at.
pub fn init_not_looked() -> String {
    "          the engine was not looked at, so the model name was not checked".to_owned()
}
/// The interpreter was already there.
pub fn init_interpreter_present() -> String {
    "interpreter  javascript is already installed".to_owned()
}
/// The interpreter was not installed.
pub fn init_interpreter_skipped() -> String {
    "interpreter  javascript not installed: `mimlys interpreters install javascript` installs it when a task needs run_script".to_owned()
}
/// The probe was not run, and why.
pub fn init_probe_skipped(why: &str) -> String {
    format!("probe        not run: {why}; `mimlys model probe` runs it when the engine answers")
}
/// The probe could not be started.
pub fn init_probe_not_started(why: &str) -> String {
    format!("probe        not run: {why}; run `mimlys model probe` later")
}
/// The next step, with an engine.
pub const INIT_NEXT_RUN: &str = "next: mimlys run \"<goal>\" --scope <your project>";
/// The next step, when the engine did not answer.
pub const INIT_NEXT_STATUS: &str =
    "next: start the engine, then `mimlys status` says whether a task can run";
/// The next step, when the engine was not looked at (the person named the model, or did not agree to
/// look): nothing is known of whether it runs.
pub const INIT_NEXT_NOT_LOOKED: &str =
    "next: `mimlys status` looks at the engine and says whether a task can run";
/// After a context warning: where it is explained.
pub const INIT_CONTEXT_BOOK: &str = "          the book's page \"Your model\" explains the context";
/// The engine answered and lists no model.
pub const INIT_LISTS_NONE: &str = "The engine answered and lists no model.";
/// "None yet": what to fill in, after "wrote <path>".
pub fn init_none_yet() -> Vec<String> {
    vec![
        "The engine's section is commented out. To fill it in, remove the # before [backends.default] and its keys (`kind`, `url`, `model`), then run `mimlys check`.".to_owned(),
        "The book's page \"Your model\" tells how to start an engine and which model to name.".to_owned(),
        "next: edit the file, then run `mimlys status`".to_owned(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// CLR-13: what a person reads speaks plainly, in words, and never carries a register id
    /// (`REQ-`, `LIM-`, `THR-`, `CLR-`, `RFC 018`), here or after its words. The texts of the demo
    /// and of `init`, with typical arguments.
    #[test]
    fn clr_13_the_first_hours_words_carry_no_register_id() {
        let dir = Path::new("/data/demo/0123456789ab");
        let config = dir.join("config.toml");
        let models = ["alpha".to_owned(), "beta:7b".to_owned()];
        let paths = ["/data/demo/0123456789ab/project".to_owned()];
        let mut texts: Vec<String> = vec![
            DEMO_ASKS_TWICE.into(),
            demo_left_behind_removed(dir),
            demo_left_behind_stays(dir, &paths),
            DEMO_COPY.into(),
            DEMO_PLAN.into(),
            DEMO_PLAN_IS.into(),
            DEMO_READ.into(),
            DEMO_CARD.into(),
            DEMO_CARD_YES.into(),
            DEMO_DONE.into(),
            demo_patch("t-1"),
            demo_promote("t-1"),
            DEMO_FILE_NOW.into(),
            DEMO_YOURS.into(),
            DEMO_REJECTED.into(),
            DEMO_HALTED_AT_CARD.into(),
            demo_halted("failed"),
            DEMO_STOPPED.into(),
            DEMO_EVENTS.into(),
            DEMO_NOT_PROMOTED.into(),
            demo_removed(dir),
            demo_not_removed(dir, &paths),
            DEMO_NEXT.into(),
            init_file_exists(Path::new("/home/u/.config/mimlys/config.toml")),
            INIT_NO_PLACE.into(),
            init_not_loopback("http://192.168.1.20:8080/v1", "192.168.1.20"),
            init_bad_url("not a URL"),
            INIT_OTHER_NEEDS_URL.into(),
            INIT_MODEL_NEEDS_ENGINE.into(),
            init_needs_model_or_yes(LLAMA_SERVER_URL),
            init_not_reached_no_model(LLAMA_SERVER_URL),
            init_lists_nothing(LLAMA_SERVER_URL),
            init_several_models(LLAMA_SERVER_URL, &models),
            init_file_appeared(Path::new("/home/u/.config/mimlys/config.toml")),
            init_look_for_it(OLLAMA_URL),
            init_use_the_one("alpha"),
            init_choose_model(2),
            init_not_reached(OLLAMA_URL),
            init_install_interpreter("https://example.org/qjs.wasm", "42a732a676ec..."),
            init_run_probe(8, 120, "alpha"),
            init_written(Path::new("/home/u/.config/mimlys/config.toml")),
            init_engine_line("ollama", OLLAMA_URL, "alpha"),
            init_detected(2),
            init_not_listed("gamma"),
            init_was_not_reached(),
            init_not_looked(),
            init_interpreter_present(),
            init_interpreter_skipped(),
            init_probe_skipped("the engine did not answer"),
            init_probe_not_started("the store is held"),
            INIT_NEXT_RUN.into(),
            INIT_NEXT_STATUS.into(),
            INIT_NEXT_NOT_LOOKED.into(),
            INIT_CONTEXT_BOOK.into(),
            INIT_LISTS_NONE.into(),
        ];
        texts.extend(demo_intro(dir));
        texts.extend(demo_kept(dir, &config, "t-1"));
        texts.extend(init_intro(Path::new("/home/u/.config/mimlys/config.toml")));
        texts.extend(init_which_engine());
        texts.extend(init_pick_a_model(&models));
        texts.extend(init_none_yet());
        for text in &texts {
            for id in ["REQ-", "LIM-", "THR-", "CLR-", "RFC 0", "RFC 1"] {
                assert!(!text.contains(id), "a register id ({id}) in: {text}");
            }
        }
    }
}
