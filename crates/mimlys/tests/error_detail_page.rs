//! The keys of an error's `detail` and the reasons of `denied` against the code (handoff 021f,
//! item 7; REQ-CLI-010; external design §18).
//!
//! `error_kinds_list.rs` holds the **kinds** of §18 to `ERROR_KINDS`. Nothing held what each kind
//! carries: §18 listed six keys (`min`, `max`, `allowed`, `id`, `ceiling`, `reference`) that only the
//! rejections sent to the model carry, and no error of the control API, and no test noticed. This
//! reads the code that builds an error's `detail` and requires, both ways:
//!
//! - the keys in the third column of §18's table are the keys the code puts in a `detail`;
//! - the reasons of `denied` that the code gives (`untrusted_place`, `untrusted_peer`, and the words
//!   of `DaemonRefusalReason`) are each named on the reference's and on §18's `denied` bullet, and
//!   a reason written there as `reason: "word"` is one the code gives.
//!
//! The code that builds a `detail` is two functions: `RuntimeError::detail` (`runtime.rs`) and
//! `AppError::error_object` (`app.rs`). A key put in a `detail` anywhere else would not be seen
//! here; the test says that it reads those two.

use mimlys_core::event::DaemonRefusalReason;
use std::collections::BTreeSet;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> Option<String> {
    std::fs::read_to_string(root().join(path)).ok()
}

/// The text of a function: from `fn name` to the first line that is a closing brace at the
/// function's own indent (`    }` for a method, `}` for a free function).
fn function(source: &str, name: &str) -> String {
    let at = source
        .find(&format!("fn {name}("))
        .unwrap_or_else(|| panic!("no function {name}"));
    let line_start = source[..at].rfind('\n').map_or(0, |i| i + 1);
    let indent: String = source[line_start..]
        .chars()
        .take_while(|c| *c == ' ')
        .collect();
    let close = format!("\n{indent}}}\n");
    let rest = &source[at..];
    let end = rest.find(&close).map_or(rest.len(), |i| i + close.len());
    rest[..end].to_owned()
}

/// The keys a function puts in a JSON object: `"key":` in a `json!` and `x["key"] =`.
fn keys_of(text: &str) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'"' {
            i += 1;
            continue;
        }
        // A string literal: from this quote to the next.
        let start = i + 1;
        let Some(len) = text[start..].find('"') else {
            break;
        };
        let end = start + len;
        let piece = &text[start..end];
        let before = &text[..i];
        let after = &text[end + 1..];
        let key_like =
            !piece.is_empty() && piece.chars().all(|c| c.is_ascii_lowercase() || c == '_');
        // `"key":` (an object literal) or `["key"] =` (an assignment).
        let literal = after.trim_start().starts_with(':') && !after.trim_start().starts_with("::");
        let assigned = before.ends_with('[') && after.starts_with(']');
        if key_like && (literal || assigned) {
            keys.insert(piece.to_owned());
        }
        i = end + 1;
    }
    keys
}

fn section_18(design: &str) -> &str {
    design
        .split("## 18. Errors of the control API")
        .nth(1)
        .and_then(|rest| rest.split("\n## ").next())
        .expect("section 18")
}

