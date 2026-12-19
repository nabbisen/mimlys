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
            common::error_line(&stderr).starts_with("error (invalid_request): "),
            "no backend is the person's to give: {stderr}"
        );
        assert!(stderr.contains("no backend to decide with"), "{stderr}");
        // REQ-CLI-010: it names the path it looked at.
        let looked_at = world.default_config_path().display().to_string();
        assert!(stderr.contains(&looked_at), "{looked_at}: {stderr}");
        // REQ-CLI-010 (external design §19.6): the first run names both commands.
        assert!(
            stderr.contains("`mimlys init`") && stderr.contains("`mimlys demo`"),
            "{stderr}"
        );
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
        assert!(
            common::error_line(&stderr).starts_with("error (unavailable): "),
            "{stderr}"
        );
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

/// REQ-CLI-010 (handoff 018a, "Today", 3; handoff 018a-4, item 4): `model probe` with its engine
/// down measured nothing, which is `unavailable` (exit 1), not a defect; the report in `--json` is
/// what it was, and the error object is beside it: `error: {kind, message, detail}`.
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
    // Additive: the report is as it was, and the error object is beside it.
    assert_eq!(report["not_measured"][0]["backend"], "default", "{report}");
    assert_eq!(report["error"]["kind"], "unavailable", "{report}");
    assert_eq!(
        report["error"]["message"], "not measured: default",
        "{report}"
    );
    assert_eq!(
        report["error"]["detail"],
        serde_json::json!({ "component": "model_backend" }),
        "{report}"
    );
}

/// External design §18, CLR-13 (handoff 018a-4, item 3): the text of an `internal` error ends,
/// once, with what to do, added by the renderer; `--json`'s `message` is unchanged (its `kind`
/// says it already); an error of another kind has no such tail. The record of probe results is a
/// directory where a file should be.
/// (`mutation: the tail written twice, or not at all`)
#[test]
fn req_cli_010_an_internal_error_ends_once_with_what_to_do_in_text_only() {
    let world = World::new();
    let config = world.config(&format!(
        "[backends.default]\nkind = \"openai_compatible\"\nurl = {:?}\nmodel = \"m\"\n",
        closed_url()
    ));
    std::fs::create_dir_all(world.data().join("probe-results.json")).unwrap();
    let (code, _, stderr) = world.run(Some(&config), &["model", "probe"]);
    assert_eq!(code, 1, "{stderr}");
    let line = common::error_line(&stderr);
    assert!(line.starts_with("error (internal): "), "{stderr}");
    let tail = "if nothing on this machine explains it (a full disk, a directory removed while mimlys ran), report it at https://github.com/nabbisen/mimlys/issues with the output of mimlys --version and mimlys status --json";
    assert!(line.ends_with(tail), "{stderr}");
    assert_eq!(stderr.matches("report it at").count(), 1, "{stderr}");
    // `--json`: the message is the failure's own words, with no tail.
    let (code, value) = world.json(Some(&config), &["model", "probe"]);
    assert_kind(code, &value, "internal", "a record that cannot be read");
    let message = value["error"]["message"].as_str().unwrap();
    assert!(
        !message.contains("report it at") && !message.contains("issues"),
        "{message}"
    );
    // The text without its tail is the message: nothing else was added.
    let shown = line.strip_prefix("error (internal): ").unwrap();
    assert!(
        shown.starts_with(message.trim_end_matches('.')),
        "{shown}\n{message}"
    );
    // An error of another kind carries no tail.
    let (code, _, stderr) = world.run(Some(&config), &["interpreters", "install", "nolang"]);
    assert_eq!(code, 1, "{stderr}");
    assert!(
        common::error_line(&stderr).starts_with("error (invalid_request): ")
            && !stderr.contains("report it at"),
        "{stderr}"
    );
}

/// REQ-CLI-010 (handoff 019c-8, item 7): a test reads an error from its own line. The product logs at
/// `info` on standard error, and on Windows a command that meets another's write of the worker's
/// permissions says so on a line of its own before the error: the first line is not always the error.
/// (`mutation: the error read from the first line of the stream`)
#[test]
fn req_cli_010_the_error_is_read_from_its_own_line_past_a_log_line_that_comes_first() {
    let log = r#"{"timestamp":"2026-12-18T22:58:28.802964Z","level":"INFO","fields":{"message":"waiting for another runtime's write of the permissions of the worker"}}"#;
    let error = "error (invalid_request): no interpreter named nolang; configured: javascript; name one of them";
    let said = format!("{log}\n{error}\n\nnote: a second line\n");
    assert_eq!(common::error_line(&said), error);
    assert_eq!(common::error_line(&format!("{error}\n")), error);
    // No line is an error: the stream is not one that an error ended.
    assert!(std::panic::catch_unwind(|| common::error_line(log)).is_err());
    // A second line is an error too: not a single error, and the test says so.
    let two = format!("{said}error (internal): another\n");
    assert!(std::panic::catch_unwind(|| common::error_line(&two)).is_err());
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
            common::error_line(&stderr).starts_with("error (invalid_request): "),
            "{what}: {stderr}"
        );
    }
    // A script that cannot be read is the setting `script` that the person must fix: a unit test
    // of `Backend::make` holds it (`req_cli_010_a_backend_without_a_usable_script_is_invalid_request`),
    // because a daemon cannot start on such a configuration and a served run could not serve it.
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
    assert!(
        common::error_line(&stderr).starts_with("error (internal): "),
        "{stderr}"
    );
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
        common::error_line(&stderr).starts_with("error (invalid_request): --detach needs a daemon"),
        "{stderr}"
    );
    assert!(stderr.contains("mimlys daemon start"), "{stderr}");
}

