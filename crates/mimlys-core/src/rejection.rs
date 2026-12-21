//! Rejections (external design §6.4; REQ-DEC-008): a code from a fixed
//! vocabulary, a typed `detail` with fixed keys, and a hint of at most
//! LIM-I5 characters from a fixed table that says what the model may
//! change. A rejection never carries filesystem contents or policy internals.

use crate::limits::{LIM_I5_MESSAGE_CHARS, LIM_I9_DETAIL_CHARS, LIM_I9_DETAIL_ITEMS};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fmt;

/// Why the runtime refused a decision before any execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RejectionCode {
    /// Not exactly one JSON object, too large, or duplicate keys.
    Malformed,
    /// Missing or unknown field, wrong type, or bad enumeration value.
    Schema,
    /// The named tool is not visible to the task.
    UnknownTool,
    /// An argument is out of bounds or invalid.
    InvalidArgument,
    /// Outside the workspace or the grants, an excluded path, an ungranted
    /// destination, or an effect the profile does not allow.
    Denied,
    /// The decision is not allowed in the current state.
    State,
    /// The action would exceed a budget.
    Budget,
    /// The user rejected the action.
    ApprovalRejected,
}

impl RejectionCode {
    /// Every code, in the order of external design §6.4.
    pub const ALL: [RejectionCode; 8] = [
        RejectionCode::Malformed,
        RejectionCode::Schema,
        RejectionCode::UnknownTool,
        RejectionCode::InvalidArgument,
        RejectionCode::Denied,
        RejectionCode::State,
        RejectionCode::Budget,
        RejectionCode::ApprovalRejected,
    ];

    /// The snake_case name used on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            RejectionCode::Malformed => "malformed",
            RejectionCode::Schema => "schema",
            RejectionCode::UnknownTool => "unknown_tool",
            RejectionCode::InvalidArgument => "invalid_argument",
            RejectionCode::Denied => "denied",
            RejectionCode::State => "state",
            RejectionCode::Budget => "budget",
            RejectionCode::ApprovalRejected => "approval_rejected",
        }
    }

    /// The hint of the fixed table (external design §6.4), at most LIM-I5 characters.
    pub fn hint(self) -> &'static str {
        match self {
            RejectionCode::Malformed => {
                "Return exactly one JSON object with a `decision` field and nothing before or after it."
            }
            RejectionCode::Schema => "Fix the field at `path` so that it matches `expected`.",
            RejectionCode::UnknownTool => "Use one of the tools listed in `visible_tools`.",
            RejectionCode::InvalidArgument => {
                "Change the argument at `path` to a value within the stated bounds."
            }
            RejectionCode::Denied => DeniedReason::GrantMissing.hint(),
            RejectionCode::State => {
                "Wait for the pending item; no new action is accepted until it is resolved."
            }
            RejectionCode::Budget => {
                "The budget is exhausted; finish with `complete` or `give_up`."
            }
            RejectionCode::ApprovalRejected => {
                "The user rejected this action; choose another approach or ask the user."
            }
        }
    }
}

impl RejectionCode {
    /// The hint as the model reads it in `transport`. In the `tool_calls`
    /// transport the envelope is not described to the model: `malformed` and
    /// `unknown_tool` tell it to call exactly one of the provided functions;
    /// every other hint is the same in both.
    pub fn hint_for(self, transport: crate::native::DecisionTransport) -> &'static str {
        match (transport, self) {
            (crate::native::DecisionTransport::ToolCalls, RejectionCode::Malformed) => {
                "Call exactly one of the provided functions, with its arguments as one JSON object. A call written into your text is not read."
            }
            (crate::native::DecisionTransport::ToolCalls, RejectionCode::UnknownTool) => {
                "Call one of the provided functions."
            }
            _ => self.hint(),
        }
    }
}

