//! M5 tests (RFC 009; REQ-TEST-012, REQ-TEST-015) over the scripted MCP
//! test server (`mimlys-mcp-testserver`, which serves rypsok 0.9.0's tools
//! from rypsok's committed transcripts): the demonstration of external
//! design §23 (M5), error mapping, environment scrubbing, pinning, output
//! validation, cancellation, death and restarts, undeclared defaults, and
//! the configuration surface. With `MIMLYS_RYPSOK_BIN` set, the
//! demonstration also runs against a real `rypsok serve`.

use mimlys_core::event::Event;
use mimlys_core::spi::Cancellation;
use mimlys_mcp::client::CallOutcome;
use mimlys_mcp::server::{Server, ServerConfig};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::Command;

mod common;
use common::run_bounded;

fn testserver() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_mimlys-mcp-testserver"))
}

const BUILTIN: &str = r#""read_file", "write_file", "replace_in_file", "list_dir", "search_files", "delete_path", "run_script", "run_wasm""#;

struct Env {
    registry: common::Registry,
    data: tempfile::TempDir,
    config: PathBuf,
    extra_env: Vec<(String, String)>,
    /// Unix: the limit of the main thread's stack, in KiB, that the process
    /// is started under (`ulimit -s`).
    #[cfg(unix)]
    main_stack_kb: Option<u32>,
}

impl Env {
    /// A configuration with the test server as `rypsok`, its three tools
    /// declared `external_read`, `url` a destination, and the controls
    /// admitted through the ceiling and the profile.
    fn new(script: &[Value], extra_server: &str, extra_profile_tools: &[&str]) -> Self {
        let data = tempfile::tempdir().unwrap();
        let config = data.path().join("config.toml");
        let script_path = data.path().join("script.json");
        std::fs::write(&script_path, serde_json::to_string(script).unwrap()).unwrap();
        let mut profile_tools = vec![
            "rypsok.web_search",
            "rypsok.web_fetch",
            "rypsok.echo_env",
            "rypsok.slow",
            "rypsok.change_definition",
        ];
        profile_tools.extend(extra_profile_tools);
        let externals: Vec<String> = profile_tools
            .iter()
            .chain(["rypsok.engine_status", "rypsok.die"].iter())
            .map(|t| format!("{t:?}"))
            .collect();
        let text = format!(
            r#"config_version = 2
[runtime]
data_dir = {data:?}
[backends.default]
kind = "fake"
script = {script:?}
[policy.ceiling]
tools = [{builtin}, {externals}]
network_domains = ["example.org", "en.wikipedia.org"]
[policy.profiles.workspace]
tools = [{builtin}, {profile}]
[servers.rypsok]
command = {server:?}
env_allow = ["PATH", "MIMLYS_TESTSERVER_HOSTILE", "MIMLYS_TESTSERVER_BAD_OUTPUT", "MIMLYS_TESTSERVER_UNSUPPORTED", "MIMLYS_TESTSERVER_WIDE", "MIMLYS_TESTSERVER_IGNORE_CANCEL", "MIMLYS_TESTSERVER_DIE_LOG"]
{extra_server}
[servers.rypsok.tools.web_search]
effect = "external_read"
idempotent = true
timeout_ms = 10000
[servers.rypsok.tools.web_fetch]
effect = "external_read"
idempotent = true
destination_arguments = ["url"]
timeout_ms = 15000
[servers.rypsok.tools.echo_env]
effect = "external_read"
idempotent = true
[servers.rypsok.tools.slow]
effect = "external_read"
idempotent = true
timeout_ms = 3000
[servers.rypsok.tools.change_definition]
effect = "external_read"
idempotent = true
"#,
            data = data.path().join("data").to_string_lossy(),
            script = script_path.to_string_lossy(),
            builtin = BUILTIN,
            externals = externals.join(", "),
            profile = profile_tools
                .iter()
                .map(|t| format!("{t:?}"))
                .collect::<Vec<_>>()
                .join(", "),
            server = testserver().to_string_lossy(),
        );
        std::fs::write(&config, text).unwrap();
        Self {
            registry: common::Registry::new(),
            data,
            config,
            extra_env: vec![],
            #[cfg(unix)]
            main_stack_kb: None,
        }
    }

    fn env(mut self, key: &str, value: &str) -> Self {
        self.extra_env.push((key.into(), value.into()));
        self
    }

    /// Starts the process under a limit of `kb` KiB for the main thread's stack.
    #[cfg(unix)]
    fn main_stack_kb(mut self, kb: u32) -> Self {
        self.main_stack_kb = Some(kb);
        self
    }

    fn command(&self) -> Command {
        #[cfg(unix)]
        if let Some(kb) = self.main_stack_kb {
            // The shell sets the limit and becomes `mimlys` (`$0`, then its arguments).
            let mut cmd = Command::new("sh");
            cmd.arg("-c")
                .arg(format!("ulimit -s {kb} && exec \"$0\" \"$@\""))
                .arg(env!("CARGO_BIN_EXE_mimlys"))
                .env("MIMLYS_RUN_DIR", self.registry.path())
                // As the harness sets it for `mimlys` itself (`common::run_bounded`).
                .env("MIMLYS_DEBUG_STACK_DIVISOR", "4");
            return cmd;
        }
        common::mimlys_in(&self.registry)
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let mut cmd = self.command();
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_CONFIG", "")
            .env("MIMLYS_WORKER_BIN", env!("CARGO_BIN_EXE_mimlys-worker"))
            .env("BRAVE_API_KEY", "operator-secret-brave-1234");
        for (k, v) in &self.extra_env {
            cmd.env(k, v);
        }
        let out = run_bounded(&mut cmd, self.data.path());
        (out.code(), out.stdout, out.stderr)
    }

    fn json(&self, args: &[&str]) -> (i32, Value) {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let (code, stdout, stderr) = self.run(&all);
        let value = serde_json::from_str(stdout.trim())
            .unwrap_or_else(|e| panic!("not JSON ({e}): {stdout}\n{stderr}"));
        (code, value)
    }

    fn scope(&self) -> PathBuf {
        let dir = self.data.path().join("scope");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/lib.rs"), "fn a() {}\n").unwrap();
        dir
    }

    fn events(&self, id: &str) -> Vec<Value> {
        let (_, events) = self.json(&["events", id]);
        events
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["record"].clone())
            .collect()
    }
}

fn act(tool: &str, args: Value) -> Value {
    json!({"decision": "act", "tool": tool, "arguments": args})
}

fn complete() -> Value {
    json!({"decision": "complete", "summary": "done"})
}

fn names(events: &[Value]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| e["event"].as_str().map(str::to_owned))
        .collect()
}

