//! The contract's page (REQ-MAIN-002; external design §22; RFC 019, decision 7):
//! `docs/src/maintainers/contract.md` lists every versioned part of the program, and a test
//! reads it. The test finds the version constants in the sources of the six crates, itself, so
//! that a constant that is added is missed by nobody: each must be on the page, in the form
//! `` `NAME` = N ``, with the value the code has.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The constants named `…VERSION…` that are not ours: the kernel's own number, which is a
/// constant of its interface.
const NOT_OURS: [&str; 1] = ["LANDLOCK_CREATE_RULESET_VERSION"];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// `const NAME: u32 = N;` with `VERSION` in the name, in a line of its own, in the source of a
/// crate (not in its tests).
fn constants_of_the_code() -> Vec<(String, u32, PathBuf)> {
    let crates = root().join("crates");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&crates).unwrap().flatten() {
        rust_files(&entry.path().join("src"), &mut files);
    }
    let mut found = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for line in text.lines() {
            let line = line.trim();
            let Some(rest) = line
                .strip_prefix("pub const ")
                .or_else(|| line.strip_prefix("pub(crate) const "))
                .or_else(|| line.strip_prefix("const "))
            else {
                continue;
            };
            let Some((name, value)) = rest.split_once(": u32 = ") else {
                continue;
            };
            if !name.contains("VERSION") || NOT_OURS.contains(&name) {
                continue;
            }
            let value = value.trim_end_matches(';').trim();
            let Ok(value) = value.parse::<u32>() else {
                panic!("{}: `{line}` is not a number", file.display());
            };
            found.push((name.to_owned(), value, file.clone()));
        }
    }
    found
}

