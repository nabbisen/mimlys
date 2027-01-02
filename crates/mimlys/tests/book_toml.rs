//! Every configuration sample of the book loads (handoff 021f, item 2; REQ-ENG-009; REQ-CFG-001).
//!
//! No test parsed the book's TOML. The annotated example in `reference/configuration.md` loaded only
//! when `BRAVE_API_KEY` was set, and its `[interpreters]` override made `run_script` unusable, and
//! nothing failed. This reads each fenced block in a page of the book (`docs/src/**/*.md` and the
//! `README.md`) whose language is `toml` and requires:
//!
//! - a block with **no mark** is a whole file: it holds `config_version`, and the loader reads it
//!   (`Config::parse`, then `validate`, then the secrets: an `env:NAME` reference is given a value of
//!   a fixed test text, so that a sample that names a secret loads where the variable is not set);
//! - a block marked `toml,fragment` is **not** a whole file: it holds no `config_version`, so that the
//!   mark cannot be used for a file that should load. It is the mark's check;
//! - a block marked `toml,other` is the file of another program (rypsok's own): the loader does not
//!   read it, and must say so, so that the mark cannot hide a sample of this program's.
//!
//! A block that fails names the page, the line and the loader's own words.

use mimlys::config::{Config, SecretRef};
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn pages(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.path());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            pages(&path, out);
        } else if path.extension().is_some_and(|e| e == "md") {
            out.push(path);
        }
    }
}

/// A `toml` block: where it is, its marks (the words after `toml,`), and its text.
struct Block {
    page: String,
    line: usize,
    marks: Vec<String>,
    text: String,
}

fn blocks_of(page: &Path, shown: &str) -> Vec<Block> {
    let text = std::fs::read_to_string(page).unwrap();
    let mut out = Vec::new();
    let mut current: Option<Block> = None;
    for (event, range) in Parser::new(&text).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
                let mut parts = info.split([',', ' ']).filter(|p| !p.is_empty());
                if parts.next() == Some("toml") {
                    current = Some(Block {
                        page: shown.to_owned(),
                        line: text[..range.start].matches('\n').count() + 1,
                        marks: parts.map(str::to_owned).collect(),
                        text: String::new(),
                    });
                }
            }
            Event::Text(t) => {
                if let Some(block) = current.as_mut() {
                    block.text.push_str(&t);
                }
            }
            Event::End(TagEnd::CodeBlock) => out.extend(current.take()),
            _ => {}
        }
    }
    out
}

/// Loads a whole file as the program does, with a fixed value for each `env:` secret.
fn load(text: &str, scratch: &Path) -> Result<(), String> {
    let mut config = Config::parse(text).map_err(|e| e.to_string())?;
    config.validate().map_err(|e| e.to_string())?;
    let secret = scratch.join("secret");
    std::fs::write(&secret, "a-fixed-test-value-of-24-chars").unwrap();
    for backend in config.backends.values_mut() {
        if let Some(key) = backend.api_key.as_mut()
            && matches!(key, SecretRef::Env(_))
        {
            *key = SecretRef::File(secret.clone());
        }
    }
    for server in config.servers.values_mut() {
        for reference in server.env_secrets.values_mut() {
            if matches!(reference, SecretRef::Env(_)) {
                *reference = SecretRef::File(secret.clone());
            }
        }
    }
    config.resolve_secrets().map_err(|e| e.to_string())?;
    Ok(())
}

/// REQ-ENG-009 (external design §22.3): every `toml` block of the book is a whole file that the loader
/// reads, or is marked `fragment` and holds no `config_version`.
#[test]
fn req_eng_009_every_toml_block_of_the_book_loads_or_is_a_marked_fragment() {
    let root = root();
    let mut files = Vec::new();
    pages(&root.join("docs/src"), &mut files);
    files.push(root.join("README.md"));
    let scratch = tempfile::tempdir().unwrap();
    let (mut whole, mut fragments, mut other) = (0, 0, 0);
    let mut failures = Vec::new();
    for page in &files {
        let shown = page
            .strip_prefix(&root)
            .unwrap_or(page)
            .display()
            .to_string()
            .replace("/../..", "");
        for block in blocks_of(page, &shown) {
            let place = format!("{}:{}", block.page, block.line);
            let has_version = block
                .text
                .lines()
                .any(|l| l.trim_start().starts_with("config_version"));
            match block.marks.as_slice() {
                [] => {
                    whole += 1;
                    if !has_version {
                        failures.push(format!(
                            "{place}: a toml block with no mark must be a whole file (it has no `config_version`): write `toml,fragment` if it is a part of one"
                        ));
                    } else if let Err(why) = load(&block.text, scratch.path()) {
                        failures.push(format!("{place}: the loader refuses the sample: {why}"));
                    }
                }
                [mark] if mark == "other" => {
                    // A file of another program (rypsok's own configuration): not a file of this
                    // one, and the loader must say so, so that the mark cannot hide a sample.
                    other += 1;
                    if Config::parse(&block.text).is_ok() {
                        failures.push(format!(
                            "{place}: a block marked `other` is read by the loader: it is a file of this program, so drop the mark"
                        ));
                    }
                }
                [mark] if mark == "fragment" => {
                    fragments += 1;
                    if has_version {
                        failures.push(format!(
                            "{place}: a block marked `fragment` holds `config_version`: it is a whole file, so drop the mark and let the loader read it"
                        ));
                    }
                }
                marks => failures.push(format!(
                    "{place}: the marks {marks:?} are not one: a toml block is unmarked (a whole file) or `fragment`"
                )),
            }
        }
    }
    assert!(
        whole + fragments + other >= 8,
        "the book's toml was read: {whole} whole, {fragments} fragments, {other} others"
    );
    assert!(
        failures.is_empty(),
        "{} toml block(s) of the book ({whole} whole files, {fragments} fragments, {other} of another program):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The mark's check and the loader's, on samples of each shape.
#[test]
fn req_eng_009_the_toml_reader_refuses_what_it_should() {
    let scratch = tempfile::tempdir().unwrap();
    // A whole file, with a secret that no variable gives: loads.
    let whole = "config_version = 2\n[backends.default]\nkind = \"openai_compatible\"\nurl = \"http://127.0.0.1:1/v1\"\nmodel = \"m\"\napi_key = \"env:A_VARIABLE_NO_ONE_SET\"\n";
    assert_eq!(load(whole, scratch.path()), Ok(()));
    // An unknown key is refused by name.
    let err = load("config_version = 2\nspeed = 3\n", scratch.path()).unwrap_err();
    assert!(err.contains("speed"), "{err}");
    // An inline secret is refused.
    assert!(load(
        "config_version = 2\n[backends.default]\nkind = \"openai_compatible\"\nurl = \"http://127.0.0.1:1/v1\"\nmodel = \"m\"\napi_key = \"sk-inline\"\n",
        scratch.path()
    )
    .is_err());
}
