//! The kind of an error is true (REQ-CLI-010, CLR-13; external design §18; RFC 018, handoff 018a
//! item 1): what the person must give or fix is `invalid_request`, an engine that does not answer
//! is `unavailable` with its `component`, and `internal` is left for a real fault of mimlys or of
//! its own files. The exit code is 1 in each case, as it was.

use serde_json::Value;

mod common;
use common::world::{World, closed_url};

fn assert_kind(code: i32, value: &Value, kind: &str, context: &str) {
    assert_eq!(code, 1, "{context}: {value}");
    assert_eq!(value["error"]["kind"], kind, "{context}: {value}");
}

/// REQ-CLI-010 (handoff 018a, "Today", 1): a fake backend without its script, which a run with no
/// configuration at all meets, is a setting the person must give: `invalid_request`, never
/// `internal`, in text and in `--json`, and with a configuration file that says the same.
#[test]
fn req_cli_010_a_run_with_no_backend_to_decide_with_is_invalid_request() {
    let world = World::new();
    let scope = world.scope();
    // No configuration file at all: the built-in defaults, whose backend is a fake without a script.
    // Not on Windows: a command that writes makes the data directory first, and with no
    // configuration that is the system's own Local AppData folder, which a runner of CI owns as
    // Administrators and mimlys refuses to use. The file case below is the same check there.
    if !cfg!(windows) {
        let (code, _, stderr) = world.run(None, &["run", "x", "--scope", &scope]);
        assert_eq!(code, 1, "{stderr}");
        assert!(
            stderr.starts_with("error (invalid_request): "),
            "no backend is the person's to give: {stderr}"
        );
        assert!(stderr.contains("no backend to decide with"), "{stderr}");
        // REQ-CLI-010: it names the path it looked at.
        let looked_at = world.default_config_path().display().to_string();
        assert!(stderr.contains(&looked_at), "{looked_at}: {stderr}");
        let (code, value) = world.json(None, &["run", "x", "--scope", &scope]);
        assert_kind(code, &value, "invalid_request", "no configuration");
        assert!(value["error"]["detail"].get("component").is_none());
    }
    // A file whose `default` is a fake without a script is the same setting.
    let config = world.config("[backends.default]\nkind = \"fake\"\n");
    let (code, value) = world.json(Some(&config), &["run", "x", "--scope", &scope]);
    assert_kind(
        code,
        &value,
        "invalid_request",
        "a fake backend without a script",
    );
    // REQ-CLI-010: the message names the file the backend is in.
    let (_, _, stderr) = world.run(Some(&config), &["run", "x", "--scope", &scope]);
    assert!(
        stderr.contains(&config.display().to_string()),
        "the file is named: {stderr}"
    );
}

/// REQ-CLI-010 (handoff 018a, "Today", 2): an engine that does not answer at a task's creation is
/// `unavailable`, naming the component `model_backend`, and nothing is created.
#[test]
fn req_cli_010_an_engine_that_does_not_answer_at_creation_is_unavailable() {
    let world = World::new();
    let scope = world.scope();
    let url = closed_url();
    let config = world.config(&format!(
        "[backends.default]\nkind = \"openai_compatible\"\nurl = {url:?}\nmodel = \"m\"\n"
    ));
    for args in [
        vec!["run", "x", "--scope", &scope],
        vec!["task", "new", "x", "--scope", &scope],
    ] {
        let (code, _, stderr) = world.run(Some(&config), &args);
        assert_eq!(code, 1, "{args:?}: {stderr}");
        assert!(stderr.starts_with("error (unavailable): "), "{stderr}");
        // CLR-13: the message names the address it tried, says why in words, and gives the step.
        assert!(
            stderr.contains(&format!("does not answer at {url} (")),
            "{stderr}"
        );
        assert!(!stderr.contains("(transport)"), "{stderr}");
        assert!(stderr.contains("Start its engine, or fix"), "{stderr}");
        let (code, value) = world.json(Some(&config), &args);
        assert_kind(code, &value, "unavailable", &format!("{args:?}"));
        assert_eq!(value["error"]["detail"]["component"], "model_backend");
    }
}

