//! The one reader of the book's pages, shared by the check (`scripts/check-book-blocks.sh`, which
//! runs `tests/book_check.rs`), the runner (`tests/book_blocks.rs`) and the guard
//! (`tests/book_guard.rs`), so that the three cannot disagree on what a command block is
//! (REQ-ENG-009; external design §22.3; handoff 019c, item 1).
//!
//! It reads a page with `pulldown-cmark`, the parser mdbook renders with: a dev-dependency of
//! `crates/mimlys` only. The parser says where a block is, what kind it is and what it stands in
//! (a list item, a quote); the rules of how the pages are written are this module's, and are the
//! rules of the line reader it replaced: a refusal that reader made because it could not read a
//! shape (a fence in a quote, on a list marker's line, indented four columns; a comment that
//! opens where GitHub and mdbook read it differently) stays a rule here, explicit, not something
//! the parser gives.
//!
//! What a page is, and the rules, are in external design §22.3.

#![allow(dead_code)]

pub mod guard;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};

/// The languages a fenced block may have (external design §22.3): what is allowed, not what is
/// refused. A new one is added here on purpose, with its fixture `allowed-<name>.md`.
pub const COMMAND_LANGUAGES: [&str; 2] = ["sh", "powershell"];
/// The languages of an output or configuration block.
pub const OUTPUT_LANGUAGES: [&str; 4] = ["text", "toml", "json", "diff"];
/// The reasons a block may give for not being run.
pub const REASONS: [&str; 4] = ["install", "model", "machine", "illustration"];
/// The label of a `sh` twin, and of a `powershell` one.
pub const UNIX_LABEL: &str = "On Linux and macOS:";
pub const WINDOWS_LABEL: &str = "On Windows:";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Sh,
    PowerShell,
}

/// The two kinds of platform the blocks are written for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// Linux and macOS.
    Unix,
    Windows,
}

pub const HERE: Platform = if cfg!(windows) {
    Platform::Windows
} else {
    Platform::Unix
};

/// A command block of a page: its info string read.
#[derive(Debug, Clone)]
pub struct Block {
    pub lang: Lang,
    /// A block CI runs: `tested`, or `tested=model` (which counts as tested for the guard).
    pub tested: bool,
    /// `tested=model`: only the model job runs it, with an engine serving the job's small model
    /// at the engine's usual address (external design §22.5). Always also `tested`.
    pub model: bool,
    pub unix_only: bool,
    pub windows_only: bool,
    /// One block for the two shells (written as `sh`).
    pub both_shells: bool,
    /// The line of its opening fence, from 1.
    pub line: usize,
    /// What the page shows in it, the fence's indentation removed, each line ended.
    pub text: String,
    /// Whether its info string is one the check accepts.
    pub ok: bool,
}

impl Block {
    /// The shell `platform` runs it with, if it runs it at all: `sh` on Unix, `powershell` on
    /// Windows, not the other platform's own, and a `both-shells` block with each one's own.
    pub fn shell_on(&self, platform: Platform) -> Option<Lang> {
        let runs = |shell| match shell {
            Lang::Sh => self.lang == Lang::Sh && !self.windows_only,
            Lang::PowerShell => {
                self.both_shells || (self.lang == Lang::PowerShell && !self.unix_only)
            }
        };
        let shell = match platform {
            Platform::Unix => Lang::Sh,
            Platform::Windows => Lang::PowerShell,
        };
        (self.tested && runs(shell)).then_some(shell)
    }
}

/// A rule the page does not follow.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Refusal {
    pub line: usize,
    pub message: String,
    /// A rule of pairing and labels (twins, labels), judged over the whole page; the others are
    /// rules of one block's shape.
    pub pairing: bool,
}

/// What one page holds.
#[derive(Debug, Default)]
pub struct Reading {
    /// Its command blocks, in order.
    pub blocks: Vec<Block>,
    /// Its refusals, in the order of their lines.
    pub refusals: Vec<Refusal>,
    /// The `sh`/`powershell` twin pairs.
    pub pairs: usize,
}

impl Reading {
    /// The refusals of the shape of a block (not of pairing and labels).
    pub fn block_refusals(&self) -> impl Iterator<Item = &Refusal> {
        self.refusals.iter().filter(|r| !r.pairing)
    }
}

/// The command blocks of a page, in order, for the runner. An `Err` names the page and the line
/// of a block whose shape or info string is not one the check accepts (the check names it first;
/// the runner does not run what it does not understand). Pairing and labels are the check's
/// alone: a page of one block for the runner's own tests is a page here.
pub fn command_blocks(page: &str, markdown: &str) -> Result<Vec<Block>, String> {
    let reading = read(markdown.as_bytes());
    if let Some(r) = reading.block_refusals().next() {
        return Err(format!("{page}:{}: {}", r.line, r.message));
    }
    Ok(reading.blocks)
}

// ---------------------------------------------------------------------------------------------
// Words of the line reader: blanks, columns, fences, markers.

/// The white space Markdown knows around a fence: a space and a tab, and not the other characters
/// `str::trim` takes (a no-break space before three backticks makes no fence).
const BLANK: [char; 2] = [' ', '\t'];

fn trim(s: &str) -> &str {
    s.trim_matches(BLANK)
}

fn unindent(s: &str) -> &str {
    s.trim_start_matches(BLANK)
}

/// The columns a line is indented, a tab going to the next multiple of 4.
fn indent(line: &str) -> usize {
    line.chars()
        .take_while(|c| BLANK.contains(c))
        .fold(0, |n, c| if c == '\t' { n + 4 - n % 4 } else { n + 1 })
}

/// The fence a line opens, if it does (`s` has its indentation removed): its character, its length
/// and its info string. A backtick fence has no backtick in its info string.
fn opens(s: &str) -> Option<(char, usize, String)> {
    let c = s.chars().next()?;
    if c != '`' && c != '~' {
        return None;
    }
    let n = s.chars().take_while(|x| *x == c).count();
    if n < 3 || (c == '`' && s[n..].contains('`')) {
        return None;
    }
    Some((c, n, trim(&s[n..]).to_owned()))
}

/// Whether `rest` (its indentation removed) closes a fence of `c`, `n` long.
fn closes(rest: &str, c: char, n: usize) -> bool {
    let t = trim(rest);
    t.starts_with(c) && t.chars().all(|x| x == c) && t.chars().count() >= n
}

/// What a line holds after its block quote, list, definition and footnote markers.
struct Content {
    rest: String,
    quoted: bool,
    marked: bool,
    /// What follows a marker is indented enough to be a code block.
    deep: bool,
}

