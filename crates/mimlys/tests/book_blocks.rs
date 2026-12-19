//! The command blocks of the book's pages, run (REQ-ENG-009; RFC 018 decision 8; RFC 019 decision
//! 5; external design §22.3; handoffs 018d and 019c).
//!
//! The pages are `README.md`, `docs/src/introduction.md` and every page that `docs/src/SUMMARY.md`
//! links, in every part (through 0.15, the pages for new users only). The reader is the check's
//! own (`tests/book/`, which reads with `pulldown-cmark`), so that the two cannot disagree on what a
//! block is. In them a command block is a fenced
//! block whose language is `sh` or `powershell`, with one mark (`tested`, or `untested=<reason>`)
//! and, optionally, `unix-only`, `windows-only` or `both-shells` (a `sh` block that is the command
//! for both shells). `scripts/check-book-blocks.sh` refuses a block that is not marked, a twin that
//! is missing, a label that is missing and the rest; this runner **runs** the `tested` blocks. There
//! is one way to mark a block and one runner: the `<!-- tested -->` marker and `book_examples.rs`
//! are retired (from 0.16):
//!
//! - **Where:** `sh` blocks on Linux and macOS (`sh -e`), and `powershell` blocks on Windows
//!   (`powershell -NoProfile`, with `$ErrorActionPreference = 'Stop'` and, after each statement
//!   that ends a line, the exit code of the last native command: PowerShell's `-File` does not
//!   carry one command's failure to the end of a script). A `both-shells` block runs on all three:
//!   with `sh -e` on Linux and macOS, and as a `powershell` block on Windows.
//! - **In what shell:** the blocks of a page run in order **in one shell**, as a person types them
//!   into one terminal (external design 22.3, from 0.16): a variable one block sets is there in the
//!   next, and so is a `cd`. On Unix a driver script (`sh -e`) sources one file for each block, and
//!   prints a mark before each; on Windows a driver (`powershell -File`) dot-sources one file for
//!   each block in one session, each statement followed by the exit code of the last native
//!   command. The output is cut at the marks, so a failure names its page, its block and the
//!   block's line, with what the page printed up to it.
//! - **In what world:** the blocks of a page run in one world of their own: a temporary
//!   home, with the built `mimlys` and `mimlys-worker` first on `PATH`, and nothing of the
//!   runner's environment. The world holds one file more when the run has it: the pinned
//!   JavaScript interpreter (`MIMLYS_QJS_WASM`), copied to the working directory at the name the
//!   page gives it after `interpreters install ... --from`. A run without it fails that page.
//!   (On Windows the known folders are the system's and the variables do not move them: a block
//!   meets the machine's own `%LOCALAPPDATA%` there, as `first_hour.rs` says.)
//! - **What passes:** a block that exits 0. **What fails:** any other end, and the failure says
//!   which page and which block, with its text and what it printed.
//!
//! The runner runs embedded: it starts `sh` or `powershell`, never `mimlys` itself through
//! `run_bounded`, so a served run (`MIMLYS_TEST_SERVED=1`) does not serve it and it needs no entry
//! in `NOT_SERVED`. A daemon a block starts ends with its world (`mimlys daemon stop`), and by itself
//! after a minute if even that fails.
//!
//! What a run prints (visible with `--nocapture`, and with every failure): one line for each
//! tested block, `ok  <page>  block <n> of <m>  (line <l>, <language>)`; for a `both-shells`
//! block the language is `both-shells, as sh` or `both-shells, as powershell`.

use std::path::{Path, PathBuf};
use std::process::Command;

mod common;

mod book;
use book::{Block, HERE, Lang, command_blocks};

/// The world of a page: a home of its own and the built binaries first on `PATH`.
struct World {
    dir: tempfile::TempDir,
    bin: PathBuf,
}