/// REQ-CLI-010: the keys §18's table lists are the keys the code puts in an error's `detail`.
#[test]
fn req_cli_010_the_detail_keys_of_the_page_are_the_codes() {
    let (Some(design), Some(runtime), Some(app)) = (
        read("docs/src/maintainers/external-design.md"),
        read("crates/mimlys-core/src/runtime.rs"),
        read("crates/mimlys/src/app.rs"),
    ) else {
        eprintln!("skipped: the sources are not in this tree");
        return;
    };
    let mut code = keys_of(&function(&runtime, "detail"));
    code.extend(keys_of(&function(&app, "error_object")));
    // `kind`, `message` and `detail` are the error object's own keys, not the detail's.
    for own in ["kind", "message", "detail"] {
        code.remove(own);
    }
    let mut page = BTreeSet::new();
    let section = section_18(&design);
    let table: Vec<&str> = section
        .lines()
        .filter(|l| l.starts_with("| `"))
        .collect();
    assert_eq!(table.len(), 8, "the table of §18 has a row for each kind");
    for row in table {
        let cells: Vec<&str> = row.trim().trim_matches('|').split('|').collect();
        assert_eq!(cells.len(), 3, "{row}");
        for (i, piece) in cells[2].split('`').enumerate() {
            if i % 2 == 1 {
                page.insert(piece.to_owned());
            }
        }
    }
    assert!(code.len() >= 10, "the code's keys were not read: {code:?}");
    let unlisted: Vec<_> = code.difference(&page).collect();
    let unknown: Vec<_> = page.difference(&code).collect();
    assert!(
        unlisted.is_empty() && unknown.is_empty(),
        "§18's table does not list {unlisted:?}; it lists {unknown:?}, which no error of the control API carries"
    );
}

/// The words of a `denied` refusal's reason, as the code gives them.
fn denied_reasons(app: &str) -> BTreeSet<String> {
    let mut words: BTreeSet<String> = DaemonRefusalReason::ALL
        .iter()
        .map(|r| r.as_str().to_owned())
        .collect();
    for constant in ["UNTRUSTED_PLACE", "UNTRUSTED_PEER"] {
        let at = app
            .find(&format!("const {constant}: &str = \""))
            .unwrap_or_else(|| panic!("no constant {constant}"));
        let value = &app[at..];
        let value = value.split('"').nth(1).expect("its value");
        words.insert(value.to_owned());
    }
    words
}

/// The lines of the `denied` bullet of a page: from its line to the `conflict` bullet's.
fn denied_bullet(text: &str) -> String {
    let start = text
        .find("- **`denied`**")
        .expect("the denied bullet");
    let rest = &text[start..];
    let end = rest.find("- **`conflict`**").expect("the conflict bullet");
    rest[..end].to_owned()
}

/// REQ-CLI-010 (REQ-SEC-016): the reasons of `denied` on the reference and on §18 are the code's.
#[test]
fn req_cli_010_the_reasons_of_denied_are_the_codes() {
    let (Some(design), Some(cli), Some(app)) = (
        read("docs/src/maintainers/external-design.md"),
        read("docs/src/reference/cli.md"),
        read("crates/mimlys/src/app.rs"),
    ) else {
        eprintln!("skipped: the sources are not in this tree");
        return;
    };
    let code = denied_reasons(&app);
    assert_eq!(code.len(), 4, "{code:?}");
    for (page, text) in [
        ("external design §18", denied_bullet(section_18(&design))),
        ("reference/cli.md", denied_bullet(&cli)),
    ] {
        for word in &code {
            assert!(
                text.contains(&format!("`{word}`")) || text.contains(&format!("\"{word}\"")),
                "{page}: the denied bullet does not name the reason {word}"
            );
        }
        // A reason written as `reason: "word"` is one the code gives.
        for piece in text.split("reason: \"").skip(1) {
            let word = piece.split('"').next().unwrap_or("");
            assert!(
                code.contains(word),
                "{page}: the denied bullet names the reason {word:?}, which the code does not give"
            );
        }
    }
}

/// The readers read: a function's keys, and the bullet.
#[test]
fn req_cli_010_the_readers_of_the_detail_read_each_shape() {
    let source = "impl X {\n    fn detail(&self) -> Option<Value> {\n        let a = json!({ \"paths\": paths, \"kept\": kept });\n        d[\"pending\"] = json!(1);\n        let s = \"not a key\";\n        Some(a)\n    }\n}\nfn other() { let x = json!({\"later\": 1}); }\n";
    let text = function(source, "detail");
    assert_eq!(
        keys_of(&text),
        ["kept", "paths", "pending"].map(str::to_owned).into()
    );
}