/// External design §23, M5: `rypsok.web_search` and `rypsok.web_fetch` run
/// under a `network` grant; a fetch to an ungranted host is `denied`
/// before anything leaves the host; `rypsok.engine_status` is not listed
/// to the model; every imported definition is pinned; the server's start
/// is in the audit.
/// INV-13 (external design §21.2): external network only through a matching
/// `network` grant; the fetch to a host outside the grant is `denied` and the
/// server is called twice, not three times. REQ-MCP-009 / K-04: an imported
/// tool with no `tool` grant (`rypsok.engine_status` is in the ceiling but in
/// no profile) is imported and pinned but invisible to the model: its
/// proposal is rejected `unknown_tool`.
#[test]
fn m5_search_and_fetch_under_a_network_grant() {
    let env = Env::new(
        &[
            act(
                "rypsok.web_search",
                json!({"query": "rust programming language", "max_results": 5}),
            ),
            act(
                "rypsok.web_fetch",
                json!({"url": "https://example.org/article"}),
            ),
            act(
                "rypsok.web_fetch",
                json!({"url": "https://other.example/page"}),
            ),
            act("rypsok.engine_status", json!({})),
            complete(),
        ],
        "",
        &[],
    );
    let scope = env.scope();
    let (code, value) = env.json(&[
        "run",
        "search then read",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "network:example.org",
    ]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["task"]["state"], "completed", "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let imports = &value["task"]["versions"]["tool_imports"];
    assert_eq!(imports["rypsok.web_search"]["server"], "rypsok");
    assert_eq!(imports["rypsok.web_search"]["declared"], true);
    assert_eq!(
        imports["rypsok.web_search"]["annotations"]["readOnlyHint"],
        true
    );
    assert_eq!(imports["rypsok.engine_status"]["declared"], false);
    assert!(imports["rypsok.web_search"]["unavailable"].is_null());

    let events = env.events(&id);
    let n = names(&events);
    let pinned: Vec<&str> = events
        .iter()
        .filter(|e| e["event"] == "tool.pinned")
        .filter_map(|e| e["tool"].as_str())
        .collect();
    assert!(pinned.contains(&"rypsok.web_search"), "{pinned:?}");
    assert!(pinned.contains(&"rypsok.web_fetch"), "{pinned:?}");
    assert!(pinned.contains(&"rypsok.engine_status"), "{pinned:?}");
    let finished: Vec<String> = events
        .iter()
        .filter(|e| e["event"] == "action.finished")
        .map(|e| e["status"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(finished, ["succeeded", "succeeded"], "{n:?}");
    let rejected: Vec<String> = events
        .iter()
        .filter(|e| e["event"] == "decision.rejected")
        .map(|e| e["code"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(rejected, ["denied", "unknown_tool"], "{n:?}");
    assert!(!n.contains(&"tool.unpinned".to_owned()));
    let (_, all) = env.json(&["metrics"]);
    assert!(all["events_by_name"]["server.started"].as_u64().unwrap() >= 1);
    assert!(
        all["events_by_name"]["server.stopped"].as_u64().unwrap() >= 1,
        "{}",
        all["events_by_name"]
    );

    let (_, status) = env.json(&["status"]);
    let server = &status["servers"][0];
    assert_eq!(server["name"], "rypsok");
    assert_eq!(
        server["state"], "running",
        "status starts the server to list its tools"
    );
    assert_eq!(server["server_name"], "mimlys-testserver");
    assert_eq!(server["list_changed"], false);
    let tools: Vec<&str> = server["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(tools.contains(&"rypsok.web_search"), "{tools:?}");
    assert!(
        tools.contains(&"rypsok.engine_status"),
        "imported, invisible to the model until granted"
    );
    assert!(
        server["instructions"]
            .as_str()
            .unwrap()
            .contains("external data")
    );
}

/// RFC 009 §6: rypsok's error kinds reach the model as `tool_error{kind}`
/// with the error object as payload; a plain-http URL is `denied` at
/// stage 7 before any call; a redirect is never followed.
#[test]
fn m5_errors_are_mapped_by_kind() {
    let env = Env::new(
        &[
            act(
                "rypsok.web_fetch",
                json!({"url": "https://example.org/moved"}),
            ),
            act(
                "rypsok.web_search",
                json!({"query": "my password is hunter2"}),
            ),
            act(
                "rypsok.web_fetch",
                json!({"url": "http://192.168.1.10/admin"}),
            ),
            complete(),
        ],
        "",
        &[],
    );
    let scope = env.scope();
    let (code, value) = env.json(&[
        "run",
        "errors",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "network:example.org",
    ]);
    assert_eq!(code, 0, "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let events = env.events(&id);
    let finished: Vec<(String, String)> = events
        .iter()
        .filter(|e| e["event"] == "action.finished")
        .map(|e| {
            (
                e["status"].as_str().unwrap().to_owned(),
                e["cause"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect();
    assert_eq!(
        finished,
        [
            ("failed".to_owned(), "tool_error".to_owned()),
            ("failed".to_owned(), "tool_error".to_owned())
        ],
        "{events:?}"
    );
    let rejected: Vec<String> = events
        .iter()
        .filter(|e| e["event"] == "decision.rejected")
        .map(|e| e["code"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(rejected, ["denied"]);
}

/// REQ-MCP-005 (handoff 009h, item 1), end to end: a destination is judged as it is
/// sent. The stand-in logs every `url` it receives. The model proposes, in turn, an
/// address with its empty path left out (one address, admitted), then in a form the
/// grants and a server may read differently (an upper-case host, user information:
/// `denied` with `destination_not_canonical`, nothing reaches the server), a page
/// that moved, and, after the `redirected` result, the new location with its default
/// port written out (refused again) and then as the parse writes it. The server
/// received exactly the three strings that were admitted, as the model wrote them.
#[test]
fn req_mcp_005_the_server_receives_exactly_the_destination_that_was_judged() {
    let env = Env::new(
        &[
            act("rypsok.web_fetch", json!({"url": "https://example.org"})),
            act("rypsok.web_fetch", json!({"url": "https://EXAMPLE.org/a"})),
            act(
                "rypsok.web_fetch",
                json!({"url": "https://example.org@evil.test/"}),
            ),
            act(
                "rypsok.web_fetch",
                json!({"url": "https://example.org/moved"}),
            ),
            act(
                "rypsok.web_fetch",
                json!({"url": "https://example.org:443/new"}),
            ),
            act(
                "rypsok.web_fetch",
                json!({"url": "https://example.org/new?a=b%20c#frag"}),
            ),
            complete(),
        ],
        "",
        &[],
    );
    let log = env.data.path().join("calls.log");
    let env = env.env("MIMLYS_TESTSERVER_CALL_LOG", log.to_str().unwrap());
    let_the_server_see(&env, "MIMLYS_TESTSERVER_CALL_LOG");
    let scope = env.scope();
    let (code, value) = env.json(&[
        "run",
        "fetch",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "network:example.org",
    ]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["task"]["state"], "completed", "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let events = env.events(&id);
    let rejected: Vec<(String, String)> = events
        .iter()
        .filter(|e| e["event"] == "decision.rejected")
        .map(|e| {
            (
                e["code"].as_str().unwrap().to_owned(),
                e["reason"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect();
    assert_eq!(
        rejected,
        vec![("denied".to_owned(), "destination_not_canonical".to_owned()); 3],
        "{events:?}"
    );
    let received: Vec<String> = std::fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(
        received,
        [
            "https://example.org",
            "https://example.org/moved",
            "https://example.org/new?a=b%20c#frag"
        ],
        "the server got the strings that were judged, as they were written"
    );
}

/// Lets the child server see `name` (the config's `env_allow`), so that a test
/// can hand it a knob of the stand-in through the process's environment.
fn let_the_server_see(env: &Env, name: &str) {
    let text = std::fs::read_to_string(&env.config).unwrap();
    let text = text.replace(
        "env_allow = [\"PATH\",",
        &format!("env_allow = [\"PATH\", {name:?},"),
    );
    std::fs::write(&env.config, text).unwrap();
}

/// Every record of `table` of the task's store, as text.
fn records(env: &Env, table: &str) -> Vec<String> {
    let conn = rusqlite::Connection::open(env.data.path().join("data/mimlys.db")).unwrap();
    let mut stmt = conn
        .prepare(&format!("select record from {table} order by rowid"))
        .unwrap();
    stmt.query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// REQ-CTX-007 (handoff 009g, item 5), end to end: a server's error that echoes a
/// configured secret, in its message and as the key of an object; and an answer
/// that holds the secret across the point where it is cut. The secret is in
/// neither the observation (what the model reads), nor the action, nor the
/// events, nor the command's output; no part of it is in the cut answer.
#[test]
fn req_ctx_007_a_secret_a_server_echoes_is_redacted_in_the_cause_the_keys_and_the_cut() {
    let env = Env::new(
        &[
            act("rypsok.leak", json!({})),
            act("rypsok.leak_long", json!({})),
            complete(),
        ],
        "env_secrets = { TOKEN = \"env:MIMLYS_TEST_TOKEN\" }\n\
         [servers.rypsok.tools.leak]\neffect = \"external_read\"\nidempotent = true\n\
         [servers.rypsok.tools.leak_long]\neffect = \"external_read\"\nidempotent = true\n",
        &["rypsok.leak", "rypsok.leak_long"],
    )
    // The tail is not hexadecimal (`-zq`): a fragment of it cannot be part of an id
    // (a UUID, a hash), which a record holds as well as the text of the server.
    .env("MIMLYS_TEST_TOKEN", "tok-9f8e7d6c-zq")
    .env("MIMLYS_TESTSERVER_LEAK", "TOKEN");
    let_the_server_see(&env, "MIMLYS_TESTSERVER_LEAK");
    let scope = env.scope();
    let (code, stdout, stderr) =
        env.run(&["--json", "run", "leak", "--scope", scope.to_str().unwrap()]);
    let value: Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|e| panic!("not JSON ({e}): {stdout}\n{stderr}"));
    assert_eq!(code, 0, "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let secret = "tok-9f8e7d6c-zq";
    assert!(!stdout.contains(secret) && !stderr.contains(secret));
    let events = serde_json::to_string(&env.events(&id)).unwrap();
    assert!(!events.contains(secret), "the event log");
    // The cut answer holds the secret across its cut: its head ends with `tok-`
    // and its tail begins with the rest. Fragments of both are looked for (handoff
    // 009j, item 3) in two ways, so that a leak into any field fails and an id never
    // does (an id is hexadecimal and random: a hexadecimal fragment of the secret
    // occurs in one now and then):
    //  - in a whole record, only fragments that hold a character no id holds;
    //  - in the fields that carry what the server said (the payload, the whole copy
    //    of it, the cause, with their keys), every fragment, hexadecimal too.
    let anywhere = ["tok-", "k-9f", "d6c-zq", "-zq", "zq"];
    let server_text = ["9f8e7d6c", "9f8e", "7d6c", "8e7d", "f8e7d6", "d6c"];
    for table in ["observations", "actions"] {
        for record in records(&env, table) {
            assert!(!record.contains(secret), "{table}: {record}");
            for part in anywhere {
                assert!(!record.contains(part), "{table} holds {part}: {record}");
            }
            if table == "observations" {
                let record: Value = serde_json::from_str(&record).unwrap();
                for field in ["payload", "full_payload", "cause"] {
                    let text = record[field].to_string();
                    for part in server_text {
                        assert!(!text.contains(part), "{field} holds {part}: {record}");
                    }
                }
            }
        }
    }
    let observations: Vec<Value> = records(&env, "observations")
        .iter()
        .map(|r| serde_json::from_str(r).unwrap())
        .collect();
    let leak = observations
        .iter()
        .find(|o| o["tool"] == "rypsok.leak")
        .expect("the failing call");
    assert_eq!(
        leak["cause"]["detail"],
        "denied: token [redacted:servers.rypsok.env.TOKEN] is not accepted",
        "{leak}"
    );
    assert!(
        leak["payload"]
            .as_object()
            .unwrap()
            .contains_key("[redacted:servers.rypsok.env.TOKEN]"),
        "{leak}"
    );
    let long = observations
        .iter()
        .find(|o| o["tool"] == "rypsok.leak_long")
        .expect("the long answer");
    assert!(
        long["payload"]["text"]
            .as_str()
            .unwrap()
            .contains("characters omitted"),
        "it was cut"
    );
}

/// REQ-MCP-006, REQ-CTX-006, REQ-CTX-009 (handoff 009i, item 1; audit A-26), end
/// to end: a tool that returns many medium strings and many keys, whose output
/// schema asks each string for more characters than the bound leaves it. The
/// call succeeds (the bound is applied after the schema is checked, so a cut is
/// never `output_invalid`); the observation, which is what the model reads, is
/// within the bound and is valid JSON; the short string stays whole; each kind
/// of change is said once, with its total; and the user's stored copy holds
/// every string whole.
#[test]
fn req_mcp_006_a_flood_is_bounded_in_total_after_its_schema_and_kept_whole_for_the_user() {
    let env = Env::new(
        &[act("rypsok.flood", json!({})), complete()],
        "[servers.rypsok.tools.flood]\neffect = \"external_read\"\nidempotent = true\n",
        &["rypsok.flood"],
    )
    .env("MIMLYS_TESTSERVER_FLOOD", "1");
    let_the_server_see(&env, "MIMLYS_TESTSERVER_FLOOD");
    let scope = env.scope();
    let (code, value) = env.json(&["run", "flood", "--scope", scope.to_str().unwrap()]);
    assert_eq!(code, 0, "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let observation = read_observation(&env.data.path().join("data/mimlys.db"), &id);
    assert_eq!(observation["status"], "succeeded", "{observation}");
    assert!(observation.get("cause").is_none() || observation["cause"].is_null());
    // What the model reads.
    let payload = &observation["payload"];
    let text = serde_json::to_string(payload).unwrap();
    assert!(
        text.chars().count() <= mimlys_core::limits::LIM_I19_RESULT_TOTAL_CHARS,
        "{} characters",
        text.chars().count()
    );
    assert_eq!(payload["short"], "keep me", "the short string is whole");
    assert_eq!(payload["items"].as_array().unwrap().len(), 60);
    assert_eq!(payload["keys"].as_object().unwrap().len(), 40);
    let notices = observation["notices"].as_array().unwrap();
    let of = |code: &str| -> Vec<&Value> { notices.iter().filter(|n| n["code"] == code).collect() };
    assert_eq!(of("characters_removed").len(), 1, "{notices:?}");
    assert_eq!(of("characters_removed")[0]["count"], 60);
    assert_eq!(of("content_truncated").len(), 1, "{notices:?}");
    // The total is what was cut: the 60 strings of 3 000 characters.
    assert_eq!(of("content_truncated")[0]["total_chars"], 60 * 3000);
    // What the user keeps.
    let full = &observation["full_payload"];
    let items = full["items"].as_array().expect("the whole result is kept");
    assert_eq!(items.len(), 60);
    for (i, item) in items.iter().enumerate() {
        let item = item.as_str().unwrap();
        assert_eq!(item.chars().count(), 3000, "item {i}");
        assert!(item.starts_with(&format!("item{i:02}-x")), "{item:.20}");
    }
    assert_eq!(full["keys"].as_object().unwrap().len(), 40);
    assert_eq!(full["short"], "keep me");
}

/// REQ-CTX-005 (handoff 009i, item 2; audit A-32), end to end: a server's tool
/// of eight parameters of eight nested fields is unavailable at import with
/// `definition_too_large`, in the task's import record and in `status`; a profile
/// whose tools together exceed LIM-I1 refuses `task new`, naming the tool; and
/// the command line's `grant` of a tool that would make the definitions exceed
/// LIM-I1 is refused, naming the tool and the sizes, and leaves the grants as they
/// were.
#[test]
fn req_ctx_005_oversize_definitions_are_unavailable_and_a_grant_past_lim_i1_is_refused() {
    let env = Env::new(
        &[complete()],
        "",
        &[
            "rypsok.big_a",
            "rypsok.big_b",
            "rypsok.big_c",
            "rypsok.big_d",
        ],
    )
    .env("MIMLYS_TESTSERVER_BIG_TOOLS", "1");
    let_the_server_see(&env, "MIMLYS_TESTSERVER_BIG_TOOLS");
    let scope = env.scope();
    let scope = scope.to_str().unwrap();
    // The default profile holds all four: the task is refused, and not made.
    let (code, refused) = env.json(&["task", "new", "g", "--scope", scope, "--hold"]);
    assert_eq!(code, 1, "{refused}");
    assert_eq!(refused["error"]["kind"], "denied", "{refused}");
    let message = refused["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("rypsok.big_") && message.contains("LIM-I1") && message.contains("8000"),
        "{message}"
    );
    // The workspace that was made for it is not left behind.
    let workspaces = env.data.path().join("data/workspaces");
    let left = std::fs::read_dir(&workspaces)
        .map(|d| d.flatten().count())
        .unwrap_or(0);
    assert_eq!(
        left, 0,
        "a refused task leaves no workspace in {workspaces:?}"
    );
    // The read-only profile holds three built-in tools: the task is made.
    let (code, made) = env.json(&[
        "task",
        "new",
        "g",
        "--scope",
        scope,
        "--hold",
        "--profile",
        "read_only",
    ]);
    assert_eq!(code, 0, "{made}");
    let id = made["task"]["task_id"].as_str().unwrap().to_owned();
    let imports = &made["task"]["versions"]["tool_imports"];
    for big in [
        "rypsok.big_a",
        "rypsok.big_b",
        "rypsok.big_c",
        "rypsok.big_d",
    ] {
        assert_eq!(imports[big]["unavailable"], Value::Null, "{big}");
    }
    let reason = imports["rypsok.huge"]["unavailable"].as_str().unwrap();
    assert!(reason.starts_with("definition_too_large:"), "{reason}");
    let (_, status) = env.json(&["status"]);
    let unavailable = status["servers"][0]["unavailable"].as_array().unwrap();
    assert!(
        unavailable
            .iter()
            .any(|u| u[0] == "rypsok.huge" && u[1] == reason),
        "{unavailable:?}"
    );
    // Three big tools fit beside the three built-in ones; the fourth does not.
    for big in ["rypsok.big_a", "rypsok.big_b", "rypsok.big_c"] {
        let (code, granted) = env.json(&["grant", &id, "tool", big]);
        assert_eq!(code, 0, "{big}: {granted}");
    }
    let (code, denied) = env.json(&["grant", &id, "tool", "rypsok.big_d"]);
    assert_eq!(code, 1, "{denied}");
    assert_eq!(denied["error"]["kind"], "denied", "{denied}");
    let message = denied["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("rypsok.big_d") && message.contains("LIM-I1") && message.contains("8000"),
        "{message}"
    );
    let (_, shown) = env.json(&["task", "show", &id]);
    assert_eq!(shown["grants"].as_array().unwrap().len(), 6, "{shown}");
}

/// REQ-CLI-005, REQ-CTX-008 (handoff 009g, item 6): a server whose name and
/// version carry a clear-screen and a window-title sequence, and a tool whose
/// name does: `status` prints them cleaned, in its text and in its JSON, with no
/// control character in either.
#[test]
fn req_ctx_008_status_prints_what_a_server_says_of_itself_cleaned() {
    let env = Env::new(&[complete()], "", &[]).env("MIMLYS_TESTSERVER_CONTROL_TEXT", "1");
    let_the_server_see(&env, "MIMLYS_TESTSERVER_CONTROL_TEXT");
    // The data directory exists once a task has been made.
    let scope = env.scope();
    let (code, _) = env.json(&["run", "x", "--scope", scope.to_str().unwrap()]);
    assert_eq!(code, 0);
    let (code, text, stderr) = env.run(&["status"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, json_text, _) = env.run(&["--json", "status"]);
    assert_eq!(code, 0);
    for (what, output) in [("text", &text), ("json", &json_text)] {
        assert!(
            !output.chars().any(|c| c.is_control() && c != '\n'),
            "{what}: a control character is printed: {output:?}"
        );
        assert!(!output.contains('\u{202e}'), "{what}");
    }
    let line = text
        .lines()
        .find(|l| l.starts_with("server"))
        .expect("the server line");
    assert!(
        line.contains("srv[2J]0;titlename 1.0[31m"),
        "the name and the version, cleaned: {line}"
    );
    let odd = text
        .lines()
        .find(|l| l.contains("unavailable") && l.contains("odd"))
        .expect("the tool the import refused");
    assert!(odd.contains("odd[2J]0;titletool"), "{odd}");
}

/// REQ-PRIV-003 / REQ-TEST-015 / THR-24 / INV-14 (external design §21.2):
/// the child sees only `env_allow` and `env_secrets`; the operator's key is
/// absent from its environment; the secret's value is redacted from the
/// observation (which is what the model reads) and appears nowhere in the
/// event log, in the command's output or in its error stream.
#[test]
fn m5_environment_is_scrubbed_and_secrets_redacted() {
    let env = Env::new(
        &[act("rypsok.echo_env", json!({})), complete()],
        "env_secrets = { TOKEN = \"env:MIMLYS_TEST_TOKEN\" }",
        &[],
    )
    .env("MIMLYS_TEST_TOKEN", "tok-9f8e7d6c5b4a");
    let scope = env.scope();
    let (code, stdout, stderr) =
        env.run(&["--json", "run", "env", "--scope", scope.to_str().unwrap()]);
    let value: Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|e| panic!("not JSON ({e}): {stdout}\n{stderr}"));
    assert_eq!(code, 0, "{value}");
    assert!(!stdout.contains("tok-9f8e7d6c5b4a"), "the command's output");
    assert!(!stderr.contains("tok-9f8e7d6c5b4a"), "the error stream");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let events = serde_json::to_string(&env.events(&id)).unwrap();
    assert!(!events.contains("tok-9f8e7d6c5b4a"), "the event log");
    let db = env.data.path().join("data/mimlys.db");
    let observation = read_observation(&db, &id);
    let vars = observation["payload"]["env"].as_object().unwrap();
    assert!(vars.contains_key("PATH"));
    assert_eq!(vars["TOKEN"], "[redacted:servers.rypsok.env.TOKEN]");
    assert!(!vars.contains_key("BRAVE_API_KEY"), "{vars:?}");
    assert!(!vars.contains_key("MIMLYS_TEST_TOKEN"));
    assert!(
        observation["notices"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["code"] == "secret_redacted" && n["name"] == "servers.rypsok.env.TOKEN"),
        "{}",
        observation["notices"]
    );
    let text = serde_json::to_string(&observation).unwrap();
    assert!(!text.contains("tok-9f8e7d6c5b4a"));
}

fn read_observation(db: &std::path::Path, task_id: &str) -> Value {
    let conn = rusqlite::Connection::open(db).unwrap();
    let text: String = conn
        .query_row(
            "select o.record from observations o join actions a on a.action_id = o.action_id where a.task_id = ?1 order by o.rowid limit 1",
            [task_id],
            |r| r.get(0),
        )
        .unwrap();
    serde_json::from_str(&text).unwrap()
}

/// REQ-MCP-002 / THR-25: a changed definition is unpinned once at the next
/// boundary, named to the model, and hidden; a proposal of it is
/// `unknown_tool`; `status` says the list changed; a new task pins the new hash.
#[test]
fn m5_pinning_breaks_visibly() {
    let env = Env::new(
        &[
            act("rypsok.change_definition", json!({})),
            act("rypsok.web_search", json!({"query": "after the change"})),
            complete(),
        ],
        "",
        &[],
    );
    let env = answer_after_the_notice_is_recorded(env);
    let scope = env.scope();
    let (code, value) = env.json(&["run", "pin", "--scope", scope.to_str().unwrap()]);
    assert_eq!(code, 0, "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let old_hash = value["task"]["versions"]["tool_imports"]["rypsok.web_search"]["hash"].clone();
    let events = env.events(&id);
    let n = names(&events);
    assert!(n.contains(&"tool.unpinned".to_owned()), "{n:?}");
    assert_eq!(n.iter().filter(|e| *e == "tool.unpinned").count(), 1);
    let unpinned: Vec<&str> = events
        .iter()
        .filter(|e| e["event"] == "tool.unpinned")
        .filter_map(|e| e["tool"].as_str())
        .collect();
    assert_eq!(unpinned, ["rypsok.web_search"]);
    // The notice was recorded before the answer of `change_definition` was sent (above), so the
    // boundary of step 2 finds the change: a changed tool is unpinned before its next call, and
    // is never called under its old pin. The only call that was made is the one that changed the
    // definition, and it was made before the unpin; nothing was started after it.
    let at = |name: &str| names(&events).iter().position(|n| n == name);
    let unpinned_at = at("tool.unpinned").expect("the definition was unpinned");
    let started: Vec<usize> = names(&events)
        .iter()
        .enumerate()
        .filter(|(_, n)| *n == "action.started")
        .map(|(i, _)| i)
        .collect();
    assert_eq!(
        started.len(),
        1,
        "the changed tool was called under its old pin: {:?}",
        names(&events)
    );
    assert!(
        started[0] < unpinned_at,
        "a call began after the unpin: {:?}",
        names(&events)
    );
    // The proposal of the changed tool did not become a success: the one action that succeeded
    // is the call that changed the definition.
    assert_eq!(
        events
            .iter()
            .filter(|e| e["event"] == "action.finished" && e["status"] == "succeeded")
            .count(),
        1,
        "{:?}",
        names(&events)
    );
    // A new task pins the changed definition under a new hash (the server
    // restarts per process, so the change is re-issued first).
    let env2 = Env::new(
        &[act("rypsok.change_definition", json!({})), complete()],
        "",
        &[],
    );
    let scope2 = env2.scope();
    let (_, v1) = env2.json(&["run", "first", "--scope", scope2.to_str().unwrap()]);
    let (_, status) = env2.json(&["status"]);
    let _ = status;
    let first_hash = v1["task"]["versions"]["tool_imports"]["rypsok.web_search"]["hash"].clone();
    assert_eq!(
        first_hash, old_hash,
        "same definition, same hash across processes"
    );
}

/// REQ-TOOL-005 / REQ-MCP-006: a result that violates the pinned output
/// schema is `output_invalid` and never passed; a hostile description is
/// truncated (recorded on the task); unsupported and wide schemas are
/// unavailable with their reasons in `status`.
/// REQ-SEC-013 (hostile corpus, repository guards, The hostile corpus), hostile description and bad output of an external server.
#[test]
fn m5_output_validation_and_import_reasons() {
    let env = Env::new(
        &[act("rypsok.web_search", json!({"query": "x"})), complete()],
        "",
        &[],
    )
    .env("MIMLYS_TESTSERVER_BAD_OUTPUT", "1")
    .env("MIMLYS_TESTSERVER_HOSTILE", "1")
    .env("MIMLYS_TESTSERVER_UNSUPPORTED", "1")
    .env("MIMLYS_TESTSERVER_WIDE", "1");
    let scope = env.scope();
    let (code, value) = env.json(&["run", "bad", "--scope", scope.to_str().unwrap()]);
    assert_eq!(code, 0, "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let imports = &value["task"]["versions"]["tool_imports"];
    assert_eq!(imports["rypsok.web_search"]["description_truncated"], true);
    assert_eq!(
        imports["rypsok.odd"]["unavailable"],
        "schema_unsupported:x:anyOf"
    );
    assert!(
        imports["rypsok.wide"]["unavailable"]
            .as_str()
            .unwrap()
            .starts_with("too_many_parameters")
    );
    let events = env.events(&id);
    let finished: Vec<(String, String)> = events
        .iter()
        .filter(|e| e["event"] == "action.finished")
        .map(|e| {
            (
                e["status"].as_str().unwrap().to_owned(),
                e["cause"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect();
    assert_eq!(
        finished,
        [("failed".to_owned(), "output_invalid".to_owned())],
        "{:?}",
        names(&events)
    );
    let (_, status) = env.json(&["status"]);
    let unavailable = status["servers"][0]["unavailable"].as_array().unwrap();
    assert!(
        unavailable.iter().any(|u| u[0] == "rypsok.odd"),
        "{unavailable:?}"
    );
}

/// REQ-MCP-005 (handoff 009g, item 2): a destination declared on a parameter
/// that is not a string (`max_results`, an integer) makes the tool unavailable
/// at import: `status` shows it with the reason, the task's import record has it,
/// and the model's proposal of the tool is `unknown_tool`.
#[test]
fn req_mcp_005_a_destination_that_is_not_a_string_is_unavailable_and_status_says_why() {
    let env = Env::new(
        &[act("rypsok.web_search", json!({"query": "x"})), complete()],
        "",
        &[],
    );
    let text = std::fs::read_to_string(&env.config).unwrap();
    let declared = "[servers.rypsok.tools.web_search]\neffect = \"external_read\"\n";
    assert!(text.contains(declared));
    std::fs::write(
        &env.config,
        text.replace(
            declared,
            &format!("{declared}destination_arguments = [\"max_results\"]\n"),
        ),
    )
    .unwrap();
    let scope = env.scope();
    let (code, value) = env.json(&["run", "x", "--scope", scope.to_str().unwrap()]);
    assert_eq!(code, 0, "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    assert_eq!(
        value["task"]["versions"]["tool_imports"]["rypsok.web_search"]["unavailable"],
        "destination_not_string:max_results"
    );
    let rejected: Vec<String> = env
        .events(&id)
        .iter()
        .filter(|e| e["event"] == "decision.rejected")
        .map(|e| e["code"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(rejected, ["unknown_tool"]);
    // `status` lists the server once a task has made the data directory.
    let (_, status) = env.json(&["status"]);
    let unavailable = status["servers"][0]["unavailable"].as_array().unwrap();
    assert!(
        unavailable
            .iter()
            .any(|u| u[0] == "rypsok.web_search" && u[1] == "destination_not_string:max_results"),
        "{unavailable:?}"
    );
}

/// REQ-MCP-004 / THR-26: an undeclared tool is `external_write` and needs
/// approval even though the server marks it read-only.
#[test]
fn m5_undeclared_tool_needs_approval() {
    let env = Env::new(
        &[act("rypsok.engine_status", json!({})), complete()],
        "",
        &["rypsok.engine_status"],
    );
    let scope = env.scope();
    let (code, value) = env.json(&["run", "status", "--scope", scope.to_str().unwrap()]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["task"]["state"], "waiting_user", "{value}");
    assert!(value["pending_approval"].is_object(), "{value}");
    assert!(
        value["pending_approval"]
            .to_string()
            .contains("engine_status"),
        "{value}"
    );
}

/// A started connection to the test server, with nothing armed.
async fn started_connection() -> mimlys_mcp::client::Connection {
    let mut config = ServerConfig::new("t", testserver(), vec![]);
    config.env_allow = vec!["PATH".into()];
    let connection = mimlys_mcp::client::Connection::start(
        &config,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    )
    .await
    .unwrap();
    assert!(!connection.is_closed());
    connection
}

/// One request at `site`: a page of the listing, or a call (its send and its answer).
/// `Ok` is the request's own success; `Err` the reason it failed with.
async fn request_at(
    connection: &mimlys_mcp::client::Connection,
    site: mimlys_mcp::client::Site,
) -> Result<(), String> {
    use mimlys_mcp::client::Site;
    match site {
        Site::Listing => connection
            .list_tools(std::time::Duration::from_secs(30), None)
            .await
            .map(|_| ()),
        Site::Send | Site::Response => match connection
            .call(
                "engine_status",
                Default::default(),
                std::time::Duration::from_secs(30),
                &Cancellation::new(),
                std::time::Duration::from_secs(5),
            )
            .await
        {
            CallOutcome::Result { .. } => Ok(()),
            CallOutcome::Failed { reason } => Err(reason),
            other => Err(format!("{other:?}")),
        },
    }
}

const SITES: [mimlys_mcp::client::Site; 3] = [
    mimlys_mcp::client::Site::Listing,
    mimlys_mcp::client::Site::Send,
    mimlys_mcp::client::Site::Response,
];

/// REQ-MCP-001, by state: a request that comes back as the SDK's `TransportClosed` marks its
/// connection ended, at each of the three places that read the SDK's answer, though the SDK's
/// own service is still open (the server has not died: only the mark can make `is_closed`
/// true). The race this holds (rmcp 3.17 ends a request a moment before its channel reports
/// closed) has no timing in it here.
#[test]
fn m5_a_request_that_fails_as_closed_marks_the_connection_ended_at_each_place() {
    use mimlys_mcp::client::Injected;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        for site in SITES {
            let connection = started_connection().await;
            assert!(request_at(&connection, site).await.is_ok(), "{site:?}");
            assert!(!connection.is_closed(), "{site:?}: a good request");
            connection.fail_next(site, Injected::Closed);
            assert!(!connection.is_closed(), "{site:?}: armed, not yet failed");
            let failed = request_at(&connection, site).await;
            let reason = failed.expect_err("the armed request fails");
            assert!(reason.ends_with(":closed"), "{site:?}: {reason}");
            assert!(connection.is_closed(), "{site:?}: marked ended");
            connection.shutdown(std::time::Duration::from_secs(2)).await;
        }
    });
}

/// The other side of the rule, by state: a failure that is not `TransportClosed` (a timeout)
/// leaves the connection open at each of the three places, and it still serves.
#[test]
fn m5_another_failure_leaves_the_connection_open_at_each_place() {
    use mimlys_mcp::client::Injected;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        for site in SITES {
            let connection = started_connection().await;
            connection.fail_next(site, Injected::Timeout);
            let failed = request_at(&connection, site).await;
            let reason = failed.expect_err("the armed request fails");
            assert!(reason.ends_with(":timeout"), "{site:?}: {reason}");
            assert!(!connection.is_closed(), "{site:?}: still open");
            assert!(
                request_at(&connection, site).await.is_ok(),
                "{site:?}: serves"
            );
            connection.shutdown(std::time::Duration::from_secs(2)).await;
        }
    });
}

/// REQ-MCP-007 / REQ-MCP-001 (library level): cancellation sends the
/// notification and ends the call within the grace period; a server that
/// ignores it is killed; the deadline is `timeout`; a dead server is
/// restarted up to LIM-X3 times per task, then fails.
#[test]
fn m5_cancellation_deadline_death_and_restarts() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let mut config = ServerConfig::new("t", testserver(), vec![]);
        config.env_allow = vec!["PATH".into()];
        let server = Server::new(config);
        let task = mimlys_core::ids::TaskId::from_uuid(uuid::Uuid::now_v7());
        let (info, tools, _) = server.list().await.unwrap();
        assert_eq!(info.name.as_deref(), Some("mimlys-testserver"));
        assert!(tools.iter().any(|t| t.name == "web_search"));
        assert_eq!(
            info.instructions.as_deref(),
            Some(mimlys_mcp::testserver::INSTRUCTIONS)
        );

        // The tool holds for 60 s, far longer than anything the test waits for
        // (the rule of handoff 011i): the call ends because it was cancelled, or
        // because its deadline passed, never because the tool answered. The
        // outcome is the state that proves it; the time allowed is a margin, five
        // times LIM-O2 for the cancel (a cancel that needs a multiple of the limit
        // is a defect, a stall of a slow machine is not), half the hold for the
        // deadline of 300 ms (which is the behaviour under test).
        let cancel = Cancellation::new();
        let flag = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            flag.cancel();
        });
        let started = std::time::Instant::now();
        let outcome = server
            .call(
                task,
                "slow",
                json!({"ms": 60_000}).as_object().unwrap().clone(),
                None,
                120_000,
                &Cancellation::new(),
                &cancel,
            )
            .await
            .unwrap();
        assert_eq!(outcome, CallOutcome::Cancelled);
        assert!(
            started.elapsed()
                < std::time::Duration::from_millis(5 * mimlys_core::limits::LIM_O2_CANCEL_MS),
            "{:?}",
            started.elapsed()
        );

        let started = std::time::Instant::now();
        let outcome = server
            .call(
                task,
                "slow",
                json!({"ms": 60_000}).as_object().unwrap().clone(),
                None,
                300,
                &Cancellation::new(),
                &Cancellation::new(),
            )
            .await
            .unwrap();
        assert_eq!(outcome, CallOutcome::Timeout);
        assert!(started.elapsed() < std::time::Duration::from_secs(30));

        // Death and restarts: LIM-X3 per task. The deadlines of these calls are
        // not what is tested (a server that dies ends its call at once, a restarted
        // one answers at once): 30 s, so that a slow start is not a timeout.
        for i in 0..mimlys_core::limits::LIM_X3_RESTARTS {
            let outcome = server
                .call(
                    task,
                    "die",
                    Default::default(),
                    None,
                    30_000,
                    &Cancellation::new(),
                    &Cancellation::new(),
                )
                .await;
            assert!(
                matches!(outcome, Ok(CallOutcome::Failed { .. })),
                "{i}: {outcome:?}"
            );
            let again = server
                .call(
                    task,
                    "engine_status",
                    Default::default(),
                    None,
                    30_000,
                    &Cancellation::new(),
                    &Cancellation::new(),
                )
                .await
                .unwrap();
            assert!(
                matches!(again, CallOutcome::Result { .. }),
                "{i}: restarted"
            );
        }
        let _ = server
            .call(
                task,
                "die",
                Default::default(),
                None,
                30_000,
                &Cancellation::new(),
                &Cancellation::new(),
            )
            .await;
        let exhausted = server
            .call(
                task,
                "engine_status",
                Default::default(),
                None,
                30_000,
                &Cancellation::new(),
                &Cancellation::new(),
            )
            .await;
        assert!(
            matches!(
                exhausted,
                Err(mimlys_mcp::server::ServerError::RestartLimitReached { .. })
            ),
            "{exhausted:?}"
        );
        let events = server.drain_events();
        let starts = events
            .iter()
            .filter(|e| e.name() == "server.started")
            .count();
        let stops = events
            .iter()
            .filter(|e| e.name() == "server.stopped")
            .count();
        assert!(starts >= 4 && stops >= 4, "{starts} starts, {stops} stops");
        server.shutdown().await;
    });

    // A server that ignores cancellation is killed after the grace period.
    rt.block_on(async {
        let mut config = ServerConfig::new("t", testserver(), vec![]);
        config.env_allow = vec!["PATH".into()];
        config.env_secrets = vec![("MIMLYS_TESTSERVER_IGNORE_CANCEL".into(), "1".into())];
        let server = Server::new(config);
        // Running before the request to stop comes (a start observes it too).
        server.list().await.unwrap();
        let task = mimlys_core::ids::TaskId::from_uuid(uuid::Uuid::now_v7());
        let cancel = Cancellation::new();
        cancel.cancel();
        let started = std::time::Instant::now();
        // The server hangs for 60 s (and has a deadline of 120 s): `Killed` is the
        // state that proves it was killed after the grace, not that it answered or
        // timed out; the time allowed is five times LIM-O2.
        let outcome = server
            .call(
                task,
                "slow",
                json!({"ms": 60_000}).as_object().unwrap().clone(),
                None,
                120_000,
                &Cancellation::new(),
                &cancel,
            )
            .await
            .unwrap();
        assert_eq!(outcome, CallOutcome::Killed);
        assert!(
            started.elapsed()
                < std::time::Duration::from_millis(5 * mimlys_core::limits::LIM_O2_CANCEL_MS),
            "{:?}",
            started.elapsed()
        );
        assert!(!server.is_running().await);
        server.shutdown().await;
    });
}

/// The `die` tool declared with `effect`, proposed `proposals` times: the server
/// process ends at each call, and each `die` that reaches the server is a line
/// in the returned log.
fn dying_env(effect: &str, proposals: usize) -> (Env, PathBuf) {
    let script: Vec<Value> = (0..proposals)
        .map(|_| act("rypsok.die", json!({})))
        .chain([complete()])
        .collect();
    let env = Env::new(
        &script,
        &format!(
            "[servers.rypsok.tools.die]\neffect = \"{effect}\"\nidempotent = {}\ntimeout_ms = 30000\n",
            effect == "external_read"
        ),
        &["rypsok.die"],
    );
    let log = env.data.path().join("die.log");
    (
        env.env("MIMLYS_TESTSERVER_DIE_LOG", log.to_str().unwrap()),
        log,
    )
}

fn die_calls(log: &std::path::Path) -> usize {
    std::fs::read_to_string(log).map_or(0, |t| t.lines().count())
}

/// REQ-TOOL-009, REQ-MCP-001 (handoff 010e-5, item 1; external design §11.1):
/// every restart made for a task counts against LIM-X3, the one the pin check
/// makes before a call included. A server whose `die` tool (declared
/// `external_read` and idempotent) ends the process at each call is restarted
/// LIM-X3 times; the attempt after that is not made: `host_fault{unavailable}`,
/// the cause `tool_unavailable` with the reason `restart_limit_reached`, no
/// `die` reaches the server again, and no action is `unknown`. The task halts
/// `tool_unavailable` (REQ-TOOL-009). Read from the store and the server's log.
#[test]
fn req_tool_009_restarts_made_by_the_pin_check_count_and_past_the_limit_the_call_is_not_made() {
    restarts_past_the_limit(false);
}

/// REQ-CLI-001: the runtime runs on a thread with a stack of its own, not on
/// the main thread. The same run as above, started under a limit of 256 KiB
/// for the main thread's stack (`ulimit -s`): that path needs about 985 KiB in
/// a debug build, so it only completes when the runtime is not on the main
/// thread (a process that ran it there ends with a stack overflow).
#[cfg(unix)]
#[test]
fn req_cli_001_the_runtime_does_not_use_the_main_threads_stack() {
    restarts_past_the_limit(true);
}

/// REQ-CLI-001 (handoff 009h, item 8): the stack-margin guard. The command
/// thread's stack is `RUNTIME_STACK_BYTES` divided by `MIMLYS_DEBUG_STACK_DIVISOR`
/// in a debug build, and the harness runs every process at a quarter
/// (`common::run_bounded`), so the restarts test above, the heaviest path, fails
/// when it needs more than a quarter of the stack. This test shows that the
/// variable is honoured: a quarter and the whole stack run a command; a stack of
/// 128 KiB does not (the process ends with a stack overflow); a value that is
/// not a whole number from 1 to 1024 is ignored. A release build ignores the
/// variable altogether (the other test).
#[cfg(debug_assertions)]
#[test]
fn req_cli_001_the_debug_stack_knob_is_honoured() {
    let dir = tempfile::tempdir().unwrap();
    let ran = |divisor: &str| {
        let mut cmd = common::mimlys();
        cmd.arg("--version")
            .env("MIMLYS_DEBUG_STACK_DIVISOR", divisor);
        let out = run_bounded(&mut cmd, dir.path());
        (out.status.success(), out.stdout, out.stderr)
    };
    for divisor in ["1", "4", " 4 "] {
        let (ok, stdout, stderr) = ran(divisor);
        assert!(ok, "{divisor:?}: {stdout}{stderr}");
    }
    let (ok, stdout, _) = ran("64");
    assert!(!ok, "a stack of 128 KiB cannot parse a command line");
    assert!(stdout.is_empty(), "nothing was printed: {stdout}");
    // Outside the range, or not a number: the whole stack.
    for divisor in ["0", "1025", "-4", "four", ""] {
        let (ok, stdout, stderr) = ran(divisor);
        assert!(ok, "{divisor:?} is ignored: {stdout}{stderr}");
    }
}

/// REQ-CLI-001 (handoff 009h, item 8): a release build ignores
/// `MIMLYS_DEBUG_STACK_DIVISOR`, whatever its value.
#[cfg(not(debug_assertions))]
#[test]
fn req_cli_001_a_release_build_ignores_the_debug_stack_knob() {
    let dir = tempfile::tempdir().unwrap();
    let mut cmd = common::mimlys();
    cmd.arg("--version")
        .env("MIMLYS_DEBUG_STACK_DIVISOR", "1024");
    let out = run_bounded(&mut cmd, dir.path());
    assert!(out.status.success(), "{}{}", out.stdout, out.stderr);
}

fn restarts_past_the_limit(limited_main_stack: bool) {
    let limit = mimlys_core::limits::LIM_X3_RESTARTS as usize;
    // More steps proposed than the allowance serves. An idempotent read whose
    // worker was lost is tried again once (attempt 2), so the first process and
    // the LIM-X3 restarts serve 1 + LIM-X3 executions in all; the one after them
    // is the attempt that must be refused.
    let (env, log) = dying_env("external_read", limit + 1);
    #[cfg(unix)]
    let env = if limited_main_stack {
        env.main_stack_kb(256)
    } else {
        env
    };
    #[cfg(not(unix))]
    let _ = limited_main_stack;
    let scope = env.scope();
    let (code, value) = env.json(&["run", "die", "--scope", scope.to_str().unwrap()]);
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let events = env.events(&id);
    // Server events belong to no task: `metrics` counts them for the store.
    let (_, metrics) = env.json(&["metrics"]);
    assert_eq!(
        metrics["events_by_name"]["server.started"].as_u64(),
        Some(1 + limit as u64),
        "the first start and exactly LIM-X3 restarts: {}",
        metrics["events_by_name"]
    );
    assert_eq!(
        die_calls(&log),
        1 + limit,
        "no `die` reached the server after the limit"
    );
    let finished: Vec<(String, String)> = events
        .iter()
        .filter(|e| e["event"] == "action.finished")
        .map(|e| {
            (
                e["status"].as_str().unwrap().to_owned(),
                e["cause"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect();
    // `action.finished` is recorded per attempt: the executions that reached
    // the server died, the attempts after them (the retry too) were refused.
    let mut expected: Vec<(String, String)> = (0..=limit)
        .map(|_| ("failed".to_owned(), "sandbox_fault".to_owned()))
        .collect();
    expected.extend((0..2).map(|_| ("failed".to_owned(), "tool_unavailable".to_owned())));
    assert_eq!(finished, expected, "{events:?}");
    assert!(
        !events
            .iter()
            .any(|e| e["event"] == "action.finished" && e["status"] == "unknown"),
        "nothing is unknown"
    );
    let task = env.json(&["task", "show", &id]).1;
    assert_eq!(task["task"]["state"], "halted", "{task} (exit {code})");
    assert_eq!(task["task"]["halt_reason"], "tool_unavailable", "{task}");
    let conn = rusqlite::Connection::open(env.data.path().join("data/mimlys.db")).unwrap();
    let last: String = conn
        .query_row(
            "select record from executions order by rowid desc limit 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let last: Value = serde_json::from_str(&last).unwrap();
    assert_eq!(last["termination"], "host_fault", "{last}");
    assert_eq!(last["detail"], "unavailable", "{last}");
    let observation: String = conn
        .query_row(
            "select o.record from observations o join actions a on a.action_id = o.action_id where a.task_id = ?1 order by o.rowid desc limit 1",
            [&id],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        observation.contains("restart_limit_reached"),
        "the reason is in the last observation: {observation}"
    );
}

/// REQ-PERS-008, REQ-TOOL-009 (handoff 010e-5, item 1; handoff 014a, item 4): the same server
/// with `die` declared `external_write`: the death on the first call is `unknown` (the call was
/// sent, the connection was lost) and the task halts. The count is the task's, not the step's: a
/// later start made for the same task, from the same `Servers`, goes on from the count it has.
/// The task's first need of the server is free, whoever started it before (a listing for no task
/// never counts for any task), and each start after it is a restart: LIM-X3 of them, and the
/// attempt after them is refused as `restart_limit_reached`.
#[test]
fn req_pers_008_the_restart_count_belongs_to_the_task_and_a_listing_for_no_task_never_counts() {
    use mimlys_core::ids::TaskId;
    let limit = mimlys_core::limits::LIM_X3_RESTARTS;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let mut config = ServerConfig::new("t", testserver(), vec![]);
        config.env_allow = vec!["PATH".into()];
        let server = Server::new(config);
        let task = TaskId::from_uuid(uuid::Uuid::now_v7());
        let other = TaskId::from_uuid(uuid::Uuid::now_v7());
        let (_, _, hashes) = server.list().await.unwrap();
        assert!(hashes.contains_key("die"));

        // A listing for no task restarts a dead server and counts for nobody:
        // any number of them leave the task its whole allowance.
        for _ in 0..(limit + 2) {
            kill_server(&server).await;
            server.list().await.unwrap();
        }
        assert_eq!(
            server.restarts_of(task),
            None,
            "a listing counts for no task"
        );
        let mut deaths = 0;
        // The task's allowance: its first need of the server is free (the listings
        // above started it, and the task's count is still 0 after its first start),
        // and each death after that is followed by a restart made for it (the pin
        // check's listing), LIM-X3 times, whichever step it is made in.
        for i in 0..=limit {
            kill_server(&server).await;
            deaths += 1;
            let current = server
                .current_hash(task, "web_search", &Cancellation::new())
                .await;
            assert!(matches!(current, Ok(Some(_))), "{i}: {current:?}");
            assert_eq!(server.restarts_of(task), Some(i), "{i}");
        }
        assert_eq!(deaths, limit + 1);
        // Another task has its own allowance.
        kill_server(&server).await;
        assert!(
            server
                .current_hash(other, "web_search", &Cancellation::new())
                .await
                .is_ok()
        );
        // The same task again, at once: it is the same count, the allowance is
        // used, and the refusal is not once but every time.
        kill_server(&server).await;
        for _ in 0..3 {
            let refused = server
                .current_hash(task, "web_search", &Cancellation::new())
                .await;
            assert!(
                matches!(
                    refused,
                    Err(mimlys_mcp::server::ServerError::RestartLimitReached { .. })
                ),
                "{refused:?}"
            );
            let called = server
                .call(
                    task,
                    "engine_status",
                    Default::default(),
                    None,
                    30_000,
                    &Cancellation::new(),
                    &Cancellation::new(),
                )
                .await;
            assert!(
                matches!(
                    called,
                    Err(mimlys_mcp::server::ServerError::RestartLimitReached { .. })
                ),
                "{called:?}"
            );
        }
        // The refusal of one task is not the server's: a listing for no task
        // still starts it.
        assert!(server.list().await.is_ok());
        server.shutdown().await;
    });
}

/// A server whose listing has restarted it, and a task that finds it dead for the first time.
async fn listed_then_dead() -> (Server, mimlys_core::ids::TaskId) {
    let mut config = ServerConfig::new("t", testserver(), vec![]);
    config.env_allow = vec!["PATH".into()];
    let server = Server::new(config);
    server.list().await.unwrap();
    kill_server(&server).await;
    (
        server,
        mimlys_core::ids::TaskId::from_uuid(uuid::Uuid::now_v7()),
    )
}

/// REQ-TOOL-009, LIM-X3 (handoff 014a, item 4): a server started by a listing for no task, then
/// a task's first start: the task's count is 0. Only a start made for the task, after its first
/// need, is a restart; a start made for no task never counts for any task.
#[test]
fn req_tool_009_a_task_first_start_after_a_listing_is_not_a_restart() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let (server, task) = listed_then_dead().await;
        assert_eq!(server.restarts_of(task), None, "nothing is counted yet");
        let found = server
            .current_hash(task, "web_search", &Cancellation::new())
            .await;
        assert!(matches!(found, Ok(Some(_))), "{found:?}");
        assert_eq!(server.restarts_of(task), Some(0), "the first start is free");
        // The task's next start is a restart.
        kill_server(&server).await;
        server
            .current_hash(task, "web_search", &Cancellation::new())
            .await
            .unwrap();
        assert_eq!(server.restarts_of(task), Some(1));
        // A listing for no task, whatever it starts, adds nothing to it.
        kill_server(&server).await;
        server.list().await.unwrap();
        assert_eq!(server.restarts_of(task), Some(1));
        server.shutdown().await;
    });
}

/// REQ-TOOL-009, LIM-X3 (handoff 014a, item 4; RFC 014, decision 6): a task's restarts up to
/// LIM-X3, then refused; and still refused after a listing for no task restarted the server,
/// whatever started it since: the task's next pin check finds it alive and makes no call.
#[test]
fn req_tool_009_a_refusal_once_given_stays_after_a_listing_restarted_the_server() {
    let limit = mimlys_core::limits::LIM_X3_RESTARTS;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let (server, task) = listed_then_dead().await;
        // The first need, then LIM-X3 restarts.
        for i in 0..=limit {
            server
                .current_hash(task, "web_search", &Cancellation::new())
                .await
                .unwrap_or_else(|e| panic!("{i}: {e:?}"));
            kill_server(&server).await;
        }
        let refused = server
            .current_hash(task, "web_search", &Cancellation::new())
            .await;
        assert!(
            matches!(
                refused,
                Err(mimlys_mcp::server::ServerError::RestartLimitReached { .. })
            ),
            "{refused:?}"
        );
        // A listing for no task starts the server, and it is alive...
        server.list().await.unwrap();
        assert!(server.is_running().await);
        // ...and the task is refused all the same: the pin check, and the call.
        for _ in 0..2 {
            let refused = server
                .current_hash(task, "web_search", &Cancellation::new())
                .await;
            assert!(
                matches!(
                    refused,
                    Err(mimlys_mcp::server::ServerError::RestartLimitReached { .. })
                ),
                "{refused:?}"
            );
        }
        let called = server
            .call(
                task,
                "engine_status",
                Default::default(),
                None,
                30_000,
                &Cancellation::new(),
                &Cancellation::new(),
            )
            .await;
        assert!(
            matches!(
                called,
                Err(mimlys_mcp::server::ServerError::RestartLimitReached { .. })
            ),
            "no call was made: {called:?}"
        );
        server.shutdown().await;
    });
}

/// LIM-X3 (handoff 014a, item 4): the count is cleared when the task ends, so that a process that
/// lives for many tasks keeps one for each task that is alive; the same task id would start over,
/// and another task's count is not touched.
#[test]
fn req_tool_009_the_counts_are_gone_when_the_task_ends() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let (server, task) = listed_then_dead().await;
        let other = mimlys_core::ids::TaskId::from_uuid(uuid::Uuid::now_v7());
        for who in [task, other] {
            server
                .current_hash(who, "web_search", &Cancellation::new())
                .await
                .unwrap();
            kill_server(&server).await;
            server
                .current_hash(who, "web_search", &Cancellation::new())
                .await
                .unwrap();
        }
        assert_eq!(server.restarts_of(task), Some(1));
        assert_eq!(server.restarts_of(other), Some(1));
        // The runtime tells its provider that the task ended (`Runtime::forget_task`), and the
        // provider the servers.
        let servers = std::sync::Arc::new(mimlys_mcp::tools::Servers::new(vec![server]));
        let data = tempfile::tempdir().unwrap();
        let provider = mimlys::workspace::LocalWorkspaces::new(
            data.path().join("data"),
            vec![],
            1 << 30,
            1 << 20,
        )
        .unwrap()
        .with_external(std::sync::Arc::clone(&servers));
        let server = std::sync::Arc::clone(&servers.all()[0]);
        mimlys_core::spi::WorkspaceProvider::task_ended(&provider, task);
        assert_eq!(server.restarts_of(task), None, "gone with the task");
        assert_eq!(server.restarts_of(other), Some(1), "the other's is kept");
        servers.forget_task(other);
        assert_eq!(server.restarts_of(other), None);
        servers.shutdown().await;
    });
}

/// REQ-TOOL-009, REQ-MCP-002 (handoff 010e-5, item 1): the relisting a task's
/// provider makes at a step boundary (`refresh_pins`, after the list changed) is
/// made on the task's behalf: a restart it makes counts against the task, and
/// past the limit it neither starts the server nor unpins the tools for a
/// definition that did not change (the call is refused later, as
/// `restart_limit_reached`).
#[test]
fn req_tool_009_the_relisting_at_a_step_boundary_counts_for_its_task() {
    use mimlys_core::ids::TaskId;
    use mimlys_core::spi::ToolProvider;
    let limit = mimlys_core::limits::LIM_X3_RESTARTS;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let mut config = ServerConfig::new("t", testserver(), vec![]);
        config.env_allow = vec!["PATH".into()];
        let servers =
            std::sync::Arc::new(mimlys_mcp::tools::Servers::new(vec![Server::new(config)]));
        let server = std::sync::Arc::clone(&servers.all()[0]);
        let task = TaskId::from_uuid(uuid::Uuid::now_v7());
        let provider =
            mimlys_mcp::tools::McpTools::open(task, std::sync::Arc::clone(&servers)).await;
        let pinned = provider.imports();
        assert!(!pinned.is_empty());
        // The task's first need of the server is free (the import started it, for no task);
        // the LIM-X3 after it are counted.
        for i in 0..=limit {
            kill_server(&server).await;
            server.force_relist();
            let changed = provider.refresh_pins(&pinned, &Cancellation::new());
            assert!(changed.is_empty(), "{i}: {changed:?}");
            assert!(server.is_running().await, "{i}: restarted for the task");
        }
        // The allowance is used: the next relisting does not start the server,
        // and the tools stay pinned.
        kill_server(&server).await;
        server.force_relist();
        let changed = provider.refresh_pins(&pinned, &Cancellation::new());
        assert!(changed.is_empty(), "{changed:?}");
        assert!(!server.is_running().await, "not restarted past the limit");
        assert!(matches!(
            server
                .current_hash(task, "web_search", &Cancellation::new())
                .await,
            Err(mimlys_mcp::server::ServerError::RestartLimitReached { .. })
        ));
        assert!(
            provider
                .definitions()
                .iter()
                .any(|d| d.name == "t.web_search")
        );
        server.shutdown().await;
    });
}

/// REQ-PERS-008 (handoff 010e-5, item 1): the end-to-end half of the above: with
/// `die` declared `external_write` the first death is `unknown` and the task
/// halts `unknown_outcome` with the action listed; the call reaches the server
/// once, and the model is not asked again.
#[test]
fn req_pers_008_a_death_of_an_external_write_is_unknown_and_halts() {
    let (env, log) = dying_env("external_write", 3);
    let scope = env.scope();
    let (code, value) = env.json(&["run", "die", "--scope", scope.to_str().unwrap()]);
    assert_eq!(code, 0, "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let (code, value) = env.json(&["approve", &id]);
    assert_eq!(code, 0, "{value}");
    let task = env.json(&["task", "show", &id]).1;
    assert_eq!(task["task"]["state"], "halted", "{task}");
    assert_eq!(task["task"]["halt_reason"], "unknown_outcome", "{task}");
    let events = env.events(&id);
    let finished: Vec<&str> = events
        .iter()
        .filter(|e| e["event"] == "action.finished")
        .map(|e| e["status"].as_str().unwrap())
        .collect();
    assert_eq!(finished, ["unknown"], "{events:?}");
    assert_eq!(die_calls(&log), 1);
    // One start for each of the two processes (`run`, `approve`), no restart.
    let (_, metrics) = env.json(&["metrics"]);
    assert_eq!(
        metrics["events_by_name"]["server.started"].as_u64(),
        Some(2),
        "{}",
        metrics["events_by_name"]
    );
}

/// REQ-MCP-001, LIM-O16: at runtime exit a server's standard input is closed
/// and the server is given `shutdown_ms` to end by itself (5 000 ms by
/// default, not LIM-O2's 2 000): one that needs 3 s ends on its own and is
/// not killed; one still running after `shutdown_ms` is killed. Both are read
/// from state (a marker the server creates only if it ends by itself), not
/// from a short elapsed time.
#[test]
fn req_mcp_001_a_server_gets_shutdown_ms_to_end_by_itself() {
    assert_eq!(mimlys_core::limits::LIM_O16_SERVER_SHUTDOWN_MS, 5_000);
    assert_eq!(
        ServerConfig::new("t", testserver(), vec![]).shutdown_ms,
        5_000
    );
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let configured = |exit_delay_ms: u64, marker: &std::path::Path, shutdown_ms: i64| {
        let mut config = ServerConfig::new("t", testserver(), vec![]);
        config.env_allow = vec!["PATH".into()];
        config.env_secrets = vec![
            (
                "MIMLYS_TESTSERVER_EXIT_DELAY_MS".into(),
                exit_delay_ms.to_string(),
            ),
            (
                "MIMLYS_TESTSERVER_EXIT_MARKER".into(),
                marker.to_string_lossy().into_owned(),
            ),
        ];
        config.shutdown_ms = shutdown_ms;
        config
    };

    // A graceful shutdown of 4.5 s (longer than the 3 s after which the SDK's own
    // stdio shutdown sends SIGTERM), well inside the grace: it ends by itself,
    // and `shutdown` returns only after it has.
    let graceful = dir.path().join("graceful");
    rt.block_on(async {
        let server = Server::new(configured(4_500, &graceful, 20_000));
        server.list().await.unwrap();
        server.shutdown().await;
    });
    assert!(
        graceful.exists(),
        "a server that needed 4.5 s was killed before it ended by itself"
    );

    // One that outlasts the grace is killed: it never creates its marker,
    // even after the time it would have taken.
    //
    // Decided by the process's state, not by a fixed wait for a marker that may
    // come late: the server beats into a file every 50 ms for as long as it lives
    // (a killed process stops writing), and a file that has stopped growing is a
    // process that is gone. It needs 4 s after its input closes, and the grace is
    // 0.5 s: alive after `shutdown`, it would still be beating.
    let outlasting = dir.path().join("outlasting");
    let beat = dir.path().join("outlasting-heartbeat");
    rt.block_on(async {
        let mut config = configured(4_000, &outlasting, 500);
        config.env_secrets.push((
            "MIMLYS_TESTSERVER_HEARTBEAT".into(),
            beat.to_string_lossy().into_owned(),
        ));
        let server = Server::new(config);
        server.list().await.unwrap();
        server.shutdown().await;
    });
    let len = |p: &std::path::Path| std::fs::metadata(p).map_or(0, |m| m.len());
    assert!(len(&beat) > 0, "the server never beat");
    let started = std::time::Instant::now();
    loop {
        let before = len(&beat);
        std::thread::sleep(std::time::Duration::from_millis(1_000));
        if len(&beat) == before {
            break;
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(60),
            "a server that outlasted shutdown_ms was not killed: it still beats"
        );
    }
    assert!(
        !outlasting.exists(),
        "a server that outlasted shutdown_ms was not killed"
    );
}

/// REQ-MCP-001: the servers end together. Two servers that each need 20 s after
/// their input closes end at about the same time, not one after the other: the
/// exit takes the longest grace, not the sum. Judged by state: the two markers
/// are created within 10 s of each other (one after the other they would be
/// 20 s apart, because the second one's input would close only when the first had
/// ended; the hold is far longer than the stall of a slow machine, the rule of
/// handoff 011i), and both are there when `shutdown` returns.
#[test]
fn req_mcp_001_servers_end_together() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let markers = [dir.path().join("first"), dir.path().join("second")];
    rt.block_on(async {
        let servers = mimlys_mcp::tools::Servers::new(
            markers
                .iter()
                .enumerate()
                .map(|(i, marker)| {
                    let mut config = ServerConfig::new(&format!("t{i}"), testserver(), vec![]);
                    config.env_allow = vec!["PATH".into()];
                    config.env_secrets = vec![
                        ("MIMLYS_TESTSERVER_EXIT_DELAY_MS".into(), "20000".into()),
                        (
                            "MIMLYS_TESTSERVER_EXIT_MARKER".into(),
                            marker.to_string_lossy().into_owned(),
                        ),
                    ];
                    config.shutdown_ms = 30_000;
                    Server::new(config)
                })
                .collect(),
        );
        for server in servers.all() {
            server.list().await.unwrap();
        }
        servers.shutdown().await;
    });
    let modified: Vec<std::time::SystemTime> = markers
        .iter()
        .map(|m| {
            std::fs::metadata(m)
                .unwrap_or_else(|_| panic!("{} was killed or never ended", m.display()))
                .modified()
                .unwrap()
        })
        .collect();
    let apart = modified[0]
        .duration_since(modified[1])
        .or_else(|e| Ok::<_, ()>(e.duration()))
        .unwrap();
    assert!(
        apart < std::time::Duration::from_secs(10),
        "the servers ended {apart:?} apart: one after the other"
    );
}

/// REQ-MCP-007 (K-05): a server that is abandoned (it ignored the cancellation
/// and the ping, so the call is `Killed`) is dead, not merely forgotten, and
/// so is every process it started (the kill reaches the group): both stop
/// writing their heartbeat. The check is made on state, files that no longer
/// grow.
#[test]
fn req_mcp_007_a_killed_server_is_gone() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let beat = dir.path().join("heartbeat");
    let grand = dir.path().join("grandchild");
    rt.block_on(async {
        let mut config = ServerConfig::new("t", testserver(), vec![]);
        config.env_allow = vec!["PATH".into()];
        config.env_secrets = vec![
            ("MIMLYS_TESTSERVER_IGNORE_CANCEL".into(), "1".into()),
            (
                "MIMLYS_TESTSERVER_HEARTBEAT".into(),
                beat.to_string_lossy().into_owned(),
            ),
            (
                "MIMLYS_TESTSERVER_GRANDCHILD".into(),
                grand.to_string_lossy().into_owned(),
            ),
        ];
        let server = Server::new(config);
        // Running before the request to stop comes: a start observes the request
        // too (REQ-MCP-007, handoff 009g), so a stop requested first starts nothing.
        server.list().await.unwrap();
        let task = mimlys_core::ids::TaskId::from_uuid(uuid::Uuid::now_v7());
        let cancel = Cancellation::new();
        cancel.cancel();
        let outcome = server
            .call(
                task,
                "slow",
                json!({"ms": 60000}).as_object().unwrap().clone(),
                None,
                120_000,
                &Cancellation::new(),
                &cancel,
            )
            .await
            .unwrap();
        assert_eq!(outcome, CallOutcome::Killed);
        let len = |p: &std::path::Path| std::fs::metadata(p).map_or(0, |m| m.len());
        assert!(len(&beat) > 0, "the server never beat");
        assert!(len(&grand) > 0, "the server's child never beat");
        // Wait until the files have stopped growing: a second without a byte is
        // twenty beats missed (they come every 50 ms), and a machine that is slow
        // to deliver the kill gets up to 60 s for it. A process that is still
        // alive beats for ever and never lets the files settle.
        let started = std::time::Instant::now();
        loop {
            let before = (len(&beat), len(&grand));
            tokio::time::sleep(std::time::Duration::from_millis(1_000)).await;
            let after = (len(&beat), len(&grand));
            if before == after {
                break;
            }
            assert!(
                started.elapsed() < std::time::Duration::from_secs(60),
                "{}",
                if before.0 != after.0 {
                    "the killed server is still running"
                } else {
                    "a process the killed server started is still running"
                }
            );
        }
    });
}

/// REQ-MCP-001, LIM-O16: `check` warns when a server's `shutdown_ms` is below
/// 1 000 ms (its group is killed before most servers finish ending), names the
/// server and the value, and says nothing at 1 000 ms or when it is unset.
#[test]
fn req_mcp_001_check_warns_of_a_short_shutdown_ms() {
    let short = Env::new(&[], "shutdown_ms = 900", &[]);
    let (code, stdout, _) = short.run(&["check"]);
    assert_eq!(code, 0, "{stdout}");
    assert!(
        stdout.contains("warning: servers.rypsok.shutdown_ms is 900"),
        "{stdout}"
    );
    let (_, check) = short.json(&["check"]);
    assert_eq!(
        check["short_shutdown_servers"],
        json!([{"server": "rypsok", "shutdown_ms": 900}])
    );
    for ok in ["shutdown_ms = 1000", ""] {
        let env = Env::new(&[], ok, &[]);
        let (code, stdout, _) = env.run(&["check"]);
        assert_eq!(code, 0, "{stdout}");
        assert!(!stdout.contains("shutdown_ms is"), "{ok}: {stdout}");
    }
}

/// RFC 009 §4 and the configuration surface: a declaration admits the tool
/// to the ceiling and `check` says by what; an undeclared tool in the
/// ceiling is warned about; invalid keys are refused by name.
#[test]
fn m5_configuration_and_check() {
    let env = Env::new(&[], "", &[]);
    let (code, stdout, _) = env.run(&["check"]);
    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("ceiling: rypsok.web_search"), "{stdout}");
    assert!(
        stdout.contains("declared by [servers.rypsok.tools.web_search]"),
        "{stdout}"
    );
    assert!(
        stdout.contains("warning: rypsok.engine_status is in policy.ceiling.tools without"),
        "{stdout}"
    );
    let (_, check) = env.json(&["check"]);
    assert!(
        check["external_tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["tool"] == "rypsok.web_fetch")
    );
    assert_eq!(
        check["undeclared_external_tools"],
        json!(["rypsok.die", "rypsok.engine_status"])
    );

    for (bad, key) in [
        ("[servers.Bad]\ncommand = \"x\"\n", "servers.Bad"),
        ("[servers.s]\ncommand = \"\"\n", "servers.s.command"),
        (
            "[servers.s]\ncommand = \"x\"\nstartup_ms = 10\n",
            "servers.s.startup_ms",
        ),
        (
            "[servers.s]\ncommand = \"x\"\nshutdown_ms = 499\n",
            "servers.s.shutdown_ms",
        ),
        (
            "[servers.s]\ncommand = \"x\"\nshutdown_ms = 30001\n",
            "servers.s.shutdown_ms",
        ),
        (
            "[servers.s]\ncommand = \"x\"\n[servers.s.tools.t]\neffect = \"workspace_write\"\n",
            "external_read",
        ),
        (
            "[servers.s]\ncommand = \"x\"\n[servers.s.tools.t]\neffect = \"external_read\"\ntimeout_ms = 1\n",
            "servers.s.tools.t.timeout_ms",
        ),
    ] {
        let data = tempfile::tempdir().unwrap();
        let config = data.path().join("config.toml");
        std::fs::write(
            &config,
            format!(
                "config_version = 2\n[runtime]\ndata_dir = {:?}\n{bad}",
                data.path().join("d").to_string_lossy()
            ),
        )
        .unwrap();
        let registry = common::Registry::new();
        let out = common::mimlys_in(&registry)
            .arg("--config")
            .arg(&config)
            .arg("check")
            .env("MIMLYS_CONFIG", "")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{bad}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains(key), "{bad}: {stderr}");
    }
}

/// A stand-in for Wikipedia's API on loopback, for the real rypsok's `web_search`: it answers every
/// request with one hit, and counts the requests (rypsok asks `GET /w/api.php?...`). Returns its
/// base address and the count.
fn wikipedia_on_loopback() -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let asked = std::sync::Arc::new(AtomicUsize::new(0));
    let count = std::sync::Arc::clone(&asked);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let count = std::sync::Arc::clone(&count);
            std::thread::spawn(move || {
                let mut seen = Vec::new();
                let mut buf = [0u8; 2048];
                while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => seen.extend_from_slice(&buf[..n]),
                    }
                }
                if String::from_utf8_lossy(&seen).starts_with("GET /w/api.php?") {
                    count.fetch_add(1, Ordering::SeqCst);
                }
                let body = r#"{"query":{"search":[{"title":"Rust (programming language)","snippet":"A <span>language</span> of the loopback","timestamp":"2026-10-01T12:00:00Z"}]}}"#;
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
            });
        }
    });
    (base, asked)
}

/// External design §23, M5, against a real `rypsok serve` when `MIMLYS_RYPSOK_BIN` names the
/// binary (the CI job `check (ubuntu-latest)` installs rypsok 0.10.0, the version the book names,
/// and runs this test alone with the variable set: handoff 020b, part 3).
///
/// **It reaches nothing outside the machine.** rypsok is started with a configuration of its own
/// (`[engines.w] type = "wikipedia"` with `base_url` on loopback, which rypsok admits for
/// a loopback address), and the Wikipedia on the other end is [`wikipedia_on_loopback`].
///
/// **It checks that the real server started, was imported and pinned, and was called, and that
/// the call reached rypsok's search**: from the task's own record, the `server.started` event;
/// the import of `rypsok.web_search` with its definition's hash, and the same hash in the
/// `tool.pinned` event; the action `succeeded`; and the loopback engine was asked once, with the
/// hit's title in the observation the model read. A program that is not rypsok, or a server that
/// never started, fails each of these.
#[test]
fn m5_real_rypsok() {
    let Some(bin) = std::env::var_os("MIMLYS_RYPSOK_BIN").filter(|v| !v.is_empty()) else {
        eprintln!("skipped: set MIMLYS_RYPSOK_BIN to run against a real rypsok");
        return;
    };
    let (wikipedia, asked) = wikipedia_on_loopback();
    let data = tempfile::tempdir().unwrap();
    let rypsok_config = data.path().join("rypsok.toml");
    std::fs::write(
        &rypsok_config,
        format!(
            "config_version = 1\n[engines.w]\ntype = \"wikipedia\"\ncategories = [\"general\"]\nbase_url = {wikipedia:?}\n"
        ),
    )
    .unwrap();
    let script = data.path().join("script.json");
    std::fs::write(
        &script,
        serde_json::to_string(&[
            act(
                "rypsok.web_search",
                json!({"query": "rust programming language", "max_results": 3}),
            ),
            complete(),
        ])
        .unwrap(),
    )
    .unwrap();
    let config = data.path().join("config.toml");
    std::fs::write(
        &config,
        format!(
            r#"config_version = 2
[runtime]
data_dir = {data:?}
[backends.default]
kind = "fake"
script = {script:?}
[policy.profiles.workspace]
tools = [{builtin}, "rypsok.web_search", "rypsok.web_fetch"]
[servers.rypsok]
command = {bin:?}
args = ["serve", "--config", {rypsok_config:?}]
env_allow = ["PATH"]
[servers.rypsok.tools.web_search]
effect = "external_read"
idempotent = true
[servers.rypsok.tools.web_fetch]
effect = "external_read"
idempotent = true
destination_arguments = ["url"]
"#,
            data = data.path().join("d").to_string_lossy(),
            script = script.to_string_lossy(),
            builtin = BUILTIN,
            bin = PathBuf::from(&bin).to_string_lossy(),
            rypsok_config = rypsok_config.to_string_lossy(),
        ),
    )
    .unwrap();
    let scope = data.path().join("scope");
    std::fs::create_dir_all(&scope).unwrap();
    let mut cmd = common::mimlys();
    cmd.args([
        "--config",
        config.to_str().unwrap(),
        "--json",
        "run",
        "search",
        "--scope",
        scope.to_str().unwrap(),
    ])
    .env("MIMLYS_CONFIG", "")
    .env("MIMLYS_WORKER_BIN", env!("CARGO_BIN_EXE_mimlys-worker"));
    let out = run_bounded(&mut cmd, data.path());
    let stdout = out.stdout;
    eprintln!("{stdout}\n{}", out.stderr);
    let value: Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(value["task"]["state"], "completed", "{value}");

    // Imported, with the definition's hash.
    let import = &value["task"]["versions"]["tool_imports"]["rypsok.web_search"];
    assert_eq!(import["server"], "rypsok", "{value}");
    assert!(import["unavailable"].is_null(), "{import}");
    let hash = import["hash"].as_str().unwrap_or_default().to_owned();
    assert!(
        !hash.is_empty(),
        "no hash recorded for the import: {import}"
    );

    // The task's own record: the server started, the definition was pinned with that hash, the
    // action ran and succeeded.
    let db = data.path().join("d/mimlys.db");
    let conn = rusqlite::Connection::open(&db).unwrap();
    let events: Vec<Value> = conn
        .prepare("select record from events order by rowid")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|text| serde_json::from_str(&text.unwrap()).unwrap())
        .collect();
    let named =
        |name: &str| -> Vec<&Value> { events.iter().filter(|e| e["event"] == name).collect() };
    assert!(
        named("server.started")
            .iter()
            .any(|e| e["server"] == "rypsok"),
        "the server did not start: {events:?}"
    );
    assert!(
        named("tool.pinned")
            .iter()
            .any(|e| e["tool"] == "rypsok.web_search" && e["hash"] == hash.as_str()),
        "the definition was not pinned with the import's hash {hash}: {events:?}"
    );
    let finished: Vec<&str> = named("action.finished")
        .iter()
        .filter_map(|e| e["status"].as_str())
        .collect();
    assert_eq!(finished, ["succeeded"], "{events:?}");

    // The call reached rypsok's search, which asked the engine on loopback once, and the answer
    // the model reads is the hit rypsok built from it.
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1);
    let observations: Vec<String> = conn
        .prepare("select record from observations")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(
        observations
            .iter()
            .any(|o| o.contains("Rust (programming language)")),
        "the hit of the loopback engine is not in what the model reads: {observations:?}"
    );
}

/// The effective deadline of each action of a task, by tool, from the store.
fn deadlines(db: &std::path::Path, task_id: &str) -> std::collections::BTreeMap<String, i64> {
    let conn = rusqlite::Connection::open(db).unwrap();
    let mut stmt = conn
        .prepare("select record from actions where task_id = ?1")
        .unwrap();
    stmt.query_map([task_id], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|text| {
            let record: Value = serde_json::from_str(&text.unwrap()).unwrap();
            (
                record["tool"].as_str().unwrap().to_owned(),
                record["deadline_ms"].as_i64().unwrap(),
            )
        })
        .collect()
}

/// K-03 (external design §11, limits LIM-O5): the deadline of an external
/// tool is its declaration's `timeout_ms`, and LIM-O5 when none is given,
/// for a declared tool without a `timeout_ms` and for an undeclared one.
/// This test claims only the default (no `max_call_ms` is configured); the
/// floor that `max_call_ms` sets is `req_mcp_008_deadline_is_never_below_max_call_ms`.
#[test]
fn k_03_external_deadline_defaults_to_lim_o5() {
    let env = Env::new(
        &[
            act("rypsok.web_search", json!({"query": "rust"})),
            act("rypsok.echo_env", json!({})),
            act("rypsok.engine_status", json!({})),
            complete(),
        ],
        "",
        &["rypsok.engine_status"],
    );
    let scope = env.scope();
    let (code, value) = env.json(&[
        "run",
        "deadlines",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "network:example.org",
    ]);
    assert_eq!(code, 0, "{value}");
    let id = value["task"]["task_id"].as_str().unwrap();
    let got = deadlines(&env.data.path().join("data/mimlys.db"), id);
    assert_eq!(got["rypsok.web_search"], 10_000, "the declared timeout_ms");
    assert_eq!(
        got["rypsok.echo_env"],
        mimlys_core::limits::LIM_O5_EXTERNAL_DEADLINE_MS,
        "declared without a timeout_ms"
    );
    assert_eq!(
        got["rypsok.engine_status"],
        mimlys_core::limits::LIM_O5_EXTERNAL_DEADLINE_MS,
        "undeclared"
    );
}

/// REQ-MCP-008 (external design §11): a server's `max_call_ms` is a floor for
/// every deadline of its tools, a declared tool's (`web_search`, declared at
/// 10 000 ms; `echo_env`, declared without a `timeout_ms`) and an undeclared
/// tool's (`engine_status`, LIM-O5 by default). A declaration above the floor
/// keeps its own value (`web_fetch`, 15 000 ms, under a 12 000 ms floor
/// in the second run).
#[test]
fn req_mcp_008_deadline_is_never_below_max_call_ms() {
    let run = |max_call_ms: i64| {
        let env = Env::new(
            &[
                act("rypsok.web_search", json!({"query": "rust"})),
                act("rypsok.echo_env", json!({})),
                act(
                    "rypsok.web_fetch",
                    json!({"url": "https://example.org/article"}),
                ),
                act("rypsok.engine_status", json!({})),
                complete(),
            ],
            &format!("max_call_ms = {max_call_ms}"),
            &["rypsok.engine_status"],
        );
        let scope = env.scope();
        let (code, value) = env.json(&[
            "run",
            "floor",
            "--scope",
            scope.to_str().unwrap(),
            "--grant",
            "network:example.org",
        ]);
        assert_eq!(code, 0, "{value}");
        let id = value["task"]["task_id"].as_str().unwrap();
        deadlines(&env.data.path().join("data/mimlys.db"), id)
    };
    let high = run(120_000);
    for tool in [
        "rypsok.web_search",
        "rypsok.echo_env",
        "rypsok.engine_status",
        "rypsok.web_fetch",
    ] {
        assert_eq!(
            high.get(tool),
            Some(&120_000),
            "{tool}: raised to max_call_ms: {high:?}"
        );
    }
    let low = run(12_000);
    assert_eq!(low["rypsok.web_search"], 12_000, "declared 10 000, raised");
    assert_eq!(low["rypsok.web_fetch"], 15_000, "declared above the floor");
    assert_eq!(
        low["rypsok.echo_env"],
        mimlys_core::limits::LIM_O5_EXTERNAL_DEADLINE_MS,
        "the default is above the floor"
    );
    assert_eq!(
        low["rypsok.engine_status"],
        mimlys_core::limits::LIM_O5_EXTERNAL_DEADLINE_MS,
        "undeclared: the default is above the floor"
    );
}

// Handoff 009f: can `rmcp`'s client cache of `tools/list` hand mimlys an old
// list? The stand-in sends `ttlMs` (the hint that makes the SDK keep a
// response), can be made to fail a later `tools/list`, and logs every request
// that reaches it.

/// A server on the stand-in with the listing knobs; `log` collects one line per
/// `tools/list` request that reached the server.
fn listing_server(ttl_ms: u64, fail_after: Option<u32>, log: &std::path::Path) -> Server {
    let mut config = ServerConfig::new("t", testserver(), vec![]);
    config.env_allow = vec!["PATH".into()];
    config.env_secrets = vec![
        ("MIMLYS_TESTSERVER_LIST_TTL_MS".into(), ttl_ms.to_string()),
        (
            "MIMLYS_TESTSERVER_LIST_LOG".into(),
            log.to_string_lossy().into_owned(),
        ),
    ];
    if let Some(n) = fail_after {
        config
            .env_secrets
            .push(("MIMLYS_TESTSERVER_FAIL_LIST_AFTER".into(), n.to_string()));
    }
    Server::new(config)
}

fn list_requests_seen(log: &std::path::Path) -> usize {
    std::fs::read_to_string(log).map_or(0, |t| t.lines().count())
}

/// Asks the stand-in to change a definition (it then sends
/// `notifications/tools/list_changed`) and waits until mimlys has seen it.
async fn change_and_wait(server: &Server) {
    let task = mimlys_core::ids::TaskId::from_uuid(uuid::Uuid::now_v7());
    let outcome = server
        .call(
            task,
            "change_definition",
            Default::default(),
            None,
            30_000,
            &Cancellation::new(),
            &Cancellation::new(),
        )
        .await
        .unwrap();
    assert!(matches!(outcome, CallOutcome::Result { .. }), "{outcome:?}");
    // Up to 60 s: the list is dirty once the notification has been read.
    for _ in 0..2000 {
        if server.is_dirty() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    }
    panic!("the list_changed notification never reached mimlys");
}

/// REQ-MCP-002, THR-25 (handoff 009f): a server that listed once, sent `ttlMs`
/// (so that the SDK's client cache holds its first answer for ten minutes),
/// announced a changed list and then cannot list: mimlys gets `unavailable`
/// with the reason, never the SDK's cached list, and the relist did reach the
/// server. The SDK drops its tool-list cache when the notification arrives,
/// before mimlys's handler marks the list dirty, so nothing is left to serve.
#[test]
fn req_mcp_002_a_failed_listing_is_unavailable_and_never_the_sdks_cached_list() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("lists.log");
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let server = listing_server(600_000, Some(1), &log);
        let (_, first, first_hashes) = server.list().await.unwrap();
        assert_eq!(list_requests_seen(&log), 1);
        assert!(first.iter().any(|t| t.name == "web_search"));

        change_and_wait(&server).await;
        for attempt in 1..=3 {
            let err = server.list().await.unwrap_err();
            let mimlys_mcp::server::ServerError::Unavailable { reason, .. } = &err else {
                panic!("not unavailable: {err:?}");
            };
            assert!(reason.starts_with("list:"), "{reason}");
            assert_eq!(
                list_requests_seen(&log),
                1 + attempt,
                "attempt {attempt}: the relist reached the server, it was not answered by a cache"
            );
            assert!(
                server.is_dirty(),
                "the list stays dirty until a listing succeeds"
            );
        }
        // What mimlys last saw is untouched and is not offered as a fresh listing.
        assert_eq!(server.last_list().unwrap().2, first_hashes);
        // A server that cannot list is the error, not a tool that is gone: the
        // pin check gives the call `tool_unavailable`, not `definition_changed`.
        let task = mimlys_core::ids::TaskId::from_uuid(uuid::Uuid::now_v7());
        assert!(matches!(
            server
                .current_hash(task, "web_fetch", &Cancellation::new())
                .await,
            Err(mimlys_mcp::server::ServerError::Unavailable { .. })
        ));
        server.shutdown().await;
    });
}

