//! The hook's line (REQ-SEC-011): bounded, redacted, one line. The hook as
//! installed in the binaries is tested through them
//! (`crates/mimlys/tests/panic_hook.rs`).

use super::*;
use mimlys_core::limits::LIM_I5_MESSAGE_CHARS;

fn secrets() -> Redactor {
    Redactor::new(&[("API_KEY".into(), "hunter2-the-secret-value".into())])
}

/// REQ-SEC-011: the configured secret is redacted, the text is one line, and
/// it is cut at LIM-I5 characters.
#[test]
fn req_sec_011_the_hook_line_is_redacted_and_bounded() {
    let message = format!(
        "boom hunter2-the-secret-value\nsecond line\u{202e} {}",
        "x".repeat(1000)
    );
    let line = line(
        "mimlys",
        Some("main"),
        &message,
        Some((
            "/home/u/work/mimlys/crates/mimlys-core/src/runtime/loop_.rs",
            412,
        )),
        Some(&secrets()),
    );
    assert_eq!(line.lines().count(), 1, "{line}");
    assert!(!line.contains("hunter2"), "{line}");
    let value: serde_json::Value = serde_json::from_str(&line).unwrap();
    let text = value["fields"]["panic_message"].as_str().unwrap();
    assert!(
        text.starts_with("boom [redacted:API_KEY] second line"),
        "{text}"
    );
    assert!(text.chars().count() <= LIM_I5_MESSAGE_CHARS);
    assert!(!text.contains('\u{202e}') && !text.contains('\n'));
    assert_eq!(value["fields"]["binary"], "mimlys");
    assert_eq!(value["fields"]["thread"], "main");
    assert!(!line.contains("backtrace"), "{line}");
    assert_eq!(value["fields"]["location"], "src/runtime/loop_.rs:412");
    assert!(!line.contains("/home/") && !line.contains("work"), "{line}");
}

/// REQ-SEC-011: before the configuration loaded the hook cannot redact, and
/// says nothing it could not stand behind: it still bounds and strips.
#[test]
fn req_sec_011_the_hook_line_before_the_secrets_are_known_still_bounds_and_strips() {
    let message = format!("early\u{7}\u{202e}\nline {}", "y".repeat(1000));
    let line = line("mimlys-worker", None, &message, None, None);
    let value: serde_json::Value = serde_json::from_str(&line).unwrap();
    let text = value["fields"]["panic_message"].as_str().unwrap();
    assert!(text.starts_with("early line "), "{text}");
    assert!(text.chars().count() <= LIM_I5_MESSAGE_CHARS);
    assert_eq!(value["fields"]["thread"], "unnamed");
    assert!(value["fields"]["location"].is_null(), "{line}");
}

/// REQ-SEC-011: the location is crate-relative: from the last `src`
/// component on, whatever the separator, and never an absolute path.
#[test]
fn req_sec_011_the_location_is_crate_relative() {
    for (file, expected) in [
        ("crates/mimlys/src/main.rs", "src/main.rs"),
        (
            "/home/u/work/mimlys/crates/mimlys-exec/src/worker_main.rs",
            "src/worker_main.rs",
        ),
        (
            "/home/u/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/tokio-1.0.0/src/runtime/task/harness.rs",
            "src/runtime/task/harness.rs",
        ),
        (
            r"D:\a\mimlys\mimlys\crates\mimlys\src\main.rs",
            "src/main.rs",
        ),
        (
            r"C:\Users\me\.cargo\registry\src\x\a-1.0\src\lib.rs",
            "src/lib.rs",
        ),
        ("/rustc/abc123/library/core/lib.rs", "lib.rs"),
        ("build.rs", "build.rs"),
        ("/home/u/src", "src"),
        ("", ""),
    ] {
        assert_eq!(crate_relative(file), expected, "{file}");
    }
}

