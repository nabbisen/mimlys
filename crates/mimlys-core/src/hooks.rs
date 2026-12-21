//! The validator hooks over grants, policy and budgets (external design
//! §6.3 stages 7, 9 and 10; handoff 003 §3.4). The validator calls them in
//! order; they never touch the filesystem.

use crate::action::{EffectKind, EffectView};
use crate::clock::Instant;
use crate::effect;
use crate::grant::{DestinationForm, GrantSet};
use crate::host_tool::ArgViolation;
use crate::path::{CaseMode, WorkspacePath};
use crate::policy::{ExclusionMatcher, Profile};
use crate::rejection::{BudgetKind, Denial, DeniedReason};
use crate::tool::{ParamType, Provider, ToolDefinition};
use crate::validate::{BudgetReservation, Derived, EffectDerivation, GrantCheck};
use serde_json::{Map, Value};

/// What the hooks know about the task at this step.
#[derive(Clone, Copy, Debug)]
pub struct TaskView {
    /// The current instant.
    pub now: Instant,
    /// Milliseconds until the task's deadline.
    pub remaining_ms: i64,
    /// Bytes the workspace may still grow by, when the quota is tracked (REQ-WS-008).
    pub workspace_remaining_bytes: Option<u64>,
}

/// The policy hooks (REQ-CAP-001, REQ-WS-003, REQ-APR-001, REQ-TOOL-006, REQ-WS-008).
pub struct PolicyHooks<'a> {
    /// The task's grants.
    pub grants: &'a GrantSet,
    /// The task's profile.
    pub profile: &'a Profile,
    /// Compiled exclusions (materialization and secrets together).
    pub exclusions: &'a ExclusionMatcher,
    /// Case mode of the workspace.
    pub case: CaseMode,
    /// The task at this step.
    pub task: TaskView,
    /// The declared host tools (RFC 011 §6).
    pub host_tools: &'a std::collections::BTreeMap<String, crate::host_tool::HostToolDeclaration>,
}

impl GrantCheck for PolicyHooks<'_> {
    /// Stage 7: excluded workspace paths, ungranted destinations (a destination that
    /// is not a string among them) and ungranted host tools.
    /// Escapes and absolute paths were denied before this hook (REQ-DEC-007).
    fn check(&self, tool: &ToolDefinition, args: &Map<String, Value>) -> Result<(), Denial> {
        for name in tool.input.path_params() {
            if let Some(Value::String(s)) = args.get(name) {
                let path = if s.is_empty() {
                    WorkspacePath::root()
                } else {
                    WorkspacePath::canonicalize(s)
                        .map_err(|_| Denial::new(DeniedReason::PathOutsideWorkspace))?
                };
                if self.exclusions.is_excluded(&path) {
                    return Err(Denial::new(DeniedReason::PathExcluded));
                }
            }
        }
        for name in &tool.destination_arguments {
            match args.get(name) {
                None => {}
                Some(Value::String(url)) => {
                    if crate::grant::GrantSet::is_plain_http(url) {
                        return Err(Denial::new(DeniedReason::SchemeNotHttps));
                    }
                    // The text that is judged is the text a server reads
                    // (REQ-MCP-005): written otherwise than its parse, it is
                    // refused, with the form to write instead. A destination
                    // that does not parse is not covered by any grant.
                    if let DestinationForm::NotCanonical(canonical) =
                        crate::grant::destination_form(url)
                    {
                        return Err(Denial::not_canonical(&canonical));
                    }
                    if !self.grants.permits_destination(url, self.task.now) {
                        return Err(Denial::grant(
                            DeniedReason::DestinationNotGranted,
                            crate::grant::GrantKindWord::Network,
                        ));
                    }
                }
                // A destination is a string (REQ-MCP-005): any other value is
                // not covered by a grant.
                Some(_) => {
                    return Err(Denial::grant(
                        DeniedReason::DestinationNotGranted,
                        crate::grant::GrantKindWord::Network,
                    ));
                }
            }
        }
        if tool.name == "run_host_tool"
            && let Some(Value::String(host_tool)) = args.get("tool")
        {
            if !self.grants.permits_host_tool(host_tool, self.task.now) {
                return Err(Denial::grant(
                    DeniedReason::GrantMissing,
                    crate::grant::GrantKindWord::HostTool,
                ));
            }
            let Some(declaration) = self.host_tools.get(host_tool) else {
                return Err(Denial::grant(
                    DeniedReason::GrantMissing,
                    crate::grant::GrantKindWord::HostTool,
                ));
            };
            let extra: Vec<String> = args
                .get("args")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            match declaration.validate_args(&extra) {
                Ok(_) => {}
                Err(ArgViolation::TooMany { max }) => return Err(Denial::too_many(max)),
                Err(ArgViolation::NotAllowed { index, argument }) => {
                    return Err(Denial::argument(index, &argument));
                }
            }
        }
        Ok(())
    }
}