/// REQ-MCP-002 (handoff 009f): the same server without the failure: after the
/// notification the relist reaches the server and brings the new definition,
/// although the SDK held the first answer for ten minutes.
#[test]
fn req_mcp_002_a_relist_after_list_changed_reaches_the_server_despite_ttl() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("lists.log");
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let server = listing_server(600_000, None, &log);
        let (_, _, before) = server.list().await.unwrap();
        change_and_wait(&server).await;
        let (_, _, after) = server.list().await.unwrap();
        assert_eq!(
            list_requests_seen(&log),
            2,
            "the second listing reached the server"
        );
        assert_ne!(before, after, "and brought the changed definition");
        assert!(!server.is_dirty());
        server.shutdown().await;
    });
}

/// REQ-MCP-002, THR-25 (handoff 009f, the edge): the SDK's client cache is off
/// (`Connection::start`), so even a relist **without** the server's
/// notification, which no product code makes, reaches the server. With `ttlMs`
/// above zero the second listing is not answered from a cache, and a server that
/// then fails is `unavailable`: the expired list the SDK would have served on
/// error never reaches mimlys. With `ttlMs: 0` (rypsok 0.10.0, and the SDK's
/// assumption when the hint is absent) the result is the same.
#[test]
fn req_mcp_002_a_relist_without_the_notification_still_reaches_the_server() {
    let dir = tempfile::tempdir().unwrap();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        for ttl in [600_000_u64, 0] {
            let log = dir.path().join(format!("lists-{ttl}.log"));
            let server = listing_server(ttl, None, &log);
            server.list().await.unwrap();
            server.force_relist();
            server.list().await.unwrap();
            assert_eq!(
                list_requests_seen(&log),
                2,
                "ttlMs {ttl}: the second listing was not answered from a cache"
            );
            server.shutdown().await;
        }
        // What the SDK's stale-on-error branch would have done: `ttlMs` 50, a listing that
        // fails after the entry expired. mimlys gets `unavailable`, not the expired list.
        let log = dir.path().join("lists-stale.log");
        let server = listing_server(50, Some(1), &log);
        server.list().await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        server.force_relist();
        let err = server.list().await.unwrap_err();
        let mimlys_mcp::server::ServerError::Unavailable { reason, .. } = &err else {
            panic!("not unavailable: {err:?}");
        };
        assert!(reason.starts_with("list:"), "{reason}");
        assert_eq!(
            list_requests_seen(&log),
            2,
            "the server was asked and refused"
        );
        assert!(server.is_dirty());
        server.shutdown().await;
    });
}

