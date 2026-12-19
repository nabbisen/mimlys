//! The guard of handoff 019c, item 4: every leaf command of the command line is shown working, on
//! both families, by a `tested` block of the book, and its row in `reference/cli.md` links to the
//! page that shows it.
//!
//! This module holds the reading: what a block's lines call, which leaf commands a set of pages
//! runs on which family, and what the reference page's rows link to. It knows nothing of clap; the
//! test that owns the real `Cli::command()` (`tests/book_guard.rs`) hands it the leaf commands and
//! the global options, so that a fixture can hand it others.

use super::{Platform, Reading};
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::collections::{BTreeMap, BTreeSet};

/// One leaf command: the words that name it after `mimlys` and its global options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leaf {
    pub words: Vec<String>,
}

impl Leaf {
    pub fn new(words: &str) -> Self {
        Self {
            words: words.split_whitespace().map(str::to_owned).collect(),
        }
    }

    /// How a message names it.
    pub fn name(&self) -> String {
        format!("mimlys {}", self.words.join(" "))
    }
}

/// The options that every command takes, from the command line's own definition: those that take
/// a value (the next word is theirs) and those that do not.
#[derive(Debug, Clone, Default)]
pub struct Globals {
    pub with_value: BTreeSet<String>,
    pub flags: BTreeSet<String>,
}