/// The script tools whose `mode` argument derives their effect (RFC 005 §5).
const MODE_TOOLS: [&str; 2] = ["run_script", "run_wasm"];

/// Whether the arguments of a script tool ask for `mode = read_only`: the one
/// reading of the argument, shared by the effect derivation here and by the
/// executor that opens the workspace read-only, so that what is classified a
/// read is what is enforced as one. Any other value, or none, is `read_write`
/// (the schema admits no other value, and the default is the safe side).
pub fn is_read_only_mode(args: &Map<String, Value>) -> bool {
    args.get("mode").and_then(Value::as_str) == Some("read_only")
}

impl EffectDerivation for PolicyHooks<'_> {
    /// Stage 9: the effect in force, and approval per `effect::derive`. The
    /// effect is the tool's declared one, except that a host tool's is its
    /// declaration's (RFC 011 §6, §8) and a built-in script tool's in
    /// `read_only` mode is `workspace_read` (RFC 005 §5: `read_only` derives
    /// `workspace_read`, `read_write` derives `workspace_write`); the sandbox
    /// opens the workspace read-only in that mode.
    fn derive(&self, tool: &ToolDefinition, args: &Map<String, Value>) -> Derived {
        let effect = match (tool.name.as_str(), args.get("tool").and_then(Value::as_str)) {
            ("run_host_tool", Some(name)) => self
                .host_tools
                .get(name)
                .map(|d| d.effect_view())
                .unwrap_or(tool.effect),
            (name, _)
                if MODE_TOOLS.contains(&name)
                    && tool.provider == Provider::Builtin
                    && is_read_only_mode(args) =>
            {
                EffectView {
                    kind: EffectKind::WorkspaceRead,
                    ..tool.effect
                }
            }
            _ => tool.effect,
        };
        let implications = effect::derive(&tool.name, effect, self.profile);
        Derived {
            effect,
            approval_required: implications.approval_required,
        }
    }
}

impl BudgetReservation for PolicyHooks<'_> {
    /// Stage 10: the deadline must not have passed; a write larger than the
    /// remaining workspace quota is refused; the effective deadline is the
    /// smaller of the tool's default and the task's remaining time. A host
    /// tool's default is its declaration's `timeout_ms` (LIM-H1 unless
    /// declared; RFC 011 §6), not the gateway definition's.
    fn reserve(
        &self,
        tool: &ToolDefinition,
        args: &Map<String, Value>,
        _derived: &Derived,
    ) -> Result<i64, BudgetKind> {
        if self.task.remaining_ms <= 0 {
            return Err(BudgetKind::Deadline);
        }
        if let Some(remaining) = self.task.workspace_remaining_bytes {
            let incoming: u64 = tool
                .input
                .params
                .iter()
                .filter(|p| {
                    matches!(
                        p.ty,
                        ParamType::String {
                            max_bytes: Some(_),
                            ..
                        }
                    )
                })
                .filter_map(|p| args.get(&p.name).and_then(Value::as_str))
                .map(|s| s.len() as u64)
                .sum();
            if incoming > remaining {
                return Err(BudgetKind::Workspace);
            }
        }
        let default_ms = match (tool.name.as_str(), args.get("tool").and_then(Value::as_str)) {
            ("run_host_tool", Some(name)) => self
                .host_tools
                .get(name)
                .map_or(tool.deadline_ms, |d| d.timeout_ms),
            _ => tool.deadline_ms,
        };
        Ok(default_ms.min(self.task.remaining_ms))
    }
}

#[cfg(test)]
mod tests;