fn content(line: &str) -> Content {
    let mut c = Content {
        rest: line.to_owned(),
        quoted: false,
        marked: false,
        deep: false,
    };
    let mut s = line;
    while !s.is_empty() {
        // A thematic break, not a list.
        if s.starts_with(['-', '*', '_'])
            && s.chars().all(|x| matches!(x, '-' | '*' | '_' | ' ' | '\t'))
        {
            break;
        }
        if let Some(after) = s.strip_prefix('>') {
            c.quoted = true;
            s = after;
            if indent(s) >= 5 && !unindent(s).is_empty() {
                c.deep = true;
            }
        } else if let Some(len) = marker_len(s) {
            c.marked = true;
            let m = &s[..len];
            s = &s[len..];
            let blanks = m.trim_start_matches(|x| !BLANK.contains(&x));
            if !s.is_empty() && (blanks.len() >= 5 || blanks.contains('\t')) {
                c.deep = true;
            }
        } else {
            break;
        }
        s = unindent(s);
    }
    c.rest = s.to_owned();
    c
}

/// The length of a list, definition or footnote marker at the start of `s`, with the blanks after it.
fn marker_len(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = 0;
    if matches!(b.first(), Some(b'-' | b'+' | b'*' | b':')) {
        i = 1;
    } else if b.first().is_some_and(u8::is_ascii_digit) {
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if !matches!(b.get(i), Some(b'.' | b')')) {
            i = 0;
        } else {
            i += 1;
        }
    }
    if i > 0 {
        let j = i + s[i..].len() - s[i..].trim_start_matches(BLANK).len();
        if j > i || i == s.len() {
            return Some(j);
        }
    }
    // A footnote definition: `[^label]:` and the blanks after it.
    if let Some(after) = s.strip_prefix("[^")
        && let Some(end) = after.find(']')
        && after[end + 1..].starts_with(':')
    {
        let used = 2 + end + 2;
        let blanks = s[used..].len() - s[used..].trim_start_matches(BLANK).len();
        return Some(used + blanks);
    }
    None
}

/// Does the line `s` leave a comment open?
fn opencomment(mut s: &str) -> bool {
    while let Some(i) = s.find("<!--") {
        // `<!-->` is a whole comment.
        s = &s[i + 2..];
        let Some(i) = s.find("-->") else {
            return true;
        };
        s = &s[i + 3..];
    }
    false
}

/// A line of a command block holds printable ASCII and tabs (a carriage return at the end of a
/// line is a line end, taken off before this). The first character that is not, named by its code
/// point, or the byte itself where it starts no UTF-8 character.
fn not_ascii(line: &[u8]) -> Option<String> {
    for (i, &b) in line.iter().enumerate() {
        if b == 9 || b == 13 || (32..=126).contains(&b) {
            continue;
        }
        let len = match b {
            0xC2..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF4 => 4,
            _ => 1,
        };
        if len > 1 {
            if let Some(chunk) = line.get(i..i + len)
                && let Ok(s) = std::str::from_utf8(chunk)
            {
                let ch = s.chars().next().unwrap();
                return Some(format!("the character U+{:04X}", ch as u32));
            }
        } else if b < 0x80 {
            return Some(format!("the character U+{b:04X}"));
        }
        return Some(format!("the byte 0x{b:02X}, which is not UTF-8,"));
    }
    None
}

fn words(list: &[&str]) -> String {
    let n = list.len();
    let mut said = String::new();
    for (i, w) in list.iter().enumerate() {
        said.push_str(match i {
            0 => "",
            _ if i == n - 1 => " or ",
            _ => ", ",
        });
        said.push_str(&format!("`{w}`"));
    }
    said
}

fn choice() -> String {
    format!(
        "write a command block as {}, with its mark, and an output or configuration block as {}",
        words(&COMMAND_LANGUAGES),
        words(&OUTPUT_LANGUAGES)
    )
}

const UNCLOSED: &str = "a `<!--` that its line does not close, and that is not a comment of several lines at the margin: it can hide what follows from the reader; close it on this line";
const PRE: &str =
    "a `<pre>` element, a code block whose language the check cannot read: write a fence";

// ---------------------------------------------------------------------------------------------
// A fence judged: its info string, and what pairing and labels will need.

#[derive(Debug)]
struct Judged {
    lang: String,
    scope: String,
    line: usize,
    ok: bool,
    marks: u32,
    tested: bool,
    model: bool,
    body: String,
    /// The one line paragraph right before it, exactly (its label, if it is one).
    label: String,
    /// The label a reader sees last before it, however written.
    above: String,
    /// The paragraph of one line before it that is nearly a label.
    near: String,
    text: String,
    /// The info string, for the runner's flags.
    parts: Vec<String>,
}

impl Judged {
    fn alone(&self) -> bool {
        (self.lang == "sh" && self.scope == "unix-only")
            || (self.lang == "powershell" && self.scope == "windows-only")
    }
}

/// A label as it reads without emphasis, colon and case.
fn loose(t: &str) -> String {
    t.replace(['*', '_'], "")
        .trim_end_matches(':')
        .to_lowercase()
}

/// The label that `t` is nearly: `None` if `t` is a label, or nothing like one.
fn nearly(t: &str) -> Option<&'static str> {
    if t == UNIX_LABEL || t == WINDOWS_LABEL {
        return None;
    }
    if loose(t) == loose(UNIX_LABEL) {
        return Some(UNIX_LABEL);
    }
    (loose(t) == loose(WINDOWS_LABEL)).then_some(WINDOWS_LABEL)
}

fn a_label(t: &str) -> bool {
    t == UNIX_LABEL || t == WINDOWS_LABEL
}

/// What the container stack of the walk holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ctx {
    Quote,
    List,
    /// A list item, with the line of its marker.
    Item(usize),
    Other,
}

/// The block before another, at one depth.
#[derive(Debug, Clone, Copy)]
enum Sib {
    None,
    /// A paragraph of one line, at that line (0-based).
    Para(usize),
    Other,
}

struct Reader {
    /// The page's lines as written (a carriage return at a line's end taken off).
    raw: Vec<Vec<u8>>,
    /// The same, as text (what is no UTF-8 replaced), for the parser and the rules of text.
    lines: Vec<String>,
    refusals: BTreeSet<Refusal>,
    judged: Vec<Judged>,
    /// Lines (0-based) that belong to a code block or an HTML block, which the line rules of
    /// paragraphs do not look at.
    covered: BTreeSet<usize>,
    /// Lines that hold inline HTML, and the lines that hold inline code (ranges, as lines of the
    /// source).
    inline_html: BTreeSet<usize>,
    /// Fences that are output blocks: their opening lines (0-based).
    outputs: BTreeSet<usize>,
    /// Lines of fences that were judged or refused, so that a stray label can tell them apart.
    fences: BTreeSet<usize>,
    /// The line index up to which a fence the line reader scanned reaches.
    scanned_until: usize,
}

impl Reader {
    fn refuse(&mut self, line0: usize, message: impl Into<String>) {
        self.refusals.insert(Refusal {
            line: line0 + 1,
            message: message.into(),
            pairing: false,
        });
    }

    fn refuse_pairing(&mut self, line0: usize, message: impl Into<String>) {
        self.refusals.insert(Refusal {
            line: line0 + 1,
            message: message.into(),
            pairing: true,
        });
    }