impl World {
    fn new() -> Self {
        // A path to a Unix socket is limited to about 104 bytes (external design §19.5), and the
        // daemon's socket lies under the home: on Unix the world is under `/tmp`, short on every
        // platform, and not under the long per-user temporary directory of macOS.
        let base = if cfg!(unix) && Path::new("/tmp").is_dir() {
            PathBuf::from("/tmp")
        } else {
            std::env::temp_dir()
        };
        let dir = tempfile::Builder::new()
            .prefix("mly-")
            .rand_bytes(8)
            .tempdir_in(base)
            .expect("a directory for the world");
        for sub in ["h", "t", "work", "r"] {
            std::fs::create_dir_all(dir.path().join(sub)).unwrap();
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir.path().join("r"), std::fs::Permissions::from_mode(0o700))
                .unwrap();
        }
        let bin = Path::new(env!("CARGO_BIN_EXE_mimlys"))
            .parent()
            .expect("the directory of the built mimlys")
            .to_path_buf();
        Self { dir, bin }
    }

    fn path(&self, sub: &str) -> PathBuf {
        self.dir.path().join(sub)
    }

    /// `program` with the world's environment and nothing of the runner's: a home of its own and
    /// the built binaries first on `PATH`; the working directory is the world's `work`.
    fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut cmd = Command::new(program);
        cmd.env_clear().current_dir(self.path("work"));
        let home = self.path("h");
        let temp = self.path("t");
        let bin = self.bin.to_string_lossy().into_owned();
        if cfg!(windows) {
            let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
            for key in [
                "SystemRoot",
                "windir",
                "SystemDrive",
                "ComSpec",
                "PATHEXT",
                "ProgramFiles",
                "ProgramData",
                "PROCESSOR_ARCHITECTURE",
                "NUMBER_OF_PROCESSORS",
                "OS",
            ] {
                if let Some(value) = std::env::var_os(key) {
                    cmd.env(key, value);
                }
            }
            cmd.env(
                "PATH",
                format!(r"{bin};{root}\System32;{root};{root}\System32\WindowsPowerShell\v1.0"),
            );
            cmd.env("USERPROFILE", &home)
                .env("APPDATA", home.join("AppData").join("Roaming"))
                .env("LOCALAPPDATA", home.join("AppData").join("Local"))
                .env("TEMP", &temp)
                .env("TMP", &temp);
        } else {
            cmd.env("PATH", format!("{bin}:/usr/bin:/bin"))
                .env("HOME", &home)
                .env("XDG_RUNTIME_DIR", self.path("r"))
                .env("TMPDIR", &temp)
                .env("TERM", "dumb");
        }
        // A daemon that a block starts and a failure leaves ends by itself (the debug seam of
        // LIM-O13), as in `book_examples.rs`.
        cmd.env("MIMLYS_DAEMON_IDLE_MS", "60000");
        cmd
    }

    /// The command that runs a page's driver script: one shell for all the blocks of the page.
    fn page_command(&self, lang: Lang, driver: &Path) -> Command {
        match lang {
            Lang::Sh => {
                let mut cmd = self.command("sh");
                cmd.arg("-e").arg(driver);
                cmd
            }
            Lang::PowerShell => {
                let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
                let mut cmd = self.command(format!(
                    r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe"
                ));
                cmd.args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                ])
                .arg(driver);
                cmd
            }
        }
    }

    /// Ends a daemon a block started, and says nothing if there is none. (Not through
    /// `run_bounded`, which wants the registry's test variable of every `mimlys` it runs: this
    /// world is the user's, not a test environment's.)
    fn stop_daemon(&self) {
        let mut cmd = self.command(self.bin.join(if cfg!(windows) {
            "mimlys.exe"
        } else {
            "mimlys"
        }));
        cmd.args(["daemon", "stop"])
            .stdin(std::process::Stdio::null());
        let _ = cmd.output();
    }
}

/// A PowerShell script for a block: stop at an error, and after each statement that ends a line
/// outside a here-string, a bracket or a continuation, end with the exit code of the last native
/// command when it is not 0 (`-File` does not report one command's failure, only the last).
fn powershell_script(text: &str) -> String {
    let mut out = String::from("$ErrorActionPreference = 'Stop'\n");
    let (mut here, mut depth) = (None::<&str>, 0i32);
    for line in text.lines() {
        out.push_str(line);
        out.push('\n');
        let t = line.trim();
        if let Some(end) = here {
            if t.starts_with(end) {
                here = None;
            } else {
                continue;
            }
        } else if t.ends_with("@'") {
            here = Some("'@");
            continue;
        } else if t.ends_with("@\"") {
            here = Some("\"@");
            continue;
        }
        depth += line.matches(['{', '(']).count() as i32 - line.matches(['}', ')']).count() as i32;
        let continues = t.ends_with('`') || t.ends_with('|') || t.ends_with(',');
        if depth <= 0 && !continues && !t.is_empty() && !t.starts_with('#') {
            out.push_str("if ($LASTEXITCODE) { exit $LASTEXITCODE }\n");
        }
    }
    out
}

/// What the driver of a page prints before each block, with the block's number after it: the
/// output of the page is cut at these lines, and the last one seen names the block that failed.
const BLOCK_MARK: &str = "@@mimlys-book-block@@";

/// The interpreter file a page asks for, by the name the page gives it: the argument of `--from`
/// in a line that calls `interpreters install`, in a tested block that runs here. `None` for a page
/// that does not install one.
fn interpreter_name(blocks: &[(Lang, &Block)]) -> Option<String> {
    for (_, block) in blocks {
        for line in block.text.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            if !words.windows(2).any(|w| w == ["interpreters", "install"]) {
                continue;
            }
            let unquote = |w: &str| w.trim_matches(['"', '\'']).to_owned();
            for (k, word) in words.iter().enumerate() {
                if *word == "--from" {
                    return words.get(k + 1).map(|w| unquote(w));
                }
                if let Some(name) = word.strip_prefix("--from=") {
                    return Some(unquote(name));
                }
            }
        }
    }
    None
}

/// The interpreter file this run has: the one `MIMLYS_QJS_WASM` names, which CI fetches and checks
/// against the pinned SHA-256 (`scripts/fetch-interpreter.sh`).
fn interpreter_of_the_run() -> Option<PathBuf> {
    std::env::var_os("MIMLYS_QJS_WASM")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
}

/// Runs the tested blocks of one page, in order, in one shell, in a world of its own, with the
/// interpreter file of this run. `Ok` holds one line per block; `Err` says which page and block
/// failed, with its text and what the page printed.
fn run_page(page: &str, markdown: &str) -> Result<Vec<String>, String> {
    run_page_with(page, markdown, interpreter_of_the_run().as_deref())
}