/// REQ-CLI-010 (handoff 018a, "Today", 3): `model probe` with its engine down measured nothing,
/// which is `unavailable` (exit 1), not a defect; the report in `--json` is what it was.
#[test]
fn req_cli_010_a_probe_that_could_not_reach_its_engine_is_unavailable() {
    let world = World::new();
    let config = world.config(&format!(
        "[backends.default]\nkind = \"openai_compatible\"\nurl = {:?}\nmodel = \"m\"\n",
        closed_url()
    ));
    let (code, _, stderr) = world.run(Some(&config), &["model", "probe"]);
    assert_eq!(code, 1, "{stderr}");
    assert!(
        stderr.contains("error (unavailable): not measured: default"),
        "{stderr}"
    );
    let (code, report) = world.json(Some(&config), &["model", "probe"]);
    assert_eq!(code, 1, "{report}");
    assert_eq!(
        report["not_measured"][0]["class"], "unreachable",
        "{report}"
    );
    assert!(
        report.get("error").is_none(),
        "the report is unchanged: {report}"
    );
}

/// REQ-CLI-010: what the person gave and mimlys refused (an argument, a path, a setting) is
/// `invalid_request` in `--json`'s `error.kind`, one by one.
#[test]
fn req_cli_010_what_the_person_must_fix_is_invalid_request() {
    let world = World::new();
    let config = world.with_script();
    let scope = world.scope();
    let missing = world.dir.path().join("no-such-directory");
    let missing = missing.to_string_lossy().into_owned();
    let cases: Vec<(&str, Vec<&str>)> = vec![
        (
            "a scope that is not a directory",
            vec!["run", "x", "--scope", &missing],
        ),
        (
            "--from-snapshot without --from-task",
            vec!["run", "x", "--scope", &scope, "--from-snapshot", "abcd"],
        ),
        (
            "a grant that is not one",
            vec!["run", "x", "--scope", &scope, "--grant", "nonsense"],
        ),
        (
            "a deadline that is not a duration",
            vec!["run", "x", "--scope", &scope, "--deadline", "soon"],
        ),
        (
            "a completion check that is not JSON",
            vec!["run", "x", "--scope", &scope, "--completion-check", "{"],
        ),
        (
            "a language mimlys has no interpreter for",
            vec!["interpreters", "install", "nolang"],
        ),
        (
            "a state task prune does not take",
            vec!["task", "prune", "--state", "running"],
        ),
    ];
    for (what, args) in cases {
        let (code, value) = world.json(Some(&config), &args);
        assert_kind(code, &value, "invalid_request", what);
        let (code, _, stderr) = world.run(Some(&config), &args);
        assert_eq!(code, 1, "{what}: {stderr}");
        assert!(
            stderr.starts_with("error (invalid_request): "),
            "{what}: {stderr}"
        );
    }
    // A script that cannot be read is the setting `script` that the person must fix.
    let unreadable = world.config(&format!(
        "[backends.default]\nkind = \"fake\"\nscript = {:?}\n",
        world.dir.path().join("no-script.json").to_string_lossy()
    ));
    let (code, value) = world.json(Some(&unreadable), &["run", "x", "--scope", &scope]);
    assert_kind(code, &value, "invalid_request", "an unreadable script");
}

/// REQ-CLI-010: a real fault stays `internal`. The record of probe results is a directory where a
/// file should be: reading it fails in the file system, which is nothing the request said wrong.
#[test]
fn req_cli_010_a_file_that_cannot_be_read_is_still_internal() {
    let world = World::new();
    let config = world.config(&format!(
        "[backends.default]\nkind = \"openai_compatible\"\nurl = {:?}\nmodel = \"m\"\n",
        closed_url()
    ));
    std::fs::create_dir_all(world.data().join("probe-results.json")).unwrap();
    let (code, value) = world.json(Some(&config), &["model", "probe"]);
    assert_kind(code, &value, "internal", "a record that cannot be read");
    assert!(value["error"]["detail"].get("component").is_none());
    let (code, _, stderr) = world.run(Some(&config), &["model", "probe"]);
    assert_eq!(code, 1, "{stderr}");
    assert!(stderr.starts_with("error (internal): "), "{stderr}");
}

/// REQ-CLI-010: `--detach` with no daemon is refused before anything is created, as a request the
/// person must fix (start a daemon, or leave the command to follow the task).
#[test]
fn req_cli_010_detach_without_a_daemon_is_invalid_request() {
    let world = World::new();
    let config = world.with_script();
    let scope = world.scope();
    let (code, value) = world.json(Some(&config), &["run", "x", "--scope", &scope, "--detach"]);
    assert_kind(code, &value, "invalid_request", "--detach without a daemon");
    let (code, _, stderr) = world.run(Some(&config), &["run", "x", "--scope", &scope, "--detach"]);
    assert_eq!(code, 1, "{stderr}");
    assert!(
        stderr.starts_with("error (invalid_request): --detach needs a daemon"),
        "{stderr}"
    );
    assert!(stderr.contains("mimlys daemon start"), "{stderr}");
}
