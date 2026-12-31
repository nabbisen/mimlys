use super::*;
use crate::limits::LIM_T1_STEPS;

/// REQ-CAP-009 / ED §9.2: the shipped profiles, their tools and defaults; the policy validates and hashes.
#[test]
fn req_cap_009_shipped_profiles() {
    let p = Policy::shipped();
    p.validate().unwrap();
    assert_eq!(p.default_profile, "workspace");
    assert!(!p.remote_backend_allowed);
    let ro = p.profile("read_only").unwrap();
    assert_eq!(ro.tools, ["read_file", "list_dir", "search_files"]);
    let ws = p.profile("workspace").unwrap();
    assert_eq!(ws.tools.len(), BUILTIN_TOOLS.len());
    assert!(
        ws.approval_tools.is_empty(),
        "REQ-SEC-014: no routine approval by default; the M2 stopgap ended with rollback (RFC 006 §9)"
    );
    assert_eq!(ws.budgets.steps, LIM_T1_STEPS);
    assert_eq!(ws.on_reject, OnReject::Continue);
    assert_eq!(ws.on_cancel, OnCancel::Rollback);
    let pj = p.profile("project").unwrap();
    assert_eq!(
        pj.tools, ws.tools,
        "`project` differs from `workspace` by name only"
    );
    assert_eq!(p.initial_grants(ro).len(), 3);
    assert_eq!(p.hash(), Policy::shipped().hash());
    assert!(p.profile("admin").is_none());
}

/// REQ-CAP-003 / CLR-3: validation names the key and states the range or ceiling.
#[test]
fn req_cap_003_validation_names_key_and_bounds() {
    let mut p = Policy::shipped();
    p.profiles.get_mut("workspace").unwrap().budgets.steps = 9999;
    let e = p.validate().unwrap_err();
    assert_eq!(e.key, "profiles.workspace.budgets.steps");
    assert!(e.reason.contains("..=200"), "{e}");
    let mut p = Policy::shipped();
    p.profiles
        .get_mut("workspace")
        .unwrap()
        .tools
        .push("launch_missiles".into());
    let e = p.validate().unwrap_err();
    assert_eq!(e.key, "profiles.workspace.tools");
    assert!(e.reason.contains("launch_missiles"));
    let mut p = Policy::shipped();
    p.default_profile = "nope".into();
    assert_eq!(p.validate().unwrap_err().key, "default_profile");
    let mut p = Policy::shipped();
    p.config_version = 2;
    assert_eq!(p.validate().unwrap_err().key, "config_version");
    let mut p = Policy::shipped();
    p.exclusions.secrets.push("[".into());
    assert_eq!(p.validate().unwrap_err().key, "exclusions.secrets");
    // Unknown keys are refused at deserialization (REQ-CFG-001).
    let json = serde_json::to_value(Policy::shipped()).unwrap();
    let mut with_extra = json.clone();
    with_extra["surprise"] = serde_json::json!(1);
    assert!(serde_json::from_value::<Policy>(with_extra).is_err());
    let back: Policy = serde_json::from_value(json).unwrap();
    assert_eq!(back, Policy::shipped());
}

/// REQ-CAP-003: the ceiling permits grants only within its lists and roots; the error lists what is permitted.
#[test]
fn req_cap_003_ceiling_permits() {
    let mut c = Policy::shipped().ceiling;
    c.host_read_roots = vec!["/home/u/docs".into()];
    c.network_domains = vec!["*.rust-lang.org".into(), "example.org".into()];
    assert!(
        c.permits(&GrantKind::Tool {
            name: "read_file".into()
        })
        .is_ok()
    );
    let e = c
        .permits(&GrantKind::Tool {
            name: "shell".into(),
        })
        .unwrap_err();
    assert_eq!(e.grant_kind, "tool");
    assert!(e.permitted.contains(&"read_file".to_owned()));
    assert!(
        c.permits(&GrantKind::HostRead {
            root: "/home/u/docs/sub".into(),
            patterns: vec![]
        })
        .is_ok()
    );
    assert!(
        c.permits(&GrantKind::HostRead {
            root: "/home/u/docs".into(),
            patterns: vec![]
        })
        .is_ok()
    );
    assert!(
        c.permits(&GrantKind::HostRead {
            root: "/home/u/docsx".into(),
            patterns: vec![]
        })
        .is_err()
    );
    assert!(
        c.permits(&GrantKind::HostWrite {
            root: "/home/u/docs".into(),
            patterns: vec![]
        })
        .is_err()
    );
    assert!(
        c.permits(&GrantKind::Network {
            domains: vec!["docs.rust-lang.org".into(), "example.org".into()],
            ports: vec![]
        })
        .is_ok()
    );
    assert!(
        c.permits(&GrantKind::Network {
            domains: vec!["evil.net".into()],
            ports: vec![]
        })
        .is_err()
    );
    assert!(
        c.permits(&GrantKind::HostTool {
            name: "cargo_test".into()
        })
        .is_err()
    );
}