impl fmt::Display for RejectionCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What was wrong with a malformed decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MalformedProblem {
    /// The value is not a JSON object, or is not valid JSON.
    NotObject,
    /// More than one JSON value.
    MultipleValues,
    /// Text after the object.
    TrailingText,
    /// A key appears twice in one object.
    DuplicateKey,
    /// Larger than LIM-D1.
    TooLarge,
}

/// Why a path or operation was denied.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeniedReason {
    /// The path leaves the workspace root.
    PathOutsideWorkspace,
    /// The path matches an exclusion pattern.
    PathExcluded,
    /// No grant covers the operation.
    GrantMissing,
    /// A destination argument is not covered by a network grant.
    DestinationNotGranted,
    /// A destination argument is an `http` URL; only `https` is admitted (REQ-MCP-005).
    SchemeNotHttps,
    /// A destination argument is not written in its canonical form, or holds user
    /// information: the text that is judged is the text that is sent (REQ-MCP-005).
    DestinationNotCanonical,
    /// Promotion is not allowed here.
    PromoteNotAllowed,
    /// A host tool argument is neither an allowed literal nor a pattern match (RFC 011 §6).
    ArgumentNotAllowed,
    /// The approval request cannot name every argument within LIM-I6, so the user
    /// cannot be asked (REQ-APR-002).
    ArgumentsDoNotFit,
}

impl DeniedReason {
    /// Every reason, in the order of external design §6.4.
    pub const ALL: [DeniedReason; 9] = [
        DeniedReason::PathOutsideWorkspace,
        DeniedReason::PathExcluded,
        DeniedReason::GrantMissing,
        DeniedReason::DestinationNotGranted,
        DeniedReason::SchemeNotHttps,
        DeniedReason::DestinationNotCanonical,
        DeniedReason::PromoteNotAllowed,
        DeniedReason::ArgumentNotAllowed,
        DeniedReason::ArgumentsDoNotFit,
    ];

    /// The hint of the fixed table for this reason (CLR-5): what the model may change.
    pub fn hint(self) -> &'static str {
        match self {
            DeniedReason::PathOutsideWorkspace => {
                "Use a path relative to the workspace root; nothing outside the workspace is readable or writable."
            }
            DeniedReason::PathExcluded => {
                "The path is excluded by policy (secrets, build outputs, version control); work with other files."
            }
            DeniedReason::GrantMissing => {
                "No grant covers this; use the tools and grants you have, or ask the user for the missing grant with `ask_user`."
            }
            DeniedReason::DestinationNotGranted => {
                "The destination is not covered by a `network` grant; use a granted domain, or ask the user to grant this one."
            }
            DeniedReason::SchemeNotHttps => {
                "Only `https` addresses are admitted; propose the `https` form of this URL (the same host and path), or ask the user."
            }
            DeniedReason::DestinationNotCanonical => {
                "Write the destination in its canonical form, given in `value`: a lower-case host, no user information, no default port, no spaces or backslashes."
            }
            DeniedReason::PromoteNotAllowed => {
                "Promotion is the user's operation; finish the task and leave the promotion to the user."
            }
            DeniedReason::ArgumentNotAllowed => {
                "Pass only the declared literals or values matching the declared pattern, and no more arguments than declared; no paths, no other flags."
            }
            DeniedReason::ArgumentsDoNotFit => {
                "This tool's argument names are too long to put to the user for approval; use another tool, or ask the user."
            }
        }
    }
}

/// Why the state refuses a decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StateReason {
    /// An approval or question is pending.
    PendingUserItem,
    /// The completion check is running.
    CompletionCheckRunning,
    /// The task is not running.
    NotRunning,
    /// The task is plan-first and no plan is approved yet: an `act` or a `complete` is refused
    /// (from 0.13; REQ-TASK-015).
    PlanRequired,
}

/// Which budget an action would exceed at stage 10 (external design §6.3,
/// §6.4): the deadline, and the workspace quota for a write. The step budget
/// halts at the step boundary (LIM-T1) and LIM-T3 bounds an action's
/// retries; neither is a rejection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetKind {
    /// The deadline.
    Deadline,
    /// LIM-W1, LIM-W2, LIM-W3.
    Workspace,
}