/// [`run_page`] with the interpreter file given (`None`: a run that has none).
fn run_page_with(
    page: &str,
    markdown: &str,
    interpreter: Option<&Path>,
) -> Result<Vec<String>, String> {
    let blocks: Vec<(Lang, Block)> = command_blocks(page, markdown)?
        .into_iter()
        .filter_map(|block| block.shell_on(HERE).map(|shell| (shell, block)))
        .collect();
    if blocks.is_empty() {
        return Ok(Vec::new());
    }
    let world = World::new();
    // The one file the world holds beyond `mimlys` (external design 22.3): the interpreter, at the
    // name the page gives it. A run without it fails the page, never passes it.
    let refs: Vec<(Lang, &Block)> = blocks.iter().map(|(l, b)| (*l, b)).collect();
    if let Some(name) = interpreter_name(&refs) {
        let relative = Path::new(&name);
        if relative.is_absolute() || relative.components().any(|c| c.as_os_str() == "..") {
            return Err(format!(
                "{page}: the page installs the interpreter from `{name}`, which is not a path inside the world: write a name relative to the working directory"
            ));
        }
        let Some(from) = interpreter else {
            return Err(format!(
                "{page}: the page installs the interpreter from `{name}`, and this run has no interpreter file (MIMLYS_QJS_WASM names none): fetch it with scripts/fetch-interpreter.sh, as CI does"
            ));
        };
        let to = world.path("work").join(relative);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::copy(from, &to).unwrap_or_else(|e| panic!("{}: {e}", from.display()));
    }
    let shell = blocks[0].0;
    let m = blocks.len();
    let mut driver = match shell {
        Lang::Sh => String::new(),
        Lang::PowerShell => String::from("$ErrorActionPreference = 'Stop'\n"),
    };
    for (k, (lang, block)) in blocks.iter().enumerate() {
        let n = k + 1;
        let (name, script) = match lang {
            Lang::Sh => ("block.sh", block.text.clone()),
            Lang::PowerShell => ("block.ps1", powershell_script(&block.text)),
        };
        let path = world.path("t").join(format!("{n}-{name}"));
        std::fs::write(&path, script).unwrap();
        let path = path.to_string_lossy().into_owned();
        match lang {
            Lang::Sh => {
                driver.push_str(&format!("printf '%s\\n' '{BLOCK_MARK} {n}'\n. '{path}'\n"))
            }
            Lang::PowerShell => {
                // The block runs as a script block in this session (dot-sourced), not as a file:
                // an `exit N` of a dot-sourced file only ends that file, and the page would go
                // on; in a script block it ends the session with N, as a failed block must.
                driver.push_str(&format!(
                    "Write-Output '{BLOCK_MARK} {n}'\n. ([scriptblock]::Create([System.IO.File]::ReadAllText('{path}')))\n"
                ))
            }
        }
    }
    let name = if shell == Lang::Sh {
        "driver.sh"
    } else {
        "driver.ps1"
    };
    let driver_path = world.path("t").join(name);
    std::fs::write(&driver_path, driver).unwrap();
    // One bound for the page: each of its blocks may take what one run may, at most half an hour.
    let bound = (common::BOUND * m as u32).min(std::time::Duration::from_secs(1800));
    let mut cmd = world.page_command(shell, &driver_path);
    let out = common::run_bounded_for(&mut cmd, world.dir.path(), bound);
    world.stop_daemon();
    // The output, cut at the blocks' marks.
    let mut printed: Vec<String> = Vec::new();
    for line in out.stdout.lines() {
        if line.starts_with(BLOCK_MARK) {
            printed.push(String::new());
        } else if let Some(last) = printed.last_mut() {
            last.push_str(line);
            last.push('\n');
        }
    }
    let started = printed.len();
    let lang_of = |block: &Block, shell: Lang| {
        let lang = if shell == Lang::Sh {
            "sh"
        } else {
            "powershell"
        };
        if block.both_shells {
            format!("both-shells, as {lang}")
        } else {
            lang.to_owned()
        }
    };
    if out.code() != 0 || started < m {
        let n = started.max(1);
        let (shell, block) = &blocks[n - 1];
        return Err(format!(
            "{page}: tested block {n} of {m} (line {}, {}) failed with exit code {}:\n----- the block\n{}----- what the page printed up to it (standard output)\n{}\n----- standard error\n{}",
            block.line,
            lang_of(block, *shell),
            out.code(),
            block.text,
            printed
                .iter()
                .map(|p| p.trim_end())
                .collect::<Vec<_>>()
                .join("\n-----\n"),
            out.stderr.trim_end()
        ));
    }
    Ok(blocks
        .iter()
        .enumerate()
        .map(|(k, (shell, block))| {
            format!(
                "ok  {page}  block {} of {m}  (line {}, {})",
                k + 1,
                block.line,
                lang_of(block, *shell)
            )
        })
        .collect())
}

/// The repository's root, or `None` in a source tree without the book (a packaged crate carries
/// only its own directory).
fn repository() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.join("docs/src/SUMMARY.md").is_file().then_some(root)
}

/// REQ-ENG-009: every `tested` block of every page runs, in order, in a world of its
/// own, and exits 0.
#[test]
fn req_eng_009_the_tested_blocks_of_every_page_run() {
    let Some(root) = repository() else {
        common::skip(
            "req_eng_009_the_tested_blocks_of_every_page_run",
            "the book is not in this source tree",
        );
        return;
    };
    let mut ran = 0;
    let book = book::pages(&root);
    assert!(book.fails.is_empty(), "{}", book.fails.join("\n"));
    for (name, path) in book.pages {
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let report = run_page(&name, &text).unwrap_or_else(|e| panic!("{e}"));
        for line in &report {
            println!("{line}");
        }
        ran += report.len();
    }
    println!("{ran} tested block(s) ran on this platform");
    assert!(
        ran > 0,
        "no tested block ran: the pages have none for this platform, or none was read"
    );
}