/// What a refusal of a place on purpose looks like in `--json`: `denied`, `detail.reason`
/// `untrusted_place`, and the place in `detail.path`; no component.
fn assert_untrusted_place(code: i32, value: &Value, path: &std::path::Path, context: &str) {
    assert_kind(code, value, "denied", context);
    let detail = &value["error"]["detail"];
    assert_eq!(detail["reason"], "untrusted_place", "{context}: {value}");
    let shown = detail["path"]
        .as_str()
        .unwrap_or_else(|| panic!("{context}: {value}"));
    let (shown, wanted) = (shown.trim_end_matches(['\\', '/']), path.to_string_lossy());
    assert!(
        shown.eq_ignore_ascii_case(wanted.trim_end_matches(['\\', '/'])),
        "{context}: the place is {wanted}: {value}"
    );
    assert!(detail.get("component").is_none(), "{context}: {value}");
}

/// External design §18 (handoff 018a-4), **Windows**: a data directory that another account owns
/// is a place mimlys refuses on purpose: `denied`, `untrusted_place`, naming it, recognized by the
/// type of the refusal and never by its words. The system's own folder is owned by the installer
/// account, not by the user, and nothing is written to it.
#[cfg(windows)]
#[test]
fn req_cli_010_a_data_directory_of_another_owner_is_denied_untrusted_place_on_windows() {
    let world = World::new();
    let system = std::path::PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot"));
    let script = world.dir.path().join("script.json");
    std::fs::write(&script, "[]").unwrap();
    let config = world.dir.path().join("config.toml");
    std::fs::write(
        &config,
        format!(
            "config_version = 2\n[runtime]\ndata_dir = {:?}\n[backends.default]\nkind = \"fake\"\nscript = {:?}\n",
            system.to_string_lossy(),
            script.to_string_lossy()
        ),
    )
    .unwrap();
    let scope = world.scope();
    let args = ["task", "new", "x", "--hold", "--scope", &scope];
    let (code, value) = world.json(Some(&config), &args);
    assert_untrusted_place(code, &value, &system, "a directory of another owner");
    let (code, _, stderr) = world.run(Some(&config), &args);
    assert_eq!(code, 1, "{stderr}");
    assert!(
        common::error_line(&stderr).starts_with("error (denied): ")
            && stderr.contains("is owned by"),
        "{stderr}"
    );
    assert!(!stderr.contains("report it at"), "{stderr}");
}

/// External design §18 (handoff 018a-4), **Windows**: a link where mimlys's own directory must be
/// (a junction in place of `workspaces`) is a place mimlys refuses on purpose, naming the link.
#[cfg(windows)]
#[test]
fn req_cli_010_a_link_where_a_directory_of_mimlys_must_be_is_denied_untrusted_place() {
    let world = World::new();
    let config = world.with_script();
    let elsewhere = world.dir.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let workspaces = world.data().join("workspaces");
    std::fs::create_dir_all(world.data()).unwrap();
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&workspaces)
        .arg(&elsewhere)
        .output()
        .expect("cmd runs");
    assert!(made.status.success(), "{made:?}");
    let scope = world.scope();
    let (code, value) = world.json(
        Some(&config),
        &["task", "new", "x", "--hold", "--scope", &scope],
    );
    assert_untrusted_place(code, &value, &workspaces, "a junction for workspaces");
    assert!(
        value["error"]["message"]
            .as_str()
            .unwrap()
            .contains("is a link"),
        "{value}"
    );
}