/// REQ-WS-003 / LIM-W4 / LIM-W5: exclusion patterns match directories at any depth and files by name.
#[test]
fn req_ws_003_exclusion_matching() {
    let p = Policy::shipped();
    let all: Vec<String> = p
        .exclusions
        .materialize
        .iter()
        .chain(p.exclusions.secrets.iter())
        .cloned()
        .collect();
    let m = ExclusionMatcher::new(&all, CaseMode::Sensitive).unwrap();
    let path =
        |s: &str| WorkspacePath::canonicalize_with(s, crate::path::PlatformRules::Posix).unwrap();
    for excluded in [
        ".git",
        ".git/config",
        "sub/.git/HEAD",
        "target/debug/x",
        "node_modules/a/b.js",
        ".env",
        ".env.local",
        "config/.env",
        "keys/server.pem",
        "id_rsa",
        ".ssh/known_hosts",
        "sub/.aws/credentials",
    ] {
        assert!(m.is_excluded(&path(excluded)), "{excluded}");
    }
    for allowed in [
        "src/main.rs",
        "environment.md",
        "gitignore",
        "targets.txt",
        "node_modules.md",
        "pemfile.txt",
    ] {
        assert!(!m.is_excluded(&path(allowed)), "{allowed}");
    }
    let ci = ExclusionMatcher::new(&[".ENV".into()], CaseMode::Insensitive).unwrap();
    assert!(ci.is_excluded(&path(".env")));
    let cs = ExclusionMatcher::new(&[".ENV".into()], CaseMode::Sensitive).unwrap();
    assert!(!cs.is_excluded(&path(".env")));
}

/// ED §9.1 / RFC 011 §6: `run_host_tool` is visible through `host_tool`
/// grants alone: the shipped ceiling does not list it, a profile may not,
/// `approval_tools` may, and a profile's `host_tools` must be declared.
#[test]
fn rfc_011_run_host_tool_is_not_a_tool_grant() {
    let shipped = Policy::shipped();
    assert!(!shipped.ceiling.tools.iter().any(|t| t == "run_host_tool"));
    let mut p = shipped.clone();
    p.profiles
        .get_mut("workspace")
        .unwrap()
        .tools
        .push("run_host_tool".into());
    let err = p.validate().unwrap_err();
    assert_eq!(err.key, "profiles.workspace.tools");
    assert!(err.reason.contains("host_tool:<name>"), "{}", err.reason);
    let mut p = shipped.clone();
    p.profiles
        .get_mut("workspace")
        .unwrap()
        .approval_tools
        .push("run_host_tool".into());
    p.validate().unwrap();
    let mut p = shipped.clone();
    p.profiles
        .get_mut("workspace")
        .unwrap()
        .host_tools
        .push("cargo_test".into());
    assert_eq!(
        p.validate().unwrap_err().key,
        "profiles.workspace.host_tools"
    );
    p.ceiling.host_tools.push("cargo_test".into());
    p.validate().unwrap();
    let grants = p.initial_grants(p.profile("workspace").unwrap());
    assert!(grants.contains(&GrantKind::HostTool {
        name: "cargo_test".into()
    }));
}