/// The value the page gives `name`: the number after `` `NAME` = ``.
fn value_on_the_page(page: &str, name: &str) -> Option<u32> {
    let marker = format!("`{name}` = ");
    let start = page.find(&marker)? + marker.len();
    let digits: String = page[start..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

fn page() -> String {
    std::fs::read_to_string(root().join("docs/src/maintainers/contract.md")).unwrap()
}

/// REQ-MAIN-002: every version constant of the six crates is on the contract's page with the
/// value the code has. (`mutation: one value on the page is changed`)
#[test]
fn req_main_002_every_version_constant_of_the_code_is_on_the_contracts_page_with_its_value() {
    let page = page();
    let found = constants_of_the_code();
    assert!(!found.is_empty(), "no version constant was found");
    let mut wrong = Vec::new();
    for (name, value, file) in &found {
        match value_on_the_page(&page, name) {
            None => wrong.push(format!(
                "`{name}` ({}) is not on the contract's page: add it as `{name}` = {value}",
                file.display()
            )),
            Some(on_page) if on_page != *value => wrong.push(format!(
                "`{name}` is {value} in the code and {on_page} on the contract's page"
            )),
            Some(_) => {}
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// REQ-MAIN-002: the search finds the constants that are known to be there, so that a search that
/// found nothing cannot pass the test above. Each is read from the code's own constant, not from
/// its source text (a constant that is not public, `DAEMON_ENTRY_VERSION`, is found by the search
/// alone).
#[test]
fn req_main_002_the_search_for_version_constants_finds_the_ones_the_crates_export() {
    let found = constants_of_the_code();
    for (name, value) in [
        (
            "DECISION_SCHEMA_VERSION",
            mimlys_core::decision::DECISION_SCHEMA_VERSION,
        ),
        (
            "ACTION_SCHEMA_VERSION",
            mimlys_core::action::ACTION_SCHEMA_VERSION,
        ),
        (
            "EVENT_SCHEMA_VERSION",
            mimlys_core::event::EVENT_SCHEMA_VERSION,
        ),
        ("PROTOCOL_VERSION", mimlys_exec::protocol::PROTOCOL_VERSION),
        ("CONFIG_VERSION", mimlys::config::CONFIG_VERSION),
        ("SCHEMA_VERSION", mimlys_persist::sqlite::SCHEMA_VERSION),
        ("RECORD_VERSION", mimlys_persist::store::RECORD_VERSION),
        ("ENTRY_VERSION", mimlys::registry::ENTRY_VERSION),
        ("HELLO_VERSION", mimlys::daemon::wire::HELLO_VERSION),
        ("FRAME_VERSION", mimlys::daemon::wire::FRAME_VERSION),
        ("VERSION", mimlys::probe_results::VERSION),
    ] {
        assert!(
            found.iter().any(|(n, v, _)| n == name && *v == value),
            "the search did not find `{name}` = {value}"
        );
        assert_eq!(
            value_on_the_page(&page(), name),
            Some(value),
            "`{name}` on the page"
        );
    }
    assert!(
        !found.iter().any(|(n, _, _)| NOT_OURS.contains(&n.as_str())),
        "the kernel's constant is excluded by name"
    );
}

/// The page marks the two parts that only two processes of one release exchange as not covered,
/// and says why (external design §22).
#[test]
fn req_main_002_the_worker_protocol_and_the_frames_after_the_hello_are_not_covered() {
    let page = page();
    for part in ["The worker protocol", "The daemon's frames after the hello"] {
        let row = page
            .lines()
            .find(|l| l.starts_with(&format!("| {part} |")))
            .unwrap_or_else(|| panic!("no row for `{part}`"));
        assert!(row.contains("not covered:"), "{row}");
        assert!(row.contains("two processes of one release"), "{row}");
    }
    let hello = page
        .lines()
        .find(|l| l.starts_with("| The daemon's hello |"))
        .expect("a row for the hello");
    assert!(
        !hello.contains("not covered"),
        "the hello is how two versions recognise each other: {hello}"
    );
}

/// The text of the function `name` in `source`: from its `fn` line to the first line that is a
/// lone closing brace at the same indentation.
fn function_text<'a>(source: &'a str, name: &str) -> &'a str {
    let start = source
        .find(&format!("fn {name}("))
        .unwrap_or_else(|| panic!("no `fn {name}`"));
    let end = source[start..]
        .find("\n}\n")
        .unwrap_or_else(|| panic!("`fn {name}` does not end"));
    &source[start..start + end + 2]
}

/// External design §22 (019e-2): `MIMLYS_WORKER_BIN` is a test seam, read only when
/// `debug_assertions` are on, so that a release always runs the worker beside its own executable
/// (which is why the worker protocol is not covered). The one read of the variable passes through
/// the function that gates it, and no other source of the six crates names the variable.
/// (`mutation: the gate is removed`)
#[test]
fn req_main_002_a_release_build_does_not_read_the_worker_bin_variable() {
    let crates = root().join("crates");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&crates).unwrap().flatten() {
        rust_files(&entry.path().join("src"), &mut files);
    }
    let mut naming = Vec::new();
    for file in &files {
        if file.file_name().is_some_and(|n| n == "tests.rs") {
            continue;
        }
        let text = std::fs::read_to_string(file).unwrap();
        if text.contains("MIMLYS_WORKER_BIN") || text.contains("WORKER_BIN_ENV") {
            naming.push(file.clone());
        }
    }
    assert_eq!(
        naming.len(),
        1,
        "only `app.rs` names MIMLYS_WORKER_BIN: {naming:?}"
    );
    assert!(
        naming[0].ends_with("crates/mimlys/src/app.rs"),
        "{naming:?}"
    );
    let app = std::fs::read_to_string(&naming[0]).unwrap();
    assert_eq!(
        app.matches("env::var_os(WORKER_BIN_ENV)").count(),
        1,
        "the variable is read once"
    );
    assert!(
        app.contains("worker_binary_seam(std::env::var_os(WORKER_BIN_ENV))"),
        "the read goes through the gate"
    );
    let gate = function_text(&app, "worker_binary_seam");
    assert!(
        gate.contains("if cfg!(debug_assertions)"),
        "the variable is gated by debug_assertions: {gate}"
    );
}

/// The variables the page lists that the sources of the six crates do not name, because a library
/// reads them for us: the proxy variables and `REQUEST_METHOD` (`reqwest`'s proxy support, for
/// `interpreters install`), `XDG_DATA_HOME` and `XDG_CONFIG_HOME` (`directories`, for the data
/// directory's and the configuration's place), and the colour variables (`anstyle-query`, for the
/// command line parser's colour: `NO_COLOR`, `CLICOLOR`, `CLICOLOR_FORCE`, `COLORTERM`, `TERM`, `CI`).
const READ_BY_A_LIBRARY: [&str; 13] = [
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "REQUEST_METHOD",
    "XDG_DATA_HOME",
    "XDG_CONFIG_HOME",
    "NO_COLOR",
    "CLICOLOR",
    "CLICOLOR_FORCE",
    "COLORTERM",
    "TERM",
    "CI",
];

/// What the audit of 019e-2 found and 019e-3 named: the variables that a release reads, which the
/// row's first half ("What a release reads") must name; `USER`, `USERNAME` and `LOGNAME` for
/// `os_user`, `ProgramFiles` and `ProgramFiles(x86)` (Windows), `HOME` and `XDG_CONFIG_HOME`, and
/// the temporary directory's (`TMPDIR`; `TMP`, `TEMP` and `USERPROFILE` on Windows).
const NAMED_AS_READ: [&str; 11] = [
    "USER",
    "USERNAME",
    "LOGNAME",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "HOME",
    "XDG_CONFIG_HOME",
    "TMPDIR",
    "TMP",
    "TEMP",
    "USERPROFILE",
];

/// The text of the section of the page whose heading is `## <heading>`: up to the next `## `.
fn section_of<'a>(page: &'a str, heading: &str) -> &'a str {
    let start = page
        .find(&format!("\n## {heading}\n"))
        .unwrap_or_else(|| panic!("no section `{heading}`"));
    let rest = &page[start + 1..];
    match rest[3..].find("\n## ") {
        Some(end) => &rest[..end + 3],
        None => rest,
    }
}

