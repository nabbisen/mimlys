use super::*;
use crate::action::EffectKind;
use crate::clock::{Clock, FakeClock};
use crate::event::Actor;
use crate::grant::{Grant, GrantKind};
use crate::ids::{GrantId, ScriptedIds, TaskId};
use crate::path::PlatformRules;
use crate::policy::Policy;
use crate::rejection::{Detail, Rejection, RejectionCode};
use crate::tool::{Param, ParamSchema, Provider, ResourceProfile};
use crate::validate::{Outcome, ValidationContext, validate};
use serde_json::json;

fn tools() -> Vec<ToolDefinition> {
    let read = EffectView {
        kind: EffectKind::WorkspaceRead,
        reversible: true,
        idempotent: true,
    };
    let write = EffectView {
        kind: EffectKind::WorkspaceWrite,
        reversible: true,
        idempotent: true,
    };
    let fetch = EffectView {
        kind: EffectKind::ExternalRead,
        reversible: true,
        idempotent: true,
    };
    vec![
        ToolDefinition {
            name: "read_file".into(),
            description: "r".into(),
            input: ParamSchema {
                params: vec![Param {
                    name: "path".into(),
                    ty: ParamType::WorkspacePath,
                    optional: false,
                    description: "p".into(),
                }],
            },
            output: None,
            effect: read,
            deadline_ms: 30_000,
            profile: ResourceProfile::Builtin,
            destination_arguments: vec![],
            provider: Provider::Builtin,
        },
        ToolDefinition {
            name: "write_file".into(),
            description: "w".into(),
            input: ParamSchema {
                params: vec![
                    Param {
                        name: "path".into(),
                        ty: ParamType::WorkspacePath,
                        optional: false,
                        description: "p".into(),
                    },
                    Param {
                        name: "content".into(),
                        ty: ParamType::String {
                            min_chars: 0,
                            max_chars: 1_000_000,
                            max_bytes: Some(1_000_000),
                        },
                        optional: false,
                        description: "c".into(),
                    },
                ],
            },
            output: None,
            effect: write,
            deadline_ms: 30_000,
            profile: ResourceProfile::Builtin,
            destination_arguments: vec![],
            provider: Provider::Builtin,
        },
        ToolDefinition {
            name: "rypsok.web_fetch".into(),
            description: "f".into(),
            input: ParamSchema {
                params: vec![Param {
                    name: "url".into(),
                    ty: ParamType::String {
                        min_chars: 1,
                        max_chars: 2048,
                        max_bytes: None,
                    },
                    optional: false,
                    description: "u".into(),
                }],
            },
            output: None,
            effect: fetch,
            deadline_ms: 15_000,
            profile: ResourceProfile::Builtin,
            destination_arguments: vec!["url".into()],
            provider: Provider::Mcp {
                server: "rypsok".into(),
            },
        },
    ]
}

use crate::action::EffectView;

struct Fixture {
    tools: Vec<ToolDefinition>,
    policy: Policy,
    grants: GrantSet,
    exclusions: ExclusionMatcher,
    clock: FakeClock,
}

impl Fixture {
    fn new(network: bool) -> Self {
        let policy = Policy::shipped();
        let ids = ScriptedIds::default();
        let clock = FakeClock::default();
        let task = TaskId::new(&ids);
        let mut grants = GrantSet::new();
        for t in ["read_file", "write_file", "rypsok.web_fetch"] {
            grants.add(Grant::issue(
                GrantId::new(&ids),
                task,
                GrantKind::Tool { name: t.into() },
                Actor::Runtime,
                clock.now(),
                None,
            ));
        }
        if network {
            grants.add(Grant::issue(
                GrantId::new(&ids),
                task,
                GrantKind::Network {
                    domains: vec!["example.org".into()],
                    ports: vec![],
                },
                Actor::Runtime,
                clock.now(),
                None,
            ));
        }
        let all: Vec<String> = policy
            .exclusions
            .materialize
            .iter()
            .chain(policy.exclusions.secrets.iter())
            .cloned()
            .collect();
        let exclusions = ExclusionMatcher::new(&all, CaseMode::Sensitive).unwrap();
        Self {
            tools: tools(),
            policy,
            grants,
            exclusions,
            clock,
        }
    }