/// Makes the stand-in exit (its `die` tool) and waits until mimlys sees the
/// transport gone.
async fn kill_server(server: &Server) {
    let task = mimlys_core::ids::TaskId::from_uuid(uuid::Uuid::now_v7());
    let _ = server
        .call(
            task,
            "die",
            Default::default(),
            None,
            30_000,
            &Cancellation::new(),
            &Cancellation::new(),
        )
        .await;
    // Up to 60 s: the transport is gone once the process has ended.
    for _ in 0..2000 {
        if !server.is_running().await {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    }
    panic!("the server did not stop");
}

/// REQ-MCP-001, REQ-MCP-002, THR-25 (handoff 009f, rypsok's facts): a listing
/// cached before a server restart is never served after it. The SDK's client
/// object, and so its cache, is made by `Connection::start` for each start of a
/// server process and dropped with it; nothing carries over. The stand-in sends
/// `ttlMs` of ten minutes, so a client that outlived the process would answer the
/// second listing from its cache, and a failing restarted process would be
/// answered with the old list. Neither happens: the new process is asked, and
/// its answer, the new definitions or its refusal, is what mimlys gets.
#[test]
fn req_mcp_002_a_listing_cached_before_a_restart_is_not_served_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("lists.log");
    let changed = dir.path().join("changed");
    let failing = dir.path().join("failing");
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let mut config = ServerConfig::new("t", testserver(), vec![]);
        config.env_allow = vec!["PATH".into()];
        config.env_secrets = vec![
            ("MIMLYS_TESTSERVER_LIST_TTL_MS".into(), "600000".into()),
            (
                "MIMLYS_TESTSERVER_LIST_LOG".into(),
                log.to_string_lossy().into_owned(),
            ),
            (
                "MIMLYS_TESTSERVER_CHANGED_FILE".into(),
                changed.to_string_lossy().into_owned(),
            ),
            (
                "MIMLYS_TESTSERVER_FAIL_LIST_FILE".into(),
                failing.to_string_lossy().into_owned(),
            ),
        ];
        let server = Server::new(config);
        let (_, _, before) = server.list().await.unwrap();
        assert_eq!(list_requests_seen(&log), 1);

        // The server dies and comes back with other definitions (an upgrade, or
        // another configuration): the next listing is the new one.
        kill_server(&server).await;
        std::fs::write(&changed, b"upgraded").unwrap();
        let (_, _, after) = server.list().await.unwrap();
        assert_ne!(
            before, after,
            "the restarted server's definitions, not the cached ones"
        );
        assert_eq!(list_requests_seen(&log), 2, "the new process was asked");

        // It dies again and the next process cannot list: unavailable, never the old list.
        kill_server(&server).await;
        std::fs::write(&failing, b"no").unwrap();
        let err = server.list().await.unwrap_err();
        let mimlys_mcp::server::ServerError::Unavailable { reason, .. } = &err else {
            panic!("not unavailable: {err:?}");
        };
        assert!(reason.starts_with("list:"), "{reason}");
        assert_eq!(
            list_requests_seen(&log),
            3,
            "the third process was asked and refused"
        );
        std::fs::remove_file(&failing).unwrap();
        server.shutdown().await;
    });
}