/// REQ-ENG-009 (handoff 019c-8, item 2): the address the install page gives for the interpreter's file is
/// the pin's, so that the page cannot go stale. Every address of the interpreter's project that the
/// page writes must be exactly the pinned one, and the page must write it at least once.
#[test]
fn req_eng_009_the_install_page_gives_the_pinned_address_of_the_interpreters_file() {
    let Some(root) = repository() else {
        common::skip(
            "req_eng_009_the_install_page_gives_the_pinned_address_of_the_interpreters_file",
            "the book is not in this source tree",
        );
        return;
    };
    let pin = mimlys_exec::interpreters::pinned("javascript")
        .expect("the javascript interpreter is pinned")
        .url;
    let page =
        std::fs::read_to_string(root.join("docs/src/install.md")).expect("docs/src/install.md");
    let origin = "https://github.com/quickjs-ng/";
    let mut seen = 0;
    for (at, _) in page.match_indices(origin) {
        let end = page[at..]
            .find(|c: char| {
                c.is_whitespace() || matches!(c, '`' | ')' | '>' | '"' | '\'' | ',' | ';')
            })
            .map_or(page.len(), |n| at + n);
        let address = page[at..end].trim_end_matches('.');
        assert_eq!(
            address, pin,
            "docs/src/install.md gives an address for the interpreter's file that is not the pinned one"
        );
        seen += 1;
    }
    assert!(
        seen > 0,
        "docs/src/install.md does not give the address of the interpreter's file"
    );
}

/// REQ-ENG-009 (handoff 019c-8, item 1): a `grant` the book shows adds what the task lacks. Each
/// `grant <task> tool <name>` of a block is read against the profile of the task made last before it
/// (the profile `--profile` names on the `run` or `task new` line, else the default, `workspace`), as the
/// shipped policy holds it: the tool must not be one that profile already has, or the page teaches a grant
/// that changes nothing. The page's own configuration overlays only `approval_tools`.
/// (`mutation: the example's task is made under the workspace profile again`)
#[test]
fn req_eng_009_a_grant_in_the_book_adds_what_the_task_lacks() {
    let Some(root) = repository() else {
        common::skip(
            "req_eng_009_a_grant_in_the_book_adds_what_the_task_lacks",
            "the book is not in this source tree",
        );
        return;
    };
    let policy = mimlys_core::policy::Policy::shipped();
    let mut seen = 0;
    let book = book::pages(&root);
    for (name, path) in book.pages {
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let blocks = command_blocks(&name, &text).unwrap_or_else(|e| panic!("{e}"));
        let mut profile = policy.default_profile.clone();
        for block in blocks.iter().filter(|b| b.lang == Lang::Sh) {
            for (n, line) in block.text.lines().enumerate() {
                let words: Vec<&str> = line.split_whitespace().collect();
                let after = |word: &str| {
                    words
                        .iter()
                        .position(|w| *w == word)
                        .and_then(|i| words.get(i + 1))
                        .map(|w| w.trim_matches(|c| c == '"' || c == '\''))
                };
                let makes =
                    words.windows(2).any(|w| w == ["task", "new"]) || words.contains(&"run");
                if makes && words.contains(&"mimlys") {
                    profile = after("--profile")
                        .map_or_else(|| policy.default_profile.clone(), str::to_owned);
                }
                if let (Some(_), Some(tool)) = (
                    words.iter().position(|w| *w == "grant"),
                    words
                        .iter()
                        .position(|w| *w == "tool")
                        .and_then(|i| words.get(i + 1)),
                ) {
                    let tool = tool.trim_matches(|c| c == '"' || c == '\'' || c == ')');
                    let held = policy.profiles.get(&profile).unwrap_or_else(|| {
                        panic!("{name}: the profile {profile} is not a shipped one")
                    });
                    assert!(
                        !held.tools.iter().any(|t| t == tool),
                        "{name}, line {}: the example grants the tool {tool} to a task of the profile {profile}, which already has it: a grant that changes nothing",
                        block.line + 1 + n
                    );
                    seen += 1;
                }
            }
        }
    }
    assert!(seen > 0, "the book shows no `grant ... tool ...`");
}

/// The test that runs every page of the book, by its name.
const EVERY_PAGE: &str = "req_eng_009_the_tested_blocks_of_every_page_run";