    /// Judges the info string of a fence opened at `line0`.
    fn judge(&mut self, line0: usize, info: &str, body: String, text: String) -> Option<usize> {
        let parts: Vec<&str> = if info.is_empty() {
            Vec::new()
        } else {
            info.split(',').collect()
        };
        let mut lang = parts.first().map_or("", |p| trim(p)).to_owned();
        let mut extra = String::new();
        if let Some(at) = lang.find(BLANK) {
            extra = trim(&lang[at..]).to_owned();
            lang.truncate(at);
        }
        if lang.is_empty() {
            self.refuse(line0, format!("a block with no language: {}", choice()));
            return None;
        }
        if !COMMAND_LANGUAGES.contains(&lang.as_str()) && !OUTPUT_LANGUAGES.contains(&lang.as_str())
        {
            let low = lang.to_lowercase();
            if COMMAND_LANGUAGES.contains(&low.as_str()) || OUTPUT_LANGUAGES.contains(&low.as_str())
            {
                self.refuse(
                    line0,
                    format!("the language `{lang}` is not spelled so: write `{low}`"),
                );
            } else if low == "bash" {
                self.refuse(
                    line0,
                    format!("the language `{lang}` is not on the list: write `sh`, with its mark"),
                );
            } else {
                self.refuse(
                    line0,
                    format!("the language `{lang}` is not on the list: {}", choice()),
                );
            }
            return None;
        }
        if OUTPUT_LANGUAGES.contains(&lang.as_str()) {
            self.outputs.insert(line0);
            return None;
        }
        let (mut marks, mut scope, mut reason, mut ok, mut clash) =
            (0u32, String::new(), String::new(), true, false);
        let mut at = 0;
        let n = parts.len();
        if !extra.is_empty() {
            self.refuse(line0, format!("`{extra}` in the info string is none of tested, tested=model, untested=<reason>, unix-only, windows-only, both-shells"));
            ok = false;
        }
        let mut tested = false;
        let mut model = false;
        for k in 2..=n {
            let w = trim(parts[k - 1]);
            if w == "tested" || w == "tested=model" {
                marks += 1;
                reason = "tested".into();
                tested = true;
                model = w == "tested=model";
            } else if let Some(m) = w.strip_prefix("tested=") {
                // The one mark with a value is `tested=model`; a malformed one is refused with
                // what to write, and counts as a mark (so it is not also "no mark").
                marks += 1;
                self.refuse(
                    line0,
                    format!(
                        "the mark `tested={m}` is not one: write `tested`, or `tested=model` for a block the model job runs"
                    ),
                );
                ok = false;
            } else if let Some(r) = w.strip_prefix("untested=") {
                marks += 1;
                if !REASONS.contains(&r) {
                    self.refuse(
                        line0,
                        format!(
                            "the reason `{r}` is not one of install, model, machine, illustration"
                        ),
                    );
                    ok = false;
                }
                reason = "untested".into();
            } else if matches!(w, "unix-only" | "windows-only" | "both-shells") {
                if !scope.is_empty() {
                    if (w == "both-shells") != (scope == "both-shells") {
                        let other = if w == "both-shells" {
                            scope.as_str()
                        } else {
                            w
                        };
                        self.refuse(line0, format!("`both-shells` beside `{other}`: a block is for both shells or for one platform"));
                        clash = true;
                    } else {
                        self.refuse(line0, "two platform words");
                    }
                    ok = false;
                }
                scope = w.to_owned();
                at = k;
            } else {
                self.refuse(line0, format!("`{w}` in the info string is none of tested, tested=model, untested=<reason>, unix-only, windows-only, both-shells"));
                ok = false;
            }
        }
        // A block whose platform is refused is judged for neither twin nor label: one reason is
        // enough, and what it should be is not known.
        if clash {
            scope = "refused".into();
        } else if lang == "powershell" && scope == "both-shells" {
            self.refuse(line0, "a `powershell` block that is `both-shells`: write a command both shells share once, as a `sh` block");
            ok = false;
            scope = "refused".into();
        }
        if !scope.is_empty() && scope != "refused" && at != n {
            self.refuse(line0, format!("`{scope}` is not the last word of the info string: write the platform word last, after the mark"));
            ok = false;
        }
        if marks == 0 {
            self.refuse(line0, format!("a `{lang}` block with no mark: write `{lang},tested`, `{lang},tested=model` or `{lang},untested=<reason>`"));
            ok = false;
        }
        if marks > 1 {
            self.refuse(
                line0,
                format!("a `{lang}` block with {marks} marks, not one"),
            );
            ok = false;
        }
        if lang == "sh" && scope == "windows-only" {
            self.refuse(
                line0,
                "a `sh` block that is `windows-only`: it would run nowhere",
            );
            ok = false;
        }
        if lang == "powershell" && scope == "unix-only" {
            self.refuse(
                line0,
                "a `powershell` block that is `unix-only`: it would run nowhere",
            );
            ok = false;
        }
        let _ = reason;
        self.judged.push(Judged {
            lang,
            scope,
            line: line0,
            ok,
            marks,
            tested,
            model,
            body,
            label: String::new(),
            above: String::new(),
            near: String::new(),
            text,
            parts: parts.iter().map(|p| trim(p).to_owned()).collect(),
        });
        Some(self.judged.len() - 1)
    }
}

/// How the walk of the parser's events keeps what the labels need.
#[derive(Default)]
struct Words {
    /// The words of the line being read, and of the last line that showed any.
    current: String,
    last: String,
    /// The paragraph just ended, if it is one of one line: its line (0-based).
    near: Option<usize>,
    /// A label paragraph that stands alone (its line, 0-based) and has not met what follows it.
    stray: Option<usize>,
    /// The paragraph being read: its first line (0-based) and whether it is, whole, a label.
    para: Option<(usize, bool)>,
}

impl Words {
    fn flush(&mut self) {
        let t = trim(&self.current).replace('\u{a0}', " ");
        let t = trim(&t).to_owned();
        if !t.is_empty() {
            self.last = t;
        }
        self.current.clear();
    }
}