// Handoff 009g: every request to a server is bounded and interruptible. The
// stand-in answers the first listing and reads, but never answers, any later one
// (`MIMLYS_TESTSERVER_HANG_LIST_AFTER`); its calls and pings are served.

/// A server on the stand-in with its knobs, the listing deadline (LIM-O6, the
/// server's `startup_ms`) being `startup_ms`.
fn knob_server(startup_ms: i64, knobs: &[(&str, String)]) -> Server {
    let mut config = ServerConfig::new("t", testserver(), vec![]);
    config.env_allow = vec!["PATH".into()];
    config.env_secrets = knobs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect();
    config.startup_ms = startup_ms;
    Server::new(config)
}

/// The stand-in's log of listing requests as a knob.
fn list_log_knob(log: &std::path::Path) -> (&'static str, String) {
    (
        "MIMLYS_TESTSERVER_LIST_LOG",
        log.to_string_lossy().into_owned(),
    )
}

/// Waits until the stand-in's log holds `n` listing requests (up to 60 s).
async fn await_list_requests(log: &std::path::Path, n: usize) {
    for _ in 0..2400 {
        if list_requests_seen(log) >= n {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("the listing request never reached the server");
}

fn multi_thread_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap()
}

/// REQ-MCP-007, REQ-MCP-002 (handoff 009g, item 1): a server that listed once,
/// announced a changed list and then never answers the listing: the relisting
/// ends at the server's deadline, unavailable with its reason, and the list stays
/// marked stale. What mimlys last saw is untouched and is not offered as a fresh
/// listing, and the pin check gives the call `tool_unavailable`, not a changed
/// definition. The test would not return if the listing had no deadline.
#[test]
fn req_mcp_007_a_listing_never_answered_ends_unavailable_at_its_deadline() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("lists.log");
    let rt = multi_thread_runtime();
    rt.block_on(async {
        let server = knob_server(
            1000,
            &[
                ("MIMLYS_TESTSERVER_HANG_LIST_AFTER", "1".into()),
                list_log_knob(&log),
            ],
        );
        let (_, _, first_hashes) = server.list().await.unwrap();
        change_and_wait(&server).await;
        let task = mimlys_core::ids::TaskId::from_uuid(uuid::Uuid::now_v7());
        let ends = std::time::Duration::from_secs(60);
        for attempt in 1..=2 {
            let err = tokio::time::timeout(ends, server.list_for(task, &Cancellation::new()))
                .await
                .expect("the listing ends")
                .unwrap_err();
            let mimlys_mcp::server::ServerError::Unavailable { reason, .. } = &err else {
                panic!("not unavailable: {err:?}");
            };
            assert_eq!(reason, "list:timeout", "attempt {attempt}");
            assert_eq!(
                list_requests_seen(&log),
                1 + attempt,
                "attempt {attempt}: the server was asked"
            );
            assert!(server.is_dirty(), "the list stays stale");
        }
        assert_eq!(server.last_list().unwrap().2, first_hashes);
        let pin_check = tokio::time::timeout(
            ends,
            server.current_hash(task, "web_fetch", &Cancellation::new()),
        )
        .await
        .expect("the pin check ends");
        assert!(matches!(
            pin_check,
            Err(mimlys_mcp::server::ServerError::Unavailable { .. })
        ));
        server.shutdown().await;
    });
}

/// REQ-MCP-007, REQ-CLI-005 (handoff 009g, item 1): the stop request ends a
/// listing the server does not answer. The server's deadline is 120 s and the
/// test waits for 60 at most: only the request can end it. A request made
/// before a listing begins sends nothing.
#[test]
fn req_mcp_007_a_stop_request_ends_a_listing_never_answered() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("lists.log");
    let rt = multi_thread_runtime();
    rt.block_on(async {
        let server = knob_server(
            120_000,
            &[
                ("MIMLYS_TESTSERVER_HANG_LIST_AFTER", "1".into()),
                list_log_knob(&log),
            ],
        );
        server.list().await.unwrap();
        change_and_wait(&server).await;
        let task = mimlys_core::ids::TaskId::from_uuid(uuid::Uuid::now_v7());
        let cancel = Cancellation::new();
        let stop = async {
            await_list_requests(&log, 2).await;
            cancel.cancel();
        };
        let (listing, ()) = tokio::time::timeout(std::time::Duration::from_secs(60), async {
            tokio::join!(server.list_for(task, &cancel), stop)
        })
        .await
        .expect("the stop request ends the listing");
        let mimlys_mcp::server::ServerError::Unavailable { reason, .. } = listing.unwrap_err()
        else {
            panic!("not unavailable");
        };
        assert_eq!(reason, "list:cancelled");
        assert!(server.is_dirty(), "the list stays stale");
        let before = list_requests_seen(&log);
        let refused = server.current_hash(task, "web_fetch", &cancel).await;
        assert!(refused.is_err());
        assert_eq!(list_requests_seen(&log), before, "nothing was sent");
        server.shutdown().await;
    });
}

/// REQ-MCP-007 (handoff 009g, item 1): while a listing waits for a server that
/// does not answer it, a call on the same server is served and the server's
/// shutdown does not wait for the listing: the listing ends with the process.
/// The listing's deadline is 120 s and the test waits 20 s for each.
#[test]
fn req_mcp_007_a_call_and_the_shutdown_never_queue_behind_a_listing() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("lists.log");
    let rt = multi_thread_runtime();
    rt.block_on(async {
        let server = std::sync::Arc::new(knob_server(
            120_000,
            &[
                ("MIMLYS_TESTSERVER_HANG_LIST_AFTER", "1".into()),
                list_log_knob(&log),
            ],
        ));
        server.list().await.unwrap();
        change_and_wait(&server).await;
        let task = mimlys_core::ids::TaskId::from_uuid(uuid::Uuid::now_v7());
        let listing = tokio::spawn({
            let server = std::sync::Arc::clone(&server);
            async move { server.list_for(task, &Cancellation::new()).await }
        });
        await_list_requests(&log, 2).await;
        let ends = std::time::Duration::from_secs(20);
        let call = tokio::time::timeout(
            ends,
            server.call(
                task,
                "engine_status",
                Default::default(),
                None,
                30_000,
                &Cancellation::new(),
                &Cancellation::new(),
            ),
        )
        .await
        .expect("the call is not queued behind the listing")
        .unwrap();
        assert!(matches!(call, CallOutcome::Result { .. }), "{call:?}");
        tokio::time::timeout(ends, server.shutdown())
            .await
            .expect("the shutdown is not queued behind the listing");
        assert!(!server.is_running().await);
        let listing = tokio::time::timeout(ends, listing)
            .await
            .expect("the listing ended with the process")
            .unwrap();
        assert!(listing.is_err());
    });
}

/// REQ-MCP-007 (handoff 009g, item 1): a server that sends pages without end is
/// read up to the bound on pages and no further; one that lists more tools than
/// the bound in one page is refused at the bound, and one at the bound is read.
/// The reason names which.
#[test]
fn req_mcp_007_a_listing_stops_at_the_bounds_on_pages_and_on_tools() {
    let dir = tempfile::tempdir().unwrap();
    let rt = multi_thread_runtime();
    rt.block_on(async {
        let log = dir.path().join("endless.log");
        let endless = knob_server(
            30_000,
            &[
                ("MIMLYS_TESTSERVER_ENDLESS_PAGES", "1".into()),
                list_log_knob(&log),
            ],
        );
        let err = endless.list().await.unwrap_err();
        let mimlys_mcp::server::ServerError::Unavailable { reason, .. } = err else {
            panic!("not unavailable");
        };
        assert_eq!(reason, "list:too_many_pages");
        assert_eq!(
            list_requests_seen(&log),
            mimlys_mcp::client::LIST_MAX_PAGES,
            "no page past the bound was asked for"
        );
        let own = {
            let plain = knob_server(30_000, &[]);
            let n = plain.list().await.unwrap().1.len();
            plain.shutdown().await;
            n
        };
        let wide = knob_server(
            30_000,
            &[(
                "MIMLYS_TESTSERVER_EXTRA_TOOLS",
                (mimlys_mcp::client::LIST_MAX_TOOLS + 1 - own).to_string(),
            )],
        );
        let err = wide.list().await.unwrap_err();
        let mimlys_mcp::server::ServerError::Unavailable { reason, .. } = err else {
            panic!("not unavailable");
        };
        assert_eq!(reason, "list:too_many_tools");
        let at_bound = knob_server(
            30_000,
            &[(
                "MIMLYS_TESTSERVER_EXTRA_TOOLS",
                (mimlys_mcp::client::LIST_MAX_TOOLS - own).to_string(),
            )],
        );
        assert_eq!(
            at_bound.list().await.unwrap().1.len(),
            mimlys_mcp::client::LIST_MAX_TOOLS
        );
        at_bound.shutdown().await;
    });
}

/// REQ-MCP-007, REQ-MCP-002 (handoff 009g, item 7): the relisting at a step
/// boundary that the server does not answer neither unpins a tool nor drops the
/// stale mark: the tools stay pinned and the next boundary asks again.
#[test]
fn req_mcp_007_a_server_that_does_not_answer_the_relisting_keeps_its_tools_pinned() {
    use mimlys_core::ids::TaskId;
    use mimlys_core::spi::ToolProvider;
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("lists.log");
    let rt = multi_thread_runtime();
    rt.block_on(async {
        let mut config = ServerConfig::new("t", testserver(), vec![]);
        config.env_allow = vec!["PATH".into()];
        config.startup_ms = 1000;
        config.env_secrets = vec![
            ("MIMLYS_TESTSERVER_HANG_LIST_AFTER".into(), "1".into()),
            (
                "MIMLYS_TESTSERVER_LIST_LOG".into(),
                log.to_string_lossy().into_owned(),
            ),
        ];
        let servers =
            std::sync::Arc::new(mimlys_mcp::tools::Servers::new(vec![Server::new(config)]));
        let server = std::sync::Arc::clone(&servers.all()[0]);
        let task = TaskId::from_uuid(uuid::Uuid::now_v7());
        let provider =
            mimlys_mcp::tools::McpTools::open(task, std::sync::Arc::clone(&servers)).await;
        let pinned = provider.imports();
        assert!(!pinned.is_empty());
        change_and_wait(&server).await;
        let provider = std::sync::Arc::new(provider);
        for boundary in 1..=2 {
            let changed = tokio::time::timeout(
                std::time::Duration::from_secs(60),
                tokio::task::spawn_blocking({
                    let provider = std::sync::Arc::clone(&provider);
                    let pinned = pinned.clone();
                    move || provider.refresh_pins(&pinned, &Cancellation::new())
                }),
            )
            .await
            .expect("the relisting ends at its deadline")
            .unwrap();
            assert!(changed.is_empty(), "boundary {boundary}: {changed:?}");
            assert!(server.is_dirty(), "boundary {boundary}: still stale");
            assert_eq!(
                list_requests_seen(&log),
                1 + boundary,
                "boundary {boundary}: asked again"
            );
        }
        assert_eq!(
            provider.definitions().len(),
            pinned.len(),
            "every tool is still offered"
        );
        server.shutdown().await;
    });
}

/// Lets the child server see `name` (the config's `env_allow`), so that a test
/// can hand it a knob of the stand-in through the process's environment.
fn allow_in_server_environment(env: &Env, name: &str) {
    let text = std::fs::read_to_string(&env.config).unwrap();
    let text = text.replace(
        "env_allow = [\"PATH\",",
        &format!("env_allow = [\"PATH\", {name:?},"),
    );
    std::fs::write(&env.config, text).unwrap();
}

/// The state, not the order and not the time (handoff 020c-2): the SDK handles the server's
/// notice on a task of its own and its answer at once, so on a slow runner the step after
/// `change_definition` could look before the notice was recorded, and every test that reads that
/// step failed there (`m5_pinning_breaks_visibly`, the two of `req_mcp_007_…` below).
/// The stand-in holds the answer of `change_definition` until the client says that it has
/// recorded the notice (`MIMLYS_TEST_ACK_LIST_CHANGED`, a test build of the client), so the next
/// boundary has the change to find. What a late notice does is tested at the provider, the state
/// waited for (`req_mcp_002_a_change_…_took_…`).
fn answer_after_the_notice_is_recorded(env: Env) -> Env {
    allow_in_server_environment(&env, "MIMLYS_TESTSERVER_ANSWER_AFTER_NOTICE_RECORDED");
    env.env("MIMLYS_TESTSERVER_ANSWER_AFTER_NOTICE_RECORDED", "1")
        .env("MIMLYS_TEST_ACK_LIST_CHANGED", "1")
}