/// The words of a line as a shell reads them, for this purpose: quotes group and are dropped, and
/// the characters that start a command inside another (`$(`, `(`, `|`, `&`, `;`, a backtick, a
/// brace) separate words.
fn tokens(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    for c in line.chars() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            } else {
                word.push(c);
            }
            continue;
        }
        match c {
            '"' | '\'' => {
                quote = Some(c);
                started = true;
            }
            c if c.is_whitespace() || "()|&;`{}".contains(c) => {
                if started {
                    out.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(word);
    }
    out
}

/// The commands a text calls: for each place where the word `mimlys` stands as a word of a line
/// (also inside `$(…)`, and after `&` or `|` or `;`), the words that follow it **after its global
/// options**, which are skipped with their values.
pub fn calls(text: &str, globals: &Globals) -> Vec<Vec<String>> {
    let mut found = Vec::new();
    for line in text.lines() {
        let words = tokens(line);
        for (i, word) in words.iter().enumerate() {
            if word != "mimlys" && word != "mimlys.exe" {
                continue;
            }
            let mut j = i + 1;
            while let Some(w) = words.get(j) {
                if globals.flags.contains(w) {
                    j += 1;
                } else if globals.with_value.contains(w) {
                    j += 2;
                } else if w
                    .split_once('=')
                    .is_some_and(|(name, _)| globals.with_value.contains(name))
                {
                    j += 1;
                } else {
                    break;
                }
            }
            found.push(words.get(j..).unwrap_or_default().to_vec());
        }
    }
    found
}

/// Whether a call is of the leaf: the leaf's words are the first words of the call.
fn runs(call: &[String], leaf: &Leaf) -> bool {
    call.len() >= leaf.words.len() && call[..leaf.words.len()] == leaf.words[..]
}

/// On which families a page runs a command with a `tested` block: (Linux and macOS, Windows). A
/// block counts for the platforms it runs on, as the runner reads it (`shell_on`): a `unix-only`
/// block is not one for Windows.
fn families(reading: &Reading, leaf: &Leaf, globals: &Globals) -> (bool, bool) {
    let mut unix = false;
    let mut windows = false;
    for block in reading.blocks.iter().filter(|b| b.ok && b.tested) {
        if !calls(&block.text, globals).iter().any(|c| runs(c, leaf)) {
            continue;
        }
        unix |= block.shell_on(Platform::Unix).is_some();
        windows |= block.shell_on(Platform::Windows).is_some();
    }
    (unix, windows)
}

/// What the leaf commands lack: one message for each, naming the command and what is missing. The
/// `exceptions` are leaf commands with the reason each is not asked for.
pub fn lacking(
    readings: &[(String, Reading)],
    leaves: &[Leaf],
    globals: &Globals,
    exceptions: &[(&str, &str)],
) -> Vec<String> {
    let mut out = Vec::new();
    for leaf in leaves {
        if exceptions
            .iter()
            .any(|(words, _)| leaf.words.join(" ") == *words)
        {
            continue;
        }
        let per_page: Vec<(&str, bool, bool)> = readings
            .iter()
            .map(|(page, reading)| {
                let (u, w) = families(reading, leaf, globals);
                (page.as_str(), u, w)
            })
            .filter(|(_, u, w)| *u || *w)
            .collect();
        if per_page.iter().any(|(_, u, w)| *u && *w) {
            continue;
        }
        let name = leaf.name();
        if per_page.is_empty() {
            out.push(format!(
                "`{name}`: no `tested` block runs it. Show it working on the page that teaches it: a `tested` block with a line that calls `{name}`, as a `both-shells` block or as a `sh` block with a `powershell` twin"
            ));
            continue;
        }
        let said: Vec<String> = per_page
            .iter()
            .map(|(page, u, _)| {
                format!(
                    "`{page}` runs it {}",
                    if *u {
                        "on Linux and macOS only"
                    } else {
                        "on Windows only"
                    }
                )
            })
            .collect();
        let missing = if per_page.iter().any(|(_, u, _)| *u) {
            "Windows"
        } else {
            "Linux and macOS"
        };
        out.push(format!(
            "`{name}`: no `tested` block runs it on {missing} ({}). Make the block `both-shells`, or add the twin for {missing}",
            said.join("; ")
        ));
    }
    out
}

/// The ids of a page's headings, as mdbook gives them: the text lower-cased, a blank as `-`, only
/// letters, digits, `-` and `_` kept, a repeat numbered from 1; an id the heading names itself
/// (`{#id}`) is its own.
pub fn anchors(markdown: &str) -> Vec<String> {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_HEADING_ATTRIBUTES;
    let mut out = Vec::new();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut inside: Option<(Option<String>, String)> = None;
    for event in Parser::new_ext(markdown, options) {
        match event {
            Event::Start(Tag::Heading { id, level, .. }) => {
                let _: HeadingLevel = level;
                inside = Some((id.map(|i| i.to_string()), String::new()));
            }
            Event::Text(t) | Event::Code(t) => {
                if let Some((_, text)) = inside.as_mut() {
                    text.push_str(&t);
                }
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((id, text)) = inside.take() {
                    let base = id.unwrap_or_else(|| {
                        text.chars()
                            .filter_map(|c| {
                                if c.is_alphanumeric() || c == '_' || c == '-' {
                                    Some(c.to_ascii_lowercase())
                                } else if c.is_whitespace() {
                                    Some('-')
                                } else {
                                    None
                                }
                            })
                            .collect()
                    });
                    let n = seen.entry(base.clone()).or_insert(0);
                    out.push(if *n == 0 {
                        base.clone()
                    } else {
                        format!("{base}-{n}")
                    });
                    *n += 1;
                }
            }
            _ => {}
        }
    }
    out
}

/// A row of the reference page: the leaf command its first cell names, and the links of the row.
#[derive(Debug)]
pub struct Row {
    pub line: usize,
    pub leaf: Option<Leaf>,
    /// Each link as written: its target.
    pub links: Vec<String>,
}

/// The cells of a table row, split at the bars that are not escaped.
fn cells(row: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut escaped = false;
    for c in row.trim().trim_start_matches('|').chars() {
        if escaped {
            out.last_mut().unwrap().push('\\');
            out.last_mut().unwrap().push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '|' {
            out.push(String::new());
        } else {
            out.last_mut().unwrap().push(c);
        }
    }
    out
}

/// The rows of the commands' table of the reference page: a line that starts with a code span.
pub fn rows(reference: &str, leaves: &[Leaf]) -> Vec<Row> {
    let mut out = Vec::new();
    // The commands' table: the one headed `| Command | What it does |`.
    let mut in_table = false;
    for (n, line) in reference.lines().enumerate() {
        if line.starts_with("| Command | What it does |") {
            in_table = true;
            continue;
        }
        if !line.starts_with('|') {
            in_table = false;
        }
        if !in_table || !line.starts_with("| `") {
            continue;
        }
        let cells = cells(line);
        let first = &cells[0];
        let span = first.split('`').nth(1).unwrap_or_default();
        let words: Vec<String> = tokens(span)
            .into_iter()
            .take_while(|w| w.chars().all(|c| c.is_ascii_lowercase() || c == '-'))
            .collect();
        let leaf = leaves
            .iter()
            .filter(|l| words.len() >= l.words.len() && words[..l.words.len()] == l.words[..])
            .max_by_key(|l| l.words.len())
            .cloned();
        let mut links = Vec::new();
        let mut rest = line;
        while let Some(i) = rest.find("](") {
            rest = &rest[i + 2..];
            if let Some(j) = rest.find(')') {
                links.push(rest[..j].to_owned());
                rest = &rest[j..];
            }
        }
        out.push(Row {
            line: n + 1,
            leaf,
            links,
        });
    }
    out
}

/// The path of a link from a page: the directory of the page joined with the target, `.` and `..`
/// resolved. `None` for a link that leaves the book or is not to a page.
fn resolve(from: &str, target: &str) -> Option<(String, String)> {
    if target.contains("://") || target.starts_with('#') {
        return None;
    }
    let (path, anchor) = target.split_once('#').unwrap_or((target, ""));
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some((parts.join("/"), anchor.to_owned()))
}

/// What the reference page's rows lack: each command's row links to a page that shows it working
/// on both families, at an anchor the page has. `page_anchors` gives the headings of a page by its
/// name.
pub fn linked(
    reference_name: &str,
    reference: &str,
    readings: &[(String, Reading)],
    page_anchors: &dyn Fn(&str) -> Vec<String>,
    leaves: &[Leaf],
    globals: &Globals,
    exceptions: &[(&str, &str)],
) -> Vec<String> {
    let mut out = Vec::new();
    let table = rows(reference, leaves);
    for leaf in leaves {
        if exceptions
            .iter()
            .any(|(words, _)| leaf.words.join(" ") == *words)
        {
            continue;
        }
        let mine: Vec<&Row> = table
            .iter()
            .filter(|r| r.leaf.as_ref() == Some(leaf))
            .collect();
        let name = leaf.name();
        if mine.is_empty() {
            out.push(format!("`{name}`: no row of {reference_name} names it"));
            continue;
        }
        for row in mine {
            let mut reasons = Vec::new();
            let mut good = false;
            for link in &row.links {
                let Some((page, anchor)) = resolve(reference_name, link) else {
                    continue;
                };
                let Some((_, reading)) = readings.iter().find(|(n, _)| *n == page) else {
                    reasons.push(format!("`{link}` is not a page of the book"));
                    continue;
                };
                if anchor.is_empty() {
                    reasons.push(format!("`{link}` has no anchor"));
                    continue;
                }
                if !page_anchors(&page).contains(&anchor) {
                    reasons.push(format!("`{link}`: `{page}` has no heading `{anchor}`"));
                    continue;
                }
                let (unix, windows) = families(reading, leaf, globals);
                if !(unix && windows) {
                    reasons.push(format!(
                        "`{link}`: `{page}` holds no `tested` block that runs it on {}",
                        if unix {
                            "Windows"
                        } else if windows {
                            "Linux and macOS"
                        } else {
                            "either family"
                        }
                    ));
                    continue;
                }
                good = true;
            }
            if good {
                continue;
            }
            let why = if reasons.is_empty() {
                "it has no link to a page of the book".to_owned()
            } else {
                reasons.join("; ")
            };
            out.push(format!(
                "`{name}`: its row ({reference_name}:{}) does not link to an example: {why}. Link the row to the heading of the page that shows it",
                row.line
            ));
        }
    }
    out
}