/// Reads one page. `bytes` are the page as saved: a byte that is no UTF-8 is named by the refusal
/// of the command block that holds it, never passed.
pub fn read(bytes: &[u8]) -> Reading {
    let mut bytes = bytes;
    let mut first_refusal: Option<(usize, String)> = None;
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        bytes = &bytes[3..];
        first_refusal = Some((0, "a byte order mark: save the page without it".into()));
    }
    let mut raw: Vec<Vec<u8>> = bytes.split(|b| *b == b'\n').map(<[u8]>::to_vec).collect();
    if bytes.ends_with(b"\n") || bytes.is_empty() {
        raw.pop();
    }
    for line in &mut raw {
        if line.last() == Some(&b'\r') {
            line.pop();
        }
    }
    let lines: Vec<String> = raw
        .iter()
        .map(|l| String::from_utf8_lossy(l).replace('\r', " "))
        .collect();
    let mut r = Reader {
        raw,
        lines,
        refusals: BTreeSet::new(),
        judged: Vec::new(),
        covered: BTreeSet::new(),
        inline_html: BTreeSet::new(),
        outputs: BTreeSet::new(),
        fences: BTreeSet::new(),
        scanned_until: 0,
    };
    if let Some((line, message)) = first_refusal {
        r.refuse(line, message);
    }
    // A carriage return inside a line, which a renderer takes for a line end, and an mdbook
    // directive, which can bring in blocks the check does not read: both of every line.
    for i in 0..r.raw.len() {
        if r.raw[i].contains(&b'\r') {
            r.refuse(
                i,
                "a carriage return inside a line, which a renderer takes for a line end",
            );
        }
        let line = r.lines[i].clone();
        let mut t = line.as_str();
        let mut consumed = 0;
        while let Some((start, after)) = directive_at(t) {
            let escaped = consumed + start > 0 && line.as_bytes()[consumed + start - 1] == b'\\';
            let rest = &t[after..];
            consumed += after;
            t = rest;
            let title = t
                .strip_prefix("title")
                .is_some_and(|x| x.starts_with(BLANK));
            if !escaped && !title {
                r.refuse(
                    i,
                    "an mdbook directive: the check does not read what it brings in",
                );
                break;
            }
        }
    }
    r.walk();
    r.finish()
}

/// The next `{{` of `s` that opens a directive (blanks, then `#` or the end of the line): where it
/// starts, and where the text after its `#` starts.
fn directive_at(s: &str) -> Option<(usize, usize)> {
    let mut from = 0;
    while let Some(i) = s[from..].find("{{") {
        let at = from + i;
        let after = s[at + 2..].trim_start_matches(BLANK);
        let used = s.len() - after.len();
        if after.starts_with('#') {
            return Some((at, used + 1));
        }
        if after.is_empty() {
            return Some((at, used));
        }
        from = at + 1;
    }
    None
}

const MARKER: &str = "the comment that marked a block as tested is retired: write `tested` in the block's info string (`sh,tested`), the one way to mark a block";
const RAW: &str = "raw HTML, which the pages do not hold (a tag, inline or as a block): write Markdown; a comment may stand on lines of its own at the margin, closed there";
const NEVER_CLOSED: &str = "a `<!--` that is never closed: it hides the rest of the page";
const RISKY: &str = "raw HTML that can hold what the check does not read: write Markdown";
const OFF_MARGIN: &str = "a comment of several lines that does not start at the margin: the check cannot tell where it ends";

/// The text of a line as the parser's offsets see it.
struct Offsets {
    starts: Vec<usize>,
}

impl Offsets {
    fn of(lines: &[String]) -> (String, Self) {
        let mut text = String::new();
        let mut starts = Vec::with_capacity(lines.len());
        for l in lines {
            starts.push(text.len());
            text.push_str(l);
            text.push('\n');
        }
        (text, Self { starts })
    }

    /// The line (0-based) that holds byte `at`.
    fn line(&self, at: usize) -> usize {
        self.starts.partition_point(|&s| s <= at).saturating_sub(1)
    }
}

/// A code block being read.
struct Code {
    fenced: bool,
    info: String,
    start: usize,
    text: String,
    quoted: bool,
    on_marker: bool,
    prev: Sib,
    above: String,
    near: Option<usize>,
}

/// Is `<pre` (a `<pre` element, any case) in `line`, outside inline code?
fn has_pre(line: &str) -> bool {
    let s = line.to_lowercase().replace("\\`", "");
    let mut out = String::new();
    let mut in_code = false;
    for c in s.chars() {
        if c == '`' {
            in_code = !in_code;
        } else if !in_code {
            out.push(c);
        }
    }
    out.match_indices("<pre").any(|(i, _)| {
        out[i + 4..]
            .chars()
            .next()
            .is_none_or(|c| matches!(c, ' ' | '\t' | '/' | '>'))
    })
}

/// Raw HTML that does not end at an empty line, so its extent here could differ from the page.
fn risky(s: &str) -> bool {
    let low = s.to_lowercase();
    ["<script", "<style", "<textarea"].iter().any(|t| {
        low.strip_prefix(t).is_some_and(|r| {
            r.chars()
                .next()
                .is_none_or(|c| matches!(c, ' ' | '\t' | '/' | '>'))
        })
    }) || ((s.starts_with("<!") || s.starts_with("<?")) && !s.starts_with("<!--"))
}

fn inside(what: &str, from: usize) -> String {
    format!(
        "{what} inside a comment or raw HTML (from line {}): move it out, and leave an empty line after raw HTML",
        from + 1
    )
}

/// The mdbook version whose options the reader's (set in `Reader::walk`) were checked against. The workflows
/// install a version of their own; a test (`req_eng_009_the_mdbook_version_the_workflows_install_is_the_one_the_readers_options_were_checked_against`)
/// fails when it is another, so that a bump of mdbook fails until the options are checked again and the two move together.
pub const MDBOOK_CHECKED: &str = "0.5.4";