impl BudgetKind {
    /// The snake_case name used on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            BudgetKind::Deadline => "deadline",
            BudgetKind::Workspace => "workspace",
        }
    }
}

/// A `reason` of `decision.rejected` (external design §6.4, §17.1; RFC 019 decision 7): the
/// reason of a `denied` rejection, of a `state` rejection or the budget of a `budget` rejection.
/// **The one list of those words**, the three lists in one: no other word can be written. The
/// strings are those the events have always held.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RejectionReason {
    /// `denied`: [`DeniedReason::PathOutsideWorkspace`].
    PathOutsideWorkspace,
    /// `denied`: [`DeniedReason::PathExcluded`].
    PathExcluded,
    /// `denied`: [`DeniedReason::GrantMissing`].
    GrantMissing,
    /// `denied`: [`DeniedReason::DestinationNotGranted`].
    DestinationNotGranted,
    /// `denied`: [`DeniedReason::SchemeNotHttps`].
    SchemeNotHttps,
    /// `denied`: [`DeniedReason::DestinationNotCanonical`].
    DestinationNotCanonical,
    /// `denied`: [`DeniedReason::PromoteNotAllowed`].
    PromoteNotAllowed,
    /// `denied`: [`DeniedReason::ArgumentNotAllowed`].
    ArgumentNotAllowed,
    /// `denied`: [`DeniedReason::ArgumentsDoNotFit`].
    ArgumentsDoNotFit,
    /// `state`: [`StateReason::PendingUserItem`].
    PendingUserItem,
    /// `state`: [`StateReason::CompletionCheckRunning`].
    CompletionCheckRunning,
    /// `state`: [`StateReason::NotRunning`].
    NotRunning,
    /// `state`: [`StateReason::PlanRequired`].
    PlanRequired,
    /// `budget`: [`BudgetKind::Deadline`].
    Deadline,
    /// `budget`: [`BudgetKind::Workspace`].
    Workspace,
}

impl RejectionReason {
    /// The snake_case word, as it is written: the word of the reason it stands for.
    pub fn as_str(self) -> &'static str {
        match self {
            RejectionReason::PathOutsideWorkspace => "path_outside_workspace",
            RejectionReason::PathExcluded => "path_excluded",
            RejectionReason::GrantMissing => "grant_missing",
            RejectionReason::DestinationNotGranted => "destination_not_granted",
            RejectionReason::SchemeNotHttps => "scheme_not_https",
            RejectionReason::DestinationNotCanonical => "destination_not_canonical",
            RejectionReason::PromoteNotAllowed => "promote_not_allowed",
            RejectionReason::ArgumentNotAllowed => "argument_not_allowed",
            RejectionReason::ArgumentsDoNotFit => "arguments_do_not_fit",
            RejectionReason::PendingUserItem => "pending_user_item",
            RejectionReason::CompletionCheckRunning => "completion_check_running",
            RejectionReason::NotRunning => "not_running",
            RejectionReason::PlanRequired => "plan_required",
            RejectionReason::Deadline => "deadline",
            RejectionReason::Workspace => "workspace",
        }
    }
}

impl From<DeniedReason> for RejectionReason {
    fn from(reason: DeniedReason) -> Self {
        match reason {
            DeniedReason::PathOutsideWorkspace => RejectionReason::PathOutsideWorkspace,
            DeniedReason::PathExcluded => RejectionReason::PathExcluded,
            DeniedReason::GrantMissing => RejectionReason::GrantMissing,
            DeniedReason::DestinationNotGranted => RejectionReason::DestinationNotGranted,
            DeniedReason::SchemeNotHttps => RejectionReason::SchemeNotHttps,
            DeniedReason::DestinationNotCanonical => RejectionReason::DestinationNotCanonical,
            DeniedReason::PromoteNotAllowed => RejectionReason::PromoteNotAllowed,
            DeniedReason::ArgumentNotAllowed => RejectionReason::ArgumentNotAllowed,
            DeniedReason::ArgumentsDoNotFit => RejectionReason::ArgumentsDoNotFit,
        }
    }
}

