//! Every command shown working (REQ-ENG-009; handoff 019c, item 4; external design §22.3).
//!
//! The test walks `Cli::command()`, the grammar the binary parses with, and collects every leaf
//! command (clap's `help` apart). For each it needs a page of the book with a `tested` block that
//! runs it **on both families**: a `both-shells` block, or a `sh` block and a `powershell` one. A
//! block runs a command when a line of it calls `mimlys` (as a word: also inside `$(…)`, and after
//! `&`) with the command's words, after any global option; which options are global, and which
//! take a value, are read from the grammar, not listed here. Each command's row in
//! `reference/cli.md` must link to a heading of a page that shows it.
//!
//! A failure names the command and what is missing. No command is excepted: `init` is shown by a
//! block marked `tested=model`, which counts as tested (handoff 019d).

mod book;

use book::guard::{Globals, Leaf, anchors, lacking, linked};
use book::{Reading, check, read};
use clap::CommandFactory;
use mimlys::cli::Cli;
use std::path::PathBuf;

/// The commands not asked for, with the reason: none. `init` was the one, until the model job (handoff
/// 019d; external design §22.5) ran its block (`tested=model`, which counts as tested here), so a command
/// that needs a model engine is shown like every other, and a new command without an example cannot land.
const EXCEPTIONS: [(&str, &str); 0] = [];

/// The leaf commands and the global options of the command line, read from its grammar.
fn grammar() -> (Vec<Leaf>, Globals) {
    let mut command = Cli::command();
    command.build();
    let mut globals = Globals::default();
    for arg in command.get_arguments().filter(|a| a.is_global_set()) {
        let takes_value = arg.get_num_args().is_some_and(|n| n.takes_values());
        for name in arg
            .get_long()
            .map(|l| format!("--{l}"))
            .into_iter()
            .chain(arg.get_short().map(|s| format!("-{s}")))
        {
            if takes_value {
                globals.with_value.insert(name);
            } else {
                globals.flags.insert(name);
            }
        }
    }
    let mut leaves = Vec::new();
    fn walk(command: &clap::Command, path: &mut Vec<String>, out: &mut Vec<Leaf>) {
        for sub in command.get_subcommands().filter(|s| s.get_name() != "help") {
            path.push(sub.get_name().to_owned());
            if sub.get_subcommands().any(|s| s.get_name() != "help") {
                walk(sub, path, out);
            } else {
                out.push(Leaf {
                    words: path.clone(),
                });
            }
            path.pop();
        }
    }
    walk(&command, &mut Vec::new(), &mut leaves);
    (leaves, globals)
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The leaf commands are the ones the book's reference lists, and the grammar's own options are
/// the ones the reader skips.
#[test]
fn req_eng_009_the_guard_reads_the_command_line_itself() {
    let (leaves, globals) = grammar();
    let names: Vec<String> = leaves.iter().map(|l| l.words.join(" ")).collect();
    for expected in [
        "run",
        "task pause",
        "task new",
        "daemon status",
        "toolchain revoke",
        "interpreters install",
        "init",
    ] {
        assert!(names.contains(&expected.to_owned()), "{names:?}");
    }
    assert!(!names.iter().any(|n| n.contains("help")), "{names:?}");
    // A command with subcommands is not a leaf.
    assert!(!names.contains(&"task".to_owned()), "{names:?}");
    // The global options, and whether each takes a value, are the grammar's.
    assert!(globals.with_value.contains("--config"), "{globals:?}");
    assert!(globals.flags.contains("--json"), "{globals:?}");
    assert!(!globals.flags.contains("--config"), "{globals:?}");
    // The exception is a command of the grammar, and a reason is written for it.
    for (words, reason) in EXCEPTIONS {
        assert!(names.contains(&words.to_owned()), "{words}: {names:?}");
        assert!(!reason.is_empty());
    }
}

/// Each leaf command of the grammar has a page that runs it on both families, and a row in the
/// reference that links to one.
#[test]
fn req_eng_009_every_leaf_command_is_shown_working_on_both_families() {
    let (leaves, globals) = grammar();
    let root = root();
    let checked = check(&root);
    assert!(
        checked.fails.is_empty(),
        "the pages do not follow external design 22.3:\n{}",
        checked.fails.join("\n")
    );
    let mut failures = lacking(&checked.readings, &leaves, &globals, &EXCEPTIONS);
    let reference = std::fs::read_to_string(root.join("docs/src/reference/cli.md")).unwrap();
    let anchors_of = |page: &str| -> Vec<String> {
        std::fs::read_to_string(root.join(page))
            .map(|text| anchors(&text))
            .unwrap_or_default()
    };
    failures.extend(linked(
        "docs/src/reference/cli.md",
        &reference,
        &checked.readings,
        &anchors_of,
        &leaves,
        &globals,
        &EXCEPTIONS,
    ));
    assert!(
        failures.is_empty(),
        "{} command(s) of the command line are not shown working:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn globals() -> Globals {
    grammar().1
}

fn page(name: &str, markdown: &str) -> (String, Reading) {
    (name.to_owned(), read(markdown.as_bytes()))
}

const LABELS: &str = "On Linux and macOS:\n\n";

/// What the guard says of pages made for the purpose.
#[test]
fn req_eng_009_the_guard_names_the_command_and_what_is_missing() {
    let globals = globals();
    let leaves = [Leaf::new("task pause"), Leaf::new("status")];
    let both = "```sh,tested,both-shells\nmimlys status\nmimlys task pause \"$t\"\n```\n";

    // A page set with every command on both families passes.
    let pages = vec![page("docs/src/a.md", both)];
    assert_eq!(
        lacking(&pages, &leaves, &globals, &[]),
        Vec::<String>::new()
    );

    // A set that lacks a command says which, and that no block runs it.
    let pages = vec![page(
        "docs/src/a.md",
        "```sh,tested,both-shells\nmimlys status\n```\n",
    )];
    let said = lacking(&pages, &leaves, &globals, &[]);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with("`mimlys task pause`: no `tested` block runs it"),
        "{said:?}"
    );

    // A command whose only block is `unix-only` is not shown on Windows, and the message says so.
    let pages = vec![page(
        "docs/src/a.md",
        &format!(
            "{LABELS}```sh,tested,unix-only\nmimlys task pause \"$t\"\n```\n\n\
             ```sh,tested,both-shells\nmimlys status\n```\n"
        ),
    )];
    let said = lacking(&pages, &leaves, &globals, &[]);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with("`mimlys task pause`: no `tested` block runs it on Windows"),
        "{said:?}"
    );
    assert!(said[0].contains("docs/src/a.md"), "{said:?}");

    // A `sh` block and its `powershell` twin are both families; an `untested` block is none.
    let twins = format!(
        "{LABELS}```sh,tested\nmimlys task pause \"$t\"\n```\n\nOn Windows:\n\n```powershell,tested\nmimlys task pause \"$t\"\n```\n\n\
         ```sh,tested,both-shells\nmimlys status\n```\n"
    );
    let pages = vec![page("docs/src/a.md", &twins)];
    assert_eq!(
        lacking(&pages, &leaves, &globals, &[]),
        Vec::<String>::new()
    );
    let pages = vec![page(
        "docs/src/a.md",
        "```sh,untested=model,both-shells\nmimlys task pause \"$t\"\nmimlys status\n```\n",
    )];
    assert_eq!(lacking(&pages, &leaves, &globals, &[]).len(), 2);

    // An exception is not asked for.
    assert!(
        lacking(
            &pages,
            &leaves,
            &globals,
            &[("task pause", "r"), ("status", "r")]
        )
        .is_empty()
    );
}