/// REQ-ENG-009 (handoff 019c-8, item 3; 019c-9, point b): the test that runs every page runs once for each
/// platform, in `book-blocks-run`. Every `cargo test` line of `ci.yml` outside that job (the `check` job's two
/// runs, `rosetta`, `msrv` and the rest) skips it by name (a runtime skip would be counted in the skip
/// lines), and `book-blocks-run` skips nothing. The name in the workflow is the test's own.
/// (`mutation: the skip taken out of the msrv job, or put into book-blocks-run`)
#[test]
fn req_eng_009_the_page_runner_runs_in_its_own_job_only() {
    let Some(root) = repository() else {
        common::skip(
            "req_eng_009_the_page_runner_runs_in_its_own_job_only",
            "the workflow is not in this source tree",
        );
        return;
    };
    let Ok(ci) = std::fs::read_to_string(root.join(".github/workflows/ci.yml")) else {
        common::skip(
            "req_eng_009_the_page_runner_runs_in_its_own_job_only",
            "the workflow is not in this source tree",
        );
        return;
    };
    assert!(
        include_str!("book_blocks.rs").contains(&format!("fn {EVERY_PAGE}()")),
        "the test that runs every page is not called {EVERY_PAGE}"
    );
    let skip = format!("--skip {EVERY_PAGE}");
    // The jobs, each from its two-space-indented key to the next one.
    let mut jobs: Vec<(String, Vec<&str>)> = Vec::new();
    for line in ci.lines() {
        if line.starts_with("  ")
            && !line.starts_with("   ")
            && line.trim_end().ends_with(':')
            && !line.trim_start().starts_with('#')
        {
            jobs.push((line.trim().trim_end_matches(':').to_owned(), Vec::new()));
        } else if let Some((_, lines)) = jobs.last_mut() {
            lines.push(line);
        }
    }
    let job = |key: &str| {
        jobs.iter()
            .find(|(k, _)| k == key)
            .map(|(_, lines)| lines)
            .unwrap_or_else(|| panic!(".github/workflows/ci.yml has no job {key}"))
    };
    let runs = |lines: &Vec<&str>| {
        lines
            .iter()
            .filter(|l| !l.trim_start().starts_with('#') && l.contains("cargo test"))
            .map(|l| l.trim().to_owned())
            .collect::<Vec<_>>()
    };
    // The rule: every `cargo test` line of the workflow outside `book-blocks-run` carries the skip, so that a
    // job added later cannot run the pages without this test saying so.
    let mut held = 0;
    for (key, lines) in &jobs {
        if key == "book-blocks-run" {
            continue;
        }
        for line in runs(lines) {
            assert!(
                line.contains(&skip),
                "the job {key} runs `cargo test` without `{skip}` (the pages run in book-blocks-run alone): {line}"
            );
            held += 1;
        }
    }
    // The jobs that run the whole suite are among those held (a rule that read no line would hold nothing).
    for (what, key, wanted) in [
        ("the workspace run", "check", "cargo test --workspace"),
        ("the served run", "check", "MIMLYS_TEST_SERVED=1 cargo test"),
        ("the Rosetta run", "rosetta", "cargo test --workspace"),
        (
            "the run of the minimum Rust version",
            "msrv",
            "cargo test --workspace",
        ),
    ] {
        assert!(
            runs(job(key)).iter().any(|l| l.contains(wanted)),
            "the job {key} has no line of {what} ({wanted})"
        );
    }
    assert!(
        held >= 4,
        "only {held} line(s) of `cargo test` read outside book-blocks-run"
    );
    let own = runs(job("book-blocks-run"));
    assert!(
        own.iter().any(|l| l.contains("--test book_blocks"))
            && own.iter().all(|l| !l.contains("--skip")),
        "book-blocks-run must run the whole of book_blocks and skip nothing: {own:?}"
    );
}

/// REQ-ENG-009 (handoff 019c-9, point d): the mdbook version the workflows install is the one the reader's
/// options were checked against (`book::MDBOOK_CHECKED`, named in the comment of `Reader::walk`). A bump of
/// mdbook fails here until its options are checked again, and the workflow and the constant move together.
/// Every `cargo install mdbook --version V` of `book.yml` and `ci.yml` is read, and `book.yml` has one.
/// (`mutation: the version in book.yml changed`)
#[test]
fn req_eng_009_the_mdbook_version_the_workflows_install_is_the_one_the_readers_options_were_checked_against()
 {
    let name = "req_eng_009_the_mdbook_version_the_workflows_install_is_the_one_the_readers_options_were_checked_against";
    let Some(root) = repository() else {
        common::skip(name, "the workflows are not in this source tree");
        return;
    };
    let mut in_book = 0;
    for file in ["book.yml", "ci.yml"] {
        let Ok(text) = std::fs::read_to_string(root.join(".github/workflows").join(file)) else {
            common::skip(name, "the workflows are not in this source tree");
            return;
        };
        for line in text.lines().filter(|l| !l.trim_start().starts_with('#')) {
            if let Some(at) = line.find("cargo install mdbook --version ") {
                let version = line[at + "cargo install mdbook --version ".len()..]
                    .split_whitespace()
                    .next()
                    .unwrap_or_default();
                assert_eq!(
                    version,
                    book::MDBOOK_CHECKED,
                    ".github/workflows/{file} installs mdbook {version}, and the reader's options were checked against {}: check them again (the comment in tests/book/mod.rs says how) and move both",
                    book::MDBOOK_CHECKED
                );
                if file == "book.yml" {
                    in_book += 1;
                }
            }
        }
    }
    assert!(
        in_book > 0,
        ".github/workflows/book.yml installs no mdbook (`cargo install mdbook --version V`)"
    );
    assert!(
        include_str!("book/mod.rs")
            .contains(&format!("The options of mdbook {}", book::MDBOOK_CHECKED)),
        "the comment of Reader::walk does not name mdbook {}",
        book::MDBOOK_CHECKED
    );
}

/// REQ-ENG-009: a tested block that exits non-zero fails the run, naming the page and the block
/// (a scratch page, not one of the book's).
#[test]
fn req_eng_009_a_failing_block_fails_naming_the_page_and_the_block() {
    let page = "scratch/page.md";
    let markdown = "```sh,tested\ntrue\n```\n\n```powershell,tested\n$null = 1\n```\n\n\
                    text\n\n```sh,tested\nexit 3\n```\n\n```powershell,tested\nexit 3\n```\n";
    let err = run_page(page, markdown).unwrap_err();
    assert!(err.contains(page), "{err}");
    assert!(err.contains("tested block 2 of 2"), "{err}");
    assert!(err.contains("exit code 3"), "{err}");
    assert!(err.contains("exit 3"), "{err}");
    // And the block before it ran: the failure is the second one's, not the first's.
    let ok = run_page(
        page,
        "```sh,tested\ntrue\n```\n\n```powershell,tested\n$null = 1\n```\n",
    )
    .unwrap();
    assert_eq!(ok.len(), 1, "{ok:?}");
    assert!(ok[0].contains("block 1 of 1"), "{ok:?}");
}