    fn run(&self, raw: &str, remaining_ms: i64, workspace_remaining: Option<u64>) -> Outcome {
        let hooks = PolicyHooks {
            grants: &self.grants,
            profile: self.policy.profile("workspace").unwrap(),
            exclusions: &self.exclusions,
            case: CaseMode::Sensitive,
            task: TaskView {
                now: self.clock.now(),
                remaining_ms,
                workspace_remaining_bytes: workspace_remaining,
            },
            host_tools: &self.policy.host_tools,
        };
        let ctx = ValidationContext {
            task_running: true,
            pending_user_item: false,
            tools: &self.tools,
            rules: PlatformRules::Posix,
            grants: &hooks,
            effects: &hooks,
            budgets: &hooks,
            plan_required: false,
        };
        validate(&ctx, raw.as_bytes())
    }
}

fn denied_reason(o: &Outcome) -> DeniedReason {
    match o {
        Outcome::Rejected {
            rejection:
                Rejection {
                    code: RejectionCode::Denied,
                    detail: Detail::Denied { reason, .. },
                    ..
                },
            ..
        } => *reason,
        other => panic!("expected denied: {other:?}"),
    }
}

/// The host tool `probe` is declared, and the gateway tool `run_host_tool` is visible.
fn declare_the_probe_host_tool(f: &mut Fixture) {
    f.policy.host_tools.insert(
        "probe".into(),
        crate::host_tool::HostToolDeclaration {
            name: "probe".into(),
            command: "/usr/bin/true".into(),
            args: vec![],
            allowed_args: vec!["ok".into()],
            arg_pattern: None,
            max_args: 1,
            effect: EffectKind::WorkspaceWrite,
            reversible: false,
            timeout_ms: 10_000,
            read_paths: vec![],
            env: Default::default(),
            env_allow: vec![],
            network: false,
            allow_paths: false,
        },
    );
    f.tools.push(ToolDefinition {
        name: "run_host_tool".into(),
        description: "h".into(),
        input: ParamSchema {
            params: vec![
                Param {
                    name: "tool".into(),
                    ty: ParamType::Enum {
                        values: vec!["probe".into()],
                    },
                    optional: false,
                    description: "t".into(),
                },
                Param {
                    name: "args".into(),
                    ty: ParamType::StringArray {
                        max_items: 1,
                        max_chars: 400,
                    },
                    optional: true,
                    description: "a".into(),
                },
            ],
        },
        output: None,
        effect: EffectView {
            kind: EffectKind::HostWrite,
            reversible: false,
            idempotent: false,
        },
        deadline_ms: 600_000,
        profile: ResourceProfile::Host,
        destination_arguments: vec![],
        provider: Provider::Builtin,
    });
}

/// REQ-SEC-006 (stage 7): `run_host_tool` is refused without a `host_tool` grant for the tool named:
/// the declaration and the gateway being visible do not authorize it.
#[test]
fn req_sec_006_a_host_tool_is_refused_without_its_grant() {
    let mut f = Fixture::new(false);
    declare_the_probe_host_tool(&mut f);
    let raw =
        r#"{"decision":"act","tool":"run_host_tool","arguments":{"tool":"probe","args":["ok"]}}"#;
    let o = f.run(raw, 60_000, None);
    assert_eq!(denied_reason(&o), DeniedReason::GrantMissing, "{o:?}");
}

/// REQ-TOOL-006 / RFC 011 §6 (stage 10): a host tool's deadline is its
/// declaration's `timeout_ms`, bounded by the task's remaining time; the
/// gateway definition's default applies to no declared tool.
#[test]
fn req_tool_006_host_tool_deadline_is_the_declared_timeout() {
    let mut f = Fixture::new(false);
    let ids = ScriptedIds::default();
    let task = TaskId::new(&ids);
    f.grants.add(Grant::issue(
        GrantId::new(&ids),
        task,
        GrantKind::HostTool {
            name: "probe".into(),
        },
        Actor::Runtime,
        f.clock.now(),
        None,
    ));
    declare_the_probe_host_tool(&mut f);
    let raw =
        r#"{"decision":"act","tool":"run_host_tool","arguments":{"tool":"probe","args":["ok"]}}"#;
    let Outcome::Authorized(a) = f.run(raw, 60_000, None) else {
        panic!()
    };
    assert_eq!(a.deadline_ms(), 10_000, "the declaration's timeout_ms");
    let Outcome::Authorized(a) = f.run(raw, 4_000, None) else {
        panic!()
    };
    assert_eq!(
        a.deadline_ms(),
        4_000,
        "bounded by the task's remaining time"
    );
}