/// §20.1: the second line says that mimlys ended after a defect and what to do, in the words of
/// the case: an embedded run, a daemon, the worker.
#[test]
fn the_second_line_says_what_to_do_in_the_words_of_the_case() {
    let embedded: serde_json::Value = serde_json::from_str(&ending_line("mimlys", false)).unwrap();
    let text = embedded["fields"]["what_to_do"].as_str().unwrap();
    assert!(text.contains("next mimlys command") && text.contains("mimlys task list"));
    assert!(!text.contains("daemon start"), "{text}");
    let daemon: serde_json::Value = serde_json::from_str(&ending_line("mimlys", true)).unwrap();
    let text = daemon["fields"]["what_to_do"].as_str().unwrap();
    assert!(text.contains("mimlys daemon start") && text.contains("next mimlys command"));
    let worker: serde_json::Value =
        serde_json::from_str(&ending_line("mimlys-worker", false)).unwrap();
    assert!(
        worker["fields"]["what_to_do"]
            .as_str()
            .unwrap()
            .contains("starts another")
    );
    for line in [
        ending_line("mimlys", false),
        ending_line("mimlys", true),
        ending_line("mimlys-worker", false),
    ] {
        assert_eq!(line.lines().count(), 1, "one line: {line}");
    }
}

const CHILD: &str = "MIMLYS_PANIC_HOOK_TEST_CHILD";

/// Runs this test binary again on the test `name`, as a child that sees `CHILD` set to `mode`.
/// **A child that is not over within 30 s is killed and the test fails:** a hook that does not end
/// the process is a defect, not a hang of the suite.
fn child(name: &str, mode: &str) -> (Option<i32>, String, std::time::Duration) {
    use std::io::Read;
    let began = std::time::Instant::now();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            &format!("panic_hook::tests::{name}"),
            "--nocapture",
        ])
        .env(CHILD, mode)
        .stderr(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if began.elapsed() > std::time::Duration::from_secs(30) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the child test {name} did not end within 30 s");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    (status.code(), reader.join().unwrap(), began.elapsed())
}

/// §20.1: ending from inside the hook cannot hang on a lock another thread holds. Standard error's
/// lock is held (by a thread that never lets it go) when a thread panics: the process ends with
/// code 101 within the bound, and the lines that could not be written are the only loss.
#[test]
fn the_hook_ends_the_process_although_another_thread_holds_standard_errors_lock() {
    match std::env::var(CHILD).as_deref() {
        Ok("stderr") => {
            install("mimlys");
            let held = std::sync::Arc::new(std::sync::Barrier::new(2));
            let holder = std::sync::Arc::clone(&held);
            std::thread::spawn(move || {
                let _lock = std::io::stderr().lock();
                holder.wait();
                std::thread::sleep(Duration::from_secs(3600));
            });
            held.wait();
            panic!("a panic while another thread holds standard error");
        }
        Ok(_) => unreachable!(),
        Err(_) => {}
    }
    let (code, _, took) = child(
        "the_hook_ends_the_process_although_another_thread_holds_standard_errors_lock",
        "stderr",
    );
    assert_eq!(code, Some(101), "ended by the code, not by the watchdog");
    assert!(took < END_WATCHDOG, "{took:?}");
}

/// Standard output's lock is held too, and a panic ends the process all the same.
#[test]
fn the_hook_ends_the_process_although_another_thread_holds_standard_outputs_lock() {
    match std::env::var(CHILD).as_deref() {
        Ok("stdout") => {
            install("mimlys");
            let held = std::sync::Arc::new(std::sync::Barrier::new(2));
            let holder = std::sync::Arc::clone(&held);
            std::thread::spawn(move || {
                let _lock = std::io::stdout().lock();
                holder.wait();
                std::thread::sleep(Duration::from_secs(3600));
            });
            held.wait();
            panic!("a panic while another thread holds standard output");
        }
        Ok(_) => unreachable!(),
        Err(_) => {}
    }
    let (code, stderr, took) = child(
        "the_hook_ends_the_process_although_another_thread_holds_standard_outputs_lock",
        "stdout",
    );
    assert_eq!(code, Some(101));
    assert!(took < END_WATCHDOG, "{took:?}");
    assert_eq!(
        stderr.lines().filter(|l| l.starts_with('{')).count(),
        2,
        "{stderr}"
    );
}

