# How a task runs

You give mimlys a goal; a model proposes what to do, one decision at a time;
mimlys checks every decision before anything happens. This page follows one
task from the goal to the end, in the order things happen, so that you can
predict what mimlys will do and see why it did something else. Each section
after the examples ends with where the exact rules are written.

A **step** is one round: mimlys builds a request, the model answers with one
decision, mimlys checks it, and, if it is an action, runs it and records what
came of it. The next step's request carries the result.

## The examples on this page

The examples use the scripted model, so that they run anywhere; with a model of your own the same
commands apply. A script of decisions stands in for the model, one decision for each step, in
order. The script is the whole page's, and the tasks below take its decisions in turn: the first
two are for the question, the next four for the plan-first task, and so on. **Run the examples in
order, all of them, from the first block.**

A daemon is one process and keeps its place in the script from one command to the next (a command
that is a process of its own starts the script again). So the configuration sets
`serve = "on_demand"`: the first command starts the daemon (see [Running mimlys as a
daemon](./running-as-a-daemon.md)), and the last example stops it. The configuration also makes
the profiles `workspace` and `read_only` ask before every `write_file` (`approval_tools`), so that
a write waits for you.

On Linux and macOS:

```sh,tested
mkdir -p mimlys-tryout/project
printf 'Hello, wrold!\n' > mimlys-tryout/project/greeting.txt
cat > mimlys-tryout/script.json <<'EOF'
[
  {"decision": "ask_user", "question": "Which file holds the greeting?"},
  {"decision": "complete", "summary": "the answer was enough"},
  {"decision": "plan", "steps": ["read the file", "fix it"]},
  {"decision": "act", "tool": "read_file", "arguments": {"path": "greeting.txt"}},
  {"decision": "act", "tool": "write_file", "arguments": {"path": "greeting.txt", "content": "Hello, world!\n"}, "reason": "fix the spelling"},
  {"decision": "complete", "summary": "fixed"},
  {"decision": "act", "tool": "write_file", "arguments": {"path": "greeting.txt", "content": "HELLO, WORLD!\n"}, "reason": "make it loud"},
  {"decision": "act", "tool": "write_file", "arguments": {"path": "greeting.txt", "content": "Hello, World!\n"}, "reason": "capitalise it"},
  {"decision": "complete", "summary": "done without the write"},
  {"decision": "act", "tool": "read_file", "arguments": {"path": "greeting.txt"}},
  {"decision": "complete", "summary": "read it"},
  {"decision": "act", "tool": "write_file", "arguments": {"path": "greeting.txt", "content": "Hello!\n"}, "reason": "shorten it"}
]
EOF
cat > mimlys-tryout/try.toml <<EOF
config_version = 2

[runtime]
data_dir = "$PWD/mimlys-tryout/data"
serve = "on_demand"

[backends.default]
kind = "fake"
script = "$PWD/mimlys-tryout/script.json"

[policy.profiles.read_only]
approval_tools = ["write_file"]

[policy.profiles.workspace]
approval_tools = ["write_file"]
EOF
config=mimlys-tryout/try.toml
```

On Windows:

```powershell,tested
New-Item -ItemType Directory -Force mimlys-tryout\project | Out-Null
[System.IO.File]::WriteAllText("$PWD\mimlys-tryout\project\greeting.txt", "Hello, wrold!`n")
@'
[
  {"decision": "ask_user", "question": "Which file holds the greeting?"},
  {"decision": "complete", "summary": "the answer was enough"},
  {"decision": "plan", "steps": ["read the file", "fix it"]},
  {"decision": "act", "tool": "read_file", "arguments": {"path": "greeting.txt"}},
  {"decision": "act", "tool": "write_file", "arguments": {"path": "greeting.txt", "content": "Hello, world!\n"}, "reason": "fix the spelling"},
  {"decision": "complete", "summary": "fixed"},
  {"decision": "act", "tool": "write_file", "arguments": {"path": "greeting.txt", "content": "HELLO, WORLD!\n"}, "reason": "make it loud"},
  {"decision": "act", "tool": "write_file", "arguments": {"path": "greeting.txt", "content": "Hello, World!\n"}, "reason": "capitalise it"},
  {"decision": "complete", "summary": "done without the write"},
  {"decision": "act", "tool": "read_file", "arguments": {"path": "greeting.txt"}},
  {"decision": "complete", "summary": "read it"},
  {"decision": "act", "tool": "write_file", "arguments": {"path": "greeting.txt", "content": "Hello!\n"}, "reason": "shorten it"}
]
'@ | Set-Content -Encoding ascii mimlys-tryout\script.json
@"
config_version = 2

[runtime]
data_dir = '$PWD\mimlys-tryout\data'
serve = "on_demand"

[backends.default]
kind = "fake"
script = '$PWD\mimlys-tryout\script.json'

[policy.profiles.read_only]
approval_tools = ["write_file"]