/// REQ-MCP-009 / K-04 (external design §9.1, §11): an external tool is named
/// `server.tool` and is visible only through a `tool` grant. The shipped
/// policy grants none: no shipped profile lists one (so no task starts with
/// a `tool` grant for `rypsok.engine_status` or any other external tool)
/// and the shipped ceiling does not admit one until a declaration does.
#[test]
fn req_mcp_009_shipped_policy_grants_no_external_tool() {
    let p = Policy::shipped();
    for (name, profile) in &p.profiles {
        for kind in p.initial_grants(profile) {
            match kind {
                GrantKind::Tool { name: tool } => assert!(
                    !tool.contains('.'),
                    "profile {name} starts with a grant for the external tool {tool}"
                ),
                GrantKind::HostTool { .. } => {}
                other => panic!("profile {name} starts with {other:?}"),
            }
        }
        assert!(
            !profile.approval_tools.iter().any(|t| t.contains('.')),
            "profile {name} lists an external tool"
        );
    }
    assert!(
        p.ceiling.tools.iter().all(|t| !t.contains('.')),
        "the shipped ceiling admits an external tool: {:?}",
        p.ceiling.tools
    );
    assert!(
        p.ceiling
            .permits(&GrantKind::Tool {
                name: "rypsok.engine_status".into()
            })
            .is_err()
    );
}

/// REQ-CONF-013, LIM-H7: `ceiling.cpu_share` is a whole percent of the machine's
/// cores, half by default, and a value outside one to a hundred is refused
/// naming the key and the range (CLR-3).
#[test]
fn req_conf_013_the_ceiling_names_the_cpu_share_within_its_range() {
    let mut p = Policy::shipped();
    assert_eq!(p.ceiling.cpu_share, 50, "half the cores (LIM-H7)");
    p.validate().unwrap();
    for ok in [1, 50, 100] {
        p.ceiling.cpu_share = ok;
        p.validate().unwrap();
    }
    for bad in [0, 101, 4000] {
        p.ceiling.cpu_share = bad;
        let e = p.validate().unwrap_err();
        assert_eq!(e.key, "ceiling.cpu_share");
        assert!(e.reason.contains("1..=100"), "{e}");
    }
}

/// REQ-TASK-013: `effort_max` is the highest level a ceiling or a profile allows; a profile's is at
/// most the ceiling's, the key is named when it is not, and a policy that sets none keeps the
/// content hash it always had (LIM-U6).
#[test]
fn req_task_013_effort_max_of_the_ceiling_and_of_a_profile() {
    use crate::effort::{Bound, EffortLevel};
    let before = Policy::shipped().hash();
    let mut p = Policy::shipped();
    assert_eq!(p.ceiling.effort_max, None);
    assert!(
        p.profiles
            .values()
            .all(|profile| profile.effort_max.is_none())
    );
    let workspace = p.profile("workspace").unwrap().clone();
    assert_eq!(
        p.effort_bound(&workspace),
        (EffortLevel::Deep, Bound::None),
        "absent means every level"
    );

    p.ceiling.effort_max = Some(EffortLevel::Standard);
    p.validate().unwrap();
    assert_ne!(p.hash(), before, "a policy that sets one is another policy");
    assert_eq!(
        p.effort_bound(&workspace),
        (EffortLevel::Standard, Bound::Ceiling)
    );

    // A profile may lower it, not raise it.
    p.profiles.get_mut("workspace").unwrap().effort_max = Some(EffortLevel::Quick);
    p.validate().unwrap();
    let workspace = p.profile("workspace").unwrap().clone();
    assert_eq!(
        p.effort_bound(&workspace),
        (EffortLevel::Quick, Bound::Profile("workspace".into()))
    );
    p.profiles.get_mut("workspace").unwrap().effort_max = Some(EffortLevel::Deep);
    let e = p.validate().unwrap_err();
    assert_eq!(e.key, "profiles.workspace.effort_max");
    assert!(
        e.reason.contains("`deep`") && e.reason.contains("`standard`"),
        "{e}"
    );

    // Setting none writes nothing: the shipped policy's hash is the one of 0.12.
    assert_eq!(Policy::shipped().hash(), before);
    assert!(
        !serde_json::to_string(&Policy::shipped())
            .unwrap()
            .contains("effort_max")
    );
}

/// REQ-CAP-010 (RFC 022 decision 3): retiring the profile key `promote` does not change the hash
/// of an unedited policy, so that no task made before is told it began under another
/// configuration. The value is the one 0.17.1 computed for the shipped policy.
#[test]
fn req_cap_010_the_hash_of_the_shipped_policy_is_the_one_0_17_1_gave() {
    assert_eq!(
        Policy::shipped().hash().to_string(),
        "3ba07e708bbb090b75238ec3e2b67da882d7afda22e7adff2e83237eabab3ab0"
    );
}