/// The words of `text` that are in backticks and look like the name of an environment variable:
/// they start with a capital and hold letters, digits and `_`.
fn variables_of(text: &str) -> Vec<String> {
    text.split('`')
        .skip(1)
        .step_by(2)
        .filter(|w| {
            w.starts_with(|c: char| c.is_ascii_uppercase())
                && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
        .map(str::to_owned)
        .collect()
}

/// External design §22 (019e-2): every variable that the page's section "The environment
/// variables" names is found in the sources of the six crates (as a string), or is one that a
/// library reads; the section says that the test seams are not covered; and the table's row of the
/// same name points to the section.
#[test]
fn req_main_002_every_environment_variable_the_page_lists_is_found_in_the_sources() {
    let page = page();
    let section = section_of(&page, "The environment variables");
    let names = variables_of(section);
    assert!(
        names.len() >= 10 && names.iter().any(|n| n == "MIMLYS_CONFIG"),
        "the section names the variables: {names:?}"
    );
    let crates = root().join("crates");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&crates).unwrap().flatten() {
        rust_files(&entry.path().join("src"), &mut files);
    }
    let sources: String = files
        .iter()
        .map(|f| std::fs::read_to_string(f).unwrap())
        .collect();
    let missing: Vec<&String> = names
        .iter()
        .filter(|n| {
            !READ_BY_A_LIBRARY.contains(&n.as_str()) && !sources.contains(&format!("\"{n}\""))
        })
        .collect();
    assert!(
        missing.is_empty(),
        "named on the page and not in the sources: {missing:?}"
    );
    let row = page
        .lines()
        .find(|l| l.starts_with("| The environment variables |"))
        .unwrap();
    assert!(
        row.contains("(#the-environment-variables)")
            && row.contains("test seams")
            && row.contains("are not covered"),
        "the row points to the section and says that the test seams are not covered: {row}"
    );
    assert!(
        section.contains("test seams") && section.contains("are not covered"),
        "the section says that the test seams are not covered"
    );
    // 019e-3: what the audit found is named, on the side where it belongs.
    let (reads, sets) = section
        .split_once("**What a release sets")
        .expect("the section has a half for what a release sets");
    let unnamed: Vec<&str> = NAMED_AS_READ
        .iter()
        .copied()
        .filter(|n| !reads.contains(&format!("`{n}`")))
        .collect();
    assert!(
        unnamed.is_empty(),
        "read by a release and not named in the section's first half: {unnamed:?}"
    );
    assert!(
        sets.contains("`MIMLYS_WORKER`"),
        "the section names the marker that the runtime sets for the worker"
    );
    let worker_row = page
        .lines()
        .find(|l| l.starts_with("| The worker protocol |"))
        .unwrap();
    assert!(
        worker_row.contains("`MIMLYS_WORKER`") && worker_row.contains("not covered"),
        "the worker protocol's row says that the marker is not covered: {worker_row}"
    );
}

/// The commands that the first cell of a row of `cli.md`'s "JSON output" table names: each
/// backtick span, with `a b\|c\|d` read as `a b`, `a c`, `a d`.
fn commands_of_a_row(first_cell: &str) -> Vec<String> {
    let mut out = Vec::new();
    for span in first_cell.split('`').skip(1).step_by(2) {
        let parts: Vec<&str> = span.split("\\|").collect();
        if parts.len() == 1 {
            out.push(span.trim().to_owned());
            continue;
        }
        let (prefix, first) = parts[0].rsplit_once(' ').unwrap_or(("", parts[0]));
        out.push(format!("{prefix} {first}").trim().to_owned());
        for alternative in &parts[1..] {
            out.push(format!("{prefix} {alternative}").trim().to_owned());
        }
    }
    out
}

/// External design §22 (019e-2): the table "JSON output" of `reference/cli.md` gives each command
/// one row. A command named in two rows is a fault, except in a row that only adds to another (its
/// first cell says "also carry").
/// (`mutation: a second row of task list`)
#[test]
fn req_main_002_the_json_table_gives_each_command_one_row() {
    let cli = std::fs::read_to_string(root().join("docs/src/reference/cli.md")).unwrap();
    let start = cli
        .find("\n## JSON output\n")
        .expect("the JSON output section");
    let section = &cli[start + 1..];
    let end = section[3..].find("\n#").map_or(section.len(), |e| e + 3);
    let mut seen: Vec<(String, usize)> = Vec::new();
    let mut rows = 0;
    for (n, line) in section[..end].lines().enumerate() {
        let Some(rest) = line.strip_prefix("| ") else {
            continue;
        };
        let Some((first_cell, _)) = rest.split_once(" | ") else {
            continue;
        };
        if first_cell == "Command" || first_cell.starts_with("---") {
            continue;
        }
        rows += 1;
        if first_cell.contains("also carry") {
            continue;
        }
        for command in commands_of_a_row(first_cell) {
            seen.push((command, n));
        }
    }
    assert!(rows >= 20, "the table was read: {rows} rows");
    assert!(
        seen.iter().any(|(c, _)| c == "task list") && seen.iter().any(|(c, _)| c == "task show"),
        "the commands of the rows were read: {seen:?}"
    );
    let mut twice = Vec::new();
    for (i, (command, row)) in seen.iter().enumerate() {
        if seen[..i].iter().any(|(c, r)| c == command && r != row) {
            twice.push(command.clone());
        }
    }
    assert!(
        twice.is_empty(),
        "commands with more than one row in the table \"JSON output\" of cli.md: {twice:?}"
    );
}