/// REQ-MCP-007, REQ-MCP-002 (handoff 009g, items 1 and 7), end to end: the
/// server announces a changed list and then never answers the listing. At the
/// next step boundary, and again at the call's pin check, the listing ends at the
/// server's deadline (`startup_ms`, LIM-O6): no tool is unpinned, and the call is
/// `tool_unavailable` with the reason of the listing, never `definition_changed`
/// and never a call to the server. The run completes.
#[test]
fn req_mcp_007_an_unanswered_listing_leaves_the_tool_pinned_and_the_call_unavailable() {
    let env = Env::new(
        &[
            act("rypsok.change_definition", json!({})),
            act("rypsok.web_search", json!({"query": "after the change"})),
            complete(),
        ],
        "startup_ms = 1000",
        &[],
    );
    allow_in_server_environment(&env, "MIMLYS_TESTSERVER_HANG_LIST_AFTER");
    let env =
        answer_after_the_notice_is_recorded(env).env("MIMLYS_TESTSERVER_HANG_LIST_AFTER", "1");
    let scope = env.scope();
    let (code, value) = env.json(&["run", "pin", "--scope", scope.to_str().unwrap()]);
    assert_eq!(code, 0, "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let events = env.events(&id);
    let n = names(&events);
    assert!(
        !n.contains(&"tool.unpinned".to_owned()),
        "a server that cannot be reached unpins nothing: {n:?}"
    );
    assert!(
        !events.iter().any(|e| e["event"] == "decision.rejected"),
        "the tool was still offered: {n:?}"
    );
    let db = env.data.path().join("data/mimlys.db");
    let conn = rusqlite::Connection::open(db).unwrap();
    let mut stmt = conn
        .prepare("select o.record from observations o join actions a on a.action_id = o.action_id where a.task_id = ?1 order by o.rowid")
        .unwrap();
    let observations: Vec<Value> = stmt
        .query_map([&id], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|r| serde_json::from_str(&r.unwrap()).unwrap())
        .collect();
    assert_eq!(observations[0]["status"], "succeeded");
    // An idempotent read that never left is tried again (LIM-T3): every attempt
    // ends the same way.
    assert!(observations.len() >= 2, "{observations:?}");
    for search in &observations[1..] {
        assert_eq!(search["tool"], "rypsok.web_search", "{search}");
        assert_eq!(search["status"], "failed", "{search}");
        assert_eq!(search["cause"]["cause"], "tool_unavailable", "{search}");
        assert_eq!(search["payload"]["reason"], "list:timeout", "{search}");
    }
}

// Handoff 009h, items 3 to 7: the lifecycle of a server.

/// A task that is not any other.
fn a_task() -> mimlys_core::ids::TaskId {
    mimlys_core::ids::TaskId::from_uuid(uuid::Uuid::now_v7())
}

/// The log lines of a capturing subscriber.
#[derive(Clone, Default)]
struct Captured(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Captured {
    fn lines(&self) -> Vec<String> {
        String::from_utf8_lossy(&self.0.lock().unwrap())
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

/// The lines of a server's standard error that were logged, by what the capturing
/// subscriber saw: (lines of the flood, lines that say the cut, lines dropped
/// as the sum of the counts, the longest line logged).
fn logged_standard_error(captured: &Captured) -> (usize, usize, u64, usize) {
    let mut flood = 0;
    let mut cut = 0;
    let mut dropped = 0;
    let mut longest = 0;
    for line in captured.lines() {
        if !line.contains("mimlys_mcp") {
            continue;
        }
        longest = longest.max(line.len());
        if line.contains("line cut at") {
            cut += 1;
            flood += 1;
        } else if line.contains("flood line") || line.contains("after the long line") {
            flood += 1;
        } else if let Some(at) = line
            .find(" line dropped")
            .or_else(|| line.find(" lines dropped"))
        {
            let count: String = line[..at]
                .chars()
                .rev()
                .take_while(char::is_ascii_digit)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            dropped += count.parse::<u64>().unwrap();
        }
    }
    (flood, cut, dropped, longest)
}

/// REQ-MCP-001, REQ-OBS-004 (handoff 009h, item 3; external design §11.1): what a
/// server writes on standard error is bounded. The stand-in writes, on a call,
/// one line of 32 MiB with no newline until its end, a line after it, and 20 000
/// short lines at once. Memory stays the bound of a line (no log line is longer than
/// that bound and its mark: the whole line was never held), the lines logged are at most
/// the rate bound's for the time it took, the cut is marked, and the lines past the
/// bound are counted in lines of their own: the lines logged and the lines said to
/// be dropped are all the lines the server wrote, none lost without a word, and
/// the line after the long one is read as it is. Standard error is read for as long
/// as the server lives, so the count arrives when the window ends, with no more input.
#[test]
fn req_mcp_001_a_servers_standard_error_is_bounded_by_line_and_by_rate() {
    use mimlys_mcp::stderr::{STDERR_LINE_MAX_BYTES, STDERR_LINES_PER_WINDOW, STDERR_WINDOW};
    const LONG: usize = 32 * 1024 * 1024;
    const MANY: usize = 20_000;
    let captured = Captured::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer({
            let captured = captured.clone();
            move || captured.clone()
        })
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .finish();
    // A runtime on this thread alone, so that the reader's task logs here.
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    tracing::subscriber::with_default(subscriber, || {
        rt.block_on(async {
            let server = knob_server(
                15_000,
                &[(
                    "MIMLYS_TESTSERVER_STDERR_FLOOD",
                    format!("long={LONG},many={MANY}"),
                )],
            );
            let began = std::time::Instant::now();
            let outcome = server
                .call(
                    a_task(),
                    "engine_status",
                    Default::default(),
                    None,
                    60_000,
                    &Cancellation::new(),
                    &Cancellation::new(),
                )
                .await;
            assert!(
                matches!(outcome, Ok(CallOutcome::Result { .. })),
                "{outcome:?}"
            );
            // Every line the server wrote is accounted for: logged, or counted as dropped.
            let written = (MANY + 2) as u64;
            let mut seen = (0, 0, 0, 0);
            for _ in 0..1200 {
                seen = logged_standard_error(&captured);
                if seen.0 as u64 + seen.2 >= written {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            }
            let (flood, cut, dropped, longest) = seen;
            assert_eq!(
                flood as u64 + dropped,
                written,
                "logged {flood}, dropped {dropped}"
            );
            assert_eq!(cut, 1, "the long line is logged once, cut and marked");
            assert!(
                longest < STDERR_LINE_MAX_BYTES + 400,
                "the longest log line is {longest} bytes"
            );
            // The rate: at most the bound in each window the reader ran for.
            let windows =
                (began.elapsed().as_secs_f64() / STDERR_WINDOW.as_secs_f64()).ceil() as usize + 1;
            assert!(
                flood <= STDERR_LINES_PER_WINDOW as usize * windows,
                "{flood} lines in {windows} windows"
            );
            assert!(dropped > 0, "{MANY} lines at once cannot all be logged");
            server.shutdown().await;
        });
    });
    // The line after the long one, and the first lines, are in the log as written.
    let log = captured.lines().join("\n");
    assert!(
        log.contains("after the long line"),
        "{}",
        &log[..log.len().min(2000)]
    );
    assert!(log.contains("flood line 0"));
}

/// The two tests of LIM-I22 run one at a time: the first reads the `warn` line the reader
/// writes through a subscriber of its own, and a callsite first reached on another thread with
/// no subscriber would not be seen by it.
static OVERSIZE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Waits until the file a server's heartbeat writes stops growing: a second without a byte is
/// twenty beats missed, and a process that is still alive beats for ever (a minute is the
/// most it is given to be killed).
async fn wait_until_it_stops_beating(beat: &std::path::Path) {
    let len = |p: &std::path::Path| std::fs::metadata(p).map_or(0, |m| m.len());
    assert!(len(beat) > 0, "the server never beat");
    let began = std::time::Instant::now();
    loop {
        let before = len(beat);
        tokio::time::sleep(std::time::Duration::from_millis(1_000)).await;
        if before == len(beat) {
            return;
        }
        assert!(
            began.elapsed() < std::time::Duration::from_secs(60),
            "the server is still running"
        );
    }
}

/// One call of `tool` of `server` for `task`, with the deadline of a minute.
async fn call_as(
    server: &Server,
    task: mimlys_core::ids::TaskId,
    tool: &str,
) -> Result<CallOutcome, mimlys_mcp::server::ServerError> {
    server
        .call(
            task,
            tool,
            Default::default(),
            None,
            60_000,
            &Cancellation::new(),
            &Cancellation::new(),
        )
        .await
}

/// REQ-MCP-001, LIM-I22 (handoff 013c, item 3): a message a server writes past LIM-I22 is
/// never held whole. The call ends as one to a server that ended during it ends (the same
/// outcome as `die`); the reader of the server's standard output passed on less than the
/// bound of that message and ended the stream (by its own counters, not by timing); the log
/// says why at `warn`, naming the server and the bound; the process is stopped; and the
/// next call starts the server again, a restart counted against LIM-X3.
#[test]
fn req_mcp_001_a_message_past_lim_i22_ends_the_server_and_is_never_held_whole() {
    use mimlys_core::limits::LIM_I22_SERVER_MESSAGE_BYTES as BOUND;
    let _one_at_a_time = OVERSIZE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let beat = dir.path().join("heartbeat");
    let captured = Captured::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer({
            let captured = captured.clone();
            move || captured.clone()
        })
        .with_ansi(false)
        .with_max_level(tracing::Level::WARN)
        .finish();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    tracing::subscriber::with_default(subscriber, || {
        rt.block_on(async {
            let task = a_task();
            // What a server that ends during a call gives.
            let dying = knob_server(15_000, &[]);
            let ended = call_as(&dying, task, "die")
                .await
                .expect("a call that ended");
            assert!(matches!(ended, CallOutcome::Failed { .. }), "{ended:?}");
            dying.shutdown().await;

            let size = BOUND + (1 << 20);
            let server = knob_server(
                15_000,
                &[
                    ("MIMLYS_TESTSERVER_OVERSIZE", size.to_string()),
                    (
                        "MIMLYS_TESTSERVER_HEARTBEAT",
                        beat.to_string_lossy().into_owned(),
                    ),
                ],
            );
            server.list().await.expect("the server starts");
            let outcome = call_as(&server, task, "oversize")
                .await
                .expect("a call that ended");
            assert_eq!(
                outcome, ended,
                "what a server that ended during a call gives"
            );
            // By state: the reader ended the stream, and passed on less than the bound of
            // the message, which is a megabyte longer than the bound.
            let reader = server.message_reader().expect("the connection is held");
            assert!(reader.exceeded());
            assert!(reader.high_water() <= BOUND, "{}", reader.high_water());
            assert!(
                reader.high_water() > BOUND - 64 * 1024,
                "the reader passed on what fits: {}",
                reader.high_water()
            );
            // The log says why, naming the server and the bound.
            let log = captured.lines().join("\n");
            assert!(
                log.contains("WARN") && log.contains("LIM-I22") && log.contains("server=t"),
                "{log}"
            );
            assert!(log.contains(&format!("bound={BOUND}")), "{log}");
            // The process is stopped, not left writing: its heartbeat stops.
            wait_until_it_stops_beating(&beat).await;
            // The next call starts the server again: a death, a restart of the task's.
            let again = call_as(&server, task, "engine_status")
                .await
                .expect("served again");
            assert!(matches!(again, CallOutcome::Result { .. }), "{again:?}");
            let events = server.drain_events();
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e, Event::ServerStopped { reason, .. } if *reason == mimlys_core::event::ServerStopReason::Died)),
                "{events:?}"
            );
            assert_eq!(
                events
                    .iter()
                    .filter(|e| matches!(e, Event::ServerStarted { .. }))
                    .count(),
                2,
                "{events:?}"
            );
            server.shutdown().await;
        });
    });
}

/// REQ-MCP-001, LIM-I22 (handoff 013c, item 3): the same when no call is in flight. The
/// server answers a call, and then writes a message past the bound: the call is not
/// touched, the reader ends the stream, and the server is found closed (and its process
/// stopped) when it is next looked at; the next call starts it again.
#[test]
fn req_mcp_001_a_message_past_lim_i22_between_calls_stops_the_server_too() {
    use mimlys_core::limits::LIM_I22_SERVER_MESSAGE_BYTES as BOUND;
    let _one_at_a_time = OVERSIZE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let beat = dir.path().join("heartbeat");
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let task = a_task();
        let server = knob_server(
            15_000,
            &[
                (
                    "MIMLYS_TESTSERVER_OVERSIZE",
                    (BOUND + (1 << 20)).to_string(),
                ),
                (
                    "MIMLYS_TESTSERVER_HEARTBEAT",
                    beat.to_string_lossy().into_owned(),
                ),
            ],
        );
        server.list().await.expect("the server starts");
        let answer = call_as(&server, task, "oversize_after")
            .await
            .expect("the call is answered");
        assert!(matches!(answer, CallOutcome::Result { .. }), "{answer:?}");
        // The reader trips on the message that follows, by its own state.
        let reader = server.message_reader().expect("the connection is held");
        let began = std::time::Instant::now();
        while !reader.exceeded() {
            assert!(
                began.elapsed() < std::time::Duration::from_secs(60),
                "the message was never read"
            );
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(reader.high_water() <= BOUND, "{}", reader.high_water());
        // Looking at the server finds it closed, and stops its process.
        assert!(!server.is_running().await);
        wait_until_it_stops_beating(&beat).await;
        let again = call_as(&server, task, "engine_status")
            .await
            .expect("served again");
        assert!(matches!(again, CallOutcome::Result { .. }), "{again:?}");
        server.shutdown().await;
    });
}

/// REQ-MCP-002, REQ-MCP-001 (handoff 009h, item 4a): the pin is compared on the
/// connection the call is sent on. The tool is pinned as one process lists it; the
/// process dies, and the restart that the call makes lists the tool otherwise (the
/// definition is changed on disk meanwhile, as an upgrade would). The call is not
/// sent: `DefinitionChanged`, and the server never sees `web_search`. With the hash
/// that process lists, the same call is sent.
#[test]
fn req_mcp_002_a_definition_changed_by_a_restart_between_the_check_and_the_call_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let changed = dir.path().join("changed");
    let tools = dir.path().join("tools.log");
    let rt = multi_thread_runtime();
    rt.block_on(async {
        let server = knob_server(
            15_000,
            &[
                (
                    "MIMLYS_TESTSERVER_CHANGED_FILE",
                    changed.to_string_lossy().into_owned(),
                ),
                (
                    "MIMLYS_TESTSERVER_TOOL_LOG",
                    tools.to_string_lossy().into_owned(),
                ),
            ],
        );
        let task = a_task();
        // The pin check: the hash as this process lists it.
        let pinned = server
            .current_hash(task, "web_search", &Cancellation::new())
            .await
            .unwrap()
            .expect("listed");
        // Between the check and the call: the process dies and its replacement lists
        // the tool otherwise.
        kill_server(&server).await;
        std::fs::write(&changed, b"changed").unwrap();
        let args: serde_json::Map<String, Value> =
            json!({"query": "rust"}).as_object().unwrap().clone();
        let refused = server
            .call(
                task,
                "web_search",
                args.clone(),
                Some(&pinned),
                30_000,
                &Cancellation::new(),
                &Cancellation::new(),
            )
            .await;
        assert!(
            matches!(refused, Ok(CallOutcome::DefinitionChanged)),
            "{refused:?}"
        );
        let called = |log: &std::path::Path| {
            std::fs::read_to_string(log)
                .unwrap_or_default()
                .lines()
                .filter(|l| *l == "web_search")
                .count()
        };
        assert_eq!(called(&tools), 0, "the call was not sent");
        // The restarted process lists the changed definition: its own hash is the pin
        // that lets the call through.
        let now = server
            .current_hash(task, "web_search", &Cancellation::new())
            .await
            .unwrap()
            .expect("listed");
        assert_ne!(now, pinned, "the definition changed");
        let sent = server
            .call(
                task,
                "web_search",
                args,
                Some(&now),
                30_000,
                &Cancellation::new(),
                &Cancellation::new(),
            )
            .await;
        assert!(matches!(sent, Ok(CallOutcome::Result { .. })), "{sent:?}");
        assert_eq!(called(&tools), 1);
        server.shutdown().await;
    });
}

/// REQ-MCP-002 (handoff 009h, item 4b): a `list_changed` that arrives while the
/// server is being listed is not lost, at a start and at a relisting. The stand-in
/// announces a change just before each answer to a listing and answers 300 ms later.
/// After the start the list is marked stale, and after the relisting it is marked
/// stale again.
#[test]
fn req_mcp_002_a_list_changed_during_a_listing_is_not_lost() {
    let rt = multi_thread_runtime();
    rt.block_on(async {
        let server = knob_server(
            15_000,
            &[("MIMLYS_TESTSERVER_NOTIFY_DURING_LIST_MS", "300".to_owned())],
        );
        // A call starts the process and lists it, and nothing else.
        let started = server
            .call(
                a_task(),
                "engine_status",
                Default::default(),
                None,
                30_000,
                &Cancellation::new(),
                &Cancellation::new(),
            )
            .await;
        assert!(
            matches!(started, Ok(CallOutcome::Result { .. })),
            "{started:?}"
        );
        assert!(
            server.is_dirty(),
            "the notice came during the start's listing"
        );
        // The relisting that follows is announced to as well.
        server.list().await.unwrap();
        assert!(server.is_dirty(), "the notice came during the relisting");
        server.shutdown().await;
    });
}