impl Reader {
    fn walk(&mut self) {
        let (text, offs) = Offsets::of(&self.lines);
        // The options of mdbook 0.5.4 (the version CI installs, `.github/workflows/book.yml`; it is `MDBOOK_CHECKED`, and
        // a test holds the two to each other), so that this
        // reader sees the structure of a page as the book's renderer does (handoff 019c-8, answer 5).
        // They were found by running that version on a page that uses each syntax, and reading the HTML
        // it wrote (the source of mdbook was not read): tables, footnotes (the `[^1]` form, not the old
        // `^[inline]` one), strikethrough, task lists, heading attributes (`{#id .class}`), GFM
        // (a block quote's `[!NOTE]` tag) and definition lists are on; superscript, subscript, math,
        // wiki links, the metadata blocks (`---` and `+++`) and container extensions (`:::`) are off. The two
        // lists match. Smart punctuation is also on in mdbook; it changes the text of a rendering (quotes,
        // dashes, ellipses), never a block's shape, and a command block's text is code, so it is left off here.
        let mut opts = Options::empty();
        opts.insert(Options::ENABLE_TABLES);
        opts.insert(Options::ENABLE_FOOTNOTES);
        opts.insert(Options::ENABLE_STRIKETHROUGH);
        opts.insert(Options::ENABLE_TASKLISTS);
        opts.insert(Options::ENABLE_HEADING_ATTRIBUTES);
        opts.insert(Options::ENABLE_GFM);
        opts.insert(Options::ENABLE_DEFINITION_LIST);
        let mut stack: Vec<Ctx> = Vec::new();
        let mut sib: Vec<Sib> = vec![Sib::None];
        let mut w = Words::default();
        let mut para: Option<(usize, usize)> = None;
        let mut code: Option<Code> = None;
        let mut html: Option<usize> = None;
        let mut inline_code: Vec<Range<usize>> = Vec::new();
        let mut bodies: Vec<(usize, usize)> = Vec::new();
        for (event, range) in Parser::new_ext(&text, opts).into_offset_iter() {
            match event {
                Event::Start(Tag::CodeBlock(kind)) => {
                    w.flush();
                    let start = offs.line(range.start);
                    let (fenced, info) = match kind {
                        CodeBlockKind::Fenced(info) => (true, trim(&info).to_owned()),
                        CodeBlockKind::Indented => (false, String::new()),
                    };
                    let on_marker = stack.iter().rev().find_map(|c| match c {
                        Ctx::Item(l) => Some(*l == start),
                        _ => None,
                    }) == Some(true);
                    code = Some(Code {
                        fenced,
                        info,
                        start,
                        text: String::new(),
                        quoted: stack.contains(&Ctx::Quote),
                        on_marker,
                        prev: *sib.last().unwrap(),
                        above: std::mem::take(&mut w.last),
                        near: w.near.take(),
                    });
                }
                Event::End(TagEnd::CodeBlock) => {
                    let Some(c) = code.take() else { continue };
                    let end = offs.line(range.end.saturating_sub(1)).max(c.start);
                    bodies.push((c.start, end));
                    self.code_block(c, end, &mut w);
                    *sib.last_mut().unwrap() = Sib::Other;
                }
                Event::Text(t) if code.is_some() => code.as_mut().unwrap().text.push_str(&t),
                Event::Start(Tag::HtmlBlock) => html = Some(offs.line(range.start)),
                Event::End(TagEnd::HtmlBlock) => {
                    let start = html.take().unwrap_or(0);
                    let end = offs.line(range.end.saturating_sub(1)).max(start);
                    self.html_block(start, end, &stack);
                    *sib.last_mut().unwrap() = Sib::Other;
                }
                Event::Html(_) => {}
                Event::InlineHtml(_) => {
                    self.inline_html.insert(offs.line(range.start));
                }
                Event::Start(Tag::Paragraph) => {
                    let first = offs.line(range.start);
                    let last = offs.line(range.end.saturating_sub(1)).max(first);
                    let label = last == first
                        && a_label(trim(&self.lines[first]))
                        && indent(&self.lines[first]) <= 3;
                    w.para = Some((first, label));
                    w.flush();
                    para = Some((first, last));
                }
                Event::End(TagEnd::Paragraph) => {
                    w.flush();
                    w.para = None;
                    let (first, last) = para.take().unwrap_or((0, 0));
                    if first == last {
                        w.near = Some(first);
                        *sib.last_mut().unwrap() = Sib::Para(first);
                        if a_label(trim(&self.lines[first])) && indent(&self.lines[first]) <= 3 {
                            w.stray = Some(first);
                        }
                    } else {
                        w.near = None;
                        *sib.last_mut().unwrap() = Sib::Other;
                    }
                }
                Event::Start(Tag::Heading { .. } | Tag::Table(_)) => w.flush(),
                Event::End(TagEnd::Heading(_) | TagEnd::Table) => {
                    w.flush();
                    w.near = None;
                    *sib.last_mut().unwrap() = Sib::Other;
                }
                Event::End(TagEnd::TableCell | TagEnd::TableRow | TagEnd::TableHead) => {
                    w.flush();
                    w.near = None;
                }
                Event::Start(Tag::BlockQuote(_)) => {
                    w.flush();
                    stack.push(Ctx::Quote);
                    sib.push(Sib::None);
                }
                Event::Start(Tag::List(_)) => {
                    stack.push(Ctx::List);
                    sib.push(Sib::None);
                }
                Event::Start(Tag::Item) => {
                    w.flush();
                    stack.push(Ctx::Item(offs.line(range.start)));
                    sib.push(Sib::None);
                }
                Event::Start(
                    Tag::FootnoteDefinition(_)
                    | Tag::DefinitionList
                    | Tag::DefinitionListTitle
                    | Tag::DefinitionListDefinition,
                ) => {
                    w.flush();
                    stack.push(Ctx::Other);
                    sib.push(Sib::None);
                }
                Event::End(
                    TagEnd::BlockQuote(_)
                    | TagEnd::List(_)
                    | TagEnd::Item
                    | TagEnd::FootnoteDefinition
                    | TagEnd::DefinitionList
                    | TagEnd::DefinitionListTitle
                    | TagEnd::DefinitionListDefinition,
                ) => {
                    w.flush();
                    w.near = None;
                    stack.pop();
                    sib.pop();
                    *sib.last_mut().unwrap() = Sib::Other;
                }
                Event::Rule => {
                    self.stray_met(&mut w);
                    w.flush();
                    w.last = "\u{0}".into();
                    w.near = None;
                    *sib.last_mut().unwrap() = Sib::Other;
                }
                Event::Text(t) => {
                    if !trim(&t.replace('\u{a0}', " ")).is_empty() {
                        self.stray_met(&mut w);
                    }
                    w.current.push_str(&t);
                }
                Event::Code(t) => {
                    self.stray_met(&mut w);
                    w.current.push_str(&t);
                    inline_code.push(range);
                }
                Event::SoftBreak | Event::HardBreak => w.flush(),
                _ => {}
            }
        }
        self.stray_met(&mut w);
        self.text_lines(&offs, &inline_code);
    }

    /// What follows a label that stands alone, when it is words: another label, or anything else
    /// (a fence settles it itself, in `code_block`, where its language is known).
    fn stray_met(&mut self, w: &mut Words) {
        let Some(at) = w.stray.take() else { return };
        let label = trim(&self.lines[at]).to_owned();
        let over = match w.para {
            Some((k, true)) => format!("over another label (line {})", k + 1),
            _ => "over nothing: no block follows it".to_owned(),
        };
        self.refuse_pairing(
            at,
            format!("the label `{label}` {over}: a label stands only right before the command block it is for"),
        );
    }

    /// The line rules of text: a `<!--` that its line does not close, and inline HTML.
    fn text_lines(&mut self, offs: &Offsets, inline_code: &[Range<usize>]) {
        let mut masked: BTreeMap<usize, Vec<Range<usize>>> = BTreeMap::new();
        for r in inline_code {
            let (a, b) = (offs.line(r.start), offs.line(r.end.saturating_sub(1)));
            for l in a..=b {
                let from = if l == a { r.start - offs.starts[l] } else { 0 };
                let to = if l == b {
                    r.end - offs.starts[l]
                } else {
                    self.lines[l].len()
                };
                masked.entry(l).or_default().push(from..to);
            }
        }
        for i in 0..self.lines.len() {
            if self.covered.contains(&i) {
                continue;
            }
            let mut line = self.lines[i].clone();
            if let Some(ranges) = masked.get(&i) {
                let mut bytes = line.clone().into_bytes();
                for r in ranges {
                    for b in &mut bytes[r.start.min(line.len())..r.end.min(line.len())] {
                        *b = b' ';
                    }
                }
                line = String::from_utf8_lossy(&bytes).into_owned();
            }
            if opencomment(&line) {
                self.refuse(i, UNCLOSED);
            } else if self.inline_html.contains(&i) {
                if has_pre(&self.lines[i]) {
                    self.refuse(i, PRE);
                } else {
                    self.refuse(i, RAW);
                }
            } else if has_pre(&line) {
                self.refuse(i, PRE);
            }
        }
    }

