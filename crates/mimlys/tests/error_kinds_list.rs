//! The error kinds are **one list** (REQ-CLI-010; external design §18; handoff 019b, item 2): the
//! words of the table in §18 of the external design are the words of `ERROR_KINDS`, in the same
//! order, so that a kind that is added to the one is added to the other, and the book says the
//! same list (`docs/src/reference/cli.md`, the line of "any error").

use mimlys_core::runtime::ERROR_KINDS;
use std::path::PathBuf;

fn doc(path: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// REQ-CLI-010: the first column of the table of §18 is `ERROR_KINDS`.
#[test]
fn req_cli_010_the_kinds_of_the_external_design_are_the_one_list() {
    let text = doc("docs/src/maintainers/external-design.md");
    let section = text
        .split("## 18. Errors of the control API")
        .nth(1)
        .and_then(|rest| rest.split("\n## ").next())
        .expect("section 18");
    let kinds: Vec<&str> = section
        .lines()
        .filter_map(|line| line.strip_prefix("| `"))
        .filter_map(|rest| rest.split('`').next())
        .collect();
    assert_eq!(
        kinds, ERROR_KINDS,
        "the table of §18 and ERROR_KINDS differ"
    );
}

/// REQ-CLI-010: the book's line of "any error" names the same kinds, in the same order.
#[test]
fn req_cli_010_the_book_names_the_one_list() {
    let text = doc("docs/src/reference/cli.md");
    let line = text
        .lines()
        .find(|l| l.starts_with("| any error |"))
        .expect("the line of any error");
    let named = line
        .split("with kind from ")
        .nth(1)
        .and_then(|rest| rest.split(';').next())
        .expect("the kinds");
    let kinds: Vec<&str> = named
        .split(", ")
        .map(|k| k.trim_matches(|c| c == '`' || c == ' '))
        .collect();
    assert_eq!(kinds, ERROR_KINDS, "{named}");
}