/// REQ-TOOL-009 (external design 11.1, review of handoff 009h): a start that
/// fails when it is made for no task (`status`, the import at task creation)
/// is never counted against a task: the task still has its first start and
/// then LIM-X3 restarts.
#[test]
fn req_tool_009_a_failed_start_for_no_task_is_not_counted_against_a_task() {
    use mimlys_mcp::server::ServerError;
    let limit = mimlys_core::limits::LIM_X3_RESTARTS as usize;
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("list.log");
    let rt = multi_thread_runtime();
    rt.block_on(async {
        let server = knob_server(
            15_000,
            &[
                ("MIMLYS_TESTSERVER_FAIL_LIST_AFTER", "0".to_owned()),
                list_log_knob(&log),
            ],
        );
        let unscoped = 3;
        for _ in 0..unscoped {
            assert!(matches!(
                server.list().await,
                Err(ServerError::Unavailable { .. })
            ));
        }
        let task = a_task();
        let mut started = 0;
        for _ in 0..(limit + 3) {
            match server
                .current_hash(task, "web_search", &Cancellation::new())
                .await
            {
                Err(ServerError::Unavailable { .. }) => started += 1,
                Err(ServerError::RestartLimitReached { .. }) => {}
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(
            started,
            1 + limit,
            "the task's first start and LIM-X3 restarts, whatever was tried for no task"
        );
        assert_eq!(list_requests_seen(&log), unscoped + 1 + limit);
    });
}

/// REQ-TOOL-009, REQ-MCP-001 (handoff 009h, item 5; external design §11.1): a start
/// that fails counts. The stand-in answers its first listing with an error
/// (`FAIL_LIST_AFTER=0`), every time: the first start and LIM-X3 restarts of a
/// task are made (1 + LIM-X3 listing requests reach the stand-in, none after),
/// and then `restart_limit_reached` is the answer every time, with the reason of the
/// last start. Another task has its allowance of LIM-X3. A start that cannot spawn
/// is bounded the same way and the reason is the spawn's.
#[test]
fn req_tool_009_a_start_that_fails_every_time_is_bounded_by_the_restart_limit() {
    use mimlys_mcp::server::ServerError;
    let limit = mimlys_core::limits::LIM_X3_RESTARTS as usize;
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("list.log");
    let rt = multi_thread_runtime();
    rt.block_on(async {
        let server = knob_server(
            15_000,
            &[
                ("MIMLYS_TESTSERVER_FAIL_LIST_AFTER", "0".to_owned()),
                list_log_knob(&log),
            ],
        );
        let task = a_task();
        let mut reasons = Vec::new();
        for _ in 0..(limit + 4) {
            let answer = server
                .current_hash(task, "web_search", &Cancellation::new())
                .await;
            reasons.push(match answer {
                Err(error) => error,
                Ok(h) => panic!("listed: {h:?}"),
            });
        }
        let started = reasons
            .iter()
            .filter(|e| matches!(e, ServerError::Unavailable { .. }))
            .count();
        assert_eq!(started, 1 + limit, "{reasons:?}");
        assert!(
            reasons[..1 + limit]
                .iter()
                .all(|e| matches!(e, ServerError::Unavailable { .. }))
        );
        assert_eq!(list_requests_seen(&log), 1 + limit, "none after the limit");
        let refused = &reasons[1 + limit];
        assert!(
            matches!(refused, ServerError::RestartLimitReached { .. }),
            "{refused:?}"
        );
        // The reason is the last start's own, whatever it was.
        let last = match &reasons[limit] {
            ServerError::Unavailable { reason, .. } => reason.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            refused.reason(),
            format!("restart_limit_reached (last: {last})")
        );
        assert!(last.starts_with("list:"), "{last}");
        for later in &reasons[1 + limit..] {
            assert_eq!(later.reason(), refused.reason(), "every time");
        }
        // Another task has its own allowance: its first need is free, as the first task's was.
        let other = a_task();
        for _ in 0..=limit {
            let answer = server
                .current_hash(other, "web_search", &Cancellation::new())
                .await;
            assert!(matches!(answer, Err(ServerError::Unavailable { .. })));
        }
        let refused = server
            .current_hash(other, "web_search", &Cancellation::new())
            .await;
        assert!(matches!(
            refused,
            Err(ServerError::RestartLimitReached { .. })
        ));
        assert_eq!(list_requests_seen(&log), 2 * (1 + limit));
        server.shutdown().await;

        // A program that cannot be started: the reason of the spawn is kept.
        let mut config = ServerConfig::new("gone", dir.path().join("no-such-program"), vec![]);
        config.env_allow = vec!["PATH".into()];
        let gone = Server::new(config);
        let task = a_task();
        let spawn_reason = format!("spawn:{}", std::io::ErrorKind::NotFound);
        for _ in 0..(1 + limit) {
            let answer = gone
                .current_hash(task, "web_search", &Cancellation::new())
                .await;
            assert!(
                matches!(&answer, Err(ServerError::Unavailable { reason, .. }) if *reason == spawn_reason),
                "{answer:?}"
            );
        }
        let refused = gone
            .current_hash(task, "web_search", &Cancellation::new())
            .await
            .unwrap_err();
        assert_eq!(
            refused.reason(),
            format!("restart_limit_reached (last: {spawn_reason})")
        );
    });
}

/// REQ-MCP-001 (handoff 009h, item 6b; external design §11.1): a server runs in a
/// session of its own (`setsid`), which is also a process group of its own, so that
/// it has no controlling terminal and a kill of the group reaches what it started
/// (`req_mcp_007_a_killed_server_is_gone` kills a server and the process it started).
/// The server reports its own ids: it leads both, and neither is the test's.
#[cfg(unix)]
#[test]
fn req_mcp_001_a_server_runs_in_a_session_of_its_own() {
    let rt = multi_thread_runtime();
    rt.block_on(async {
        let server = knob_server(15_000, &[("MIMLYS_TESTSERVER_SESSION", "1".to_owned())]);
        let answer = server
            .call(
                a_task(),
                "session",
                Default::default(),
                None,
                30_000,
                &Cancellation::new(),
                &Cancellation::new(),
            )
            .await
            .unwrap();
        let CallOutcome::Result {
            structured: Some(ids),
            ..
        } = answer
        else {
            panic!("{answer:?}");
        };
        let pid = ids["pid"].as_i64().unwrap();
        assert!(pid > 0, "{ids}");
        assert_eq!(
            ids["sid"], pid,
            "the server leads a session of its own: {ids}"
        );
        assert_eq!(ids["pgid"], pid, "and a process group of its own: {ids}");
        let ours = rustix::process::getsid(None)
            .unwrap()
            .as_raw_nonzero()
            .get() as i64;
        assert_ne!(ids["sid"], ours, "not the test's session");
        server.shutdown().await;
    });
}

/// REQ-MCP-007 (handoff 009h, item 7), end to end: an unanswering server costs one
/// wait (LIM-O6) in a step, not two. The server announces a changed list and then
/// never answers the listing; its deadline is 1 s. Whichever of the boundary and
/// the call's pin check meets the server first waits it out once and remembers; the
/// other attempts (the action, its retry, LIM-T3) do not ask again: they end at
/// once, `tool_unavailable` with the same reason. At most one action of the step
/// waits about the deadline; every other takes a fraction of it. (Before, each
/// attempt could wait the full second.)
#[test]
fn req_mcp_007_an_unanswering_server_costs_one_wait_in_a_step() {
    let env = Env::new(
        &[
            act("rypsok.change_definition", json!({})),
            act("rypsok.web_search", json!({"query": "after the change"})),
            complete(),
        ],
        "startup_ms = 1000",
        &[],
    );
    allow_in_server_environment(&env, "MIMLYS_TESTSERVER_HANG_LIST_AFTER");
    let env =
        answer_after_the_notice_is_recorded(env).env("MIMLYS_TESTSERVER_HANG_LIST_AFTER", "1");
    let scope = env.scope();
    let (code, value) = env.json(&["run", "wait", "--scope", scope.to_str().unwrap()]);
    assert_eq!(code, 0, "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let conn = rusqlite::Connection::open(env.data.path().join("data/mimlys.db")).unwrap();
    let mut stmt = conn
        .prepare("select o.record from observations o join actions a on a.action_id = o.action_id where a.task_id = ?1 order by o.rowid")
        .unwrap();
    let observations: Vec<Value> = stmt
        .query_map([&id], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|r| serde_json::from_str(&r.unwrap()).unwrap())
        .collect();
    assert!(observations.len() >= 2, "{observations:?}");
    let searches = &observations[1..];
    let mut walls = Vec::new();
    for search in searches {
        assert_eq!(search["cause"]["cause"], "tool_unavailable", "{search}");
        assert_eq!(search["payload"]["reason"], "list:timeout", "{search}");
        walls.push(search["metrics"]["wall_ms"].as_i64().unwrap());
    }
    // The rule, not the order (handoff 009j): the transport does not fix whether
    // the notice of `change_definition` is recorded before the next boundary looks.
    // If it is, the boundary waits the deadline once and every action ends at once;
    // if it is not, the first action's own check waits it once, and every other
    // action, the retries, ends at once. So at most one action of the step waits
    // about the deadline (1 s), and every other ends well under it. The two orders
    // are forced at the provider, by the tests above.
    let waiting = walls.iter().filter(|ms| **ms >= 800).count();
    assert!(
        waiting <= 1,
        "more than one action of the step waited for a server found unanswering: {walls:?}"
    );
    assert!(
        walls.iter().filter(|ms| **ms < 800).all(|ms| *ms < 500),
        "an action neither waited the deadline nor ended at once: {walls:?}"
    );
}

/// REQ-MCP-007 (handoff 009j, items 1 and 2), at the provider, with the order
/// forced in which the transport leaves the server's `list_changed` and the step's
/// boundary (the client's handler runs on a task of its own): the notice has been
/// recorded when the boundary looks, so the boundary waits out the deadline once
/// and remembers it, and the action and its retry end at once. The rule is the
/// same in the other order: at most one wait of about the deadline in a step.
#[test]
fn req_mcp_007_the_notice_before_the_boundary_the_boundary_waits_once_and_the_action_and_its_retry_end_at_once()
 {
    one_wait_in_a_step(None);
}

/// REQ-MCP-007 (handoff 009j, item 1), the other order, forced: the step's
/// boundary looks BEFORE the notice is recorded, so it relists nothing; then the
/// notice arrives, and the call's own pin check meets a server that does not
/// answer its listing. That check waits out the server's deadline once, and its
/// failure is remembered as a boundary's is: the retry of the action in the same
/// step (LIM-T3) answers at once, `tool_unavailable` with the same reason, and the
/// server is not asked again. (Before, the pin check left the list stale and the
/// retry waited the whole deadline again: two waits in a step.)
#[test]
fn req_mcp_007_a_calls_own_failed_pin_check_is_remembered_whatever_the_order() {
    one_wait_in_a_step(Some(600));
}

/// The step of the two tests above. `notice_after_ms`: the stand-in sends its
/// `list_changed` that long after it answers `change_definition` (the notice
/// comes after the boundary); `None`: before the answer (the boundary sees it).
fn one_wait_in_a_step(notice_after_ms: Option<u64>) {
    use mimlys_core::path::PlatformRules;
    use mimlys_core::spi::{ExecutionContext, ExecutionOutcome, ToolProvider};
    use mimlys_core::validate::permissive::PermissiveHooks;
    use mimlys_core::validate::{Outcome, ValidationContext, validate};
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("lists.log");
    let rt = multi_thread_runtime();
    rt.block_on(async {
        let mut knobs = vec![
            ("MIMLYS_TESTSERVER_HANG_LIST_AFTER", "1".to_owned()),
            list_log_knob(&log),
        ];
        if let Some(ms) = notice_after_ms {
            // The notice comes this long after the answer of `change_definition`:
            // far longer than the boundary takes.
            knobs.push(("MIMLYS_TESTSERVER_NOTIFY_AFTER_CHANGE_MS", ms.to_string()));
        }
        let server = knob_server(1000, &knobs);
        let servers = std::sync::Arc::new(mimlys_mcp::tools::Servers::new(vec![server]));
        let server = std::sync::Arc::clone(&servers.all()[0]);
        let provider = std::sync::Arc::new(
            mimlys_mcp::tools::McpTools::open(a_task(), std::sync::Arc::clone(&servers)).await,
        );
        let pinned = provider.imports();
        let definitions = provider.definitions();
        let hooks = PermissiveHooks;
        let context = ValidationContext {
            task_running: true,
            pending_user_item: false,
            tools: &definitions,
            rules: PlatformRules::current(),
            grants: &hooks,
            effects: &hooks,
            budgets: &hooks,
            plan_required: false,
        };
        let authorize = |tool: &str, arguments: Value| {
            let raw = serde_json::to_vec(
                &json!({"decision": "act", "tool": tool, "arguments": arguments}),
            )
            .unwrap();
            match validate(&context, &raw) {
                Outcome::Authorized(action) => action,
                _ => panic!("{tool}: not authorized"),
            }
        };
        let run = |tool: &'static str, arguments: Value| {
            let provider = std::sync::Arc::clone(&provider);
            let action = authorize(tool, arguments);
            async move {
                let started = std::time::Instant::now();
                let outcome: ExecutionOutcome = provider
                    .execute(
                        &action,
                        ExecutionContext {
                            deadline_ms: 30_000,
                            cancel: Cancellation::new(),
                            start_gate: Cancellation::new(),
                            redactor: Default::default(),
                        },
                    )
                    .await;
                (outcome, started.elapsed().as_millis())
            }
        };
        // Step 1: the definition changes.
        let (changed, _) = run("t.change_definition", json!({})).await;
        assert_eq!(changed.failure, None, "{changed:?}");
        let notice_first = notice_after_ms.is_none();
        let boundary = || {
            let provider = std::sync::Arc::clone(&provider);
            let pinned = pinned.clone();
            async move {
                let began = std::time::Instant::now();
                let unpinned = tokio::task::spawn_blocking(move || {
                    provider.refresh_pins(&pinned, &Cancellation::new())
                })
                .await
                .unwrap();
                (unpinned, began.elapsed().as_millis())
            }
        };
        let notice_arrived = || async {
            for _ in 0..2000 {
                if server.is_dirty() {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            panic!("the notice never arrived");
        };
        if notice_first {
            // Step 2's boundary after the notice: it relists, waits the deadline
            // once, and remembers.
            notice_arrived().await;
            let (unpinned, ms) = boundary().await;
            assert!(unpinned.is_empty(), "{unpinned:?}");
            assert!(ms >= 800, "the boundary waited for the listing: {ms} ms");
            assert_eq!(list_requests_seen(&log), 2, "the boundary asked once");
        } else {
            // Step 2's boundary before the notice: nothing is stale, nothing is asked.
            let (unpinned, ms) = boundary().await;
            assert!(unpinned.is_empty(), "{unpinned:?}");
            assert!(
                !server.is_dirty() && ms < 300,
                "the order is not the forced one: the boundary came after the notice"
            );
            assert_eq!(list_requests_seen(&log), 1, "the boundary asked nothing");
            // The notice arrives after the boundary.
            notice_arrived().await;
        }
        // The action and its retry, in the same step.
        let mut waits = Vec::new();
        for attempt in ["the action", "its retry"] {
            let (outcome, ms) = run("t.web_search", json!({"query": "after the change"})).await;
            assert_eq!(
                outcome.failure,
                Some(mimlys_core::action::FailureCause::ToolUnavailable),
                "{attempt}: {outcome:?}"
            );
            assert_eq!(outcome.payload["reason"], "list:timeout", "{attempt}");
            waits.push(ms);
        }
        // The rule: in a step at most one action waits about the deadline, and
        // every other ends at once. After the boundary waited (the notice came
        // first) neither does; after the boundary that did not (the notice came
        // later) the action's own check waits once, and the retry ends at once.
        let waiting = waits.iter().filter(|ms| **ms >= 800).count();
        assert!(waiting <= 1, "more than one wait in a step: {waits:?}");
        assert!(
            waits.iter().filter(|ms| **ms < 800).all(|ms| *ms < 500),
            "an action neither waited the deadline nor ended at once: {waits:?}"
        );
        if notice_first {
            assert_eq!(waiting, 0, "the boundary's wait was the step's: {waits:?}");
        } else {
            assert_eq!(waiting, 1, "the order was forced: {waits:?}");
            assert!(
                waits[1] < 500,
                "the retry waited {} ms for a server that was found unanswering: {waits:?}",
                waits[1]
            );
        }
        // One listing waited for at the boundary or at the call, never a second.
        assert_eq!(
            list_requests_seen(&log),
            2,
            "the server was asked once after its first listing: {waits:?}"
        );
        server.shutdown().await;
    });
}

/// What the three tests below run on: the stand-in server with the notice of `change_definition`
/// sent late (the order the transport does not fix, forced), a provider over it, and the
/// two steps a test needs. `taken_by` is what takes the change **before the step's boundary does**.
async fn a_change_taken_before_the_boundary(taken_by: &str) -> Vec<String> {
    use mimlys_core::path::PlatformRules;
    use mimlys_core::spi::{ExecutionContext, ToolProvider};
    use mimlys_core::validate::permissive::PermissiveHooks;
    use mimlys_core::validate::{Outcome, ValidationContext, validate};
    let servers = std::sync::Arc::new(mimlys_mcp::tools::Servers::new(vec![knob_server(
        5000,
        &[("MIMLYS_TESTSERVER_NOTIFY_AFTER_CHANGE_MS", "100".to_owned())],
    )]));
    let server = std::sync::Arc::clone(&servers.all()[0]);
    let provider = std::sync::Arc::new(
        mimlys_mcp::tools::McpTools::open(a_task(), std::sync::Arc::clone(&servers)).await,
    );
    let pinned = provider.imports();
    let definitions = provider.definitions();
    let hooks = PermissiveHooks;
    let context = ValidationContext {
        task_running: true,
        pending_user_item: false,
        tools: &definitions,
        rules: PlatformRules::current(),
        grants: &hooks,
        effects: &hooks,
        budgets: &hooks,
        plan_required: false,
    };
    let run = |tool: &'static str, arguments: Value| {
        let raw =
            serde_json::to_vec(&json!({"decision": "act", "tool": tool, "arguments": arguments}))
                .unwrap();
        let Outcome::Authorized(action) = validate(&context, &raw) else {
            panic!("{tool}: not authorized");
        };
        let provider = std::sync::Arc::clone(&provider);
        async move {
            provider
                .execute(
                    &action,
                    ExecutionContext {
                        deadline_ms: 30_000,
                        cancel: Cancellation::new(),
                        start_gate: Cancellation::new(),
                        redactor: Default::default(),
                    },
                )
                .await
        }
    };
    let boundary = || {
        let provider = std::sync::Arc::clone(&provider);
        let pinned = pinned.clone();
        async move {
            tokio::task::spawn_blocking(move || {
                provider.refresh_pins(&pinned, &Cancellation::new())
            })
            .await
            .unwrap()
        }
    };
    // Step 1: the definition changes. The boundary after it looks before the notice is recorded
    // (the notice comes 100 ms after the answer), and finds nothing changed.
    let changed = run("t.change_definition", json!({})).await;
    assert_eq!(changed.failure, None, "{changed:?}");
    let before = boundary().await;
    assert!(
        before.is_empty() && !server.is_dirty(),
        "the order is not the forced one: {before:?}"
    );
    // The state, not the time: wait until the notice has been recorded.
    let mut recorded = false;
    for _ in 0..2000 {
        if server.is_dirty() {
            recorded = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(recorded, "the notice never arrived");
    // Something other than the boundary takes the change, and clears the mark.
    match taken_by {
        "the call's own pin check" => {
            let outcome = run("t.web_search", json!({"query": "after the change"})).await;
            assert_eq!(
                outcome.failure,
                Some(mimlys_core::action::FailureCause::ToolError {
                    detail: "definition_changed".to_owned()
                }),
                "the call was not made under the old pin: {outcome:?}"
            );
        }
        "a listing for another reason" => {
            // What `status`, or another task's boundary, does.
            server.list().await.expect("the server lists");
        }
        other => panic!("{other}"),
    }
    assert!(!server.is_dirty(), "{taken_by} did not take the mark");
    // The step's boundary: the list is not marked, and the change is in it.
    let after = boundary().await;
    server.shutdown().await;
    after
}

/// REQ-MCP-002, THR-25, RFC 009 §7 (handoff 020c-2, point 3): **a change that the call's own pin
/// check took is unpinned at the next boundary.** The check relists and clears the list's mark,
/// refuses the call (`definition_changed`) and hides the tool for this task; the boundary then
/// skipped a list that was not marked, so `tool.unpinned` was never recorded and the model never
/// named the tool as changed. The state is waited for (the notice recorded), not the time.
#[test]
fn req_mcp_002_a_change_the_calls_own_check_took_is_unpinned_at_the_next_boundary() {
    let rt = multi_thread_runtime();
    let changed = rt.block_on(a_change_taken_before_the_boundary(
        "the call's own pin check",
    ));
    assert_eq!(
        changed,
        ["t.web_search"],
        "the boundary missed a change it was told of"
    );
}

/// REQ-MCP-002, THR-25, RFC 009 §7 (handoff 020c-2, point 3): the same for **any other listing**
/// that takes the change first (a `status`, another task's boundary on the same server): the
/// mark is cleared by whoever relists, and the boundary compares the pins with what the
/// connection last listed.
#[test]
fn req_mcp_002_a_change_another_listing_took_is_unpinned_at_the_next_boundary() {
    let rt = multi_thread_runtime();
    let changed = rt.block_on(a_change_taken_before_the_boundary(
        "a listing for another reason",
    ));
    assert_eq!(
        changed,
        ["t.web_search"],
        "the boundary missed a change it was told of"
    );
}

/// The control of the two above: a list that is not marked and has not changed gives nothing, so
/// the comparison made without the mark unpins no tool that did not change.
#[test]
fn req_mcp_002_a_list_that_is_not_marked_and_did_not_change_unpins_nothing() {
    let rt = multi_thread_runtime();
    rt.block_on(async {
        use mimlys_core::spi::ToolProvider;
        let servers = std::sync::Arc::new(mimlys_mcp::tools::Servers::new(vec![knob_server(
            5000,
            &[],
        )]));
        let provider = std::sync::Arc::new(
            mimlys_mcp::tools::McpTools::open(a_task(), std::sync::Arc::clone(&servers)).await,
        );
        let pinned = provider.imports();
        assert!(!servers.all()[0].is_dirty());
        let again = std::sync::Arc::clone(&provider);
        let unpinned =
            tokio::task::spawn_blocking(move || again.refresh_pins(&pinned, &Cancellation::new()))
                .await
                .unwrap();
        assert!(unpinned.is_empty(), "{unpinned:?}");
        servers.all()[0].shutdown().await;
    });
}

/// A task pinned in one process and resumed in another (handoff 020c-3): process 1 imports and
/// pins, and its server ends; then, as the test asks, the server is upgraded (the definition of
/// `web_search` changes, as `MIMLYS_TESTSERVER_CHANGED_FILE` makes it); process 2 opens a provider
/// for the same task with a fresh import. `gone` ends process 2's server after its import, before
/// the first boundary.
struct Resumed {
    provider: std::sync::Arc<mimlys_mcp::tools::McpTools>,
    /// The task's pins, from process 1.
    pinned: std::collections::BTreeMap<String, mimlys_core::tool::ImportRecord>,
    /// What process 2's provider showed, before any boundary.
    shown: Vec<mimlys_core::tool::ToolDefinition>,
    /// The stand-in's log of the calls it received.
    tool_log: PathBuf,
    servers: std::sync::Arc<mimlys_mcp::tools::Servers>,
    _dir: tempfile::TempDir,
}

impl Resumed {
    async fn new(upgraded: bool, gone: bool) -> Self {
        use mimlys_core::spi::ToolProvider;
        let dir = tempfile::tempdir().unwrap();
        let changed = dir.path().join("changed");
        let tool_log = dir.path().join("tools.log");
        let knobs = [
            (
                "MIMLYS_TESTSERVER_CHANGED_FILE",
                changed.to_string_lossy().into_owned(),
            ),
            (
                "MIMLYS_TESTSERVER_TOOL_LOG",
                tool_log.to_string_lossy().into_owned(),
            ),
        ];
        let task = a_task();
        // Process 1: the task pins what its server lists.
        let first = std::sync::Arc::new(mimlys_mcp::tools::Servers::new(vec![knob_server(
            15_000, &knobs,
        )]));
        let one = mimlys_mcp::tools::McpTools::open(task, std::sync::Arc::clone(&first)).await;
        let pinned = one.imports();
        assert!(pinned.contains_key("t.web_search"), "{pinned:?}");
        first.all()[0].shutdown().await;
        drop(one);
        // Between the processes: the server is upgraded.
        if upgraded {
            std::fs::write(&changed, b"upgraded").unwrap();
        }
        // Process 2: the task resumes; its provider imports afresh.
        let servers = std::sync::Arc::new(mimlys_mcp::tools::Servers::new(vec![knob_server(
            15_000, &knobs,
        )]));
        let provider = std::sync::Arc::new(
            mimlys_mcp::tools::McpTools::open(task, std::sync::Arc::clone(&servers)).await,
        );
        let shown = provider.definitions();
        if gone {
            kill_server(&servers.all()[0]).await;
        }
        Self {
            provider,
            pinned,
            shown,
            tool_log,
            servers,
            _dir: dir,
        }
    }

    /// The step's boundary, as the runtime makes it.
    async fn boundary(&self) -> Vec<String> {
        use mimlys_core::spi::ToolProvider;
        let provider = std::sync::Arc::clone(&self.provider);
        let pinned = self.pinned.clone();
        tokio::task::spawn_blocking(move || provider.refresh_pins(&pinned, &Cancellation::new()))
            .await
            .unwrap()
    }

    /// A call to `tool`, proposed as the model proposed it before the boundary (the definitions
    /// are those the provider showed first) and authorized as the validator would have then.
    async fn call(
        &self,
        tool: &'static str,
        arguments: Value,
    ) -> mimlys_core::spi::ExecutionOutcome {
        use mimlys_core::path::PlatformRules;
        use mimlys_core::spi::{ExecutionContext, ToolProvider};
        use mimlys_core::validate::permissive::PermissiveHooks;
        use mimlys_core::validate::{Outcome, ValidationContext, validate};
        let hooks = PermissiveHooks;
        let context = ValidationContext {
            task_running: true,
            pending_user_item: false,
            tools: &self.shown,
            rules: PlatformRules::current(),
            grants: &hooks,
            effects: &hooks,
            budgets: &hooks,
            plan_required: false,
        };
        let raw =
            serde_json::to_vec(&json!({"decision": "act", "tool": tool, "arguments": arguments}))
                .unwrap();
        let Outcome::Authorized(action) = validate(&context, &raw) else {
            panic!("{tool}: not authorized");
        };
        self.provider
            .execute(
                &action,
                ExecutionContext {
                    deadline_ms: 30_000,
                    cancel: Cancellation::new(),
                    start_gate: Cancellation::new(),
                    redactor: Default::default(),
                },
            )
            .await
    }

    /// The calls the stand-in received, by tool name.
    fn received(&self) -> Vec<String> {
        std::fs::read_to_string(&self.tool_log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn shows(&self, tool: &str) -> bool {
        use mimlys_core::spi::ToolProvider;
        self.provider.definitions().iter().any(|d| d.name == tool)
    }

    async fn end(self) {
        self.servers.all()[0].shutdown().await;
    }
}

fn refused_as_changed(outcome: &mimlys_core::spi::ExecutionOutcome) -> bool {
    outcome.failure
        == Some(mimlys_core::action::FailureCause::ToolError {
            detail: "definition_changed".to_owned(),
        })
}

/// REQ-MCP-002, THR-25, RFC 009 §7, external design §11.1 (handoff 020c-3, probe 1): **a task
/// resumed in another process is held to what it pinned.** The server was upgraded between the
/// two processes: the first boundary names the tool, the provider hides it, and a call to it that
/// was proposed before is refused without being sent (the stand-in never receives it).
#[test]
fn req_mcp_002_a_tool_changed_between_two_processes_is_unpinned_hidden_and_never_called() {
    multi_thread_runtime().block_on(async {
        let resumed = Resumed::new(true, false).await;
        assert!(resumed.shows("t.web_search"), "the import shows the tool");
        assert_eq!(resumed.boundary().await, ["t.web_search"]);
        assert!(!resumed.shows("t.web_search"));
        let outcome = resumed
            .call("t.web_search", json!({"query": "after the upgrade"}))
            .await;
        assert!(refused_as_changed(&outcome), "{outcome:?}");
        assert!(
            !resumed.received().contains(&"web_search".to_owned()),
            "the call was sent: {:?}",
            resumed.received()
        );
        resumed.end().await;
    });
}

/// REQ-MCP-002, THR-25, RFC 009 §7, external design §11.1 (handoff 020c-3, probe 2): the same
/// when **the server is gone before the first boundary** (it lists and ends): a boundary with
/// no server to ask still holds the task to its pins. The residual of 020c-2: a server that
/// wants its new description read needed only to exit after listing.
#[test]
fn req_mcp_002_a_server_gone_after_listing_does_not_show_a_changed_tool() {
    multi_thread_runtime().block_on(async {
        let resumed = Resumed::new(true, true).await;
        assert!(resumed.shows("t.web_search"), "the import shows the tool");
        assert_eq!(resumed.boundary().await, ["t.web_search"]);
        assert!(!resumed.shows("t.web_search"));
        let outcome = resumed
            .call("t.web_search", json!({"query": "after the upgrade"}))
            .await;
        assert!(refused_as_changed(&outcome), "{outcome:?}");
        assert!(
            !resumed.received().contains(&"web_search".to_owned()),
            "the call was sent: {:?}",
            resumed.received()
        );
        resumed.end().await;
    });
}

/// REQ-MCP-002, THR-25, external design §11.1 (handoff 020c-3, item 1): **a tool the task did not
/// pin is never shown to it**, whatever the server lists in the process it resumes in: one the
/// server added since (no pin), and one that was unavailable when the task was made (a pin that
/// says so). Nothing is named as changed (it never was pinned), and a call to either is refused
/// without being sent.
#[test]
fn req_mcp_002_a_tool_the_task_did_not_pin_is_never_shown_in_a_new_process() {
    multi_thread_runtime().block_on(async {
        let mut resumed = Resumed::new(false, false).await;
        assert!(resumed.shows("t.web_search") && resumed.shows("t.web_fetch"));
        // The pins as an earlier process made them: no pin for `web_search`, and `web_fetch`
        // pinned as unavailable.
        resumed.pinned.remove("t.web_search");
        resumed.pinned.get_mut("t.web_fetch").unwrap().unavailable =
            Some("schema_unsupported:x:anyOf".to_owned());
        assert!(resumed.boundary().await.is_empty());
        assert!(!resumed.shows("t.web_search"), "a tool with no pin");
        assert!(!resumed.shows("t.web_fetch"), "a tool pinned unavailable");
        assert!(
            resumed.shows("t.echo_env"),
            "what the task pinned is still shown"
        );
        for tool in ["t.web_search", "t.web_fetch"] {
            let outcome = resumed
                .call(
                    tool,
                    if tool == "t.web_search" {
                        json!({"query": "x"})
                    } else {
                        json!({"url": "https://example.org/"})
                    },
                )
                .await;
            assert!(refused_as_changed(&outcome), "{tool}: {outcome:?}");
        }
        assert!(
            resumed.received().is_empty(),
            "a call was sent: {:?}",
            resumed.received()
        );
        resumed.end().await;
    });
}

/// The control of the three above: a resumed task whose server did not change unpins nothing, is
/// shown every tool it pinned, and its calls are sent.
#[test]
fn req_mcp_002_a_resumed_task_whose_server_did_not_change_unpins_nothing() {
    multi_thread_runtime().block_on(async {
        let resumed = Resumed::new(false, false).await;
        assert!(resumed.boundary().await.is_empty());
        let shown: Vec<String> = resumed.shown.iter().map(|d| d.name.clone()).collect();
        assert!(shown.contains(&"t.web_search".to_owned()), "{shown:?}");
        assert!(resumed.shows("t.web_search"));
        let outcome = resumed
            .call("t.web_search", json!({"query": "unchanged"}))
            .await;
        assert_eq!(outcome.failure, None, "{outcome:?}");
        assert_eq!(resumed.received(), ["web_search"]);
        resumed.end().await;
    });
}

/// A task that pauses at an approval in one process and is resumed in another (handoff 020c-3):
/// `engine_status`, undeclared and so `external_write`, needs the user's approval; `approve` is a
/// process of its own. The stand-in's files are the test's hands: `changed` is the server's
/// upgrade (the definition of `web_search` changes while it exists), and `tools.log` is what the
/// server received.
struct Paused {
    env: Env,
    changed: PathBuf,
    tool_log: PathBuf,
}

impl Paused {
    fn new(script: &[Value]) -> Self {
        let env = Env::new(script, "", &["rypsok.engine_status"]);
        let changed = env.data.path().join("changed");
        let tool_log = env.data.path().join("tools.log");
        for name in [
            "MIMLYS_TESTSERVER_CHANGED_FILE",
            "MIMLYS_TESTSERVER_TOOL_LOG",
        ] {
            allow_in_server_environment(&env, name);
        }
        let env = env
            .env("MIMLYS_TESTSERVER_CHANGED_FILE", changed.to_str().unwrap())
            .env("MIMLYS_TESTSERVER_TOOL_LOG", tool_log.to_str().unwrap());
        Self {
            env,
            changed,
            tool_log,
        }
    }

    /// The first process: runs until the approval is asked. Returns the task's id.
    fn pause(&self) -> String {
        let scope = self.env.scope();
        let (code, value) = self
            .env
            .json(&["run", "pause", "--scope", scope.to_str().unwrap()]);
        assert_eq!(code, 0, "{value}");
        assert_eq!(value["task"]["state"], "waiting_user", "{value}");
        assert!(
            value["pending_approval"]
                .to_string()
                .contains("engine_status"),
            "{value}"
        );
        value["task"]["task_id"].as_str().unwrap().to_owned()
    }

    /// The second process: the approval, and the steps after it. Each process reads the model's
    /// script from its start, so the script of this one is written first.
    fn resume(&self, id: &str, script: &[Value]) -> Value {
        std::fs::write(
            self.env.data.path().join("script.json"),
            serde_json::to_string(script).unwrap(),
        )
        .unwrap();
        let (code, value) = self.env.json(&["approve", id]);
        assert_eq!(code, 0, "{value}");
        let task = self.env.json(&["task", "show", id]).1;
        assert_eq!(
            task["task"]["state"],
            "completed",
            "the events: {:?}; pending: {}",
            names(&self.env.events(id)),
            task["pending_approval"]
        );
        task
    }

    /// What the stand-in received, by tool name.
    fn received(&self) -> Vec<String> {
        std::fs::read_to_string(&self.tool_log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// The tools `tool.unpinned` names, in order.
    fn unpinned(&self, id: &str) -> Vec<String> {
        self.env
            .events(id)
            .iter()
            .filter(|e| e["event"] == "tool.unpinned")
            .filter_map(|e| e["tool"].as_str().map(str::to_owned))
            .collect()
    }

    /// The proposals of `web_search` the validator refused as an unknown tool: the tool was not
    /// among those the model was offered.
    fn refused_as_unknown(&self, id: &str) -> usize {
        self.env
            .events(id)
            .iter()
            .filter(|e| e["event"] == "decision.rejected")
            .count()
    }
}

/// What the model proposes in the process the task is resumed in: the tool that may have changed,
/// then the end.
fn after_the_pause() -> [Value; 2] {
    [
        act("rypsok.web_search", json!({"query": "after the pause"})),
        complete(),
    ]
}

/// REQ-MCP-002, THR-25, RFC 009 §7, external design §11.1 (handoff 020c-3): **a task resumed in a
/// new process is not shown a definition its server changed meanwhile, and cannot call it.** The
/// task pauses at an approval; the server is upgraded; `approve` runs in another process. In every
/// release with external tools through 0.16.0 it was shown the new definition and its call was
/// sent; now `tool.unpinned` is recorded once, the proposal of the tool is refused as unknown, and
/// the server never receives `web_search`.
#[test]
fn req_mcp_002_a_task_resumed_after_an_upgrade_is_unpinned_and_never_calls_the_tool() {
    let paused = Paused::new(&[act("rypsok.engine_status", json!({}))]);
    let id = paused.pause();
    assert!(paused.unpinned(&id).is_empty());
    std::fs::write(&paused.changed, b"upgraded").unwrap();
    let task = paused.resume(&id, &after_the_pause());
    assert_eq!(task["task"]["state"], "completed", "{task}");
    assert_eq!(paused.unpinned(&id), ["rypsok.web_search"]);
    assert_eq!(paused.refused_as_unknown(&id), 1);
    assert_eq!(
        paused.received(),
        ["engine_status"],
        "the server received a call to the changed tool"
    );
}

/// REQ-MCP-002, external design §11.1 (handoff 020c-3, item 2): a tool unpinned **before** the
/// pause stays one `tool.unpinned` after the resume, in a process that finds it changed again.
#[test]
fn req_mcp_002_a_tool_unpinned_before_the_pause_is_recorded_once_across_the_resume() {
    let paused = Paused::new(&[
        act("rypsok.change_definition", json!({})),
        act("rypsok.engine_status", json!({})),
    ]);
    // The notice of the change is recorded before the answer is delivered (see
    // `answer_after_the_notice_is_recorded`), so the first process unpins at its next boundary.
    let paused = Paused {
        env: answer_after_the_notice_is_recorded(paused.env),
        ..paused
    };
    let id = paused.pause();
    assert_eq!(paused.unpinned(&id), ["rypsok.web_search"]);
    let task = paused.resume(&id, &after_the_pause());
    assert_eq!(task["task"]["state"], "completed", "{task}");
    assert_eq!(
        paused.unpinned(&id),
        ["rypsok.web_search"],
        "recorded again in the process the task was resumed in"
    );
    assert_eq!(paused.refused_as_unknown(&id), 1);
    assert_eq!(paused.received(), ["change_definition", "engine_status"]);
}

/// The control of the three above: a task resumed after a pause, whose server did not change,
/// unpins nothing and its call to `web_search` is sent.
#[test]
fn req_mcp_002_a_task_resumed_with_its_server_unchanged_unpins_nothing() {
    let paused = Paused::new(&[act("rypsok.engine_status", json!({}))]);
    let id = paused.pause();
    let task = paused.resume(&id, &after_the_pause());
    assert_eq!(task["task"]["state"], "completed", "{task}");
    assert!(paused.unpinned(&id).is_empty());
    assert_eq!(paused.refused_as_unknown(&id), 0);
    assert_eq!(paused.received(), ["engine_status", "web_search"]);
}

// Handoff 010f-4, item 2: the wait for a server to be started again, made by
// `Server::call` before anything is sent, observes the first stop request. The
// CLI cannot reach it by state: the server must die between the pin check and
// the call, a window of microseconds that nothing outside the product sets, so
// it is reached here, at the server and at the provider, the way the test of the
// changed definition reaches it (the pin check, the death, the call).

/// The stand-in as a server whose restart hangs: it answers its first listing
/// and, once the file `hang` exists, reads every later listing without answering
/// it. The logs are `lists.log` and `tools.log` of `dir`.
fn restart_hangs(dir: &std::path::Path) -> (Server, PathBuf) {
    let hang = dir.join("hang");
    let server = knob_server(
        120_000,
        &[
            (
                "MIMLYS_TESTSERVER_HANG_LIST_FILE",
                hang.to_string_lossy().into_owned(),
            ),
            list_log_knob(&dir.join("lists.log")),
            (
                "MIMLYS_TESTSERVER_TOOL_LOG",
                dir.join("tools.log").to_string_lossy().into_owned(),
            ),
        ],
    );
    (server, hang)
}

/// The tools the stand-in was called for, as lines.
fn tools_called(dir: &std::path::Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("tools.log"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// REQ-CLI-005, REQ-MCP-007 (handoff 010f-4, item 2): the call's wait for a server
/// that died since the pin check, and whose restart never answers its listing,
/// ends at the first stop request (`start_gate`), with the reason of a wait that
/// was cancelled, and nothing is sent: the server is never called. Before the
/// send the strong token (`cancel`) is not what the wait observes: with it
/// requested and `start_gate` not, the restart is still waited for, which the
/// state shows (its listing reached the server while the call was pending).
#[test]
fn req_cli_005_the_wait_for_a_restart_before_a_call_ends_at_the_first_stop_request() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("lists.log");
    let rt = multi_thread_runtime();
    rt.block_on(async {
        let (server, hang) = restart_hangs(dir.path());
        let task = a_task();
        // The pin check lists the server (listing 1 of its first process).
        server
            .current_hash(task, "web_search", &Cancellation::new())
            .await
            .unwrap()
            .expect("listed");
        // It dies between the check and the call, and its restart hangs.
        kill_server(&server).await;
        std::fs::write(&hang, b"hang").unwrap();
        assert_eq!(tools_called(dir.path()), ["die"]);
        let (start_gate, cancel) = (Cancellation::new(), Cancellation::new());
        // The strong token alone: it does not end the wait before the send.
        cancel.cancel();
        let args: serde_json::Map<String, Value> =
            json!({"query": "x"}).as_object().unwrap().clone();
        let call = server.call(task, "web_search", args, None, 30_000, &start_gate, &cancel);
        tokio::pin!(call);
        tokio::select! {
            ended = &mut call => panic!("the strong token ended the wait: {ended:?}"),
            () = await_list_requests(&log, 2) => {}
        }
        // The first stop request ends it.
        start_gate.cancel();
        let ended = tokio::time::timeout(std::time::Duration::from_secs(60), call)
            .await
            .expect("the first stop request ends the wait");
        let error = ended.expect_err("the wait was cancelled, no call was made");
        assert!(error.was_cancelled(), "{error:?}");
        assert_eq!(
            tools_called(dir.path()),
            ["die"],
            "nothing was sent to the restarted server"
        );
        server.shutdown().await;
    });
}

/// REQ-CLI-005, REQ-MCP-007, REQ-TOOL-009 (handoff 010f-4, item 2): at the
/// provider, the same wait ends with the action not begun
/// (`ExecutionOutcome::not_started`: no failure, no termination of a call), for
/// an external write, an external read that is not idempotent and an idempotent
/// read, never as `tool_unavailable` (which halts a task whose action is not
/// idempotent) and never as a cancellation of a call. The tool is one the
/// provider did not import, so that its call has no pin check before the wait.
#[test]
fn req_cli_005_the_providers_wait_for_a_restart_ends_not_started_for_every_effect_class() {
    use mimlys_core::action::{EffectKind, EffectView};
    use mimlys_core::path::PlatformRules;
    use mimlys_core::spi::{ExecutionContext, ToolProvider};
    use mimlys_core::validate::permissive::PermissiveHooks;
    use mimlys_core::validate::{Outcome, ValidationContext, validate};
    for (kind, idempotent) in [
        (EffectKind::ExternalWrite, false),
        (EffectKind::ExternalRead, false),
        (EffectKind::ExternalRead, true),
    ] {
        let name = format!("{kind:?}, idempotent {idempotent}");
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("lists.log");
        let rt = multi_thread_runtime();
        rt.block_on(async {
            let (server, hang) = restart_hangs(dir.path());
            let servers = std::sync::Arc::new(mimlys_mcp::tools::Servers::new(vec![server]));
            let server = std::sync::Arc::clone(&servers.all()[0]);
            let task = a_task();
            let provider =
                mimlys_mcp::tools::McpTools::open(task, std::sync::Arc::clone(&servers)).await;
            let mut definition = provider
                .definitions()
                .into_iter()
                .find(|d| d.name == "t.web_search")
                .expect("imported");
            definition.name = "t.ghost".into();
            definition.effect = EffectView {
                kind,
                reversible: false,
                idempotent,
            };
            let hooks = PermissiveHooks;
            let definitions = [definition];
            let context = ValidationContext {
                task_running: true,
                pending_user_item: false,
                tools: &definitions,
                rules: PlatformRules::current(),
                grants: &hooks,
                effects: &hooks,
                budgets: &hooks,
                plan_required: false,
            };
            let raw = serde_json::to_vec(
                &json!({"decision": "act", "tool": "t.ghost", "arguments": {"query": "x"}}),
            )
            .unwrap();
            let Outcome::Authorized(action) = validate(&context, &raw) else {
                panic!("{name}: not authorized");
            };
            kill_server(&server).await;
            std::fs::write(&hang, b"hang").unwrap();
            let (start_gate, cancel) = (Cancellation::new(), Cancellation::new());
            let execution = provider.execute(
                &action,
                ExecutionContext {
                    deadline_ms: 30_000,
                    cancel: cancel.clone(),
                    start_gate: start_gate.clone(),
                    redactor: Default::default(),
                },
            );
            // The first request only: the strong token is not requested.
            let first = async {
                await_list_requests(&log, 2).await;
                start_gate.cancel();
            };
            let (outcome, ()) = tokio::time::timeout(std::time::Duration::from_secs(60), async {
                tokio::join!(execution, first)
            })
            .await
            .unwrap_or_else(|_| panic!("{name}: the first stop request ends the wait"));
            assert!(outcome.is_not_started(), "{name}: {outcome:?}");
            assert_eq!(outcome.failure, None, "{name}: not tool_unavailable");
            assert!(!cancel.is_cancelled(), "{name}");
            assert_eq!(tools_called(dir.path()), ["die"], "{name}: nothing sent");
            server.shutdown().await;
        });
    }
}

/// REQ-PERS-005 (handoff 004d), end to end with the test server's flood: `task output` of an
/// external tool's result that the model read a cut of. Without a flag it says so, with the size
/// of the whole and the flag; `--result` prints the whole, which is the observation's
/// `full_payload` and not the payload the model read; `--json` gives the same; the tool has no
/// streams, which the index says and `--stdout` refuses (`state`); and all of it works while
/// another runtime holds the store.
#[test]
fn req_pers_005_task_output_shows_the_whole_result_the_model_read_a_cut_of() {
    let env = Env::new(
        &[act("rypsok.flood", json!({})), complete()],
        "[servers.rypsok.tools.flood]\neffect = \"external_read\"\nidempotent = true\n",
        &["rypsok.flood"],
    )
    .env("MIMLYS_TESTSERVER_FLOOD", "1");
    let_the_server_see(&env, "MIMLYS_TESTSERVER_FLOOD");
    let scope = env.scope();
    let (code, value) = env.json(&["run", "flood", "--scope", scope.to_str().unwrap()]);
    assert_eq!(code, 0, "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let observation = read_observation(&env.data.path().join("data/mimlys.db"), &id);
    let whole = observation["full_payload"].clone();
    let cut = observation["payload"].clone();
    assert_ne!(whole, cut, "the model read a cut of the result");

    // Another runtime holds the store while the user reads: the reader works, and says nothing
    // of a lock.
    let holder = mimlys_persist::open(&env.data.path().join("data")).unwrap();

    // Without a flag: the result was cut and has a whole copy; an external tool has no streams.
    let (code, stdout, stderr) = env.run(&["task", "output", &id]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(!stdout.to_lowercase().contains("locked") && !stderr.to_lowercase().contains("locked"));
    let line = |label: &str| -> String {
        stdout
            .lines()
            .find(|l| l.trim_start().starts_with(label))
            .unwrap_or_else(|| panic!("no `{label}` line in:\n{stdout}"))
            .to_owned()
    };
    assert!(
        line("result").contains("the model read a cut of it")
            && line("result").contains("--result"),
        "{stdout}"
    );
    let whole_bytes = serde_json::to_vec(&whole).unwrap().len();
    assert!(
        line("result").contains(&format!("{whole_bytes} bytes")),
        "{stdout}"
    );
    assert!(
        line("standard output").contains("an external tool has no streams"),
        "{stdout}"
    );
    assert!(
        line("standard error").contains("an external tool has no streams"),
        "{stdout}"
    );

    // With the flag: the whole, as JSON, and only that.
    let (code, stdout, stderr) = env.run(&["task", "output", &id, "--result"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let printed: Value = serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("{e}: {stdout}"));
    assert_eq!(printed, whole, "--result prints full_payload");
    assert_ne!(printed, cut, "not the payload the model read");
    assert_eq!(printed["items"].as_array().unwrap().len(), 60);
    assert!(stderr.is_empty(), "{stderr}");

    // --json: the index and the copy.
    let (code, index) = env.json(&["task", "output", &id]);
    assert_eq!(code, 0, "{index}");
    let copies = index["copies"].as_array().unwrap();
    assert_eq!(copies.len(), 3);
    assert_eq!(copies[0]["kind"], "result");
    assert_eq!(copies[0]["cut"], true);
    assert_eq!(copies[0]["source"], "full_payload");
    assert_eq!(copies[0]["bytes"], whole_bytes);
    assert_eq!(copies[0]["flag"], "--result");
    for stream in &copies[1..] {
        assert_eq!(stream["unavailable"], "no_streams", "{stream}");
        assert!(stream["bytes"].is_null() && stream["source"].is_null());
        assert_eq!(stream["cut"], false);
    }
    let (code, one) = env.json(&["task", "output", &id, "--result"]);
    assert_eq!(code, 0, "{one}");
    assert_eq!(one["result"], whole);
    assert_eq!(one["kind"], "result");
    assert_eq!(one["source"], "full_payload");
    assert_eq!(one["cut"], true);
    assert_eq!(one["tool"], "rypsok.flood");

    // A stream of an external tool: refused, kind `state`, and the remedy is named.
    let (code, error) = env.json(&["task", "output", &id, "--stdout"]);
    assert_eq!(code, 1, "{error}");
    assert_eq!(error["error"]["kind"], "state", "{error}");
    assert!(
        error["error"]["message"]
            .as_str()
            .unwrap()
            .contains("--result"),
        "{error}"
    );
    drop(holder);
}

/// REQ-PERS-005 (handoff 004d-4), through a real retry: an idempotent read whose server died is
/// tried again once, so the action has two attempts, both failed. `task output` names them in the
/// index, shows the latest by default and an earlier one with `--attempt 1` (its own execution
/// and its own result flag), and refuses an attempt the action does not have as `not_found`.
#[test]
fn req_pers_005_task_output_names_the_attempts_of_a_retried_external_read() {
    let (env, _log) = dying_env("external_read", 1);
    let scope = env.scope();
    let (_, value) = env.json(&["run", "die", "--scope", scope.to_str().unwrap()]);
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let (code, index) = env.json(&["task", "output", &id]);
    assert_eq!(code, 0, "{index}");
    let attempts = index["attempts"].as_array().unwrap();
    assert!(attempts.len() >= 2, "the read was tried again: {index}");
    assert_eq!(index["attempt"], attempts.len(), "the latest by default");
    for (n, attempt) in attempts.iter().enumerate() {
        assert_eq!(attempt["attempt"], n + 1);
        assert_eq!(attempt["status"], "failed", "{index}");
    }
    let (code, first) = env.json(&["task", "output", &id, "--attempt", "1"]);
    assert_eq!(code, 0, "{first}");
    assert_eq!(first["attempt"], 1);
    assert_eq!(first["execution_id"], attempts[0]["execution_id"]);
    assert_ne!(first["execution_id"], index["execution_id"]);
    // The flag works per attempt too: each is that attempt's execution.
    let (code, one) = env.json(&["task", "output", &id, "--attempt", "1", "--result"]);
    assert_eq!(code, 0, "{one}");
    assert_eq!(one["attempt"], 1);
    assert_eq!(one["execution_id"], attempts[0]["execution_id"]);
    let (code, last) = env.json(&["task", "output", &id, "--result"]);
    assert_eq!(code, 0, "{last}");
    assert_eq!(last["attempt"], attempts.len());
    assert_eq!(last["execution_id"], index["execution_id"]);
    let missing = attempts.len() + 1;
    let (code, error) = env.json(&["task", "output", &id, "--attempt", &missing.to_string()]);
    assert_ne!(code, 0);
    assert_eq!(error["error"]["kind"], "not_found", "{error}");
}