/// REQ-ENG-009: a `both-shells` block is run on this platform, whichever it is, by this
/// platform's own shell, and fails the run like any other.
#[test]
fn req_eng_009_a_both_shells_block_runs_on_this_platform() {
    let page = "scratch/both.md";
    let ran = run_page(page, "```sh,tested,both-shells\nmimlys --version\n```\n").unwrap();
    assert_eq!(ran.len(), 1, "{ran:?}");
    let shell = if cfg!(windows) { "powershell" } else { "sh" };
    assert!(
        ran[0].ends_with(&format!("(line 1, both-shells, as {shell})")),
        "{ran:?}"
    );
    // It ran, and was not only listed: its exit code is the run's.
    let err = run_page(page, "```sh,tested,both-shells\nexit 3\n```\n").unwrap_err();
    assert!(err.contains("tested block 1 of 1"), "{err}");
    assert!(err.contains("exit code 3"), "{err}");
}

/// REQ-ENG-009: which shell runs which block, on each kind of platform, whichever the test runs on.
#[test]
fn req_eng_009_each_block_has_its_shell_on_each_platform() {
    let shells = |info: &str| {
        let page = format!("```{info}\nls\n```\n");
        let block = command_blocks("p.md", &page).unwrap().remove(0);
        (
            block.shell_on(book::Platform::Unix),
            block.shell_on(book::Platform::Windows),
        )
    };
    let (sh, ps) = (Some(Lang::Sh), Some(Lang::PowerShell));
    assert_eq!(shells("sh,tested,both-shells"), (sh, ps));
    assert_eq!(shells("sh,tested"), (sh, None));
    assert_eq!(shells("sh,tested,unix-only"), (sh, None));
    assert_eq!(shells("powershell,tested"), (None, ps));
    assert_eq!(shells("powershell,tested,windows-only"), (None, ps));
    assert_eq!(shells("sh,untested=model,both-shells"), (None, None));
    // `both-shells` has one spelling: on a `sh` block, alone.
    for info in [
        "powershell,tested,both-shells",
        "sh,tested,both-shells,unix-only",
        "sh,tested,windows-only,both-shells",
    ] {
        let err = command_blocks("p.md", &format!("```{info}\nls\n```\n")).unwrap_err();
        assert!(err.contains("`both-shells`"), "{info}: {err}");
    }
}

/// REQ-ENG-009: a block's world holds nothing of the runner's: its home and working directory are
/// the world's, and the built binaries are first on `PATH`.
#[test]
fn req_eng_009_a_page_runs_in_a_world_of_its_own() {
    let markdown = "```sh,tested\ntest \"$(command -v mimlys)\" != ''\n\
                    case \"$HOME\" in /tmp/mly-*) ;; *) exit 4 ;; esac\n\
                    test \"$(pwd -P)\" != \"$HOME\"\nmimlys --version\n```\n\n\
                    ```powershell,tested\nGet-Command mimlys | Out-Null\n\
                    if ($env:USERPROFILE -notlike '*\\mly-*') { exit 4 }\nmimlys --version\n```\n";
    let report = run_page("scratch/world.md", markdown).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(report.len(), 1, "{report:?}");
}

/// REQ-ENG-009: the marks are read as the check reads them: what runs here, what does not, and a
/// block the runner does not understand is an error, never silently skipped.
#[test]
fn req_eng_009_the_marks_and_the_parser() {
    let text = "intro\n\n```sh,tested\nmimlys status\n```\n\n```powershell,tested\nmimlys status\n```\n\n\
                ```sh,untested=model\nmimlys run x\n```\n\n```sh,tested,unix-only\nls\n```\n\n\
                ```powershell,tested,windows-only\ndir\n```\n\n```text\nsh,tested\n```\n\n\
                ~~~sh,untested=install\ncargo install mimlys\n~~~\n";
    let blocks = command_blocks("p.md", text).unwrap();
    assert_eq!(blocks.len(), 6, "{blocks:?}");
    assert_eq!(
        blocks.iter().map(|b| b.line).collect::<Vec<_>>(),
        [3, 7, 11, 15, 19, 27]
    );
    let here: Vec<usize> = blocks
        .iter()
        .filter(|b| b.shell_on(HERE).is_some())
        .map(|b| b.line)
        .collect();
    if cfg!(windows) {
        assert_eq!(here, [7, 19]);
    } else {
        assert_eq!(here, [3, 15]);
    }
    for (bad, why) in [
        ("```sh\nls\n```\n", "no mark"),
        ("```sh,tested,untested=model\nls\n```\n", "2 marks"),
        ("```sh,untested=nothing\nls\n```\n", "the reason `nothing`"),
        ("```sh,tested,fast\nls\n```\n", "`fast` in the info string"),
        ("```sh,tested\nls\n", "never closed"),
    ] {
        let err = command_blocks("p.md", bad).unwrap_err();
        assert!(err.starts_with("p.md:1: "), "{err}");
        assert!(err.contains(why), "{bad:?}: {err}");
    }
    // A block of another language, or of another spelling, is no command block: the check refuses
    // it by name, and the runner does not run a page it refuses.
    for (other, why) in [
        ("bash", "not on the list"),
        ("SH,tested", "not spelled so"),
        ("PowerShell,tested", "not spelled so"),
        ("console", "not on the list"),
    ] {
        let page = format!("```{other}\nls\n```\n");
        let err = command_blocks("p.md", &page).unwrap_err();
        assert!(err.contains(why), "{page}: {err}");
    }
    // What is no fence opens none, so the block after it is still read: backticks that are
    // inline code, a no-break space before them.
    for not_a_fence in ["```a``` b", "\u{a0}```text"] {
        let page = format!("{not_a_fence}\n\n```sh,tested\nls\n```\n");
        let blocks = command_blocks("p.md", &page).unwrap();
        assert_eq!(blocks.len(), 1, "{page:?}");
        assert_eq!(blocks[0].line, 3, "{page:?}");
    }
    // Indented four columns, it is a code block with no language, which is refused.
    let err = command_blocks("p.md", "    ```\n\n```sh,tested\nls\n```\n").unwrap_err();
    assert!(err.contains("indented"), "{err}");
    // A closing fence indented four more than its opening one is the block's text.
    let blocks = command_blocks("p.md", "```sh,tested\n    ```\nls\n```\n").unwrap();
    assert_eq!(blocks[0].text, "    ```\nls\n");
    // The raw HTML the pages do not hold, and the marker that is retired, are refused too: the
    // runner reads the page as the check does.
    for (html, why) in [
        ("Run <span>this</span>.\n", "raw HTML"),
        ("<!-- tested -->\n```sh,tested\nls\n```\n", "retired"),
    ] {
        let err = command_blocks("p.md", html).unwrap_err();
        assert!(err.contains(why), "{html}: {err}");
    }
}