    /// The old fence scan: from the line of an opening fence, what the line reader saw: the line
    /// that closes it, and the lines that are out of step with it.
    fn scan_fence(
        &mut self,
        start: usize,
        findent: usize,
        fchar: char,
        flen: usize,
    ) -> Option<usize> {
        let mut bad = false;
        for i in start + 1..self.lines.len() {
            let line = self.lines[i].clone();
            let cols = indent(&line);
            let rest = unindent(&line);
            if closes(rest, fchar, flen) {
                if cols == findent || bad {
                    return Some(i);
                }
                if cols <= findent + 3 {
                    self.refuse(i, format!("a closing fence not indented as its opening fence (line {}): align the two", start + 1));
                    return Some(i);
                }
            } else if !rest.is_empty() && cols < findent && !bad {
                self.refuse(i, format!("a line less indented than the fence of its block (line {}), where a list item would end the block: indent it as the fence", start + 1));
                bad = true;
            }
        }
        None
    }

    fn code_block(&mut self, c: Code, end: usize, w: &mut Words) {
        w.near = None;
        w.last.clear();
        for l in c.start..=end {
            self.covered.insert(l);
        }
        let first = self.lines[c.start].clone();
        if !c.fenced {
            // An indented code block has no language. A fence indented four columns is one too.
            let at = c.start;
            let msg = if opens(unindent(&first)).is_some() {
                "a fence indented four or more columns, which the check does not read: indent it three at most"
            } else if indent(&first) >= 4 {
                "an indented code block (four or more columns), which has no language: write a fence"
            } else {
                "an indented code block after a quote or list marker, which has no language: write a fence"
            };
            self.refuse(at, msg);
            self.stray_fence(w, c.start, false);
            return;
        }
        // What the line reader scanned past is part of the fence before it.
        if c.start > 0 && c.start <= self.scanned_until && !self.fences.is_empty() {
            w.stray = None;
            return;
        }
        self.fences.insert(c.start);
        let cols = indent(&first);
        let marker_rest = content(&first);
        let (fchar, flen) = opens(if c.on_marker {
            &marker_rest.rest
        } else {
            unindent(&first)
        })
        .map_or(('`', 3), |(ch, n, _)| (ch, n));
        if c.quoted {
            self.refuse(c.start, "a fence in a block quote, which the check does not read: write it outside the quote");
            self.stray_fence(w, c.start, false);
            return;
        }
        if c.on_marker {
            self.refuse(c.start, "a fence on the line of a list marker, which the check does not read: give the fence a line of its own");
            let findent = first.len() - marker_rest.rest.len();
            let close = self.scan_fence(c.start, findent, fchar, flen);
            self.scanned_until = close.unwrap_or(self.lines.len());
            if close.is_none() {
                self.refuse(c.start, "a fenced block that is never closed");
            }
            self.stray_fence(w, c.start, false);
            return;
        }
        if cols >= 4 {
            self.refuse(c.start, "a fence indented four or more columns, which the check does not read: indent it three at most");
            self.stray_fence(w, c.start, false);
            return;
        }
        let close = self.scan_fence(c.start, cols, fchar, flen);
        self.scanned_until = close.unwrap_or(self.lines.len());
        for l in c.start..=close.unwrap_or(self.lines.len() - 1) {
            self.covered.insert(l);
        }
        if close.is_none() {
            self.refuse(c.start, "a fenced block that is never closed");
        }
        let body: String = c
            .text
            .lines()
            .map(|l| format!("{}\n", l.trim_end_matches(BLANK)))
            .collect();
        let judged = self.judge(c.start, &c.info, body, c.text.clone());
        let output = self.outputs.contains(&c.start);
        self.stray_fence(w, c.start, output);
        let Some(k) = judged else { return };
        let stop = close.unwrap_or(self.lines.len());
        for i in c.start + 1..stop {
            if let Some(name) = not_ascii(&self.raw[i]) {
                self.refuse(i, format!("{name} in a command block, which holds printable ASCII, tabs and line ends only"));
            }
        }
        // The labels: the one line paragraph right before, the last words shown, the near label.
        let label = match c.prev {
            Sib::Para(l)
                if (l == 0 || trim(&self.lines[l - 1]).is_empty())
                    && indent(&self.lines[l]) == cols =>
            {
                trim(&self.lines[l]).to_owned()
            }
            _ => String::new(),
        };
        let near = c
            .near
            .map(|l| trim(&self.lines[l]).to_owned())
            .filter(|t| nearly(t).is_some())
            .unwrap_or_default();
        let j = &mut self.judged[k];
        j.label = label;
        j.above = if a_label(&c.above) {
            c.above
        } else {
            String::new()
        };
        j.near = near;
    }

    /// A fence met after a label that stands alone: settled here, since only now is its language known.
    fn stray_fence(&mut self, w: &mut Words, line: usize, output: bool) {
        let Some(at) = w.stray.take() else { return };
        if output {
            let label = trim(&self.lines[at]).to_owned();
            self.refuse_pairing(
                at,
                format!("the label `{label}` over the output block of line {}: a label stands only right before the command block it is for", line + 1),
            );
        }
    }

    /// A block of raw HTML at lines `start..=end`.
    fn html_block(&mut self, start: usize, end: usize, stack: &[Ctx]) {
        for l in start..=end {
            self.covered.insert(l);
        }
        let first = self.lines[start].clone();
        let c = content(&first);
        let s = c.rest.as_str();
        let cols = indent(&first);
        let container = !stack.is_empty();
        let comment = s.starts_with("<!--") && !c.quoted;
        // A comment that stands on lines of its own at the margin, and closes there, is the one
        // raw HTML the pages hold.
        if comment && cols == 0 && !container {
            let closes_on_first = s[2..].contains("-->");
            let last = if closes_on_first {
                Some(start)
            } else {
                (start + 1..=end).find(|&i| self.lines[i].contains("-->"))
            };
            let Some(last) = last else {
                self.refuse(start, NEVER_CLOSED);
                return;
            };
            for i in start + 1..last {
                if opens(&content(&self.lines[i]).rest).is_some() {
                    self.refuse(i, inside("a fence", start));
                    return;
                }
            }
            if last > start && opens(&content(&self.lines[last]).rest).is_some() {
                self.refuse(last, inside("a fence", start));
                return;
            }
            let line = self.lines[last].clone();
            let from = if last == start {
                line.find("-->").map_or(0, |i| i.max(2))
            } else {
                line.find("-->").unwrap_or(0)
            };
            let after = &line[(from + 3).min(line.len())..];
            if opencomment(after) {
                self.refuse(last, UNCLOSED);
            } else if !trim(after).is_empty() {
                self.refuse(start, RAW);
            } else if last == start && trim(&first) == "<!-- tested -->" {
                self.refuse(start, MARKER);
            }
            return;
        }
        // Anything else is refused, and is refused with the reason that names what is wrong with
        // it, the first that applies.
        if comment && !s[2..].contains("-->") {
            // A comment that opens off the margin.
            self.refuse(start, if c.quoted { UNCLOSED } else { OFF_MARGIN });
            return;
        }
        let is_comment = comment;
        for i in start..=end {
            let line = self.lines[i].clone();
            let ct = content(&line);
            if !is_comment && has_pre(&line) {
                self.refuse(i, PRE);
                return;
            }
            if i == start {
                if risky(&ct.rest) {
                    self.refuse(i, RISKY);
                    return;
                }
                if opencomment(&ct.rest) {
                    self.refuse(i, UNCLOSED);
                    return;
                }
            } else if opens(&ct.rest).is_some() {
                self.refuse(i, inside("a fence", start));
                return;
            } else if indent(&line) >= 4 || ct.deep {
                self.refuse(i, inside("a line indented four or more columns", start));
                return;
            } else if risky(&ct.rest)
                || (ct.rest.starts_with("<!--") && !ct.rest[2..].contains("-->"))
            {
                self.refuse(
                    i,
                    inside(
                        "an unclosed comment or a tag the check does not read",
                        start,
                    ),
                );
                return;
            } else if opencomment(&line) {
                self.refuse(i, UNCLOSED);
                return;
            }
        }
        self.refuse(start, RAW);
    }