/// External design §18 (handoff 018a-4), **Linux and macOS**: the daemon's own check of its
/// registry directory (a link where the directory must be) is a place mimlys refuses on purpose:
/// `denied`, `untrusted_place`, naming it; the daemon does not start, and makes no socket.
#[cfg(unix)]
#[test]
fn req_cli_010_a_registry_directory_that_is_a_link_is_denied_untrusted_place_for_the_daemon() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::new();
    let config = world.with_script();
    let base = tempfile::Builder::new()
        .prefix("mly-")
        .tempdir_in(std::env::temp_dir())
        .unwrap();
    let real = base.path().join("real");
    std::fs::create_dir(&real).unwrap();
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o700)).unwrap();
    let link = base.path().join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let run = |args: &[&str]| {
        let mut cmd = world.command(Some(&config), args);
        cmd.env("MIMLYS_RUN_DIR", &link);
        let out = common::run_bounded(&mut cmd, world.dir.path());
        (out.code(), out.stdout, out.stderr)
    };
    let (code, stdout, stderr) = run(&["--json", "daemon", "start", "--foreground"]);
    let value: Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|e| panic!("not JSON ({e}): {stdout}\n{stderr}"));
    assert_untrusted_place(code, &value, &link, "the daemon's registry directory");
    let (code, _, stderr) = run(&["daemon", "start", "--foreground"]);
    assert_eq!(code, 1, "{stderr}");
    assert!(
        common::error_line(&stderr).starts_with("error (denied): ")
            && !stderr.contains("report it at"),
        "{stderr}"
    );
    assert!(
        std::fs::read_dir(&real).unwrap().next().is_none(),
        "no socket was made"
    );
}

/// External design §18 (handoff 018a-5), **Linux and macOS**, a real cause and no seam: `mimlys
/// daemon start` (the detached one, whose process fails at its own check of a registry directory
/// that is a link) says the kind **its own process gave**: `denied`, `untrusted_place`, naming the
/// directory, and not `unavailable`/`daemon`, which is what a process that said none would be.
/// (`mutation: a daemon start's kind replaced by unavailable`)
#[cfg(unix)]
#[test]
fn req_cli_010_a_daemon_that_did_not_start_for_a_place_it_refuses_is_denied_untrusted_place() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::new();
    let config = world.with_script();
    let base = tempfile::Builder::new()
        .prefix("mly-")
        .tempdir_in(std::env::temp_dir())
        .unwrap();
    let real = base.path().join("real");
    std::fs::create_dir(&real).unwrap();
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o700)).unwrap();
    let link = base.path().join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let run = |args: &[&str]| {
        let mut cmd = world.command(Some(&config), args);
        cmd.env("MIMLYS_RUN_DIR", &link);
        let out = common::run_bounded(&mut cmd, world.dir.path());
        (out.code(), out.stdout, out.stderr)
    };
    let (code, stdout, stderr) = run(&["--json", "daemon", "start"]);
    let value: Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|e| panic!("not JSON ({e}): {stdout}\n{stderr}"));
    assert_untrusted_place(code, &value, &link, "the daemon's registry directory");
    assert!(
        value["error"]["message"]
            .as_str()
            .unwrap()
            .starts_with("the daemon did not start: "),
        "{value}"
    );
    let (code, _, stderr) = run(&["daemon", "start"]);
    assert_eq!(code, 1, "{stderr}");
    assert!(
        common::error_line(&stderr).starts_with("error (denied): the daemon did not start: ")
            && !stderr.contains("report it at"),
        "{stderr}"
    );
    assert!(
        std::fs::read_dir(&real).unwrap().next().is_none(),
        "no socket was made"
    );
}

/// External design §18 (handoff 018a-4), **Linux and macOS**: a client that finds the registry's
/// directory not the user's own (a mode other than 0700) where a daemon's socket is refuses it as
/// a place, before it sends a word: `denied`, `untrusted_place`.
#[cfg(unix)]
#[test]
fn req_cli_010_a_registry_directory_of_another_mode_is_denied_untrusted_place_for_a_client() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::new();
    let config = world.with_script();
    std::fs::create_dir_all(world.data()).unwrap();
    let base = tempfile::Builder::new()
        .prefix("mly-")
        .tempdir_in(std::env::temp_dir())
        .unwrap();
    let run = base.path().join("run");
    std::fs::create_dir(&run).unwrap();
    // Where the daemon's socket would be: a file is enough, the directory is looked at first.
    let socket = mimlys::daemon::plat::socket_path(&run, &world.data())
        .unwrap()
        .expect("a data directory that exists");
    std::fs::write(&socket, "").unwrap();
    std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut cmd = world.command(Some(&config), &["--json", "daemon", "status"]);
    cmd.env("MIMLYS_RUN_DIR", &run);
    let out = common::run_bounded(&mut cmd, world.dir.path());
    let value: Value = serde_json::from_str(out.stdout.trim())
        .unwrap_or_else(|e| panic!("not JSON ({e}): {}\n{}", out.stdout, out.stderr));
    assert_untrusted_place(
        out.code(),
        &value,
        &run,
        "the client's check of the directory",
    );
}
