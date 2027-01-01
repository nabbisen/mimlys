//! The links of a project that point outside it are said (RFC 022 decision 19; REQ-WS-005,
//! CLR-11), through the binary against the mock server: to you, in one line when the task is made
//! and in `task show`; to the model, in the context of its first step, once, after a restart too.
//! Never a link's target, and no `--json` field in this release.

use mimlys_model::mock::{MockConfig, MockServer, Reply};
use serde_json::{Value, json};
use std::path::PathBuf;

mod common;
use common::run_bounded;

struct Env {
    registry: common::Registry,
    data: tempfile::TempDir,
    config: PathBuf,
}

impl Env {
    fn new(server: &MockServer) -> Self {
        let data = tempfile::tempdir().unwrap();
        let config = data.path().join("config.toml");
        std::fs::write(
            &config,
            format!(
                "config_version = 2\n[runtime]\ndata_dir = {:?}\n[backends.default]\nkind = \"openai_compatible\"\nurl = {:?}\nmodel = \"test-model\"\ndecision_transport = \"envelope\"\n",
                data.path().join("data").to_string_lossy(),
                server.url(),
            ),
        )
        .unwrap();
        Self {
            registry: common::Registry::new(),
            data,
            config,
        }
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let mut cmd = common::mimlys_in(&self.registry);
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_CONFIG", "")
            .env("MIMLYS_WORKER_BIN", env!("CARGO_BIN_EXE_mimlys-worker"));
        let out = run_bounded(&mut cmd, self.data.path());
        (out.code(), out.stdout, out.stderr)
    }
}

