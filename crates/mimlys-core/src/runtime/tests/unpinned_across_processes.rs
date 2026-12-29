//! A tool unpinned in one process is unpinned in the next (handoff 020c-3; REQ-MCP-002, THR-25,
//! external design §11.1): `tool.unpinned` is recorded once per tool and task, and the model is
//! named every tool unpinned for the task, in every process the task runs in. What the runtime
//! keeps of a task in a process is the entry in `Runtime::unpinned`; a new process is the task
//! stepped with no entry.

use super::*;
use crate::event::Event;

fn harness() -> Harness {
    let mut policy = Policy::shipped();
    policy.ceiling.tools.push("ext.search".into());
    policy
        .profiles
        .get_mut("workspace")
        .unwrap()
        .tools
        .push("ext.search".into());
    let backend = Arc::new(
        ScriptedBackend::with_decisions(vec![
            act("read_file", "a"),
            act("read_file", "a"),
            act("read_file", "a"),
            act("read_file", "a"),
        ])
        .tool_calls(),
    );
    let h = Harness::with_backend_and_tools(
        backend,
        policy,
        vec![],
        crate::limits::LIM_C1_CONTEXT_CHARS,
        vec![tool("ext.search", EffectKind::WorkspaceRead)],
    );
    h.tools.import_external();
    for _ in 0..4 {
        h.tools.script(
            "read_file",
            ExecutionOutcome::succeeded(json!({"content": "x"}), 1),
        );
    }
    h
}

fn unpinned_events(h: &Harness, id: TaskId) -> Vec<String> {
    h.persistence
        .events()
        .into_iter()
        .filter(|e| e.task_id == Some(id))
        .filter_map(|e| match e.event {
            Event::ToolUnpinned { tool } => Some(tool),
            _ => None,
        })
        .collect()
}

/// The text of the last request, and the part of it that says what the task may use.
fn last_request(h: &Harness) -> (String, String) {
    let request = h.backend.requests().pop().expect("a request");
    let context: String = request
        .messages
        .iter()
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let capabilities = context
        .split("<<feedback kind=\"capabilities\">>")
        .nth(1)
        .and_then(|rest| rest.split("<</feedback>>").next())
        .unwrap_or_default()
        .to_owned();
    (context, capabilities)
}

fn names_the_tool(context: &str) -> bool {
    context.contains("<<feedback kind=\"tool_unavailable\">>")
        && context.contains("\"tool\":\"ext.search\"")
        && context.contains("definition_changed")
}

/// REQ-MCP-002: the event is written once for a tool and a task, **across processes**: a task
/// stepped in a new process, whose provider finds the same tool changed again, does not record
/// `tool.unpinned` a second time; and the model is still named the tool.
#[test]
fn req_mcp_002_a_tool_found_changed_again_in_a_new_process_is_recorded_once() {
    let h = harness();
    let id = h.create();
    h.tools.set_changed(&["ext.search"]);
    h.step(id);
    assert_eq!(unpinned_events(&h, id), ["ext.search"]);
    assert!(names_the_tool(&last_request(&h).0));
    // A new process: the runtime has no memory of the task.
    h.runtime.unpinned.lock().unwrap().remove(&id);
    h.step(id);
    assert_eq!(
        unpinned_events(&h, id),
        ["ext.search"],
        "recorded a second time in the new process"
    );
    assert!(names_the_tool(&last_request(&h).0));
}

/// REQ-MCP-002: a tool unpinned in an earlier process **stays unpinned and named** in the next,
/// whatever its provider finds there (a definition back as it was is still not the pin of a
/// task that was told it changed: "until a new task pins it"): the runtime hides it, names it, and
/// writes nothing more.
#[test]
fn req_mcp_002_a_tool_unpinned_in_an_earlier_process_stays_unpinned_and_named() {
    let h = harness();
    let id = h.create();
    h.tools.set_changed(&["ext.search"]);
    h.step(id);
    assert_eq!(unpinned_events(&h, id), ["ext.search"]);
    // A new process, whose provider shows the tool as the task pinned it.
    h.runtime.unpinned.lock().unwrap().remove(&id);
    h.tools.set_changed(&[]);
    h.step(id);
    let (context, capabilities) = last_request(&h);
    assert!(names_the_tool(&context), "{context}");
    assert!(
        !capabilities.contains("ext.search"),
        "offered although unpinned: {capabilities}"
    );
    assert_eq!(unpinned_events(&h, id), ["ext.search"]);
}

/// The control: a task whose tools did not change records nothing and is named nothing, in the
/// first process and in the next.
#[test]
fn req_mcp_002_a_task_whose_tools_did_not_change_is_named_nothing_in_a_new_process() {
    let h = harness();
    let id = h.create();
    h.step(id);
    h.runtime.unpinned.lock().unwrap().remove(&id);
    h.step(id);
    assert!(unpinned_events(&h, id).is_empty());
    let (context, capabilities) = last_request(&h);
    assert!(!context.contains("tool_unavailable"), "{context}");
    assert!(capabilities.contains("ext.search"), "{capabilities}");
}