impl From<StateReason> for RejectionReason {
    fn from(reason: StateReason) -> Self {
        match reason {
            StateReason::PendingUserItem => RejectionReason::PendingUserItem,
            StateReason::CompletionCheckRunning => RejectionReason::CompletionCheckRunning,
            StateReason::NotRunning => RejectionReason::NotRunning,
            StateReason::PlanRequired => RejectionReason::PlanRequired,
        }
    }
}

impl From<BudgetKind> for RejectionReason {
    fn from(budget: BudgetKind) -> Self {
        match budget {
            BudgetKind::Deadline => RejectionReason::Deadline,
            BudgetKind::Workspace => RejectionReason::Workspace,
        }
    }
}

impl DeniedReason {
    /// The snake_case name used on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            DeniedReason::PathOutsideWorkspace => "path_outside_workspace",
            DeniedReason::PathExcluded => "path_excluded",
            DeniedReason::GrantMissing => "grant_missing",
            DeniedReason::DestinationNotGranted => "destination_not_granted",
            DeniedReason::SchemeNotHttps => "scheme_not_https",
            DeniedReason::DestinationNotCanonical => "destination_not_canonical",
            DeniedReason::PromoteNotAllowed => "promote_not_allowed",
            DeniedReason::ArgumentNotAllowed => "argument_not_allowed",
            DeniedReason::ArgumentsDoNotFit => "arguments_do_not_fit",
        }
    }
}

impl StateReason {
    /// The snake_case name used on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            StateReason::PendingUserItem => "pending_user_item",
            StateReason::CompletionCheckRunning => "completion_check_running",
            StateReason::NotRunning => "not_running",
            StateReason::PlanRequired => "plan_required",
        }
    }

    /// Every reason, in the order of external design §6.4.
    pub const ALL: [StateReason; 4] = [
        StateReason::PendingUserItem,
        StateReason::CompletionCheckRunning,
        StateReason::NotRunning,
        StateReason::PlanRequired,
    ];

    /// The hint of the fixed table for this reason (CLR-5): every reason of the code `state`
    /// but `plan_required` has the code's hint, which waits; a plan-first task's model is told
    /// what to do instead.
    pub fn hint(self) -> &'static str {
        match self {
            StateReason::PendingUserItem
            | StateReason::CompletionCheckRunning
            | StateReason::NotRunning => RejectionCode::State.hint(),
            StateReason::PlanRequired => "State your plan first (decide `plan`).",
        }
    }
}

/// The typed detail of a rejection, with the fixed keys of external design §6.4.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Detail {
    /// For `malformed`.
    Malformed {
        /// What was wrong.
        problem: MalformedProblem,
        /// The limit involved, when `too_large`.
        #[serde(skip_serializing_if = "Option::is_none")]
        limit: Option<usize>,
    },
    /// For `schema`.
    Schema {
        /// JSON path of the offending field.
        path: String,
        /// What was expected.
        expected: String,
        /// Allowed values, when an enumeration.
        #[serde(skip_serializing_if = "Option::is_none")]
        allowed: Option<Vec<String>>,
    },
    /// For `unknown_tool`.
    UnknownTool {
        /// The name used.
        tool: String,
        /// The tools the task may use.
        visible_tools: Vec<String>,
    },
    /// For `invalid_argument`.
    InvalidArgument {
        /// JSON path of the argument.
        path: String,
        /// Lower bound, when any.
        #[serde(skip_serializing_if = "Option::is_none")]
        min: Option<i64>,
        /// Upper bound, when any.
        #[serde(skip_serializing_if = "Option::is_none")]
        max: Option<i64>,
        /// Allowed values, when any.
        #[serde(skip_serializing_if = "Option::is_none")]
        allowed: Option<Vec<String>>,
    },
    /// For `denied`.
    Denied {
        /// Why.
        reason: DeniedReason,
        /// The grant kind that would allow it, when any.
        #[serde(skip_serializing_if = "Option::is_none")]
        grant_kind: Option<crate::grant::GrantKindWord>,
        /// `argument_not_allowed`: the position of the refused argument.
        #[serde(skip_serializing_if = "Option::is_none")]
        argument: Option<usize>,
        /// `argument_not_allowed`: the refused argument, bounded;
        /// `destination_not_canonical`: the destination in its canonical form, bounded.
        #[serde(skip_serializing_if = "Option::is_none")]
        value: Option<String>,
        /// `argument_not_allowed`: how many arguments may be added.
        #[serde(skip_serializing_if = "Option::is_none")]
        max: Option<usize>,
    },
    /// For `state`.
    State {
        /// Why.
        reason: StateReason,
    },
    /// For `budget`.
    Budget {
        /// Which.
        budget: BudgetKind,
    },
    /// For `approval_rejected`.
    ApprovalRejected {
        /// The user's note, when any.
        #[serde(skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
}