/// A daemon's step (its socket, its log) is run before the lines go to standard error, and it is
/// given both lines; a step that never returns holds up nothing but itself.
#[test]
fn a_daemons_step_is_given_both_lines_and_a_step_that_never_returns_holds_up_nothing() {
    match std::env::var(CHILD).as_deref() {
        Ok("daemon") => {
            install("mimlys");
            set_at_end(|lines| {
                eprintln!("AT_END {}", lines.len());
                std::thread::sleep(Duration::from_secs(3600));
            });
            panic!("a panic in a daemon");
        }
        Ok(_) => unreachable!(),
        Err(_) => {}
    }
    let (code, stderr, took) = child(
        "a_daemons_step_is_given_both_lines_and_a_step_that_never_returns_holds_up_nothing",
        "daemon",
    );
    assert_eq!(code, Some(101));
    assert!(took < END_WATCHDOG, "{took:?}");
    assert!(stderr.contains("AT_END 2"), "{stderr}");
    assert!(
        stderr.contains("mimlys daemon start"),
        "the daemon's words: {stderr}"
    );
}

/// A panic in the destructor of a contained panic's payload is contained too (§20.1; handoff
/// 020b-3, item 2). The hook runs **before** the unwinding of the destructor's own panic begins, so
/// it asks whether the thread is inside a containment at that moment: it must be, or the hook ends
/// the process. The unit test of `guard` has no ending hook, so it could not tell (that test is
/// still there for the text); this one has the binaries' hook, in a child, and the process must go
/// on: `contain` returns `Err`, and the child says so and ends by itself with code 0.
#[test]
fn a_panic_in_the_payloads_drop_is_contained_with_the_binaries_hook_installed() {
    match std::env::var(CHILD).as_deref() {
        Ok("payload") => {
            struct Bad;
            impl Drop for Bad {
                fn drop(&mut self) {
                    panic!("a destructor of the payload");
                }
            }
            install("mimlys");
            let caught = mimlys_core::guard::contain(|| -> u8 { std::panic::panic_any(Bad) });
            match caught {
                Err(panicked) => {
                    eprintln!("WENT_ON {}", panicked.message);
                    std::process::exit(0);
                }
                Ok(_) => {
                    eprintln!("NOT_CAUGHT");
                    std::process::exit(2);
                }
            }
        }
        Ok(_) => unreachable!(),
        Err(_) => {}
    }
    let (code, stderr, _) = child(
        "a_panic_in_the_payloads_drop_is_contained_with_the_binaries_hook_installed",
        "payload",
    );
    assert!(
        !stderr.contains("mimlys ended after a defect"),
        "the hook ended the process for a panic that is contained: {stderr}"
    );
    assert_eq!(code, Some(0), "{stderr}");
    assert!(
        stderr.contains("WENT_ON a panic with a payload that is not text"),
        "{stderr}"
    );
}

/// A writer that records each call to `write` (handoff 020b-4).
#[derive(Default)]
pub(crate) struct Recorder(pub(crate) Vec<Vec<u8>>);

impl std::io::Write for Recorder {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.push(buf.to_vec());
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The ending's two lines go to a file that another writer appends to **in one call to `write`**,
/// each with its newline: a write of a file opened for appending is whole, a pair of writes is
/// not. (`mutation: one writeln! for each line` fails this.)
#[test]
fn the_two_lines_are_written_in_one_call_with_their_newlines() {
    let mut out = Recorder::default();
    let lines = vec![r#"{"first":1}"#.to_owned(), r#"{"second":2}"#.to_owned()];
    write_lines_whole(&mut out, &lines).unwrap();
    assert_eq!(out.0.len(), 1, "one call to write, not {:?}", out.0.len());
    assert_eq!(
        String::from_utf8(out.0[0].clone()).unwrap(),
        "{\"first\":1}\n{\"second\":2}\n"
    );
}
