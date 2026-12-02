//! The words of `mimlys demo` (REQ-CLI-011; external design §19.6;
//! RFC 018, decision 5). The command is contract at 1.0: every sentence here is a promise,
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
pub const DEMO_STOPPED: &str =
    "The demo was stopped before it ended: nothing reached project/greeting.txt.";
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
            DEMO_NOT_PROMOTED.into(),
            demo_removed(dir),
            demo_not_removed(dir, &paths),
            DEMO_NEXT.into(),
        ];
        texts.extend(demo_intro(dir));
        texts.extend(demo_kept(dir, &config, "t-1"));
        for text in &texts {
            for id in ["REQ-", "LIM-", "THR-", "CLR-", "RFC 0", "RFC 1"] {
                assert!(!text.contains(id), "a register id ({id}) in: {text}");
            }
        }
    }
}