fn cut(text: String) -> String {
    if text.chars().count() <= LIM_I9_DETAIL_CHARS {
        text
    } else {
        text.chars().take(LIM_I9_DETAIL_CHARS).collect()
    }
}

fn cut_list(items: Vec<String>) -> Vec<String> {
    items
        .into_iter()
        .take(LIM_I9_DETAIL_ITEMS)
        .map(cut)
        .collect()
}

fn text_of(value: &Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_owned)
}

fn list_of(value: &Value, key: &str) -> Option<Vec<String>> {
    Some(
        value
            .get(key)?
            .as_array()?
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
    )
}

fn named<T: serde::de::DeserializeOwned>(value: &Value, key: &str) -> Option<T> {
    serde_json::from_value(value.get(key)?.clone()).ok()
}

fn count_of(value: &Value, key: &str) -> Option<usize> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
}

impl Detail {
    /// The detail with every string cut to LIM-I9 and every list to LIM-I9's
    /// entries: what is stored, counted and sent to the model is bounded
    /// whatever the model wrote.
    pub fn bounded(self) -> Self {
        match self {
            Detail::Schema {
                path,
                expected,
                allowed,
            } => Detail::Schema {
                path: cut(path),
                expected: cut(expected),
                allowed: allowed.map(cut_list),
            },
            Detail::UnknownTool {
                tool,
                visible_tools,
            } => Detail::UnknownTool {
                tool: cut(tool),
                visible_tools: cut_list(visible_tools),
            },
            Detail::InvalidArgument {
                path,
                min,
                max,
                allowed,
            } => Detail::InvalidArgument {
                path: cut(path),
                min,
                max,
                allowed: allowed.map(cut_list),
            },
            Detail::Denied {
                reason,
                grant_kind,
                argument,
                value,
                max,
            } => Detail::Denied {
                reason,
                grant_kind,
                argument,
                value: value.map(cut),
                max,
            },
            Detail::ApprovalRejected { note } => Detail::ApprovalRejected {
                note: note.map(cut),
            },
            other => other,
        }
    }

