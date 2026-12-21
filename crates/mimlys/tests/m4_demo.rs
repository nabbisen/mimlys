//! The M4 demonstration (external design §23; RFCs 007 and 008): a model
//! repairs a scripted defect in a JavaScript workload within LIM-T1 steps
//! through the OpenAI-compatible adapter, with segments 1–4 byte-stable
//! across the run. The protocol is proven against the mock server in every
//! test run; the real-engine run is executed when `MIMLYS_M4_BACKEND_URL`
//! and `MIMLYS_M4_MODEL` name a server, and its transcript goes into the
//! report (`docs/src/maintainers/m4-report.md`).
//!
//! The QuickJS build comes from `MIMLYS_QJS_WASM` when set, else from the
//! pinned artifact through `mimlys interpreters install` (network).

use mimlys_model::mock::{MockConfig, MockServer, Reply, ToolsSupport, UsageStyle};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

mod common;
use common::run_bounded;

/// The QuickJS module, fetched once per test run.
fn qjs() -> PathBuf {
    static MODULE: OnceLock<PathBuf> = OnceLock::new();
    MODULE
        .get_or_init(|| {
            if let Some(p) = std::env::var_os("MIMLYS_QJS_WASM") {
                return PathBuf::from(p);
            }
            let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/interpreters");
            let data = cache.join("data");
            let pinned = mimlys_exec::interpreters::pinned("javascript").unwrap();
            let path = mimlys_exec::interpreters::default_module_path(&data, pinned.sha256);
            if !path.is_file() {
                std::fs::create_dir_all(&data).unwrap();
                let config = cache.join("config.toml");
                std::fs::write(
                    &config,
                    format!(
                        "config_version = 2\n[runtime]\ndata_dir = {:?}\n[backends.default]\n",
                        data.to_string_lossy()
                    ),
                )
                .unwrap();
                let registry = common::Registry::new();
                let out = common::mimlys_in(&registry)
                    .args([
                        "--config",
                        config.to_str().unwrap(),
                        "interpreters",
                        "install",
                        "javascript",
                    ])
                    .env("MIMLYS_CONFIG", "")
                    .output()
                    .unwrap();
                assert!(
                    out.status.success(),
                    "{}",
                    String::from_utf8_lossy(&out.stderr)
                );
            }
            path
        })
        .clone()
}

const SUM_JS: &str = "// Sums the integers from 1 to n inclusive.\nexport function sum(n) {\n  let total = 0;\n  for (let i = 1; i < n; i++) {\n    total += i;\n  }\n  return total;\n}\n";
const FIXED_SUM_JS: &str = "// Sums the integers from 1 to n inclusive.\nexport function sum(n) {\n  let total = 0;\n  for (let i = 1; i <= n; i++) {\n    total += i;\n  }\n  return total;\n}\n";
const TEST_JS: &str = "import { sum } from '/workspace/tools/sum.js';\nconst cases = [[1, 1], [4, 10], [10, 55]];\nconst failures = [];\nfor (const [n, want] of cases) {\n  const got = sum(n);\n  if (got !== want) { failures.push(`sum(${n}) = ${got}, want ${want}`); }\n}\nif (failures.length > 0) { throw new Error('FAIL ' + failures.join('; ')); }\nconsole.log('ok');\n";

/// The project: a module with an off-by-one and a test that prints `ok`
/// or exits 1.
fn scope() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("tools")).unwrap();
    std::fs::create_dir_all(dir.path().join("tests")).unwrap();
    std::fs::write(dir.path().join("tools/sum.js"), SUM_JS).unwrap();
    std::fs::write(dir.path().join("tests/sum.test.js"), TEST_JS).unwrap();
    dir
}

/// The goal and the completion check shared by both runs. `run_script`
/// takes the source text, so the check carries the test file's content;
/// it imports the module from the workspace.
const GOAL: &str = "tests/sum.test.js throws when run with run_script: fix tools/sum.js so that the test prints ok. Read both files first; run the test with run_script (language javascript, the test file's content as source).";