[policy.profiles.workspace]
approval_tools = ["write_file"]
"@ | Set-Content -Encoding ascii mimlys-tryout\try.toml
$config = 'mimlys-tryout\try.toml'
```

Each task is found by `task list`, which lists the newest first; a block that has a task to name
reads its id into a variable, and the blocks after it use the variable.

## What your goal becomes

The goal is the text you typed, of 1 to 4000 characters (mimlys refuses an
empty or longer one when it creates the task). It is stored with the task and
sent with every request, in the same place and as the same text. mimlys does
not rewrite it, shorten it, add to it or replace it with its own version. It
is labelled as yours (`<<user kind="goal">>`), and the fixed instructions
at the top of every request tell the model that this is the task it is to do.
The text travels as a JSON string, so nothing inside it can pass for one of
mimlys's own labels.

What the model decides for itself goes elsewhere: its plan (below), kept apart
from your goal.

The only way the model can ask you something is the `ask_user` decision. The task then waits
(`waiting for your answer`; a question does not expire, but the task's deadline goes on counting: see [How an action is checked](#how-an-action-is-checked)), and your answer reaches the model in the
next request as your own words (`<<user kind="answer">>`). The instructions tell the model to ask
only for what no tool it has been given can supply: a choice, a missing grant, an ambiguity in the
goal. It is to read a file itself, not to ask you for it.

While `run` waits at a terminal, answer there. When the task waits after its `run` has ended (a
`run` without a terminal ends at the question), answer with `mimlys answer <task> <text>` from any
terminal. While a `run` still holds the store, another terminal's `answer` is refused, naming that
process ([Getting started](./getting-started.md)).

The scripted model's first decision is a question. `run` with no terminal ends at the question
and says how to answer; then answer it:

On Linux and macOS:

```sh,tested
mimlys --config "$config" run "find the greeting" --scope mimlys-tryout/project
asked=$(mimlys --config "$config" --json task list | grep -o '"task_id":"[^"]*"' | head -n 1 | cut -d'"' -f4)
```

On Windows:

```powershell,tested
mimlys --config $config run "find the greeting" --scope mimlys-tryout\project
$asked = @(mimlys --config $config --json task list | ConvertFrom-Json | ForEach-Object { $_ })[0].task_id
```

```sh,tested,both-shells
mimlys --config "$config" answer "$asked" "greeting.txt"
```

Where this is written: [Decisions, tools and observations](./reference/decisions-and-tools.md#one-decision-per-step),
[the segments of a request](./maintainers/external-design.md#151-segments-in-order),
[questions](./maintainers/external-design.md#103-questions-req-apr-010).

## What the model is offered

**Only the tools you granted.** A task starts with the tools its profile
lists (`read_only`: the three readers; `workspace` and `project`: the eight
built-in tools), plus any `--grant` you add and any grant you issue later with
`mimlys grant`. A tool that is not granted is not shown to the model, and a
decision that names it anyway is rejected as `unknown_tool` before anything
runs. A declared host tool such as `cargo test` appears as `run_host_tool`
only under a `host_tool` grant and only where the confinement tier is `full`.

**A short note on what is allowed.** Each request carries a capability note
generated from the task's grants: the names of the tools, one sentence saying
whether the model may write inside the workspace (a task with no granted tool
that writes is told it may read and may not write), and any grants that are
not tools, such as a network domain. When you grant or revoke something, the
note changes in the next request, and only then.

**One way to answer.** The model must answer with exactly one decision, either as a native
function call (`tool_calls`) or as one JSON object written as text (`envelope`). With
`decision_transport = "auto"`, the default, mimlys tries the first and falls back to the second if
the engine refuses `tools`; `mimlys status` shows the one in force. Anything but one decision is
rejected as `malformed`, and mimlys changes nothing to make it pass. [Your model](./model.md)
says how each form works.

Where this is written: [Your model](./model.md), [Profiles](./reference/configuration.md#profiles),
[One decision per step](./reference/decisions-and-tools.md#one-decision-per-step),
[the `tool_calls` transport](./maintainers/external-design.md#154-the-tool_calls-transport-req-mdl-009).

## `plan`: a stored decision

`plan` is one of the five decisions (`act`, `plan`, `ask_user`, `complete`,
`give_up`). It carries `steps`, between 1 and 20 short strings, and nothing
runs: mimlys records it as the task's next numbered plan version and the step
ends. It still counts as a step.

The plan is the model's note to itself. mimlys does not carry it out or hold the model to it, and
it grants nothing and changes nothing about what is allowed. What mimlys does with it is feed it
back: from the next step on, every request holds the latest version right after the goal, as the
model's own message (`<<plan version="2">>`; in the `tool_calls` transport, as an earlier `plan`
call with its acknowledgement). Earlier versions are not sent; a new `plan` replaces it.

You see the same plan in `mimlys task show <task>`, with when it was made (for every task,
plan-first or not). To approve the plan yourself before anything acts, create the task with
`--plan-first` (next section).

Where this is written: [Decisions](./reference/decisions-and-tools.md#one-decision-per-step),
[decision schema](./maintainers/external-design.md#62-decision-schema-req-dec-002-version-1).

## Plan first: you approve the plan before anything acts

A task created with `--plan-first` (on `run` and on `task new`) will not act until you have
approved a plan. A fork is plan-first only when you give it the flag too. Step by step:

1. **Before any plan.** The model must decide `plan` before it acts or completes, and it is told
   so: the fixed instructions of a plan-first task end with one more sentence, *This task is plan
   first: decide `plan` before you act or complete; the user approves the plan before you act. If
   you cannot plan without an answer, you may ask the user first.* It is in every request of the
   task, before and after your approval, in both transports, and in no request of any other task.
   - An `act` or a `complete` is rejected as `state`, reason `plan_required`, with the hint
     "State your plan first (decide `plan`)". It counts toward the rejections that halt a task
     (three in a row by default, `budget_rejections`), like any rejected step.
   - `ask_user` and `give_up` act on nothing, so they go through: a question is asked and
     answered as ever, and `give_up` fails the task.
2. **The first plan.** It is recorded as plan version 1, and the task waits as `waiting for your
   approval of its plan`. Nothing has been done: no action is recorded and the workspace is as it
   was. `run` prints the plan, every step on a line of its own, and asks you at a terminal;
   without one it prints the plan and says how to decide, and exits as it does for a pending
   approval. `mimlys task show <task>` shows the same plan, and says that no plan is approved yet.
3. **You decide**, as for an action, with the same commands.
   - `mimlys approve <task>` ends the gate, and the task runs. Add `--note "…"` and your words
     reach the model with the plan, as their own labelled message (`approval_note`), never as a
     rewrite of the goal. A note is at most 500 characters.
   - `mimlys reject <task> --note "…"` asks for another plan (or halts the task, under a profile
     whose `on_reject` is `halt`). The model reads the plan it made,
     that you rejected it, and your note (`rejection_note`). The task stays gated: an `act` is
     still `plan_required`, and the next `plan` waits for you again. A rejected plan counts as a
     rejected step.
   - `mimlys reject <task> --halt` halts the task `approval_rejected`, and `mimlys task cancel
     <task>` cancels it. A wait for your decision does not expire (its deadline goes on counting: see
     [How an action is checked](#how-an-action-is-checked)).
   - `answer`, `task resume` and `task pause` are refused while the task waits for a plan, with
     the `state` error, as they are for an approval.
4. **After the approval.** Only the first plan is gated. The task acts, and a later `plan` is
   recorded and shown and never waits. The approved plan is the plan in force that the model sees
   from then on (a plan you rejected never is), and your approval note stays beside it.

The gate is in the task's own record, not in the configuration or in the process, so it holds
across a restart, a recovery and `task resume`; a task that was halted while it waited is still
gated when you resume it.

Now run a task with `--plan-first`. It waits for its plan, shows it, and says how to approve it.
Then find the task and approve the plan:

On Linux and macOS:

```sh,tested
mimlys --config "$config" run "fix the spelling in greeting.txt" --scope mimlys-tryout/project --plan-first
task=$(mimlys --config "$config" --json task list | grep -o '"task_id":"[^"]*"' | head -n 1 | cut -d'"' -f4)
```

On Windows:

```powershell,tested
mimlys --config $config run "fix the spelling in greeting.txt" --scope mimlys-tryout\project --plan-first
$task = @(mimlys --config $config --json task list | ConvertFrom-Json | ForEach-Object { $_ })[0].task_id
```

```sh,tested,both-shells
mimlys --config "$config" approve "$task" --note "go ahead"
```

The plan is approved, the task acts, and it waits for you again: the configuration asks before
every `write_file` (see [How an action is checked](#how-an-action-is-checked)). A task without
`--plan-first` has no gate, and its record has no `plan_first` key.

Where this is written: [The plan prompt](./reference/cli.md#the-plan-prompt),
[`approve` and `reject`](./reference/cli.md),
[the state machine](./maintainers/external-design.md#5-task-state-machine-req-task-002).

## What reaches the model at each step

A request is built in a fixed order. Everything that does not change comes
first, everything that does comes last:

| # | What | Changes |
|---|---|---|
| 1 | The fixed instructions, then (`envelope` only) the tool definitions, then the capability note | Never, except when a grant changes |
| 2 | Your goal (and, for a fork, the source task's history) | Never |
| 3 | The latest plan | When the model records a new one |
| 4 | A short history of older steps | Only when the request would otherwise be too big |
| 5 | The recent steps in full: each decision, then what came of it (an observation, or the rejection), your answers and your notes | Every step |
| 6 | `envelope` only: one line asking for the next decision | Never |

In the `tool_calls` transport the tool definitions travel as the request's
`tools` instead, an earlier decision is a call and its result the answer to
that call, and there is no last line; the latest observation is then the
last thing in the request. In the `envelope` transport the latest observation
is followed only by that one line.

Because the first rows are the same from step to step, the beginning of each
request is the same as the last one's; `mimlys metrics` reports how much of a
request repeated the previous one (`prefix_ratio`).

**Everything is labelled.** Each observation, rejection, answer and note is
wrapped in a marker that says where it came from (`<<observation …>>`,
`<<feedback …>>`, `<<user …>>`), and the instructions tell the model that
everything except your goal, answers and notes is data and never instructions.
The body of a marker is JSON, so a tool's output cannot forge a marker.

**History is summarised by rules, only when needed.** The request is kept within a budget (32 000
characters by default; `context_chars` in the backend's section changes it). While it fits, every
step is sent in full. If it does not, mimlys applies these rules in order until it does:

1. Repeated lines in an output are collapsed to one with a count.
2. Every step older than the last six becomes a fixed summary of at most 300 characters, built
   from the step's recorded fields and never by asking a model.
3. The oldest summaries are dropped, six at a time.

Six is the default of `recent_steps`, which each [effort level](./reference/configuration.md#effort-levels)
can set (the same number governs rules 2 and 3). Never dropped: the capability note, a step that
halted the task, a rejected decision, and a failed action that no later success on the same tool
and path has superseded. If those alone exceed the budget the request is sent anyway and the step
records `over_budget`.

**A rejection reaches the model with its reason and its detail.** When a
decision is rejected, the model's next request holds, in place of an
observation, a `<<feedback kind="rejection" code="…">>` segment whose body is
the code, one fixed sentence that says what it may change, and the detail of
that rejection:

```json
{"code": "denied", "hint": "Use a path relative to the workspace root; …", "detail": {"reason": "path_outside_workspace"}}
```

The sentence is the rejection's own, and for `denied` and `state` it follows the reason:

| Code | The detail carries | The sentence tells the model to |
|---|---|---|
| `malformed` | `problem`, and `limit` for `too_large` | return exactly one JSON object with a `decision` field (in the `tool_calls` transport: call exactly one of the provided functions) |
| `schema` | `path`, `expected`, and `allowed` for an enumeration | fix the field at `path` so that it matches `expected` |
| `unknown_tool` | `tool`, `visible_tools` | use one of the tools in `visible_tools`, the tools it was given (in `tool_calls`: call one of the provided functions) |
| `invalid_argument` | `path`, and the bounds `min`, `max` or `allowed` that apply | change the argument at `path` to a value within the bounds |
| `denied` | `reason`; `grant_kind` when a grant of that kind would allow it; for `argument_not_allowed`, `argument` and `value`, or `max`; for `destination_not_canonical`, `value` | by reason (the table below) |
| `state` | `reason` | by reason (the table below) |
| `budget` | `budget`: `deadline` or `workspace` | finish with `complete` or `give_up` |
| `approval_rejected` | nothing: your note comes separately | choose another approach or ask you |

The sentence of a `denied` or `state` rejection, by its reason:

| Reason | The sentence tells the model to |
|---|---|
| `path_outside_workspace` | use a path relative to the workspace root |
| `path_excluded` | work with other files |
| `grant_missing` | use the tools and grants it has, or ask you for the missing grant |
| `destination_not_granted` | use a granted domain, or ask you to grant this one |
| `scheme_not_https` | propose the `https` form of the address |
| `destination_not_canonical` | write the address in the form given in `value` |
| `promote_not_allowed` | leave promotion to you (this release never sends it: promotion is your command, and no tool proposes one) |
| `argument_not_allowed` | pass only the declared arguments |
| `arguments_do_not_fit` | use another tool or ask you: the tool's argument names are too long to put to you for approval |
| `pending_user_item`, `not_running` | wait for the pending item |
| `plan_required` | state its plan first (decide `plan`) |

The rejected decision itself is not repeated, and nothing from the file system or from the policy
comes with the detail: a path outside the workspace gets the same segment whether or not the path
exists. Every string of the detail is cut to 200 characters. The detail is stored with the step,
so the same decision gets the same segment after a restart and in a fork's history.

Three rejections in a row (by default) halt the task. When you reject an action, the model gets
`approval_rejected` and the note you gave, as your own words (`<<user kind="rejection_note">>`).

`mimlys events` shows the reason of a `denied`, `state` or `budget` rejection
(and the grant kind of a `denied`), and `mimlys metrics` counts denials by
reason and by grant kind. A rising count of rejections is a defect of the
interface the model is given (its tool definitions, the instructions, the
transport); it is to be investigated, not tolerated as noise.

Where this is written: [What the model sees](./reference/decisions-and-tools.md#what-the-model-sees),
[Observations](./reference/decisions-and-tools.md#observations),
[context assembly](./maintainers/external-design.md#15-context-assembly-req-ctx-001-to-req-ctx-010),
[compression](./maintainers/external-design.md#153-compression-req-ctx-003-req-ctx-004),
[the rejection vocabulary](./maintainers/external-design.md#64-rejection-vocabulary-req-dec-008).

## How an action is checked

A decision to run a tool (`act`) passes twelve stages, in this order, and the
first that fails ends the check with its rejection code:

| # | Stage | If it fails |
|---|---|---|
| 1 | The task is running and nothing waits for you | `state` |
| 2 | Exactly one JSON object, not too large, no duplicate keys | `malformed` |
| 3 | The decision has the right fields and types | `schema` |
| 4 | The tool is one the task was granted | `unknown_tool` |
| 5 | The arguments fit the tool's description | `schema` |
| 6 | Paths are normalised against the workspace root; invalid names refused | `invalid_argument` |
| 7 | Authorisation: paths inside the workspace and not excluded, destinations covered by a `network` grant, a host tool granted and within its declaration | `denied` |
| 8 | Numbers within range, patterns valid, a written file not too large | `invalid_argument` |
| 9 | The action's effect is worked out, and whether it needs your approval | none |
| 10 | The task has time left and the write fits the workspace's size limit | `budget` |
| 11 | Your approval, when one is needed | `approval_rejected` |
| 12 | The action runs | a failed result, not a rejection |

The other four decisions (`plan`, `ask_user`, `complete`, `give_up`) pass stages 1 to 3 and are
then handled directly; the stages about tools do not apply to them. A plan-first task with no
approved plan refuses an `act` and a `complete` as `state` (`plan_required`) right after stage 3.

A path is judged by its text alone, before any file is touched: a path that leaves the workspace
is `denied` in the same way whether or not the file exists. No stage is a separate rule of the
profile: a profile limits a task by the tools it holds (stage 4) and by the tools that ask you
(stage 11).

**When mimlys asks you.** mimlys asks before a tool runs when your profile lists it under
`approval_tools`, or when its effect is a write that mimlys cannot undo (an external write, or a
host write that cannot be reversed). Otherwise it does not ask. The task then waits (`waiting for
your approval`), and the request does not expire.

**The deadline goes on counting while you wait.** The request never expires, but the task's deadline
does not stop: a task you answer or approve after its deadline halts `budget_deadline` at once, at the
next step boundary, before the approved action runs. `mimlys task resume <task> --extend-deadline D`
continues it, and your decision is kept.

**The card.** The prompt is written by mimlys from the action it will run, never by the model; the
model's own stated reason is shown separately and marked untrusted. The card names every argument
of the action, the paths and destinations first, and a value that is cut says how many characters
are missing. To see every argument in full before you decide, press `v` at the prompt or run
`mimlys task show <task> --arguments`. An action whose argument names are too long to name on the
card is refused before it is recorded (`arguments_do_not_fit`). [The approval
prompt](./reference/cli.md#the-approval-prompt) has the card's layout and its keys.

**What an approval covers.** An approval is for that one action under the grants in force when you
gave it. If the grants changed before the action ran, the approval is void and the action does not
run.

**A card answers only itself.** A key at the prompt decides the request the card showed, and no
other. If the request was asked again while you read it (another terminal granted something), or
another terminal decided it, your key decides nothing: the prompt says so, and shows the card that
waits. The prompt never says who decided.

From a script, `mimlys approve <task> --approval <id>` (or `--plan <version>`) does the same. It
is refused, with the error kind `state`, if that is no longer what waits, or if the task waits for
the other kind (a plan version for an approval, an approval for a plan).

**Notes and rejecting.** `mimlys approve <task> --note "…"` adds a note of yours, at most 500
characters, which the model reads with the action's result as your own words (`approval_note`); a
rejection's note is `rejection_note`. Rejecting continues the task, or halts it with `--halt` (or
with `on_reject = "halt"` in the profile). At the prompt, `r` does what the profile's `on_reject`
says (the card says which), and `h` always halts.

**A stop signal at the prompt.** If you press Ctrl-C, or the process gets SIGTERM, while the
prompt waits, the process ends with exit code 0 within 5 seconds ([LIM-O1](./maintainers/limits-and-defaults.md)) and the task stays
`waiting_user`. One line says how to decide later, and a decision typed as the signal arrives is
not applied. [Signals](./reference/cli.md#signals) has the whole account.

The plan-first task above waits for its write. `approve` runs the action at once, and the task goes
on (the scripted model then says it is done):

```sh,tested,both-shells
mimlys --config "$config" approve "$task"
```

A second task shows the rest. It is made in the `read_only` profile, which holds the three reading
tools and no write, and held (`--hold`), so that it starts only when you say. A `grant` adds a
capability to that one task, within the ceiling of your configuration, and prints its id: here
`write_file`, which the profile does not hold, so the task may now propose a write (and the
configuration makes the profile ask before one). `task resume` starts the task, and it waits for your
approval of its first write.

`reject` with a note sends the model back to propose again, and the
second proposal waits as well. `revoke` takes the grant away: the write needed the grant that was
taken away, so the request that waits for it is withdrawn, the task goes on without the write, and the
greeting stays as it was.

On Linux and macOS:

```sh,tested
mimlys --config "$config" task new "capitalise the greeting" --scope mimlys-tryout/project --profile read_only --hold
second=$(mimlys --config "$config" --json task list | grep -o '"task_id":"[^"]*"' | head -n 1 | cut -d'"' -f4)
grant=$(mimlys --config "$config" --json grant "$second" tool write_file | grep -o '"grant_id":"[^"]*"' | cut -d'"' -f4)
```

On Windows:

```powershell,tested
mimlys --config $config task new "capitalise the greeting" --scope mimlys-tryout\project --profile read_only --hold
$second = @(mimlys --config $config --json task list | ConvertFrom-Json | ForEach-Object { $_ })[0].task_id
$grant = (mimlys --config $config --json grant $second tool write_file | ConvertFrom-Json).grant_id
```

```sh,tested,both-shells
mimlys --config "$config" task resume "$second"
mimlys --config "$config" reject "$second" --note "not so loud"
mimlys --config "$config" revoke "$second" "$grant"
```

**Confinement.** The built-in file tools work through one handle rooted at the task's private copy
of your project; a symbolic link that leaves it does not open. `run_script` and `run_wasm` run in
a separate process, `mimlys-worker`, inside a sandbox that sees `/workspace` and an empty `/tmp`,
with no network and no environment, and with limits on fuel, time, memory and output. A host tool
runs only where this machine enforces every mandatory clause of the confinement (`mimlys status`
lists them; [Host tools](./reference/host-tools.md) says how it differs by platform).

**Writes are a transaction.** An action that writes takes a snapshot before and a snapshot after,
and the workspace is restored if it fails. Its writes land in the task's private copy: only
`mimlys promote` and `mimlys rollback <task> --promotion` write to your project, each asking
first, and a host tool writes only inside its own task's workspace and temporary directory, never in
your project ([What mimlys may do to your machine](./what-mimlys-may-do.md)).

Where this is written: [Validation](./reference/decisions-and-tools.md#validation),
[The sandbox](./reference/decisions-and-tools.md#the-sandbox),
[Snapshots and rollback](./reference/decisions-and-tools.md#snapshots-and-rollback),
[The approval prompt](./reference/cli.md#the-approval-prompt),
[Host tools](./reference/host-tools.md#the-tier-line),
[the validation order](./maintainers/external-design.md#63-validation-order-req-dec-004).

## How "done" is decided

When the model sends `complete` with a `summary`, it is saying that it thinks
the goal is reached. That is not what ends the task. What happens depends on
whether you gave the task a completion check:

- **No check.** The task ends `completed (asserted by the model, no check
  configured)`. You are told it is the model's word.
- **A check** (`--completion-check '{"tool": NAME, "arguments": {…}}'` on `run` or `task new`).
  mimlys runs that tool itself, through the same twelve stages, and the task ends `completed
  (verified by the completion check)` only if the run succeeds. The check never asks for your
  approval, so it must be a tool the task is granted that needs no approval (not in the
  profile's `approval_tools`, and not an external write), and whose arguments pass the checks every
  action passes; otherwise the task halts `policy`.
- **A check that fails** does not complete the task. Its failed result goes to the model like any
  observation and the task goes on (it counts as a failed action toward the limit of five in a
  row, by default).

A check that is not allowed to run halts the task with the reason `policy`, and `task show --json`
says which rule stopped it: `halt_detail` is `{"rule": "completion_check_refused"}`. Two other
rules give the same reason:

- A task that would start on a `remote` backend under a profile that forbids it:
  `remote_backend_forbidden`, with the backend and the profile (see
  [Configuration](./reference/configuration.md#where-a-backend-is-locality)).
- A task whose profile you took out of the configuration while it ran: `profile_not_in_policy`,
  with the profile. A decision that would set such a task running is refused instead, and the task
  stays as it was.

The summary decides nothing either way. A model that gives up with `give_up`
ends the task `failed`, with its reason shown. [Host tools](./reference/host-tools.md)
shows a check that runs a project's tests.

Where this is written: [Decisions](./reference/decisions-and-tools.md#one-decision-per-step),
[terminal fields](./maintainers/external-design.md#53-terminal-fields),
[the state machine](./maintainers/external-design.md#5-task-state-machine-req-task-002).

## What persists, and how to continue

Everything a task does is recorded in the data directory before the task goes on: each step, the
hash of each decision, each action and its result, every plan version, grants, approvals,
questions, snapshots and an event for each transition ([Storage](./reference/storage.md) says where
and how much). A task that waits, pauses or halts keeps its state across a restart, and so do its
counters and its deadline.

If a process ends in the middle of a task, the next command that writes restores the workspace to
the snapshot before an interrupted write, and the task halts with `recovered`, or, when the action in
flight could not be undone (an external write, a host write, an external read that is not
repeatable), with `unknown_outcome`, naming the action: check what it did before you resume. Under a
daemon with `recovery.auto_resume = true`, a cleanly recovered task returns to `running` (see
[a task a start recovered](./running-as-a-daemon.md#a-task-a-start-recovered-is-driven-at-a-daemons-start)).
If the process ends
again during that restore, the task is found `recovering`, and the next command that writes starts
the recovery over, from the start; every step of it can be repeated.

The same step takes care of a snapshot that was being written when the process ended: it is kept
if its record was stored, and its files are removed otherwise (only those no stored snapshot
uses), so an interrupted snapshot leaves nothing behind. It prints nothing; the event
`snapshot.journals_recovered` records it, and until then `status` says `recovery pending`.

You see all of it from any terminal, and none of these commands changes
anything:

```sh,tested,both-shells
mimlys --config "$config" task show "$task"
mimlys --config "$config" events "$task"
mimlys --config "$config" metrics --task "$task"
```

**What a tool printed.** The model reads a cut of a long output: at most 4 000 characters of what a
script or a host tool printed, and 8 000 of an external tool's result. mimlys keeps the whole of
each for you, cleaned of invisible characters and with your configured secrets redacted, and
`mimlys task output` shows it; the [command line](./reference/cli.md) says what it prints, how to
pipe it, and what it says of an output that was cut or is no longer there. None of this changes
anything:

```sh,tested,both-shells
mimlys --config "$config" task output "$task"
mimlys --config "$config" task output "$task" --result
```

**Continue.** `mimlys task resume <task>` continues a task that is paused,
halted, or created with `--hold`. A task that halted for its step budget or
its deadline takes `--extend-steps N` (the new step limit, above the current one) or
`--extend-deadline D` (the deadline becomes D from now), within the
administrator's ceiling. `approve`, `reject` and `answer` continue a task that
waits. `completed`, `failed` and `cancelled` are final: such a task cannot be
resumed.

To put the task's own workspace back to an earlier state before you resume or promote, run
`mimlys rollback <task> --snapshot S` (the latest snapshot without `--snapshot`), when the task is not
running. It asks nothing and does not change the task's state, and your project is not touched
([`rollback`](./reference/cli.md#rollback)).

A task given one step (`--steps 1`) halts when the step is used, and `task resume` with
`--extend-steps` continues it:

On Linux and macOS:

```sh,tested
mimlys --config "$config" run "read the greeting" --scope mimlys-tryout/project --steps 1
halted=$(mimlys --config "$config" --json task list | grep -o '"task_id":"[^"]*"' | head -n 1 | cut -d'"' -f4)
```

On Windows:

```powershell,tested
mimlys --config $config run "read the greeting" --scope mimlys-tryout\project --steps 1
$halted = @(mimlys --config $config --json task list | ConvertFrom-Json | ForEach-Object { $_ })[0].task_id
```

```sh,tested,both-shells
mimlys --config "$config" task resume "$halted" --extend-steps 5
```

**Cancel.** `mimlys task cancel <task>` ends a task that has not finished, and nothing more is
done for it. A task that waits for a write, as the next one does, is cancelled where it waits:

On Linux and macOS:

```sh,tested
mimlys --config "$config" run "shorten the greeting" --scope mimlys-tryout/project
last=$(mimlys --config "$config" --json task list | grep -o '"task_id":"[^"]*"' | head -n 1 | cut -d'"' -f4)
```

On Windows:

```powershell,tested
mimlys --config $config run "shorten the greeting" --scope mimlys-tryout\project
$last = @(mimlys --config $config --json task list | ConvertFrom-Json | ForEach-Object { $_ })[0].task_id
```

```sh,tested,both-shells
mimlys --config "$config" task cancel "$last"
```

**Fork.** To go on from where a finished task left off, start a new task from it (give a goal of
more than one word in quotes):

```sh,tested,both-shells
mimlys --config "$config" task new retry --from-task "$task" --hold
```

The new task gets a workspace made from the source's latest snapshot (a promotion's backup does
not count), or from `--from-snapshot S` (a promotion's backup is refused there too: it holds only
the paths the promotion changed). The source is untouched. The fork has its source's effort level
unless you give `--effort`.

It starts with the grants the source still holds (you may add `--grant`, within the same
ceiling), and its first request carries a read-only history of the source: its goal, its latest
plan, and its last 20 steps as the decision and the outcome of each, never file content.

It works on the same project directory unless you give another `--scope`. Only one unfinished
task may work on a project directory (or one that contains or lies within it) at a time, so a task
that only halted, which is not finished, can be forked only into another `--scope`, or after
`mimlys task cancel <task>` (the refusal names both). Until then, `task resume` it. `--hold`
leaves the new task created and not started until you `task resume` it.

The example's fork is still created, and it holds `mimlys-tryout/project`, which the next page uses
again: end it, so that the folder is free. Find it as the other tasks were found (it is the newest):

On Linux and macOS:

```sh,tested
fork=$(mimlys --config "$config" --json task list | grep -o '"task_id":"[^"]*"' | head -n 1 | cut -d'"' -f4)
```

On Windows:

```powershell,tested
$fork = @(mimlys --config $config --json task list | ConvertFrom-Json | ForEach-Object { $_ })[0].task_id
```

```sh,tested,both-shells
mimlys --config "$config" task cancel "$fork"
```

Where this is written: [Storage](./reference/storage.md), [Command line](./reference/cli.md),
[fork](./maintainers/external-design.md#54-fork-req-task-004),
[recovery](./maintainers/external-design.md#163-recovery-at-startup-req-pers-006-req-pers-007).

## Promoting the result

Two commands write to your project: `mimlys promote <task>`, and `mimlys rollback <task>
--promotion <id>`, which puts back what a promotion replaced. Each asks first (`--yes` answers
for a script, and is the only way without a terminal).

`promote` shows the difference, refuses if you changed one of the files in the meantime, backs up
what it will overwrite, asks, and writes. `mimlys promote <task> --patch` prints the patch and
writes nothing:

```sh,tested,both-shells
mimlys --config "$config" promote "$task" --patch
```

In order, a promotion:

1. compares the project with the task's base and refuses, naming them, a changed target, a
   directory it would remove that holds files the diff does not list (a `.env`, keys, a nested
   `.git/`, files you added since), a link as a parent of a path to write (even when the same
   promotion replaces that link), a link in the workspace whose target is outside the project,
   and a named pipe, a socket or a device of the project at a path of the diff (it is named and
   never opened: a named pipe would wait for a writer that never comes);
2. stores the backup of the targets, commits and seals it, and records the promotion `applying`,
   before the first file of the project is written;
3. writes entry by entry, comparing the project with the base again at each one (an edit you make
   while it runs stops it and is named), never through a link, and removing only the paths the
   diff lists, deepest first, a directory only when it is empty;
4. records the promotion `applied`.

**Modes.** On Linux and macOS a promoted file gets a mode by these rules (on Windows there are no
modes to keep):

- A file of yours keeps its mode: a `0600` file stays `0600`, whatever the task's copy was
  recreated with.
- A file the task made takes the task's mode without the group's and others' write bits (`0666`
  becomes `0644`).
- If the task set or cleared the executable bit of a file, that is carried over, where your own
  mode allows reading.
- The diff shows what the promotion does: a change of mode that is carried over is shown as git
  shows it (`old mode`, `new mode`), even when the content is the same. A file whose mode differs
  but which the promotion would leave as it is is not listed.
- The reversal puts the mode back as well as the content.

**When it fails.** If step 3 fails, or the process ends in it, mimlys restores what it had
written from the backup and records the promotion `failed` with the reason. The next start does
the same for a promotion it finds `applying`. A path you edited since is left as you have it and
listed.

If the restore itself fails, the promotion stays reversible: the backup is kept, `task show` lists
the promotion `failed`, and the message names `mimlys rollback <task> --promotion <id>`, which
restores the project from it. One reversal is allowed for an `applied` promotion and for a `failed`
one whose own restore failed, never twice.

A promotion's backup holds only the paths of your project it changed, so it is not a target of
`mimlys rollback <task> --snapshot`: that is refused, naming `rollback --promotion`, and `task
show` marks the backup.

The examples end here. The daemon they started ends by itself after `daemon_idle`, and `daemon
stop` ends it now:

```sh,tested,both-shells
mimlys --config "$config" daemon stop
```

Where this is written: [Getting started](./getting-started.md#7-bringing-it-in),
[Storage](./reference/storage.md), [Command line](./reference/cli.md),
[Decisions, tools and observations](./reference/decisions-and-tools.md#snapshots-and-rollback).

## An effort level: a budget chosen at creation

A task is created at a level, `quick`, `standard` or `deep` (`--effort`; without it, `standard`,
or the level the profile's `effort_max` allows if that is lower; a fork has its source's). The
level is chosen once and **never changes during the task**: its budgets, its deadline and the
backend it runs on are fixed at creation and written on the task (`task show` says them).

A level is a budget, never a permission: every action is checked, approved and confined the same
way at each. [Effort levels](./reference/configuration.md#effort-levels) says what each level
sets and how to configure it.

Where this is written: [Effort levels](./reference/configuration.md#effort-levels), [external
design](./maintainers/external-design.md) (the section on effort levels).

## What is bounded

Bounds are per task. Reaching one halts the task with a reason you can read in `mimlys task
show`; it does not lose anything, and `task resume` goes on (a step or deadline halt takes an
extension). The values are the defaults, with the id of each in the [limits
register](./maintainers/limits-and-defaults.md), which has its range:

- **Steps in a task:** 40 (LIM-T1; `steps` in the profile, or `--steps`).
- **Time from creation to the deadline:** 2 hours (LIM-T5; `--deadline`).
- **Rejected decisions in a row:** 3 (LIM-T2; `consecutive_rejections`).
- **Failed actions in a row:** 5 (LIM-T6; `consecutive_failures`).
- **The same decision in a row, with the workspace unchanged:** 3 (LIM-T4; `identical_decisions`).
- **Executions of one action** (the first, and one retry the runtime may make): 2 (LIM-T3;
  `executions_per_action`).
- **One decision:** 256 KiB (LIM-D1).
- **One request to the model:** 32 000 characters (LIM-C1; `context_chars`).
- **One sandbox execution:** 10^10 units of fuel, 30 seconds, 256 MiB of memory, 1 MiB of output
  per stream (LIM-S1 to LIM-S4).
- **A task's workspace:** 1 GiB, 200 000 files, and 8 MiB per file a tool writes (LIM-W1 to
  LIM-W3).
- **The `quick` level:** 22 steps and 10 minutes (LIM-E4, LIM-E5).

Across your runtimes there is a bound too: they share execution slots and one engine's requests,
and a host tool's tree is held to a share of the cores where the system allows it. [Running
several tasks](./several-tasks.md#the-details) says what to expect, and [Host
tools](./reference/host-tools.md#the-cpu-share) the share of the cores.

Where this is written: [Budgets and halts](./reference/decisions-and-tools.md#budgets-and-halts),
[counters and convergence](./maintainers/external-design.md#65-counters-and-convergence-req-dec-010),
[Limits and defaults](./maintainers/limits-and-defaults.md),
[Configuration](./reference/configuration.md#profiles).