    /// Reads a detail back from its stored JSON, for the rejection `code`
    /// that was stored with it. Only the fixed keys of the code are read,
    /// whatever else the text holds, and the result is bounded again. `None`
    /// when the text does not hold the code's mandatory keys.
    pub fn from_value(code: RejectionCode, value: &Value) -> Option<Self> {
        let detail = match code {
            RejectionCode::Malformed => Detail::Malformed {
                problem: named(value, "problem")?,
                limit: count_of(value, "limit"),
            },
            RejectionCode::Schema => Detail::Schema {
                path: text_of(value, "path")?,
                expected: text_of(value, "expected")?,
                allowed: list_of(value, "allowed"),
            },
            RejectionCode::UnknownTool => Detail::UnknownTool {
                tool: text_of(value, "tool")?,
                visible_tools: list_of(value, "visible_tools")?,
            },
            RejectionCode::InvalidArgument => Detail::InvalidArgument {
                path: text_of(value, "path")?,
                min: value.get("min").and_then(Value::as_i64),
                max: value.get("max").and_then(Value::as_i64),
                allowed: list_of(value, "allowed"),
            },
            RejectionCode::Denied => Detail::Denied {
                reason: named(value, "reason")?,
                grant_kind: named(value, "grant_kind"),
                argument: count_of(value, "argument"),
                value: text_of(value, "value"),
                max: count_of(value, "max"),
            },
            RejectionCode::State => Detail::State {
                reason: named(value, "reason")?,
            },
            RejectionCode::Budget => Detail::Budget {
                budget: named(value, "budget")?,
            },
            RejectionCode::ApprovalRejected => Detail::ApprovalRejected {
                note: text_of(value, "note"),
            },
        };
        Some(detail.bounded())
    }

    /// The `reason` the event records (`denied`: the denial's; `state`: the
    /// state's; `budget`: the budget's), when the detail has one.
    pub fn reason_word(&self) -> Option<RejectionReason> {
        match self {
            Detail::Denied { reason, .. } => Some((*reason).into()),
            Detail::State { reason } => Some((*reason).into()),
            Detail::Budget { budget } => Some((*budget).into()),
            _ => None,
        }
    }

    /// The grant kind that would allow a denied decision, when any.
    pub fn grant_kind(&self) -> Option<crate::grant::GrantKindWord> {
        match self {
            Detail::Denied { grant_kind, .. } => *grant_kind,
            _ => None,
        }
    }

    /// The detail as the JSON that is stored and sent: the fixed keys only.
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("a detail serializes")
    }
}

/// What the model reads of a rejection (REQ-DEC-008, REQ-DEC-009; external
/// design §6.4): `{"code", "hint", "detail"}`. The hint is the rejection's
/// own, by reason for `denied`, as the `transport` describes the decision
/// (`malformed` and `unknown_tool` differ in `tool_calls`). The detail has
/// the fixed keys of the code and is bounded; a step stored without one
/// (written before schema version 3, or `approval_rejected`, whose note
/// travels as the user's own words) has `{"code", "hint"}` and the code's
/// hint. The rejected decision itself is never in it.
pub fn feedback_body(
    code: RejectionCode,
    detail: Option<&Detail>,
    transport: crate::native::DecisionTransport,
) -> Value {
    let hint = match detail {
        Some(Detail::Denied { reason, .. }) => reason.hint(),
        Some(Detail::State { reason }) => reason.hint(),
        _ => code.hint_for(transport),
    };
    match detail {
        Some(detail) => json!({"code": code.as_str(), "hint": hint, "detail": detail.to_value()}),
        None => json!({"code": code.as_str(), "hint": hint}),
    }
}

/// What a stage-7 denial says (external design §6.4): the reason, the grant
/// kind that would allow it, and for `argument_not_allowed` the argument's
/// position, its value and the bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Denial {
    /// Why.
    pub reason: DeniedReason,
    /// The grant kind that would allow it, when any.
    pub grant_kind: Option<crate::grant::GrantKindWord>,
    /// The position of a refused host-tool argument.
    pub argument: Option<usize>,
    /// The refused argument, bounded; for `destination_not_canonical`, the canonical form.
    pub value: Option<String>,
    /// How many arguments may be added.
    pub max: Option<usize>,
}

impl Denial {
    /// A denial with a reason and nothing else.
    pub fn new(reason: DeniedReason) -> Self {
        Self {
            reason,
            grant_kind: None,
            argument: None,
            value: None,
            max: None,
        }
    }

    /// A denial a grant of `grant_kind` would lift.
    pub fn grant(reason: DeniedReason, grant_kind: crate::grant::GrantKindWord) -> Self {
        Self {
            grant_kind: Some(grant_kind),
            ..Self::new(reason)
        }
    }