fn run_test() -> Value {
    json!({"language": "javascript", "source": TEST_JS, "mode": "read_only"})
}

fn completion_check() -> String {
    json!({"tool": "run_script", "arguments": run_test()}).to_string()
}

struct Env {
    registry: common::Registry,
    data: tempfile::TempDir,
    config: PathBuf,
}

impl Env {
    fn new(backend: &str) -> Self {
        let data = tempfile::tempdir().unwrap();
        let config = data.path().join("config.toml");
        std::fs::write(
            &config,
            format!(
                "config_version = 2\n[runtime]\ndata_dir = {:?}\n[backends.default]\n{backend}\n[interpreters.javascript]\nmodule = {:?}\n",
                data.path().join("data").to_string_lossy(),
                qjs().to_string_lossy(),
            ),
        )
        .unwrap();
        Self {
            registry: common::Registry::new(),
            data,
            config,
        }
    }

    /// A `config_version = 2` file with `backends` written after `[runtime]`: the backends and
    /// the effort levels of the real-engine test.
    fn with_backends(backends: &str) -> Self {
        let data = tempfile::tempdir().unwrap();
        let config = data.path().join("config.toml");
        std::fs::write(
            &config,
            format!(
                "config_version = 2\n[runtime]\ndata_dir = {:?}\n[interpreters.javascript]\nmodule = {:?}\n{backends}",
                data.path().join("data").to_string_lossy(),
                qjs().to_string_lossy(),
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

    fn json(&self, args: &[&str]) -> (i32, Value) {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let (code, stdout, stderr) = self.run(&all);
        let value = serde_json::from_str(stdout.trim())
            .unwrap_or_else(|e| panic!("not JSON ({e}): {stdout}\n{stderr}"));
        (code, value)
    }

    fn tree(&self, task_id: &str) -> PathBuf {
        self.data
            .path()
            .join("data/workspaces")
            .join(task_id)
            .join("tree")
    }
}

/// The scripted repair: read the test, read the module, run the test (it
/// fails), replace the comparison, run the test (ok), complete.
fn repair_script() -> Vec<Reply> {
    let act = |tool: &str, args: Value| {
        Reply::Decision(json!({"decision": "act", "tool": tool, "arguments": args}))
    };
    vec![
        Reply::Decision(
            json!({"decision": "plan", "steps": ["read the test and the module", "run the test", "fix the loop bound", "run the test again"]}),
        ),
        act("read_file", json!({"path": "tests/sum.test.js"})),
        act("read_file", json!({"path": "tools/sum.js"})),
        act("run_script", run_test()),
        act(
            "replace_in_file",
            json!({"path": "tools/sum.js", "find": "i < n", "replace": "i <= n"}),
        ),
        act("run_script", run_test()),
        Reply::Decision(
            json!({"decision": "complete", "summary": "the loop now includes n; the test prints ok"}),
        ),
    ]
}

/// External design §23, M4, against the mock server in the envelope
/// transport (the mock refuses `tools`, as an engine without function calling
/// does, so `auto` resolves to `envelope`): the adapter carries the loop end
/// to end (`completed{verified}` within LIM-T1 steps), the probe is visible in
/// `status` and `runtime.started`, the task records its backend, the prefix of
/// segments 1–4 is byte-stable across the run, and the usage the server
/// reports reaches the metrics.
#[test]
fn m4_mock_engine_repairs_the_defect() {
    repairs_the_defect(false);
}

/// The same demonstration in the `tool_calls` transport (RFC 012; REQ-MDL-009,
/// external design §15.4): the mock accepts `tools`, `auto` resolves to
/// `tool_calls`, every decision is one structured call, the history travels as
/// native turns, and the request never ends with an assistant message.
#[test]
fn m4_mock_engine_repairs_the_defect_with_tool_calls() {
    repairs_the_defect(true);
}

fn repairs_the_defect(native: bool) {
    let server = MockServer::start(
        MockConfig {
            refuse_formats: vec!["json_schema".into()],
            tools: if native {
                ToolsSupport::Accept
            } else {
                MockConfig::default().tools
            },
            ..MockConfig::default()
        },
        repair_script(),
    );
    let env = Env::new(&format!(
        "kind = \"openai_compatible\"\nurl = {:?}\nmodel = \"test-model\"\nstructured_output = \"auto\"",
        server.url()
    ));
    let scope = scope();

    let (_, status) = env.json(&["status"]);
    assert_eq!(status["backends"][0]["kind"], "openai_compatible");
    assert_eq!(status["backends"][0]["model"], "test-model");
    assert_eq!(status["backends"][0]["locality"], "local");
    assert_eq!(status["backends"][0]["reachable"], true);
    assert_eq!(status["backends"][0]["model_listed"], true);
    if native {
        assert_eq!(status["backends"][0]["decision_transport"], "tool_calls");
        assert_eq!(status["backends"][0]["structured_output"], Value::Null);
        assert_eq!(status["backends"][0]["fell_back"], false);
    } else {
        assert_eq!(status["backends"][0]["decision_transport"], "envelope");
        assert_eq!(status["backends"][0]["structured_output"], "json_object");
        assert_eq!(status["backends"][0]["fell_back"], true);
    }

    let (code, value) = env.json(&[
        "run",
        GOAL,
        "--scope",
        scope.path().to_str().unwrap(),
        "--completion-check",
        &completion_check(),
    ]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["task"]["state"], "completed", "{value}");
    assert_eq!(value["task"]["completion"], "verified", "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    assert_eq!(
        std::fs::read_to_string(env.tree(&id).join("tools/sum.js")).unwrap(),
        FIXED_SUM_JS
    );
    assert_eq!(
        std::fs::read_to_string(scope.path().join("tools/sum.js")).unwrap(),
        SUM_JS,
        "the project is untouched until promotion"
    );

    // Every decision request carried json_object (envelope) or the functions
    // (tool_calls); segments 1–4 are byte-stable.
    let requests = server.decision_requests();
    assert!(requests.len() >= 7, "{}", requests.len());
    let first = &requests[0].body["messages"];
    for (k, r) in requests.iter().enumerate() {
        if native {
            assert!(r.body.get("response_format").is_none());
            assert!(r.body.get("tool_choice").is_none());
            assert_eq!(r.body["parallel_tool_calls"], false);
            assert_eq!(
                r.body["tools"], requests[0].body["tools"],
                "the functions changed at request {k}"
            );
            assert_native_turns(k, r.body["messages"].as_array().unwrap());
        } else {
            assert_eq!(r.body["response_format"]["type"], "json_object");
            assert!(r.body.get("tools").is_none());
        }
        assert_eq!(
            r.body["messages"][0], first[0],
            "segments 1–3 changed at request {k}"
        );
        assert_eq!(
            r.body["messages"][1], first[1],
            "segment 4 changed at request {k}"
        );
        assert_eq!(r.body["max_tokens"], 4096);
        assert_eq!(r.body["stream"], false);
    }

    let (_, task) = env.json(&["task", "show", &id]);
    assert_eq!(
        task["task"]["versions"]["backend"]["kind"],
        "openai_compatible"
    );
    assert_eq!(task["task"]["versions"]["backend"]["model"], "test-model");
    let (_, events) = env.json(&["events", &id]);
    let names: Vec<&str> = events
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["record"]["event"].as_str())
        .collect();
    assert!(names.contains(&"workspace.snapshot"), "{names:?}");
    assert!(!names.contains(&"decision.rejected"), "{names:?}");
    let (_, metrics) = env.json(&["metrics", "--task", &id]);
    let c = &metrics["context"];
    eprintln!(
        "m4 mock run: {} decision requests; context {}",
        requests.len(),
        c
    );
    for (k, r) in requests.iter().enumerate() {
        let chars: usize = r.body["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["content"].as_str().unwrap_or("").chars().count())
            .sum::<usize>()
            + r.body
                .get("tools")
                .map_or(0, |t| t.to_string().chars().count());
        eprintln!(
            "  request {k}: {} messages, {chars} chars",
            r.body["messages"].as_array().unwrap().len()
        );
    }
    assert!(c["measured_steps"].as_u64().unwrap() >= 7);
    assert!(c["prompt_tokens"].as_u64().unwrap() > 0, "{c}");
    assert!(c["cached_tokens"].as_u64().unwrap() > 0, "{c}");
    assert!(c["prefix_ratio"].as_f64().unwrap() > 0.5, "{c}");
    assert!(c["chars_per_prompt_token"].as_f64().unwrap() > 1.0, "{c}");
    assert_eq!(c["over_budget_steps"], 0);
    assert_eq!(
        metrics["events_by_name"]["runtime.started"],
        Value::Null,
        "runtime.started has no task"
    );
    // REQ-PERS-013: one command wrote (`run`); `status`, `task show`, `events`
    // and `metrics` only read, and a reader records no `runtime.started`.
    let (_, all) = env.json(&["metrics"]);
    assert_eq!(
        all["events_by_name"]["runtime.started"].as_u64().unwrap(),
        1,
        "{all}"
    );
}

/// External design §15.4: every call is answered by the next message with the
/// same id, and the request does not end with an `assistant` message.
fn assert_native_turns(request: usize, messages: &[Value]) {
    let mut open: Option<&str> = None;
    for (i, m) in messages.iter().enumerate() {
        match m["role"].as_str().unwrap() {
            "assistant" => {
                assert!(open.is_none(), "request {request}, message {i}");
                let id = m["tool_calls"][0]["id"]
                    .as_str()
                    .unwrap_or_else(|| panic!("request {request}, message {i}: no call"));
                open = Some(id);
            }
            "tool" => {
                assert_eq!(
                    open.take(),
                    m["tool_call_id"].as_str(),
                    "request {request}, message {i}"
                );
            }
            _ => assert!(open.is_none(), "request {request}, message {i}"),
        }
    }
    assert!(open.is_none(), "request {request}: an unanswered call");
    assert_ne!(
        messages.last().unwrap()["role"],
        "assistant",
        "request {request} ends with an assistant message"
    );
}

/// RFC 008 §2: `auto` that ends at plain text is announced once by `run`
/// and shown by `status`; `schema` against a refusing server is a startup
/// error naming the fix; an unreachable server halts the first step
/// `backend_unavailable` instead of refusing the command.
#[test]
fn m4_structured_output_is_visible() {
    let server = MockServer::start(
        MockConfig {
            refuse_formats: vec!["json_schema".into(), "json_object".into()],
            usage: UsageStyle::None,
            ..MockConfig::default()
        },
        vec![Reply::Decision(
            json!({"decision": "complete", "summary": "demo"}),
        )],
    );
    let env = Env::new(&format!(
        "kind = \"openai_compatible\"\nurl = {:?}\nmodel = \"test-model\"",
        server.url()
    ));
    let scope = scope();
    let (code, stdout, _) = env.run(&["run", GOAL, "--scope", scope.path().to_str().unwrap()]);
    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("structured output: none"), "{stdout}");
    let (_, status) = env.json(&["status"]);
    assert_eq!(status["backends"][0]["structured_output"], "none");
    assert_eq!(status["backends"][0]["fell_back"], true);

    let env = Env::new(&format!(
        "kind = \"openai_compatible\"\nurl = {:?}\nmodel = \"test-model\"\nstructured_output = \"schema\"",
        server.url()
    ));
    // `status` says it on the backend's own line and goes on, exit 0 (handoff 015a-5, item 4: it
    // used to stop with this reason, and so hid every other backend); a command that would run a
    // step with this backend still stops, with the same reason.
    let (code, stdout, stderr) = env.run(&["status"]);
    assert_eq!(code, 0, "{stderr}");
    let line = stdout
        .lines()
        .find(|l| l.starts_with("backend         default:"))
        .unwrap_or_else(|| panic!("no backend line: {stdout}"));
    assert!(line.contains("cannot be used"), "{line}");
    assert!(line.contains("refuses json_schema"), "{line}");
    assert!(line.contains("structured_output"), "{line}");
    let (_, status) = env.json(&["status"]);
    assert!(
        status["backends"][0]["error"]
            .as_str()
            .unwrap()
            .contains("refuses json_schema"),
        "{status}"
    );
    let (code, _, stderr) = env.run(&["run", GOAL, "--scope", scope.path().to_str().unwrap()]);
    assert_eq!(code, 1);
    assert!(stderr.contains("refuses json_schema"), "{stderr}");
    assert!(stderr.contains("structured_output"), "{stderr}");

    let env =
        Env::new("kind = \"openai_compatible\"\nurl = \"http://127.0.0.1:9/v1\"\nmodel = \"m\"");
    let (code, status) = env.json(&["status"]);
    assert_eq!(code, 0);
    assert_eq!(status["backends"][0]["reachable"], false);
    assert_eq!(status["backends"][0]["detail"], "transport");
    // A creation that starts the task is refused, and nothing is created (external design 20).
    let (code, _, stderr) = env.run(&["run", GOAL, "--scope", scope.path().to_str().unwrap()]);
    assert_eq!(code, 1, "{stderr}");
    assert!(stderr.contains("does not answer"), "{stderr}");
    assert!(stderr.contains("no task was created"), "{stderr}");
    // A task held and started later meets the backend at its first request, and halts.
    let (code, made) = env.json(&[
        "task",
        "new",
        GOAL,
        "--hold",
        "--scope",
        scope.path().to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{made}");
    let id = made["task"]["task_id"].as_str().unwrap().to_owned();
    let (code, value) = env.json(&["task", "resume", &id]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["task"]["state"], "halted", "{value}");
    assert_eq!(
        value["task"]["halt_reason"], "backend_unavailable",
        "{value}"
    );
}

/// The text of an environment variable when it is set and not empty.
fn env_text(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|s| !s.is_empty())
}

/// External design §23, M4, against a real local engine: run when
/// `MIMLYS_M4_BACKEND_URL` and `MIMLYS_M4_MODEL` are set (llama-server or
/// Ollama). Prints the transcript and the measures for the report.
///
/// **The verdict is the completion check, and nothing else** (handoff 015c, item 1): the task
/// passes when it is `completed` with the completion `verified` (the check ran the test file
/// after the last change and it printed `ok`). The text of the repair is not looked at: `i <= n`
/// is one correct repair and `return total + n` is another, and a verified completion must not
/// be reported as a failure for being the second (M8 report §3).
///
/// **The level** is `MIMLYS_M4_EFFORT` (`quick`, `standard` or `deep`; absent: no flag). For
/// `deep` the second backend is `MIMLYS_M4_DEEP_BACKEND_URL` and `MIMLYS_M4_DEEP_MODEL`, written
/// as `[backends.deep]` and named by `[effort.deep]`; without them the level has no key and is
/// refused when chosen (REQ-TASK-013), which the test then reports as it is.
///
/// **A run on a CPU engine takes minutes**, longer than the suites' bound of 180 s:
/// `MIMLYS_TEST_BOUND_SECS` raises the bound of the command the test runs (the suites never set it).
#[test]
fn m4_real_engine_repairs_the_defect() {
    let (Some(url), Some(model)) = (
        env_text("MIMLYS_M4_BACKEND_URL"),
        env_text("MIMLYS_M4_MODEL"),
    ) else {
        eprintln!(
            "skipped: set MIMLYS_M4_BACKEND_URL and MIMLYS_M4_MODEL to run against a local engine"
        );
        return;
    };
    let effort = env_text("MIMLYS_M4_EFFORT");
    let mut backends = format!(
        "[backends.default]\nkind = \"openai_compatible\"\nurl = {url:?}\nmodel = {model:?}\nstructured_output = \"auto\"\ntimeout_ms = 600000\n"
    );
    if let (Some(deep_url), Some(deep_model)) = (
        env_text("MIMLYS_M4_DEEP_BACKEND_URL"),
        env_text("MIMLYS_M4_DEEP_MODEL"),
    ) {
        backends.push_str(&format!(
            "[backends.deep]\nkind = \"openai_compatible\"\nurl = {deep_url:?}\nmodel = {deep_model:?}\nstructured_output = \"auto\"\ntimeout_ms = 600000\n[effort.deep]\nbackend = \"deep\"\n"
        ));
    }
    let env = Env::with_backends(&backends);
    let scope = scope();
    let (_, status) = env.json(&["status"]);
    eprintln!(
        "status: {}",
        serde_json::to_string_pretty(&status["backends"][0]).unwrap()
    );
    assert_eq!(status["backends"][0]["reachable"], true, "{status}");
    let mut args = vec![
        "run",
        GOAL,
        "--scope",
        scope.path().to_str().unwrap(),
        "--completion-check",
    ];
    let check = completion_check();
    args.push(&check);
    if let Some(level) = &effort {
        args.extend(["--effort", level]);
    }
    let (code, value) = env.json(&args);
    let id = value["task"]["task_id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let (_, events) = env.json(&["events", &id]);
    eprintln!("events: {}", serde_json::to_string_pretty(&events).unwrap());
    let (_, metrics) = env.json(&["metrics", "--task", &id]);
    eprintln!(
        "metrics: {}",
        serde_json::to_string_pretty(&metrics["context"]).unwrap()
    );
    // What the task cost, as `task show` says it (the acceptance of handoff 015c records it).
    let (_, shown) = env.json(&["task", "show", &id]);
    eprintln!("cost: {}", shown["cost"]);
    // What the repair was, for the transcript only: it decides nothing.
    if let Ok(sum) = std::fs::read_to_string(env.tree(&id).join("tools/sum.js")) {
        eprintln!("repaired tools/sum.js:\n{sum}");
    }
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["task"]["state"], "completed", "{value}");
    assert_eq!(value["task"]["completion"], "verified", "{value}");
}

/// What one run of the M4 task against an engine of the model job came to, as the run records it.
struct ModelJobRun {
    state: String,
    failure_reason: Option<String>,
    /// Why a `halted` task stopped (`halt_reason`), for the record.
    halt_reason: Option<String>,
    completion: Option<String>,
    /// The decisions the runtime rejected (`decision.rejected`), for the record.
    rejected: usize,
    /// The steps that finished (`step.finished` events).
    steps: usize,
    /// The transport of each decision the model's engine answered (`decision.received`).
    transports: Vec<String>,
    /// Whether the run's own document is an error.
    error: Option<Value>,
}

/// The model job's verdict on one run (external design §22.5, "End to end"): the task reached a
/// terminal state, or waits for the user (an approval, a question, a plan); the run is no
/// runtime error; and every decision the model made was a native tool call (`decision.received{transport}` of the
/// model's own, `actor` `model`, is `tool_calls`, and there is at least one). Whether the completion is `verified` is reported,
/// never required: a 0.5B to 3B model's repair is not asked for (M4 report §7 is the 7B's).
///
/// A terminal state is `completed`, `cancelled`, or `failed` by the model's own `give_up`
/// (`model_gave_up`); a `failed` the runtime caused (`unrecoverable`, `workspace_lost`) and a
/// `halted` task (a budget, a rejection, the backend or a tool gone) are a runtime stopping where
/// the task is neither done nor waiting, and are not "end to end".
fn verdict_of_a_model_run(run: &ModelJobRun) -> Result<(), String> {
    if let Some(error) = &run.error {
        return Err(format!("the run ended with an error: {error}"));
    }
    let ended = match run.state.as_str() {
        "completed" | "cancelled" | "waiting_user" => true,
        "failed" => run.failure_reason.as_deref() == Some("model_gave_up"),
        _ => false,
    };
    if !ended {
        return Err(format!(
            "the task is `{}`{}: not a terminal state, and not waiting for the user",
            run.state,
            run.failure_reason
                .as_ref()
                .or(run.halt_reason.as_ref())
                .map(|r| format!(" ({r})"))
                .unwrap_or_default()
        ));
    }
    if run.transports.is_empty() {
        return Err("no decision was received: the transport cannot be read".into());
    }
    if let Some(other) = run.transports.iter().find(|t| *t != "tool_calls") {
        return Err(format!(
            "a decision came by `{other}`, not by a native tool call (`tool_calls`)"
        ));
    }
    Ok(())
}

/// The model job's end-to-end test (handoff 019d, item 3; external design §22.5): the M4 task
/// (`GOAL`, the project, `completion_check()`) against the real engine the job started at its usual
/// address, with the pinned small model, through native tool calls.
///
/// **It needs an engine, and its absence fails**: `MIMLYS_MODEL_JOB` (the engine: `llama-server` or
/// `ollama`), `MIMLYS_M4_BACKEND_URL` and `MIMLYS_M4_MODEL`, which `scripts/model-engine.sh start`
/// sets. Every job of `ci.yml` but the model job skips this test by name (`--skip model_job_`), so a
/// run of the suite without an engine does not report it passed. The test also does not pass for an
/// engine that is not answering: `status` must find the backend reachable, with the model listed.
///
/// **The verdict** is [`verdict_of_a_model_run`]: a terminal state or the user's wait, no runtime error,
/// and the transport resolved to `tool_calls`, read from the `decision.received` events the run
/// recorded, not assumed from the configuration. `verified` is printed and never required.
#[test]
fn model_job_the_m4_task_ends_end_to_end_with_native_tool_calls() {
    let (Some(engine), Some(url), Some(model)) = (
        env_text("MIMLYS_MODEL_JOB"),
        env_text("MIMLYS_M4_BACKEND_URL"),
        env_text("MIMLYS_M4_MODEL"),
    ) else {
        panic!(
            "this test needs an engine: MIMLYS_MODEL_JOB, MIMLYS_M4_BACKEND_URL and MIMLYS_M4_MODEL \
             name one (scripts/model-engine.sh start sets them in the model job). Every other run \
             skips it by name: `cargo test -- --skip model_job_`"
        );
    };
    let started = std::time::Instant::now();
    let backends = format!(
        "[backends.default]\nkind = \"openai_compatible\"\nurl = {url:?}\nmodel = {model:?}\nstructured_output = \"auto\"\ndecision_transport = \"auto\"\ntimeout_ms = 600000\n"
    );
    let env = Env::with_backends(&backends);
    let scope = scope();
    let (_, status) = env.json(&["status"]);
    eprintln!(
        "status: {}",
        serde_json::to_string_pretty(&status["backends"][0]).unwrap()
    );
    assert_eq!(
        status["backends"][0]["reachable"], true,
        "the engine does not answer: {status}"
    );
    assert_eq!(
        status["backends"][0]["model_listed"], true,
        "the engine does not list the model: {status}"
    );
    let check = completion_check();
    let (code, value) = env.json(&[
        "run",
        GOAL,
        "--scope",
        scope.path().to_str().unwrap(),
        "--completion-check",
        &check,
    ]);
    let id = value["task"]["task_id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let (_, events) = env.json(&["events", &id]);
    let records: Vec<&Value> = events
        .as_array()
        .map(|all| all.iter().map(|e| &e["record"]).collect())
        .unwrap_or_default();
    let steps = records
        .iter()
        .filter(|r| r["event"] == "step.finished")
        .count();
    let transports: Vec<String> = records
        .iter()
        // The model's decisions; the runtime records its own check of the goal in the envelope's
        // form too (`actor` `runtime`), and that is not what the model's engine answered.
        .filter(|r| r["event"] == "decision.received" && r["actor"] == "model")
        .map(|r| r["transport"].as_str().unwrap_or("none").to_owned())
        .collect();
    let (_, metrics) = env.json(&["metrics", "--task", &id]);
    eprintln!(
        "metrics: {}",
        serde_json::to_string_pretty(&metrics["context"]).unwrap()
    );
    // What the model decided and what became of it, one short line each, for the record.
    for record in records.iter().filter(|r| {
        let name = r["event"].as_str().unwrap_or_default();
        name.starts_with("decision.")
            || name.starts_with("action.")
            || name == "task.state_changed"
            || name == "step.finished"
    }) {
        let line = record.to_string();
        eprintln!("RECORD {}", line.chars().take(400).collect::<String>());
    }
    if let Ok(sum) = std::fs::read_to_string(env.tree(&id).join("tools/sum.js")) {
        eprintln!("tools/sum.js in the task's workspace:\n{sum}");
    }
    let run = ModelJobRun {
        state: value["task"]["state"].as_str().unwrap_or("none").to_owned(),
        failure_reason: value["task"]["failure_reason"].as_str().map(str::to_owned),
        halt_reason: value["task"]["halt_reason"].as_str().map(str::to_owned),
        rejected: records
            .iter()
            .filter(|r| r["event"] == "decision.rejected")
            .count(),
        completion: value["task"]["completion"].as_str().map(str::to_owned),
        steps,
        transports,
        error: value.get("error").cloned(),
    };
    // The record of the run, one line, for the measurement table of the M4 report (§8).
    eprintln!(
        "MODEL_JOB_RESULT {}",
        json!({
            "engine": engine,
            "model": model,
            "exit_code": code,
            "state": run.state,
            "failure_reason": run.failure_reason,
            "halt_reason": run.halt_reason,
            "rejected_decisions": run.rejected,
            "completion": run.completion,
            "verified": run.completion.as_deref() == Some("verified"),
            "steps": run.steps,
            "transports": run.transports,
            "wall_seconds": started.elapsed().as_secs(),
        })
    );
    if let Err(why) = verdict_of_a_model_run(&run) {
        panic!("not end to end: {why}\nthe run: {value}");
    }
}

/// The verdict itself, on runs made for the purpose (no engine): what ends a run end to end, and
/// what does not. It is a test of this file's own rule, so it carries no `model_job_` prefix and
/// runs in every job.
#[test]
fn the_model_jobs_verdict_names_what_it_refuses() {
    let run = |state: &str, transports: &[&str]| ModelJobRun {
        state: state.to_owned(),
        failure_reason: None,
        halt_reason: None,
        completion: None,
        rejected: 0,
        steps: transports.len(),
        transports: transports.iter().map(|t| (*t).to_owned()).collect(),
        error: None,
    };
    // Terminal, and the user's wait.
    assert!(verdict_of_a_model_run(&run("completed", &["tool_calls", "tool_calls"])).is_ok());
    assert!(verdict_of_a_model_run(&run("waiting_user", &["tool_calls"])).is_ok());
    // A halted task is neither.
    let halted = verdict_of_a_model_run(&run("halted", &["tool_calls"])).unwrap_err();
    assert!(halted.contains("`halted`"), "{halted}");
    // The model's own give-up ends the task; a failure the runtime caused is not an end to end.
    let mut gave_up = run("failed", &["tool_calls"]);
    gave_up.failure_reason = Some("model_gave_up".into());
    assert!(verdict_of_a_model_run(&gave_up).is_ok());
    gave_up.failure_reason = Some("unrecoverable".into());
    assert!(verdict_of_a_model_run(&gave_up).is_err());
    // The transport is read from the record: none recorded, or one by the envelope, fails.
    let none = verdict_of_a_model_run(&run("completed", &[])).unwrap_err();
    assert!(none.contains("no decision was received"), "{none}");
    let json_transport =
        verdict_of_a_model_run(&run("completed", &["tool_calls", "envelope"])).unwrap_err();
    assert!(json_transport.contains("`envelope`"), "{json_transport}");
    // A run that is an error document is a runtime error.
    let mut error = run("completed", &["tool_calls"]);
    error.error = Some(json!({"kind": "unavailable"}));
    assert!(verdict_of_a_model_run(&error).is_err());
}
