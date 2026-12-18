//! The check of the book's pages (REQ-ENG-009; external design §22.3; handoff 019c, item 1), as a
//! program: `scripts/check-book-blocks.sh [--root DIR]` runs it. It reads `README.md`, the
//! introduction and every page `docs/src/SUMMARY.md` links, with the reader of `tests/book`, and
//! prints a `FAIL: <page>:<line>: <reason>` line for each rule a page does not follow, and, last,
//! the line `ok: <n> pages, ...` when none fails. The exit code is 0, 1 when a page fails, 2 on a
//! wrong command line.
//!
//! A target with no libtest harness (`harness = false`), so that its output is its own. Run by
//! `cargo test` over the book of this repository, it is also a test: the pages follow the rules.

mod book;

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mut root = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--root" => match args.next() {
                Some(dir) => root = Some(PathBuf::from(dir)),
                None => {
                    eprintln!("usage: scripts/check-book-blocks.sh [--root DIR]");
                    return ExitCode::from(2);
                }
            },
            // The flags of a test run (`cargo test -- --nocapture`) are not the check's.
            flag if flag.starts_with("--") && root.is_none() => {}
            _ => {
                eprintln!("usage: scripts/check-book-blocks.sh [--root DIR]");
                return ExitCode::from(2);
            }
        }
    }
    let root = root.unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."));
    if !root.join("docs/src/SUMMARY.md").is_file() && !root.join("README.md").is_file() {
        // A source tree without the book (a packaged crate carries only its own directory).
        if root.ends_with("../..") {
            println!("skipped: the book is not in this source tree");
            return ExitCode::SUCCESS;
        }
    }
    let checked = book::check(&root);
    if !checked.fails.is_empty() {
        for line in &checked.fails {
            eprintln!("{line}");
        }
        eprintln!("FAILED: the pages of the book do not follow external design 22.3");
        return ExitCode::FAILURE;
    }
    println!("{}", checked.ok_line());
    ExitCode::SUCCESS
}
