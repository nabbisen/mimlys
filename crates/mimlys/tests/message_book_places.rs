//! The places in the book that the program's messages name exist (RFC 021, decision 10 and
//! Amendment 1; handoff 021b, item 8).
//!
//! A message that sends a person to the book names a page and a heading. Here the three messages
//! that send a person to the text about a local model (the first hour's, and `status`'s `next:`
//! line, which `readiness`'s own test reads) name the page "Your model", and that page has the
//! title and the heading the messages name. A page renamed or a heading dropped fails here, naming
//! the message.

use mimlys::messages::first_hour::{INIT_CONTEXT_BOOK, init_none_yet};
use std::path::PathBuf;

fn book(page: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/src")
        .join(page);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn the_messages_name_the_page_your_model_and_it_has_the_heading_they_name() {
    let page = book("model.md");
    assert!(
        page.lines().any(|l| l == "# Your model"),
        "docs/src/model.md has no title \"Your model\", which the messages name"
    );
    assert!(
        page.lines().any(|l| l == "## A local model"),
        "docs/src/model.md has no heading \"A local model\", which the messages name"
    );
    assert!(
        INIT_CONTEXT_BOOK.contains("\"Your model\""),
        "the context warning's pointer does not name \"Your model\": {INIT_CONTEXT_BOOK}"
    );
    let none_yet = init_none_yet().join("\n");
    assert!(
        none_yet.contains("\"Your model\""),
        "init's \"None yet\" does not name \"Your model\": {none_yet}"
    );
    assert!(
        !INIT_CONTEXT_BOOK.contains("(Configuration)") && !none_yet.contains("(Configuration)"),
        "a message still names Configuration for a local model"
    );
}

#[test]
fn the_page_the_other_message_names_has_its_heading() {
    // `init`'s refusal of an address that is not on this machine names Configuration, "Where a
    // backend is: locality".
    let page = book("reference/configuration.md");
    assert!(
        page.lines()
            .any(|l| l == "## Where a backend is: `locality`"),
        "reference/configuration.md has no heading for \"Where a backend is: locality\""
    );
}