    /// The rules of pairing and labels, and the reading's result.
    fn finish(mut self) -> Reading {
        let nb = self.judged.len();
        let bare = |s: &str| s.trim_matches('\n').to_owned();
        let mut twin = vec![false; nb];
        let mut paired = vec![false; nb];
        let mut pairs = 0;
        // Twins: a `sh` block that is not unix-only is followed by the next command block, a
        // `powershell` one that is not windows-only; a `powershell` block that is not windows-only
        // is the twin of the block before it.
        for i in 0..nb {
            let j = &self.judged[i];
            if j.lang == "sh"
                && !matches!(j.scope.as_str(), "unix-only" | "both-shells" | "refused")
            {
                let line = j.line;
                if i + 1 == nb
                    || self.judged[i + 1].lang != "powershell"
                    || !self.judged[i + 1].scope.is_empty()
                {
                    self.refuse_pairing(line, "a `sh` block with no `powershell` twin after it (or mark it `unix-only` or `both-shells`)");
                } else {
                    twin[i] = true;
                    paired[i + 1] = true;
                    pairs += 1;
                    if bare(&self.judged[i].body) == bare(&self.judged[i + 1].body) {
                        let other = self.judged[i + 1].line + 1;
                        self.refuse_pairing(line, format!("a `sh` block and its `powershell` twin (line {other}) with the same text: write the command once, as one `sh` block marked `both-shells`, with no label"));
                    }
                }
            }
        }
        // A block for each platform alone, one next to the other, with one text, is one command.
        for i in 0..nb.saturating_sub(1) {
            let (a, b) = (&self.judged[i], &self.judged[i + 1]);
            if a.alone() && b.alone() && a.lang != b.lang && bare(&a.body) == bare(&b.body) {
                let msg = format!(
                    "a `{}` block next to a `{}` one (line {}) with the same text: write the command once, as one `sh` block marked `both-shells`, with no label",
                    a.scope,
                    b.scope,
                    b.line + 1
                );
                let line = a.line;
                self.refuse_pairing(line, msg);
            }
        }
        for i in 0..nb {
            let (lang, scope, line) = {
                let j = &self.judged[i];
                (j.lang.clone(), j.scope.clone(), j.line)
            };
            if lang == "powershell" && scope != "windows-only" && scope != "refused" && !paired[i] {
                self.refuse_pairing(
                    line,
                    "a `powershell` block with no `sh` twin before it (or mark it `windows-only`)",
                );
            }
            // The labels: none over a block for both shells; its own over a twin and over a block
            // for one platform. A near-label is named as one, whichever of these it stands over.
            let (label, above, near) = {
                let j = &self.judged[i];
                (j.label.clone(), j.above.clone(), j.near.clone())
            };
            if lang == "sh" && scope == "both-shells" {
                if !near.is_empty() {
                    let n = nearly(&near).unwrap_or("");
                    self.refuse_pairing(line, format!("a `both-shells` block under `{near}`, which is nearly the label `{n}`: it is for both shells, so it has no label"));
                } else if !above.is_empty() {
                    self.refuse_pairing(line, format!("a `both-shells` block under `{above}`: it is for both shells, so it has no label"));
                }
            }
            let what = if twin[i] || paired[i] {
                format!("a `{lang}` twin")
            } else if self.judged[i].alone() {
                format!("a `{lang}` block that is `{scope}`")
            } else {
                String::new()
            };
            let want = if lang == "sh" {
                UNIX_LABEL
            } else {
                WINDOWS_LABEL
            };
            if !what.is_empty() && label != want {
                if !near.is_empty() {
                    self.refuse_pairing(
                        line,
                        format!(
                            "{what} under `{near}`, which is not a label: write exactly `{want}`"
                        ),
                    );
                } else if a_label(&label) {
                    self.refuse_pairing(
                        line,
                        format!("{what} under `{label}`: its label is `{want}`"),
                    );
                } else {
                    self.refuse_pairing(line, format!("{what} without its label: write `{want}` as a paragraph of its own right before it (after an empty line, indented as the fence)"));
                }
            }
        }
        let blocks = self
            .judged
            .iter()
            .map(|j| Block {
                lang: if j.lang == "sh" {
                    Lang::Sh
                } else {
                    Lang::PowerShell
                },
                tested: j.tested && j.marks == 1,
                model: j.model && j.marks == 1,
                unix_only: j.scope == "unix-only",
                windows_only: j.scope == "windows-only",
                both_shells: j.scope == "both-shells",
                line: j.line + 1,
                text: j.text.clone(),
                ok: j.ok,
            })
            .collect();
        Reading {
            blocks,
            refusals: self.refusals.into_iter().collect(),
            pairs,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The pages of the book, and the check over them.

/// The pages: `README.md`, the introduction and every page `docs/src/SUMMARY.md` links, in every
/// part. Each is its name (as the check names it) and its path.
#[derive(Debug, Default)]
pub struct Pages {
    pub pages: Vec<(String, PathBuf)>,
    /// What the structure of the book does not let the check read: `FAIL:` lines.
    pub fails: Vec<String>,
    /// The book has no `SUMMARY.md`, or links no page: nothing more is read.
    pub fatal: bool,
}

/// One link of `[title](target)` alone on a line, after an optional list marker.
fn one_link(line: &str) -> Option<&str> {
    let s = unindent(line);
    let s = match s.chars().next() {
        Some('-' | '*' | '+') if s[1..].starts_with(BLANK) => unindent(&s[1..]),
        _ => s,
    };
    let s = s.strip_prefix('[')?;
    let close = s.find(']')?;
    if s[..close].contains('[') {
        return None;
    }
    let s = s[close + 1..].strip_prefix('(')?;
    let end = s.find(')')?;
    if s[..end].contains('(') || !trim(&s[end + 1..]).is_empty() {
        return None;
    }
    Some(&s[..end])
}

/// The pages of the book at `root`.
pub fn pages(root: &Path) -> Pages {
    let mut out = Pages::default();
    for f in ["README.md", "docs/src/introduction.md"] {
        if root.join(f).is_file() {
            out.pages.push((f.to_owned(), root.join(f)));
        } else {
            out.fails.push(format!("FAIL: {f} is not a file"));
        }
    }
    let summary = "docs/src/SUMMARY.md";
    let Ok(bytes) = std::fs::read(root.join(summary)) else {
        out.fails.push(format!("FAIL: {summary} is not a file"));
        out.fatal = true;
        return out;
    };
    if !root.join(summary).is_file() {
        out.fails.push(format!("FAIL: {summary} is not a file"));
        out.fatal = true;
        return out;
    }
    let text = String::from_utf8_lossy(&bytes).into_owned();
    // Every line is a heading (a part), a separator, a comment, or one link: a line the check
    // cannot read as one could link a page it would never see.
    let mut part = String::from("Summary");
    let mut refused_lines = BTreeSet::new();
    for (i, line) in text.lines().enumerate() {
        let t = line.trim_end_matches('\r');
        if let Some(title) = t.strip_prefix("# ") {
            part = title.trim().to_owned();
            continue;
        }
        let s = trim(t);
        if s.is_empty()
            || (s.starts_with("---") && s.chars().all(|c| c == '-'))
            || (s.starts_with("<!--") && s.ends_with("-->"))
        {
            continue;
        }
        if one_link(t).is_none() {
            refused_lines.insert(i + 1);
            out.fails.push(format!("FAIL: {summary}:{}: a line of the part \"{part}\" that is not one link: write `- [title](page.md)`", i + 1));
        }
    }
    // The links, as the parser reads them.
    let mut linked: Vec<(usize, String)> = Vec::new();
    let (src, offs) = Offsets::of(
        &text
            .lines()
            .map(|l| l.trim_end_matches('\r').to_owned())
            .collect::<Vec<_>>(),
    );
    for (event, range) in Parser::new(&src).into_offset_iter() {
        if let Event::Start(Tag::Link { dest_url, .. }) = event {
            let line = offs.line(range.start) + 1;
            // A line the check refused is not read for links.
            if !refused_lines.contains(&line) {
                linked.push((line, dest_url.to_string()));
            }
        }
    }
    let mut listed: Vec<String> = Vec::new();
    for (line, target) in linked {
        let target = target.strip_prefix("./").unwrap_or(&target).to_owned();
        // A draft chapter, and a link to another site.
        if target.is_empty() || target.contains("://") {
            continue;
        }
        if !target.ends_with(".md") {
            out.fails.push(format!("FAIL: {summary}:{line}: the link `{target}` is not the path of a .md file, so the check cannot read its page"));
            continue;
        }
        if !listed.contains(&target) {
            listed.push(target);
        }
    }
    if listed.is_empty() {
        out.fails.push(format!("FAIL: {summary} links no page"));
        out.fatal = true;
        return out;
    }
    for page in listed {
        let path = root.join("docs/src").join(&page);
        if page == "introduction.md" {
            continue;
        }
        if path.is_file() {
            out.pages.push((format!("docs/src/{page}"), path));
        } else {
            out.fails
                .push(format!("FAIL: {summary} links {page}, which is not a file"));
        }
    }
    out
}

/// What the check found over a book.
#[derive(Debug, Default)]
pub struct Checked {
    /// The `FAIL:` lines.
    pub fails: Vec<String>,
    pub pages: usize,
    pub total: usize,
    pub tested: usize,
    pub untested: usize,
    /// Of the tested blocks, those only the model job runs (`tested=model`).
    pub model: usize,
    pub both: usize,
    pub pairs: usize,
    pub runs_unix: usize,
    pub runs_windows: usize,
    /// The command blocks of each page, judged.
    pub readings: Vec<(String, Reading)>,
}

impl Checked {
    /// The last line of a check that passes.
    pub fn ok_line(&self) -> String {
        // The tested blocks that only the model job runs are said last, when there are any: the
        // counts before are of every tested block, those of the model job among them.
        let model = if self.model > 0 {
            format!(
                ", of the tested blocks {} run in the model job only",
                self.model
            )
        } else {
            String::new()
        };
        format!(
            "ok: {} pages, {} command blocks ({} tested, {} untested), {} both-shells, {} sh/powershell pairs, every block marked; tested blocks run: {} on Linux and macOS, {} on Windows{model}",
            self.pages,
            self.total,
            self.tested,
            self.untested,
            self.both,
            self.pairs,
            self.runs_unix,
            self.runs_windows
        )
    }
}

/// What the check's command line says: the root to check (`--root DIR`), or none. `Err` is a command
/// line that is wrong. The flags of a test run are not the check's and are read past, with the value
/// that some of them take (`cargo test ... -- --skip NAME --test-threads 1`): CI runs this target with the
/// `--skip` that its other tests are given (handoff 019c-8, item 3).
pub fn check_args(args: impl IntoIterator<Item = String>) -> Result<Option<PathBuf>, ()> {
    let mut args = args.into_iter();
    let mut root = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--root" => root = Some(PathBuf::from(args.next().ok_or(())?)),
            // The libtest flags that take their value as the next word.
            "--skip" | "--test-threads" | "--format" | "--color" | "--logfile"
            | "--report-time" | "--ensure-time" | "--shuffle-seed" | "-Z" => {
                args.next().ok_or(())?;
            }
            flag if flag.starts_with('-') && root.is_none() => {}
            _ => return Err(()),
        }
    }
    Ok(root)
}

/// Checks the book at `root`.
pub fn check(root: &Path) -> Checked {
    let mut out = Checked::default();
    let book = pages(root);
    out.fails.extend(book.fails);
    if book.fatal {
        return out;
    }
    for (name, path) in &book.pages {
        let Ok(bytes) = std::fs::read(path) else {
            out.fails
                .push(format!("FAIL: {name}: the check could not read it"));
            continue;
        };
        let reading = read(&bytes);
        for r in &reading.refusals {
            out.fails
                .push(format!("FAIL: {name}:{}: {}", r.line, r.message));
        }
        for b in reading.blocks.iter().filter(|b| b.ok) {
            out.total += 1;
            if b.tested {
                out.tested += 1;
                out.model += usize::from(b.model);
            } else {
                out.untested += 1;
            }
            out.both += usize::from(b.both_shells);
            out.runs_unix += usize::from(b.shell_on(Platform::Unix).is_some());
            out.runs_windows += usize::from(b.shell_on(Platform::Windows).is_some());
        }
        out.pairs += reading.pairs;
        out.pages += 1;
        out.readings.push((name.clone(), reading));
    }
    out
}
