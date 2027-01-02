# Decisions, tools and observations

This chapter describes what the model sees and returns. The
normative text is the external design: [§6 Steps and
decisions](../maintainers/external-design.md#6-steps-and-decisions), [§11
Built-in tools](../maintainers/external-design.md#11-built-in-tools-req-tool-003)
and [§8 Observations](../maintainers/external-design.md#8-observations-req-ctx-006-req-ctx-009).

## One decision per step

Every step sends the model one request and expects exactly one decision back.
Nothing before or after it, no repair, no second chance within the step:
anything else is a `malformed` rejection that reaches the model as feedback in
the next step.

The decision reaches mimlys in one of two forms, the *decision transport*:

- `envelope`: one JSON object written as text, as this chapter shows it.
- `tool_calls`: the engine's native function calling. The model answers with
  one call: a function for each granted tool, and `plan`, `ask_user`,
  `complete` and `give_up` for the other four decisions.

With the default `decision_transport = "auto"` mimlys tries `tool_calls`
first and falls back to `envelope` if the engine refuses it. The rules below
hold in both. The page [Your model](../model.md) says how the transport is
chosen and how to see the one in force.

| `decision` | Fields | Effect |
|---|---|---|
| `act` | `tool`, `arguments`, `reason?` | Proposes one action; the runtime validates and may ask the user |
| `plan` | `steps` (strings) | Records a plan version; nothing runs |
| `ask_user` | `question` | The task waits for the user's answer |
| `complete` | `summary` | Ends the task (`asserted`), or runs the completion check first (`verified`) |
| `give_up` | `reason` | Ends the task `failed` |

`reason` is shown to the user on the approval screen, marked untrusted. It
never changes what the runtime does.

## Validation

An `act` goes through twelve stages in a fixed order:

1. task state
2. parse
3. schema
4. tool visibility
5. argument shape
6. path canonicalization
7. authorization
8. bounds
9. effect derivation
10. budget reservation
11. approval
12. execution

A failure is one of eight codes, each with a fixed hint that says what the
model may change: `malformed`, `schema`, `unknown_tool`, `invalid_argument`,
`denied`, `state`, `budget`, `approval_rejected`. Authorization comes before
any filesystem access: a path outside the workspace is `denied` with the same
bytes whether it exists or not.

### The reasons of `denied`

A `denied` rejection names its reason, and its hint follows the reason.

| Reason | Means |
|---|---|
| `path_outside_workspace` | the path leaves the workspace |
| `path_excluded` | the path matches an exclusion pattern |
| `grant_missing` | no grant covers the action |
| `destination_not_granted` | a destination is not covered by a `network` grant |
| `scheme_not_https` | only `https` addresses are admitted |
| `destination_not_canonical` | the address is not written the way it parses, or holds user information; the rejection's `value` is the form to write instead |
| `promote_not_allowed` | promotion is yours, not the model's (this release never sends it) |
| `argument_not_allowed` | a host tool's argument is not one its declaration allows |
| `arguments_do_not_fit` | the names of a tool's arguments are too long to put to you for approval, so the action is refused before it is recorded; the hint tells the model to use another tool or ask you |

### What the model reads of a rejection

The model reads the code, its own hint and its detail,
`{"code", "hint", "detail"}`. The detail has only the fixed keys of the code:

| Code | Keys of `detail` |
|---|---|
| `malformed` | `problem`; `limit` when the decision was `too_large` |
| `schema` | `path`, `expected`; `allowed` for an enumeration |
| `unknown_tool` | `tool`, `visible_tools` |
| `invalid_argument` | `path`; `min`, `max` and `allowed` where the argument has them |
| `denied` | `reason`; `grant_kind` when a grant of that kind would allow the action |
| `state` | `reason` |
| `budget` | `budget` (`deadline` or `workspace`) |
| `approval_rejected` | none: your note, if you gave one, reaches the model as your own words |

A `denied` for `argument_not_allowed` also carries `argument` (its position) and
`value` (the refused argument) when one argument is refused, or `max` (how many
arguments may be added) when there are too many; a `denied` for
`destination_not_canonical` carries `value`, the form to write.

Every string is cut to 200 characters and every list to 32 entries. A hint
names only keys that its segment carries. The rejected decision is not
repeated, and the detail holds nothing from the file system or the policy.

The budgets of a `budget` rejection are the deadline and the workspace's size
limit. The step budget halts at the step boundary, and the retries of one
action are bounded by `executions_per_action`. The detail is stored with the
step (the store's schema, at version 4, has a column for it), so the same
decision gets the same segment after a restart; a step stored with no detail
has the code and its hint only. `mimlys events` shows the `reason` (and the
`grant_kind` of a `denied`) in `decision.rejected`, and `mimlys metrics`
counts denials by reason and by grant kind.

## Tools

All paths are relative to the workspace root.

| Tool | Arguments | Result | Effect |
|---|---|---|---|
| `read_file` | `path`, `start_line?`, `max_chars?` (at most 8 000) | `path`, `content`, `truncated`, `total_chars`, `line_range` | `workspace_read` |
| `write_file` | `path`, `content` | `path`, `bytes_written`, `created`, `parents_created` | `workspace_write` |
| `replace_in_file` | `path`, `find`, `replace`, `occurrences?` | `path`, `replaced` (the number of replacements) | `workspace_write` |
| `list_dir` | `path`, `depth?` (1 to 3) | `path`, `entries[]{path, type, size}`, `truncated` | `workspace_read` |
| `search_files` | `pattern`, `glob?`, `max_results?` (at most 500) | `matches[]{path, line, text}`, `truncated` | `workspace_read` |
| `delete_path` | `path`, `recursive?` | `path`, `deleted` (the number of entries removed) | `workspace_write` |
| `run_script` | `language`, `source`, `stdin?`, `args?`, `mode?` | `termination`, `exit_code?`, stdout and stderr excerpts | by `mode` |
| `run_wasm` | `module`, `args?`, `stdin?`, `mode?` | `termination`, `exit_code?`, stdout and stderr excerpts | by `mode` |
| `run_host_tool` | `tool` (a declared host tool the task was granted), `args?` | `termination`, `exit_code?`, stdout and stderr excerpts | as declared (`workspace_write`; `external_read` for the dependency step) |
| `<server>.<tool>` | as imported from the MCP server | as the server's output schema says | as the administrator declared |

`delete_path` never deletes the workspace root (`is_root`), and needs `recursive: true` for a directory that is
not empty (`not_empty`).

The first eight rows are the **built-in tools**. `run_host_tool` is not one of
them: it is shown to the model only under a `host_tool` grant, and for the
declared tool the grant names.

### How the file tools open a path

The built-in file tools look at a path before they use it, open it without
blocking and look at what they opened, so a named pipe, a socket or a device
never holds a tool, or the process, for good. Anything that is not a regular
file is refused with `not_a_file` (and a hint); a directory given to
`read_file`, `write_file` or `replace_in_file` is `is_directory`.
`read_file` reads at most 8 MiB ([LIM-W3](../maintainers/limits-and-defaults.md))
and refuses a larger file with `too_large`, since it does not truncate before
it checks. `search_files` skips an entry that is not a regular file and counts
it with the entries it could not read.

### How much of a result the model reads

What the model reads of any tool's result, the built-in tools' included, is at
most 8 000 characters of JSON ([LIM-I19](../maintainers/limits-and-defaults.md)).

- `read_file` takes a `max_chars` of at most 8 000 (4 000 when it is not
  given) and returns a prefix of the text that fits as the model reads it: a
  quote or a newline is two characters in JSON, so a text full of them gives
  less than `max_chars`.
- Then `truncated` is `true` and `line_range` is what was returned.
  `total_chars` is the number of characters from `start_line` to the end of
  the file. `line_range` includes the last line even when it was cut: to read the
  rest of a cut line, start the next read at the last line of `line_range`. A single
  line longer than what fits cannot be read whole with `read_file`.
- `list_dir` and `search_files` drop whole entries from the end of the list
  until it fits and say so with `truncated`; a path is never cut, so none
  names a file that does not exist.
- The runtime applies the same bound last to every result, whatever made it,
  and says so once, as `content_truncated`.

### Which tools the model sees

A tool is visible to the model only under a grant: a `tool` grant for a
built-in or external tool, a `host_tool` grant for a declared host tool
(which shows `run_host_tool` for that tool, at tier `full` only). The
shipped `read_only` profile grants the three readers (`read_file`, `list_dir`,
`search_files`); `workspace` and `project` grant the eight built-in tools.
External and host tools need the administrator's declaration and a grant. See
[External tools](./external-tools.md) and [Host tools](./host-tools.md).

## The sandbox

`run_script` and `run_wasm` run in `mimlys-worker`, a separate process, inside
Wasmtime with three guards that each end an execution on their own:

| Guard | Key | Default | Range | Termination |
|---|---|---|---|---|
| Fuel | `[sandbox] fuel` | 10 000 000 000 | 1 000 000 to 1 000 000 000 000 | `fuel_exhausted` |
| Deadline | `[sandbox] deadline_ms` | 30 000 ms | 1 000 to 600 000 ms | `deadline` |
| Memory | `[sandbox] memory_mib` | 256 MiB | 16 to 4 096 MiB | `memory_limit` |

(The limits are LIM-S1, LIM-S2 and LIM-S3 of the
[register](../maintainers/limits-and-defaults.md).)

`[sandbox] output_bytes` ([LIM-S4](../maintainers/limits-and-defaults.md)) is
the most a stream may hold: 1 MiB by default, at least 64 KiB and at most
16 MiB. A configuration above 16 MiB does not load. The bytes of a stream are
held several times over while an execution is recorded, and at 16 MiB, with
both streams at the bound, one execution peaks at about 170 MB in the runtime
(about 310 MB for bytes that are not text) and about 115 MB in the worker
(Linux, measured).

How an execution ends:

| Termination | When |
|---|---|
| `exited` | the program ended by itself; `exit_code` says how |
| `output_limit` | a stream went over `[sandbox] output_bytes` |
| `trapped` | the program trapped; the trap's name follows |
| `cancelled` | the task was cancelled |
| `host_fault` | the sandbox or the worker failed: `invalid_module`, `unavailable` or `worker_died` |

A non-zero exit is a `tool_error` the model sees as feedback.

The program sees exactly `/workspace` (the task's tree, read-only when
`mode = read_only`), an empty `/tmp` discarded afterwards, its `args` and
`stdin`, no environment, no network, clocks rounded to a millisecond. The
`language` of `run_script` is one of the configured interpreters; the one
shipped is `javascript` (QuickJS-NG, which reads stdin and args and prints; it
has no file modules, the file tools are for files). `run_wasm` runs a wasip1
module from the workspace of at most 64 MiB
([LIM-S5](../maintainers/limits-and-defaults.md)).

The `mode` also sets the action's effect:

- `read_only` is `workspace_read`. The workspace is opened read-only, so
  nothing in it can change: the action takes no snapshot and has nothing to
  roll back.
- `read_write`, the default, is `workspace_write`: a snapshot before, one
  after when it succeeds, and a rollback when it fails or is cancelled.

Whether the profile lists the tool in `approval_tools` decides approval in both
modes.

## What the model sees

The request is built in a fixed order: a short system text, the tool
definitions, a capability summary generated from the grants, the goal, the
current plan, a compressed history of older steps, the recent steps in full
(each decision, then its observation or its rejection as a labelled
segment), and the decision request.

The first four parts are byte-identical
from step to step; the whole request stays within the context budget by
rules alone (excerpts, repeated lines collapsed, old steps summarized, then
dropped in batches), and grants, halts, rejections and unresolved failures
are never dropped. In the `tool_calls` transport the definitions travel as the
request's `tools`, a decision is one function call, and an observation is the
`tool` message that answers it; there is no decision request.

Every piece of data has a provenance label. An observation, for a `read_file`
that succeeded (the content is cut here):

```text
<<observation tool="read_file" status="succeeded">>
{"cause":null,"notices":[],"payload":{"content":"…","line_range":[1,12],"path":"src/lib.rs","total_chars":340,"truncated":false},"rolled_back":false,"status":"succeeded","stderr":"","stdout":""}
<</observation>>
```

The segment body is JSON, so a tool result or a user answer can never
forge a label. Control characters, zero-width and bidirectional marks, and the
other characters that draw nothing (the soft hyphen, variation selectors, the
fillers of some scripts, tag characters, invisible format characters) are
removed from external text with a `characters_removed` notice. Symbols that are
drawn stay, even those whose name sounds blank (the braille blank, the object
replacement character).

What a tool reads from your project's files is treated differently: the files are yours, and
Persian, Arabic, Indic and Japanese text, and emoji, need the joiners and variation selectors.
`read_file`, `list_dir` and `search_files` give the model every character of the file as it is, and
remove only the tag characters (U+E0000 to U+E007F), with one `characters_removed` notice that
counts them. The ideographic variation selectors (U+E0100 to U+E01EF) stay.

## Observations

An observation is the runtime's envelope around a tool's result. The model
reads:

| Field | Holds |
|---|---|
| `status` | `succeeded`, `failed`, `cancelled` or `unknown` |
| `cause` | `null`, or when failed an object whose `cause` is one of `tool_error`, `timeout`, `resource_exhausted`, `sandbox_fault`, `tool_unavailable` or `output_invalid`, with `detail` for `tool_error` and `sandbox_fault` and `limit` for `resource_exhausted` (for example `{"cause": "tool_error", "detail": "exit_code:1"}`) |
| `rolled_back` | whether the action's changes were undone |
| `payload` | the tool's result |
| `stdout`, `stderr` | excerpts of the streams |
| `notices` | what the runtime did to the result (cut, cleaned, rolled back) |

The runtime also records the metrics of the execution (wall time, fuel,
memory, bytes of each stream); the model does not read them.

A failed action is retried by the runtime only when the cause and the effect
allow it (a timed-out idempotent read, for instance); otherwise the failure is
fed back to the model and counts toward the failure budget.

The model reads a cut of a long result and of a long output (an excerpt of
4 000 characters, 8 000 of a result); mimlys keeps the whole of each for you,
and `mimlys task output` shows it (see [the command line](./cli.md), under
`task output`).

## Snapshots and rollback

Every action with a write effect is a transaction over the workspace: the
three write tools (`write_file`, `replace_in_file`, `delete_path`), `run_script`
and `run_wasm` in `read_write` mode, and `run_host_tool` for a host tool
declared `workspace_write`. A snapshot is taken before it and, when it
succeeds, after it.

- **It fails:** the workspace is restored to the pre-execution snapshot before
  the model sees the observation, which carries `rolled_back: true` and the
  notice `rolled_back`.
- **It is cancelled:** the same, unless the profile sets `on_cancel = "keep"`.
- **A crash finds it running:** the write is restored at the next start and
  the task halts `recovered`. A task found `recovering` (the process ended
  during a long restore) is recovered again from the start, and every step of
  the recovery can be repeated.
- **The restore fails:** the failure is logged and the task halts
  `unknown_outcome`, not silently paused on a half-restored tree. The halt's
  line says `the workspace was not rolled back`, the halt's event
  (`task.state_changed`) carries `rollback_failed: true` and `task show --json`
  has `rollback_failed: true`. (`unknown_outcome` without that clause is the
  halt of an action that cannot be undone.)

An action that cannot be undone (an external tool declared `external_write`)
is never rolled back: when it ended without its outcome being known, the task
halts `unknown_outcome`.

### What a snapshot holds

A snapshot is a manifest (every file hashed, every time) plus the files'
contents stored once by hash under the data directory. Two consecutive
snapshots of an unchanged tree share one record.

- Symbolic links are stored as links and never followed; a link whose target
  leaves the workspace is never recreated.
- The manifest records each file's permission bits (masked to `0777`; none on
  Windows), and a restore gives them back exactly: a `0600` file comes back
  `0600`. A manifest with no modes restores a file `0755` when it is
  executable and `0644` when not. A mode that cannot be set is an error, not
  ignored.
- What the snapshot does not hold, a restore removes: that includes a named
  pipe, a socket or a device that an action made in the tree.

### What a restore does

A restore verifies, then replaces. Every file it needs to write is checked
against its hash and written aside, in a directory named `.mimlys-stage-…` in
the root of the tree, before anything is removed; a missing or damaged object,
or a full disk, stops the restore with the tree as it was. Then what the
snapshot does not hold is removed, the staged files are renamed into place, and
links are written last. The reversal of a promotion works the same way, in the
root of your project. A staging directory that a crash left is removed by the
next restore, or the next reversal.

A name that is not valid UTF-8 cannot be recorded, so it refuses the creation
of the workspace (and stops a snapshot), naming the path with the name written
out byte by byte (`src/caf\xE9.txt`); a part of your project that cannot be
read refuses it too, naming the path and, unless it is a permission, the kind
of the failure.

## Budgets and halts

A task halts, with a reason, when one of these happens:

| Halt | When | Default |
|---|---|---|
| `budget_steps` | the step budget is reached | 40 steps |
| `budget_deadline` | the deadline is reached | 2 hours |
| `budget_rejections` | rejections come in a row | 3 |
| `budget_failures` | failures come in a row | 5 |
| `convergence` | the same decision is made again while the workspace's content is unchanged (the manifest of the task's latest snapshot) | 3 times |

These are the defaults of the `standard` effort level; `quick` and `deep` set
their own steps and deadline. The three counts are the profile's keys
`consecutive_rejections`, `consecutive_failures` and `identical_decisions`
(ranges 1 to 20, 1 to 50 and 2 to 10), so an administrator may change them: see
[Configuration](./configuration.md#profiles). `mimlys task resume` continues a
halted task; a step or deadline halt takes an extension within the
administrator's ceiling.

Two halts are about the tree and the tools, not the budget:

- **`definitions_too_large`.** The definitions of the tools granted to a task
  must fit the 8 000 characters the model is shown
  ([LIM-I1](../maintainers/limits-and-defaults.md)). A grant that would make
  them over it is refused. A task whose definitions are over it nonetheless
  (its tools changed under it) halts once as `definitions_too_large` and says to
  revoke a tool grant, then resume; it is never left `running` with every step
  failing.
- **`workspace_unreadable`.** A part of the task's workspace cannot be read (an
  action made a directory unreadable, or the tree could not be walked). The
  halt names the path and, when the cause is a refused permission, says to
  restore its permissions, then resume (`task show`, `resume`, `run`):
  `workspace path that could not be read: <path>; restore its permissions, then
  resume`. A rollback of such a tree names the path and changes nothing.

  When the cause is not a refused permission (an entry that vanished during the
  walk, a failing device), the error names the path and the kind of the
  failure, `part of the workspace could not be read: <path> (<kind>)`; the task
  halts the same way, the event `workspace.unreadable` carries the `kind`, and
  the lines of the halt give no advice about permissions, which would not be
  the remedy.