/// A call is read past the global options (with their values), inside `$(…)`, after `&`, and a
/// command is its own words, not another's.
#[test]
fn req_eng_009_the_guard_reads_a_call_past_the_global_options() {
    let globals = globals();
    let leaves = [
        Leaf::new("task pause"),
        Leaf::new("status"),
        Leaf::new("daemon status"),
    ];
    let shows = |text: &str| -> Vec<String> {
        let pages = vec![page(
            "docs/src/a.md",
            &format!("```sh,tested,both-shells\n{text}\n```\n"),
        )];
        let said = lacking(&pages, &leaves, &globals, &[]);
        leaves
            .iter()
            .filter(|l| {
                !said
                    .iter()
                    .any(|m| m.starts_with(&format!("`{}`", l.name())))
            })
            .map(Leaf::name)
            .collect()
    };
    assert_eq!(
        shows("mimlys --config \"$config\" task pause \"$task\""),
        ["mimlys task pause"]
    );
    assert_eq!(
        shows("mimlys --json --config=x.toml status"),
        ["mimlys status"]
    );
    assert_eq!(
        shows("id=$(mimlys --config \"$config\" --json status | head -n 1)"),
        ["mimlys status"]
    );
    assert_eq!(
        shows("& mimlys --config $config task pause $task"),
        ["mimlys task pause"]
    );
    // `daemon status` is not `status`, and an option of the command is not a global one.
    assert_eq!(shows("mimlys daemon status"), ["mimlys daemon status"]);
    assert_eq!(shows("mimlys status --storage"), ["mimlys status"]);
    // A word that only holds the name is not a call.
    assert!(shows("echo mimlysstatus; ls status").is_empty());
}

