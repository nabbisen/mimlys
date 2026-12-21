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
