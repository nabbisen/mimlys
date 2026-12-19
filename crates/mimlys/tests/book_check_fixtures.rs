//! The check of the book's pages refuses what it says (REQ-ENG-009; external design §22.3;
//! handoff 019c, item 1): each refusal of `tests/book` has a fixture page in
//! `scripts/book-blocks-fixtures/`, so that a rule removed from the check is seen even though no
//! page of the book breaks it. Run by `scripts/test-check-book-blocks.sh`, which prints one
//! verdict for each fixture.
//!
//! **Pages** (`*.md`): each is made the one page (`docs/src/page.md`) of a small repository of its
//! own, the check is run on it, and the verdict is compared with the page's verdict lines. These
//! are its first lines, or, where a page needs its first line for itself, its last (they are found
//! anywhere):
//!
//! - `<!-- pass: <the check's last line, whole> -->`: the check passes, and says exactly that;
//! - `<!-- refuse: <line>: <reason> -->`: the check fails and refuses that line of that page with
//!   that reason; one such line for each refusal.
//!
//! A page that is refused must be refused with exactly the reasons its header names and no other.
//! Two of them are also run with CRLF line ends.
//!
//! **Structures** (`structure/<name>/`): each is a repository the check cannot read as the book's;
//! the check must fail and its `FAIL:` lines must be exactly those of the file `expect`.
//!
//! The languages the check allows are read from the check itself: each needs a page
//! `allowed-<language>.md` that holds a block of it and passes, so that a language added to the
//! check without a fixture fails here.

mod book;

use std::path::{Path, PathBuf};

fn fixtures() -> Option<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/book-blocks-fixtures");
    dir.is_dir().then_some(dir)
}

/// The repository of one page: the pages the check reads and the page of the fixture.
fn make_repo(dir: &Path, page: &[u8]) {
    std::fs::create_dir_all(dir.join("docs/src")).unwrap();
    std::fs::write(dir.join("README.md"), "# mimlys\n").unwrap();
    std::fs::write(dir.join("docs/src/introduction.md"), "# Introduction\n").unwrap();
    std::fs::write(
        dir.join("docs/src/SUMMARY.md"),
        "# Summary\n\n[Introduction](introduction.md)\n\n# For new users\n\n- [The page](page.md)\n",
    )
    .unwrap();
    std::fs::write(dir.join("docs/src/page.md"), page).unwrap();
}

/// The verdict lines of a fixture: what it passes with, and the refusals it expects.
fn verdicts(header: &[u8]) -> (Option<String>, Vec<(usize, String)>) {
    let text = String::from_utf8_lossy(header);
    let mut pass = None;
    let mut refuse = Vec::new();
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}');
        if let Some(p) = line
            .strip_prefix("<!-- pass: ")
            .and_then(|l| l.strip_suffix(" -->"))
        {
            pass = Some(p.to_owned());
        } else if let Some(r) = line
            .strip_prefix("<!-- refuse: ")
            .and_then(|l| l.strip_suffix(" -->"))
        {
            let (n, reason) = r.split_once(": ").expect("a refusal: <line>: <reason>");
            refuse.push((n.parse().expect("a line number"), reason.to_owned()));
        }
    }
    (pass, refuse)
}

/// One verdict: `Ok` with what to print, or `Err` with why not.
fn verdict(scratch: &Path, page: &[u8], header: &[u8]) -> Result<String, String> {
    let repo = scratch.join("repo");
    let _ = std::fs::remove_dir_all(&repo);
    make_repo(&repo, page);
    let checked = book::check(&repo);
    let (pass, refuse) = verdicts(header);
    match (pass, refuse.is_empty()) {
        (Some(pass), true) => {
            if checked.fails.is_empty() && checked.ok_line() == pass {
                Ok(format!("passes (exit 0): {pass}"))
            } else {
                Err(format!(
                    "wanted a pass saying '{pass}', got: {} / {}",
                    checked.fails.join("; "),
                    checked.ok_line()
                ))
            }
        }
        (None, false) => {
            if checked.fails.is_empty() {
                return Err("wanted a refusal (exit 1), got a pass".into());
            }
            let mut bad = Vec::new();
            for (line, reason) in &refuse {
                let want = format!("FAIL: docs/src/page.md:{line}: {reason}");
                let seen = checked.fails.iter().filter(|f| f.contains(&want)).count();
                if seen != 1 {
                    bad.push(format!(
                        "no refusal of line {line} with the reason '{reason}' (seen {seen})"
                    ));
                }
            }
            if checked.fails.len() != refuse.len() {
                bad.push(format!(
                    "wanted {} refusal(s), got {}",
                    refuse.len(),
                    checked.fails.len()
                ));
            }
            if bad.is_empty() {
                Ok(format!(
                    "refused (exit 1), with its own reason: {}",
                    checked
                        .fails
                        .iter()
                        .map(|f| f.trim_start_matches("FAIL: docs/src/page.md:"))
                        .collect::<Vec<_>>()
                        .join(";")
                ))
            } else {
                Err(format!(
                    "{}; the check said: {}",
                    bad.join("; "),
                    checked.fails.join("; ")
                ))
            }
        }
        _ => Err("its verdict lines say neither '<!-- pass: ... -->' nor '<!-- refuse: ... -->' (or both)".into()),
    }
}