/// The rows of the reference link to an example, and the guard says what is wrong with a link.
#[test]
fn req_eng_009_the_guard_checks_the_links_of_the_reference() {
    let globals = globals();
    let leaves = [Leaf::new("task pause"), Leaf::new("status")];
    let pages = vec![
        page(
            "docs/src/running.md",
            "# Running\n\n## Pausing a task\n\n```sh,tested,both-shells\nmimlys task pause \"$t\"\nmimlys status\n```\n",
        ),
        page(
            "docs/src/other.md",
            "# Other\n\n## Alone\n\n```sh,untested=model,both-shells\nmimlys status\n```\n",
        ),
    ];
    let anchors_of = |page: &str| -> Vec<String> {
        match page {
            "docs/src/running.md" => {
                anchors("# Running\n\n## Pausing a task\n\n## Pausing a task\n")
            }
            "docs/src/other.md" => anchors("# Other\n\n## Alone\n"),
            _ => Vec::new(),
        }
    };
    let said = |reference: &str| {
        linked(
            "docs/src/reference/cli.md",
            reference,
            &pages,
            &anchors_of,
            &leaves,
            &globals,
            &[],
        )
    };
    // Good rows: a link to the heading of a page that shows the command.
    let table = "| Command | What it does |\n|---|---|\n";
    let good = format!(
        "{table}| `task pause <task>` | Pause. [Example](../running.md#pausing-a-task) |\n\
         | `status` | Status. [Example](../running.md#pausing-a-task-1) |\n"
    );
    assert_eq!(said(&good), Vec::<String>::new());
    // No row for a command.
    let said_missing = said(&format!(
        "{table}| `status` | Status. [Example](../running.md#pausing-a-task) |\n"
    ));
    assert_eq!(said_missing.len(), 1, "{said_missing:?}");
    assert!(
        said_missing[0].starts_with("`mimlys task pause`: no row"),
        "{said_missing:?}"
    );
    // A row with no link.
    let bad = said(&format!(
        "{table}| `task pause <task>` | Pause. |\n| `status` | Status. [Example](../running.md#pausing-a-task) |\n"
    ));
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert!(
        bad[0].starts_with("`mimlys task pause`: its row"),
        "{bad:?}"
    );
    assert!(bad[0].contains("no link to a page of the book"), "{bad:?}");
    // A link to a heading the page does not have.
    let bad = said(&format!(
        "{table}| `task pause <task>` | Pause. [Example](../running.md#nowhere) |\n| `status` | S. [E](../running.md#pausing-a-task) |\n"
    ));
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert!(bad[0].contains("has no heading `nowhere`"), "{bad:?}");
    // A link to a page that does not run the command on both families.
    let bad = said(&format!(
        "{table}| `task pause <task>` | P. [E](../running.md#pausing-a-task) |\n| `status` | S. [E](../other.md#alone) |\n"
    ));
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert!(bad[0].starts_with("`mimlys status`: its row"), "{bad:?}");
    assert!(
        bad[0].contains("holds no `tested` block that runs it on either family"),
        "{bad:?}"
    );
}

/// The ids of headings are mdbook's.
#[test]
fn req_eng_009_the_guard_reads_the_ids_of_headings_as_mdbook_does() {
    let ids = anchors(
        "# Title\n\n## A task: `--detach`!\n\n## What a tool may do\n\n## What a tool may do\n\n## With {#own}\n\n### Café 2\n",
    );
    assert_eq!(
        ids,
        [
            "title",
            "a-task---detach",
            "what-a-tool-may-do",
            "what-a-tool-may-do-1",
            "own",
            "café-2"
        ]
    );
}

/// External design §22.3 (from 0.16, handoff 019d): a block marked `tested=model` counts as `tested` for
/// the guard, so `init` is shown working like every command; a block marked `untested=model` does not.
/// (`mutation: init's block marked untested=model again`)
#[test]
fn req_eng_009_a_model_block_counts_as_tested_for_the_guard() {
    let globals = globals();
    let leaves = [Leaf::new("init")];
    let pages = |info: &str| {
        vec![page(
            "docs/src/a.md",
            &format!("```sh,{info},both-shells\nmimlys init --engine llama-server --yes\n```\n"),
        )]
    };
    assert_eq!(
        lacking(&pages("tested=model"), &leaves, &globals, &[]),
        Vec::<String>::new()
    );
    let said = lacking(&pages("untested=model"), &leaves, &globals, &[]);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with("`mimlys init`: no `tested` block runs it"),
        "{said:?}"
    );
}