    /// `argument_not_allowed`: the argument at `index` is neither a declared literal nor a pattern match.
    pub fn argument(index: usize, value: &str) -> Self {
        Self {
            argument: Some(index),
            value: Some(value.chars().take(LIM_I5_MESSAGE_CHARS).collect()),
            ..Self::new(DeniedReason::ArgumentNotAllowed)
        }
    }

    /// `destination_not_canonical`: the destination is not written in its canonical
    /// form, which is `canonical`. It is the model's text that is judged and sent, never
    /// rewritten; the form is what the model may write instead (bounded like every
    /// string of a detail, LIM-I9).
    pub fn not_canonical(canonical: &str) -> Self {
        Self {
            value: Some(canonical.chars().take(LIM_I9_DETAIL_CHARS).collect()),
            ..Self::new(DeniedReason::DestinationNotCanonical)
        }
    }

    /// `argument_not_allowed`: more arguments than the declaration allows.
    pub fn too_many(max: usize) -> Self {
        Self {
            max: Some(max),
            ..Self::new(DeniedReason::ArgumentNotAllowed)
        }
    }
}

/// A refused decision (REQ-DEC-008).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Rejection {
    /// The code.
    pub code: RejectionCode,
    /// The typed detail.
    pub detail: Detail,
    /// What the model may change.
    pub hint: &'static str,
}

impl Rejection {
    /// Builds a rejection; the hint comes from the fixed table.
    pub fn new(code: RejectionCode, detail: Detail) -> Self {
        let detail = detail.bounded();
        let hint = match &detail {
            Detail::Denied { reason, .. } => reason.hint(),
            Detail::State { reason } => reason.hint(),
            _ => code.hint(),
        };
        Self { code, detail, hint }
    }

    /// What the model reads of this rejection in `transport`
    /// ([`feedback_body`]).
    pub fn feedback(&self, transport: crate::native::DecisionTransport) -> Value {
        feedback_body(self.code, Some(&self.detail), transport)
    }

    /// A `malformed` rejection.
    pub fn malformed(problem: MalformedProblem, limit: Option<usize>) -> Self {
        Self::new(
            RejectionCode::Malformed,
            Detail::Malformed { problem, limit },
        )
    }

    /// A `schema` rejection.
    pub fn schema(
        path: impl Into<String>,
        expected: impl Into<String>,
        allowed: Option<Vec<String>>,
    ) -> Self {
        Self::new(
            RejectionCode::Schema,
            Detail::Schema {
                path: path.into(),
                expected: expected.into(),
                allowed,
            },
        )
    }

    /// An `invalid_argument` rejection.
    pub fn invalid_argument(
        path: impl Into<String>,
        min: Option<i64>,
        max: Option<i64>,
        allowed: Option<Vec<String>>,
    ) -> Self {
        Self::new(
            RejectionCode::InvalidArgument,
            Detail::InvalidArgument {
                path: path.into(),
                min,
                max,
                allowed,
            },
        )
    }

    /// A `denied` rejection; the hint follows the reason.
    pub fn denied(denial: Denial) -> Self {
        Self::new(
            RejectionCode::Denied,
            Detail::Denied {
                reason: denial.reason,
                grant_kind: denial.grant_kind,
                argument: denial.argument,
                value: denial.value,
                max: denial.max,
            },
        )
    }
}

/// Every hint is within LIM-I5; checked by the test suite.
pub fn hints_within_limit() -> bool {
    RejectionCode::ALL
        .iter()
        .all(|c| c.hint().chars().count() <= LIM_I5_MESSAGE_CHARS)
        && DeniedReason::ALL
            .iter()
            .all(|r| r.hint().chars().count() <= LIM_I5_MESSAGE_CHARS)
        && StateReason::ALL
            .iter()
            .all(|r| r.hint().chars().count() <= LIM_I5_MESSAGE_CHARS)
}

#[cfg(test)]
mod tests;