/// REQ-WS-003 (stage 7): excluded paths are denied with `path_excluded`; ordinary paths pass.
#[test]
fn req_ws_003_excluded_paths_denied() {
    let f = Fixture::new(false);
    let o = f.run(
        r#"{"decision":"act","tool":"read_file","arguments":{"path":".env"}}"#,
        1000,
        None,
    );
    assert_eq!(denied_reason(&o), DeniedReason::PathExcluded);
    let o = f.run(
        r#"{"decision":"act","tool":"read_file","arguments":{"path":"src/.git/config"}}"#,
        1000,
        None,
    );
    assert_eq!(denied_reason(&o), DeniedReason::PathExcluded);
    assert!(matches!(
        f.run(
            r#"{"decision":"act","tool":"read_file","arguments":{"path":"src/main.rs"}}"#,
            1000,
            None
        ),
        Outcome::Authorized(_)
    ));
    // Escapes are denied before this hook, as path_outside_workspace.
    let o = f.run(
        r#"{"decision":"act","tool":"read_file","arguments":{"path":"../.env"}}"#,
        1000,
        None,
    );
    assert_eq!(denied_reason(&o), DeniedReason::PathOutsideWorkspace);
}

/// K-02 / REQ-MCP-005 (stage 7): a destination argument needs a matching network grant.
/// INV-13 (external design §21.2), external network only through a matching
/// `network` grant: without a grant the destination is `DestinationNotGranted`;
/// with a grant for one host, a call to another host is too.
#[test]
fn k_02_destination_needs_network_grant() {
    let no_net = Fixture::new(false);
    let o = no_net.run(r#"{"decision":"act","tool":"rypsok.web_fetch","arguments":{"url":"https://example.org/x"}}"#, 1000, None);
    assert_eq!(denied_reason(&o), DeniedReason::DestinationNotGranted);
    let net = Fixture::new(true);
    assert!(matches!(net.run(r#"{"decision":"act","tool":"rypsok.web_fetch","arguments":{"url":"https://example.org/x"}}"#, 1000, None), Outcome::Authorized(_)));
    let o = net.run(
        r#"{"decision":"act","tool":"rypsok.web_fetch","arguments":{"url":"https://other.org/x"}}"#,
        1000,
        None,
    );
    assert_eq!(denied_reason(&o), DeniedReason::DestinationNotGranted);
}

/// REQ-MCP-005 (stage 7, and again on a `redirected` result, whose location the
/// model proposes as a new decision): an `http` URL is `denied` with the reason
/// `scheme_not_https`, whose hint says to propose the `https` form, for a host
/// the task may reach over `https` and for one it may not (the scheme is judged
/// first). An `https` URL to an ungranted host is still `destination_not_granted`.
#[test]
fn req_mcp_005_an_http_destination_is_scheme_not_https_at_stage_7() {
    let net = Fixture::new(true);
    for url in [
        "http://example.org/x",
        "http://example.org:443/x",
        "http://other.org/x",
    ] {
        let o = net.run(
            &format!(
                r#"{{"decision":"act","tool":"rypsok.web_fetch","arguments":{{"url":"{url}"}}}}"#
            ),
            1000,
            None,
        );
        assert_eq!(denied_reason(&o), DeniedReason::SchemeNotHttps, "{url}");
    }
    let o = net.run(
        r#"{"decision":"act","tool":"rypsok.web_fetch","arguments":{"url":"https://other.org/x"}}"#,
        1000,
        None,
    );
    assert_eq!(denied_reason(&o), DeniedReason::DestinationNotGranted);
    // The hint is the reason's own and names the `https` form.
    assert!(DeniedReason::SchemeNotHttps.hint().contains("`https` form"));
    assert!(
        !DeniedReason::SchemeNotHttps
            .hint()
            .contains("granted domain")
    );
}

/// REQ-MCP-005 (stage 7, and again on a `redirected` result, whose location the
/// model proposes as a new decision; handoff 009h, item 1): a destination is judged
/// as it is sent. One whose parse does not serialize back to the same text (an empty
/// path's `/` aside), or that holds user information, is `denied` with the reason
/// `destination_not_canonical`, before the grants are asked and whether or not the
/// host is granted; the detail's `value` is the form to write instead, which the
/// stage then admits. The text is not rewritten.
#[test]
fn req_mcp_005_a_destination_is_judged_as_it_is_sent() {
    let net = Fixture::new(true);
    let call = |url: &str| {
        net.run(
            &serde_json::to_string(
                &json!({"decision": "act", "tool": "rypsok.web_fetch", "arguments": {"url": url}}),
            )
            .unwrap(),
            1000,
            None,
        )
    };
    // The kinds of string the audit named, each with its canonical form.
    for (text, canonical) in [
        ("https://example.org\\x", "https://example.org/x"),
        ("https://example.org/a b", "https://example.org/a%20b"),
        ("https://example.org/\u{7}x", "https://example.org/%07x"),
        (" https://example.org/x", "https://example.org/x"),
        ("https://example.org@other.org/", "https://other.org/"),
        ("https://user:pw@example.org/x", "https://example.org/x"),
        ("https://0x7f.1/", "https://127.0.0.1/"),
        ("https://2130706433/", "https://127.0.0.1/"),
        ("https://example.org:443/x", "https://example.org/x"),
        ("https://EXAMPLE.org/x", "https://example.org/x"),
        // Not granted either: the form is told first.
        ("https://OTHER.org/x", "https://other.org/x"),
    ] {
        let o = call(text);
        assert_eq!(
            denied_reason(&o),
            DeniedReason::DestinationNotCanonical,
            "{text:?}"
        );
        let Outcome::Rejected { rejection, .. } = &o else {
            unreachable!()
        };
        let Detail::Denied { value, .. } = &rejection.detail else {
            unreachable!()
        };
        assert_eq!(value.as_deref(), Some(canonical), "{text:?}");
        assert_eq!(rejection.hint, DeniedReason::DestinationNotCanonical.hint());
        // Following the hint is admitted (the form is granted).
        if canonical.contains("example.org") {
            assert!(
                matches!(call(canonical), Outcome::Authorized(_)),
                "{canonical}"
            );
        }
    }
    // An empty path is written without its `/`: one address, admitted as written.
    for text in ["https://example.org", "https://example.org?q=1"] {
        assert!(matches!(call(text), Outcome::Authorized(_)), "{text}");
    }
    // The scheme is judged first (`http` has its own reason), then the form, then the grants.
    assert_eq!(
        denied_reason(&call("http://EXAMPLE.org/")),
        DeniedReason::SchemeNotHttps
    );
    assert_eq!(
        denied_reason(&call("https://other.org/x")),
        DeniedReason::DestinationNotGranted
    );
    assert_eq!(
        denied_reason(&call("not a url")),
        DeniedReason::DestinationNotGranted
    );
    // The hint names only a key the detail always carries.
    assert!(
        DeniedReason::DestinationNotCanonical
            .hint()
            .contains("`value`")
    );
}

/// REQ-MCP-005 (stage 7; handoff 009g, item 2): a destination argument that is
/// present and is not a string is `destination_not_granted`, whatever it holds:
/// an array of URLs the grant would cover, an object, a number, a boolean, null.
/// The hook is asked directly, as the stage asks it after the schema stage: it does
/// not rely on that stage to have refused the value. A string is judged as before,
/// and an absent argument is not a destination.
#[test]
fn req_mcp_005_a_destination_that_is_not_a_string_is_not_granted_at_stage_7() {
    let net = Fixture::new(true);
    let hooks = PolicyHooks {
        grants: &net.grants,
        profile: net.policy.profile("workspace").unwrap(),
        exclusions: &net.exclusions,
        case: CaseMode::Sensitive,
        task: TaskView {
            now: net.clock.now(),
            remaining_ms: 1000,
            workspace_remaining_bytes: None,
        },
        host_tools: &net.policy.host_tools,
    };
    let fetch = net
        .tools
        .iter()
        .find(|t| t.name == "rypsok.web_fetch")
        .unwrap();
    assert_eq!(fetch.destination_arguments, ["url"]);
    let check = |url: Value| {
        let mut args = Map::new();
        args.insert("url".into(), url);
        hooks.check(fetch, &args)
    };
    for value in [
        json!(["https://example.org/x"]),
        json!({"url": "https://example.org/x"}),
        json!(443),
        json!(true),
        Value::Null,
    ] {
        let denial = check(value.clone()).unwrap_err();
        assert_eq!(
            denial.reason,
            DeniedReason::DestinationNotGranted,
            "{value}"
        );
    }
    assert!(check(json!("https://example.org/x")).is_ok());
    assert_eq!(
        check(json!("https://other.org/x")).unwrap_err().reason,
        DeniedReason::DestinationNotGranted
    );
    assert!(hooks.check(fetch, &Map::new()).is_ok());
}

/// REQ-APR-001 (stage 9) and REQ-TOOL-006 / REQ-WS-008 (stage 10): approval from the profile, deadline and quota.
/// INV-04 (external design §21.2): every authorized action carries a deadline
/// (the smaller of the tool's default and the task's remaining time), and an
/// action with no time left is rejected on the deadline budget instead of
/// being given an unbounded one.
#[test]
fn req_apr_001_tool_006_ws_008_effect_and_budget_hooks() {
    let mut f = Fixture::new(false);
    let raw =
        r#"{"decision":"act","tool":"write_file","arguments":{"path":"a.txt","content":"hello"}}"#;
    let Outcome::Authorized(a) = f.run(raw, 500, Some(10)) else {
        panic!()
    };
    assert!(!a.approval_required());
    assert_eq!(
        a.deadline_ms(),
        500,
        "the smaller of the tool default and the remaining time"
    );
    let Outcome::Authorized(a) = f.run(raw, 60_000, Some(10)) else {
        panic!()
    };
    assert_eq!(a.deadline_ms(), 30_000);
    assert!(matches!(
        f.run(raw, 0, None),
        Outcome::Rejected {
            rejection: Rejection {
                detail: Detail::Budget {
                    budget: BudgetKind::Deadline
                },
                ..
            },
            ..
        }
    ));
    assert!(matches!(
        f.run(raw, 1000, Some(4)),
        Outcome::Rejected {
            rejection: Rejection {
                detail: Detail::Budget {
                    budget: BudgetKind::Workspace
                },
                ..
            },
            ..
        }
    ));
    f.policy
        .profiles
        .get_mut("workspace")
        .unwrap()
        .approval_tools = vec!["write_file".into()];
    let Outcome::Authorized(a) = f.run(raw, 1000, None) else {
        panic!()
    };
    assert!(
        a.approval_required(),
        "a tool the profile lists needs approval"
    );
}

/// RFC 005 §5, REQ-TOOL-002 (stage 9): a built-in `run_script` or `run_wasm` in
/// `read_only` mode derives `workspace_read`; in `read_write` mode, with no
/// `mode`, or with a value that is not `read_only`, the definition's
/// `workspace_write`. The flags other than the kind stay the definition's.
/// Approval by effect is the same; the profile's list is by tool name. A tool
/// of the same name from another provider, and any other tool with a `mode`
/// argument, keep their declared effect.
#[test]
fn rfc_005_mode_derives_the_effect_of_the_built_in_script_tools() {
    let f = Fixture::new(false);
    let hooks = PolicyHooks {
        grants: &f.grants,
        profile: f.policy.profile("workspace").unwrap(),
        exclusions: &f.exclusions,
        case: CaseMode::Sensitive,
        task: TaskView {
            now: f.clock.now(),
            remaining_ms: 1000,
            workspace_remaining_bytes: None,
        },
        host_tools: &f.policy.host_tools,
    };
    let write = EffectView {
        kind: EffectKind::WorkspaceWrite,
        reversible: true,
        idempotent: false,
    };
    let definition = |name: &str, provider: Provider| ToolDefinition {
        name: name.into(),
        description: "s".into(),
        input: ParamSchema { params: vec![] },
        output: None,
        effect: write,
        deadline_ms: 1000,
        profile: ResourceProfile::Sandbox,
        destination_arguments: vec![],
        provider,
    };
    let args = |mode: Option<serde_json::Value>| {
        let mut a = serde_json::Map::new();
        if let Some(m) = mode {
            a.insert("mode".into(), m);
        }
        a
    };
    for name in ["run_script", "run_wasm"] {
        let tool = definition(name, Provider::Builtin);
        let read = hooks.derive(&tool, &args(Some("read_only".into())));
        assert_eq!(read.effect.kind, EffectKind::WorkspaceRead, "{name}");
        assert!(read.effect.reversible && !read.effect.idempotent, "{name}");
        assert!(!read.approval_required, "{name}: not by effect");
        for mode in [
            Some("read_write".into()),
            None,
            Some("READ_ONLY".into()),
            Some("".into()),
            Some(serde_json::Value::Null),
            Some(true.into()),
        ] {
            let derived = hooks.derive(&tool, &args(mode.clone()));
            assert_eq!(derived.effect, write, "{name} {mode:?}");
        }
        // The same name from another provider is not the built-in tool.
        let foreign = definition(name, Provider::Mcp { server: "s".into() });
        assert_eq!(
            hooks
                .derive(&foreign, &args(Some("read_only".into())))
                .effect,
            write,
            "{name} from an MCP server"
        );
    }
    let other = definition("write_file", Provider::Builtin);
    assert_eq!(
        hooks.derive(&other, &args(Some("read_only".into()))).effect,
        write,
        "another tool's `mode` argument derives nothing"
    );
}