/// REQ-ENG-009 (handoff 019c-8, item 3): the check's command line is its own (`--root DIR`), and the
/// flags of a test run are read past with their values: CI runs this target with the `--skip NAME` that
/// the other tests of the run are given, and a word that was no flag's value made the check refuse the run.
/// (`mutation: a flag's value taken for a word of the check's own`)
#[test]
fn req_eng_009_the_checks_command_line_reads_past_the_flags_of_a_test_run() {
    let words = |line: &[&str]| book::check_args(line.iter().map(|w| (*w).to_owned()));
    assert_eq!(words(&[]), Ok(None));
    assert_eq!(words(&["--nocapture"]), Ok(None));
    assert_eq!(
        words(&["--skip", "req_eng_009_the_tested_blocks_of_every_page_run"]),
        Ok(None)
    );
    assert_eq!(words(&["--test-threads", "1", "--quiet"]), Ok(None));
    assert_eq!(words(&["--root", "dir"]), Ok(Some(PathBuf::from("dir"))));
    assert_eq!(
        words(&["--skip", "x", "--root", "dir"]),
        Ok(Some(PathBuf::from("dir")))
    );
    // What is wrong: a word of no flag, a `--root` with no directory, a `--skip` with no name.
    assert_eq!(words(&["stray"]), Err(()));
    assert_eq!(words(&["--root"]), Err(()));
    assert_eq!(words(&["--skip"]), Err(()));
}

/// REQ-ENG-009: every fixture page is judged as its verdict lines say, with the check's own
/// reasons and no other; two also with CRLF line ends; every structure as its `expect` says; and
/// every language the check allows has a fixture that passes.
#[test]
fn req_eng_009_the_check_refuses_what_it_says() {
    let Some(dir) = fixtures() else {
        println!("skipped: the check's fixtures are not in this source tree");
        return;
    };
    let scratch = tempfile::tempdir().unwrap();
    let mut failed = Vec::new();
    let ok = |name: &str, what: &str| println!("ok    {name}: {what}");
    // The allowed languages, each with its fixture.
    for lang in book::COMMAND_LANGUAGES
        .iter()
        .chain(book::OUTPUT_LANGUAGES.iter())
    {
        let name = format!("allowed-{lang}.md");
        let text = std::fs::read_to_string(dir.join(&name)).unwrap_or_default();
        if text.contains("<!-- pass: ")
            && text
                .lines()
                .any(|l| l == format!("```{lang}") || l.starts_with(&format!("```{lang},")))
        {
            ok(&format!("a fixture for the allowed language {lang}"), &name);
        } else {
            failed.push(format!("no fixture for the allowed language {lang} (wanted {name}: a page that passes, with a block of it)"));
        }
    }
    let mut names: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .collect();
    names.sort();
    assert!(!names.is_empty(), "no fixture page in {}", dir.display());
    for path in &names {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let bytes = std::fs::read(path).unwrap();
        match verdict(scratch.path(), &bytes, &bytes) {
            Ok(what) => ok(&name, &what),
            Err(why) => failed.push(format!("{name}: {why}")),
        }
    }
    // A page saved with CRLF line ends is read the same. (Made here: the repository keeps LF.)
    for name in ["control-good.md", "lang-ksh.md"] {
        let bytes = std::fs::read(dir.join(name)).unwrap();
        let mut crlf = Vec::new();
        for b in &bytes {
            if *b == b'\n' {
                crlf.push(b'\r');
            }
            crlf.push(*b);
        }
        match verdict(scratch.path(), &crlf, &bytes) {
            Ok(what) => ok(&format!("{name}, with CRLF line ends"), &what),
            Err(why) => failed.push(format!("{name}, with CRLF line ends: {why}")),
        }
    }
    let mut structures = 0;
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(dir.join("structure"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    for d in dirs {
        let name = format!("structure/{}", d.file_name().unwrap().to_string_lossy());
        let Ok(expect) = std::fs::read_to_string(d.join("expect")) else {
            failed.push(format!(
                "{name}: no fixture of the book's structure (a directory with a file 'expect')"
            ));
            continue;
        };
        structures += 1;
        let checked = book::check(&d);
        if !checked.fails.is_empty() && checked.fails.join("\n") == expect.trim_end() {
            ok(
                &name,
                &format!(
                    "refused (exit 1), with its own reason: {}",
                    checked.fails.join(";")
                ),
            );
        } else {
            failed.push(format!(
                "{name}: wanted '{}', got: {} / {}",
                expect.trim_end(),
                checked.fails.join("; "),
                checked.ok_line()
            ));
        }
    }
    println!(
        "every verdict as written: {} fixture pages, 2 of them also with CRLF line ends, {structures} structures",
        names.len()
    );
    assert!(failed.is_empty(), "FAIL  {}", failed.join("\nFAIL  "));
}