/// REQ-ENG-009 (from 0.16): the pages are `README.md`, the introduction and every page that
/// `SUMMARY.md` links, in every part.
#[test]
fn req_eng_009_the_pages_are_every_page_summary_links() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("docs/src");
    std::fs::create_dir_all(src.join("sub")).unwrap();
    std::fs::write(dir.path().join("README.md"), "# r\n").unwrap();
    for page in ["introduction", "a", "sub/b", "c"] {
        std::fs::write(src.join(format!("{page}.md")), "# p\n").unwrap();
    }
    std::fs::write(
        src.join("SUMMARY.md"),
        "# Summary\n\n[Introduction](./introduction.md)\n\n# For new users\n\n- [A](./a.md)\n  - [B](./sub/b.md)\n- [X](https://example.org/x.md)\n\n# For maintainers\n\n- [C](./c.md)\n",
    )
    .unwrap();
    let book = book::pages(dir.path());
    assert!(book.fails.is_empty(), "{:?}", book.fails);
    let names: Vec<&str> = book.pages.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "README.md",
            "docs/src/introduction.md",
            "docs/src/a.md",
            "docs/src/sub/b.md",
            "docs/src/c.md"
        ]
    );
}

/// REQ-ENG-009: the runner reads a page the check accepts as the check does: each fixture page of
/// the check that passes holds, for the runner, the command blocks its pass line counts, and the
/// runner runs, on each kind of platform, as many of them as that line says are run there.
#[test]
fn req_eng_009_the_runner_reads_the_passing_fixtures_as_the_check_does() {
    let Some(root) = repository() else {
        common::skip(
            "req_eng_009_the_runner_reads_the_passing_fixtures_as_the_check_does",
            "the check's fixtures are not in this source tree",
        );
        return;
    };
    let mut seen = 0;
    for entry in std::fs::read_dir(root.join("scripts/book-blocks-fixtures")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "md") {
            continue;
        }
        let name = path.display().to_string();
        // Read as bytes: a page that is refused may hold what is no UTF-8. The verdict is a line
        // anywhere in the page, since a page may need its first line for itself.
        let bytes = std::fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        let Some(said) = text
            .lines()
            .find_map(|l| l.strip_prefix("<!-- pass: ok: 3 pages, "))
        else {
            assert!(
                text.contains("<!-- refuse: "),
                "{name}: a fixture with neither verdict"
            );
            continue;
        };
        let text = std::str::from_utf8(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        let blocks = command_blocks(&name, text).unwrap_or_else(|e| panic!("{e}"));
        let tested = blocks.iter().filter(|b| b.tested).count();
        let read = format!(
            "{} command blocks ({tested} tested, {} untested)",
            blocks.len(),
            blocks.len() - tested
        );
        assert!(
            said.starts_with(&read),
            "{name}: the check's pass line says `{said}`, the runner read {read}"
        );
        let on = |platform| {
            blocks
                .iter()
                .filter(|b| b.shell_on(platform).is_some())
                .count()
        };
        let both = blocks.iter().filter(|b| b.both_shells).count();
        let both = format!(" {both} both-shells,");
        let runs = format!(
            "tested blocks run: {} on Linux and macOS, {} on Windows -->",
            on(book::Platform::Unix),
            on(book::Platform::Windows)
        );
        assert!(
            said.contains(&both) && said.ends_with(&runs),
            "{name}: the check's pass line says `{said}`, the runner has `{both}` and `{runs}`"
        );
        seen += 1;
    }
    assert!(seen >= 10, "only {seen} passing fixtures were read");
}