/// The text of every message of a recorded request.
fn text_of(body: &Value) -> String {
    body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["content"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

const MARK: &str = "<<feedback kind=\"links_omitted\">>";

fn replies() -> Vec<Reply> {
    vec![Reply::Decision(
        json!({"decision": "act", "tool": "read_file", "arguments": {"path": "a.txt"}}),
    )]
}

/// The link and where it points: a place outside the project that no line and no segment may say.
#[cfg(unix)]
const TARGET: &str = "/nowhere-outside-the-project/its-target-name";

/// You are told in one line when the task is made, and again in `task show`; the model is told in
/// its first context, once, after the runtime started again too; neither says the target.
#[cfg(unix)]
#[test]
fn req_ws_005_the_links_left_out_are_said_to_you_and_to_the_model_once() {
    let server = MockServer::start(MockConfig::default(), replies());
    let env = Env::new(&server);
    let scope = tempfile::tempdir().unwrap();
    std::fs::write(scope.path().join("a.txt"), "hello\n").unwrap();
    std::fs::create_dir_all(scope.path().join("config")).unwrap();
    std::os::unix::fs::symlink(TARGET, scope.path().join("config/shared")).unwrap();
    std::os::unix::fs::symlink(TARGET, scope.path().join("data-cache")).unwrap();
    std::os::unix::fs::symlink("a.txt", scope.path().join("stays")).unwrap();
    let line = "2 links were left out of the workspace, because they point outside the project: config/shared, data-cache";

    // When the task is made: the line, once.
    let (code, stdout, stderr) = env.run(&[
        "task",
        "new",
        "read a.txt",
        "--scope",
        scope.path().to_str().unwrap(),
        "--hold",
    ]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert_eq!(stdout.matches(line).count(), 1, "{stdout}");
    assert!(
        !stdout.contains(TARGET) && !stderr.contains(TARGET),
        "{stdout}{stderr}"
    );
    let id = stdout
        .lines()
        .find_map(|l| l.strip_prefix("task "))
        .and_then(|l| l.split_whitespace().next())
        .expect("the task's id")
        .to_owned();

    // In `task show`: the line; in `--json`: nothing new.
    let (code, shown, _) = env.run(&["task", "show", &id]);
    assert_eq!(code, 0, "{shown}");
    assert_eq!(shown.matches(line).count(), 1, "{shown}");
    let (code, json, _) = env.run(&["--json", "task", "show", &id]);
    assert_eq!(code, 0, "{json}");
    assert!(
        !json.contains("left out") && !json.contains("config/shared") && !json.contains(TARGET),
        "no --json field in this release: {json}"
    );

    // A second process runs the task: the first context holds the segment once, the second does
    // not, and neither holds the target.
    server.push(Reply::Decision(
        json!({"decision": "complete", "summary": "done"}),
    ));
    let (code, stdout, stderr) = env.run(&["task", "resume", &id]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let requests = server.decision_requests();
    assert!(requests.len() >= 2, "{} requests", requests.len());
    let first = text_of(&requests[0].body);
    assert_eq!(first.matches(MARK).count(), 1, "{first}");
    let body: Value = serde_json::from_str(
        first
            .split(MARK)
            .nth(1)
            .unwrap()
            .split("<</feedback>>")
            .next()
            .unwrap()
            .trim(),
    )
    .unwrap();
    assert_eq!(body["count"], 2, "{body}");
    assert_eq!(
        body["paths"],
        json!(["config/shared", "data-cache"]),
        "{body}"
    );
    assert!(
        !first.contains(TARGET),
        "a link's target is never said: {first}"
    );
    let second = text_of(&requests[1].body);
    assert!(!second.contains(MARK), "said once: {second}");
}

/// A project with no link left out: no line, in either place, and no segment.
#[test]
fn req_ws_005_a_project_with_no_link_left_out_gives_no_line_and_no_segment() {
    let server = MockServer::start(MockConfig::default(), replies());
    let env = Env::new(&server);
    let scope = tempfile::tempdir().unwrap();
    std::fs::write(scope.path().join("a.txt"), "hello\n").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("a.txt", scope.path().join("stays")).unwrap();
    let (code, stdout, stderr) = env.run(&[
        "task",
        "new",
        "read a.txt",
        "--scope",
        scope.path().to_str().unwrap(),
        "--hold",
    ]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(!stdout.contains("left out"), "{stdout}");
    let id = stdout
        .lines()
        .find_map(|l| l.strip_prefix("task "))
        .and_then(|l| l.split_whitespace().next())
        .expect("the task's id")
        .to_owned();
    let (_, shown, _) = env.run(&["task", "show", &id]);
    assert!(!shown.contains("left out"), "{shown}");
    server.push(Reply::Decision(
        json!({"decision": "complete", "summary": "done"}),
    ));
    let (code, stdout, stderr) = env.run(&["task", "resume", &id]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    for request in server.decision_requests() {
        assert!(!text_of(&request.body).contains(MARK));
    }
}

/// A workspace that release 0.17.1 made records the number of links left out and no path: `task
/// show` says the number and stops after "the project", and the model's segment holds the count
/// with no path.
#[test]
fn req_ws_005_a_workspace_of_an_earlier_release_is_said_by_its_number_alone() {
    let server = MockServer::start(MockConfig::default(), replies());
    let env = Env::new(&server);
    let scope = tempfile::tempdir().unwrap();
    std::fs::write(scope.path().join("a.txt"), "hello\n").unwrap();
    let (code, stdout, stderr) = env.run(&[
        "task",
        "new",
        "read a.txt",
        "--scope",
        scope.path().to_str().unwrap(),
        "--hold",
    ]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let id = stdout
        .lines()
        .find_map(|l| l.strip_prefix("task "))
        .and_then(|l| l.split_whitespace().next())
        .expect("the task's id")
        .to_owned();
    // The record as 0.17.1 wrote it: the count, and no `links_omitted`.
    let file = env
        .data
        .path()
        .join("data")
        .join("workspaces")
        .join(&id)
        .join("workspace.json");
    let mut record: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    record.as_object_mut().unwrap().remove("links_omitted");
    record["symlinks_omitted"] = 3.into();
    std::fs::write(&file, record.to_string()).unwrap();
    let (code, shown, _) = env.run(&["task", "show", &id]);
    assert_eq!(code, 0, "{shown}");
    let line = "3 links were left out of the workspace, because they point outside the project";
    assert!(
        shown.lines().any(|l| l == line),
        "the number alone, no colon and no empty list: {shown}"
    );
    server.push(Reply::Decision(
        json!({"decision": "complete", "summary": "done"}),
    ));
    let (code, stdout, stderr) = env.run(&["task", "resume", &id]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let first = text_of(&server.decision_requests()[0].body);
    let body: Value = serde_json::from_str(
        first
            .split(MARK)
            .nth(1)
            .expect("the segment")
            .split("<</feedback>>")
            .next()
            .unwrap()
            .trim(),
    )
    .unwrap();
    assert_eq!(body["count"], 3, "{body}");
    assert_eq!(body["paths"], json!([]), "{body}");
}