/// REQ-ENG-009: the PowerShell script of a block ends with the last native command's exit code
/// after each statement, and not inside a here-string or a bracket.
#[test]
fn req_eng_009_the_powershell_script_checks_each_statement() {
    let script = powershell_script(
        "mimlys status\n@'\nline\nmimlys inside\n'@ | Set-Content x\nif ($a) {\n  mimlys b\n}\n# note\nmimlys c `\n  --d\n",
    );
    let checks = script.matches("if ($LASTEXITCODE)").count();
    // after `mimlys status`, after the here-string's last line, after the closing brace, after
    // `--d`; not inside the here-string, the braces, or after the comment or the continued line.
    assert_eq!(checks, 4, "{script}");
    assert!(script.starts_with("$ErrorActionPreference = 'Stop'\n"));
}

/// REQ-ENG-009 (from 0.16): the blocks of a page run in one shell, as one terminal: a variable that
/// one block sets is there in the next, and so is a `cd`; and a failure names the block that failed.
#[test]
fn req_eng_009_the_blocks_of_a_page_run_in_one_shell() {
    let page = "scratch/one-shell.md";
    let markdown = "```sh,tested\ntask=abc123\nmkdir -p sub\ncd sub\n```\n\n\
                    ```powershell,tested\n$task = 'abc123'\nNew-Item -ItemType Directory -Force sub | Out-Null\nSet-Location sub\n```\n\n\
                    text\n\n\
                    ```sh,tested\ntest \"$task\" = abc123\ncase \"$(pwd)\" in */work/sub) ;; *) exit 4 ;; esac\n```\n\n\
                    ```powershell,tested\nif ($task -ne 'abc123') { exit 4 }\nif (-not ((Get-Location).Path -like '*\\work\\sub')) { exit 4 }\n```\n";
    let ran = run_page(page, markdown).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(ran.len(), 2, "{ran:?}");
    // A block that fails is the page's failure, and it is named: here the second, whose variable
    // the first did not set.
    let markdown = "```sh,tested\ntask=abc123\n```\n\n```powershell,tested\n$task = 'abc123'\n```\n\n\
                    text\n\n```sh,tested\ntest \"$task\" = other\n```\n\n\
                    ```powershell,tested\nif ($task -ne 'other') { exit 1 }\n```\n";
    let err = run_page(page, markdown).unwrap_err();
    assert!(err.contains(page), "{err}");
    assert!(err.contains("tested block 2 of 2"), "{err}");
    assert!(err.contains("exit code 1"), "{err}");
    // And the output up to it is shown, the first block's included.
    let markdown = "```sh,tested\necho first\n```\n\n```powershell,tested\nWrite-Output 'first'\n```\n\n\
                    text\n\n```sh,tested\necho second\nfalse\n```\n\n\
                    ```powershell,tested\nWrite-Output 'second'\ncmd /c exit 1\n```\n";
    let err = run_page(page, markdown).unwrap_err();
    assert!(err.contains("tested block 2 of 2"), "{err}");
    assert!(err.contains("first") && err.contains("second"), "{err}");
}

/// REQ-ENG-009 (from 0.16): the interpreter's file is copied into the world at the name the page
/// gives it, and a run without it fails the page: it never passes it.
#[test]
fn req_eng_009_the_interpreter_file_is_in_the_world_of_the_page_that_needs_it() {
    let page = "scratch/interpreter.md";
    let markdown = "```sh,tested\necho interpreters install javascript --from qjs.wasm\ntest -s qjs.wasm\n```\n\n\
                    ```powershell,tested\nWrite-Output interpreters install javascript --from qjs.wasm\n\
                    if (-not (Test-Path qjs.wasm)) { exit 4 }\n```\n";
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file.wasm");
    std::fs::write(&file, b"not an interpreter").unwrap();
    let ran = run_page_with(page, markdown, Some(&file)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(ran.len(), 1, "{ran:?}");
    // No file: the page fails, saying why, and nothing ran.
    let err = run_page_with(page, markdown, None).unwrap_err();
    assert!(err.contains(page) && err.contains("qjs.wasm"), "{err}");
    assert!(err.contains("no interpreter file"), "{err}");
    // A page that does not install one needs none.
    let ran = run_page_with(
        page,
        "```sh,tested,both-shells\nmimlys --version\n```\n",
        None,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(ran.len(), 1);
    // A name outside the world is refused.
    let outside = markdown.replace("qjs.wasm", "../qjs.wasm");
    let err = run_page_with(page, &outside, Some(&file)).unwrap_err();
    assert!(err.contains("not a path inside the world"), "{err}");
    // The name is read from the page: `--from NAME`, `--from=NAME`, quoted or not.
    let name = |text: &str| {
        let block = Block {
            lang: Lang::Sh,
            tested: true,
            unix_only: false,
            windows_only: false,
            both_shells: true,
            line: 1,
            text: text.to_owned(),
            ok: true,
        };
        interpreter_name(&[(Lang::Sh, &block)])
    };
    assert_eq!(
        name("mimlys interpreters install javascript --from qjs.wasm\n").as_deref(),
        Some("qjs.wasm")
    );
    assert_eq!(
        name("mimlys interpreters install javascript --from=qjs.wasm\n").as_deref(),
        Some("qjs.wasm")
    );
    assert_eq!(
        name("mimlys --json interpreters install javascript --from 'a.wasm'\n").as_deref(),
        Some("a.wasm")
    );
    assert_eq!(name("mimlys interpreters install javascript\n"), None);
    assert_eq!(name("mimlys interpreters list --from x\n"), None);
}
