# External tools: rypsok

The built-in tools of mimlys have no network access. Searching and reading the
web go through an external tool server over the Model Context Protocol, and the
first one is [rypsok](https://github.com/nabbisen/rypsok): one tool call,
several engines, one clean answer. This chapter sets it up.

## Install and declare

```sh,untested=install,both-shells
cargo install rypsok --locked --version 0.10.0   # the version mimlys is tested with
rypsok serve --help                              # serve answers on stdin and stdout
```

Start rypsok with a configuration file that you own, and keep it next to
mimlys's own (the place is in [Configuration](./configuration.md)). Without
one, rypsok runs on its defaults, which are fine to try but are not yours to
rely on. The examples use the Linux place, `~/.config/mimlys/rypsok.toml`;
on macOS and Windows write the path of your own file. The file:

```toml,other
config_version = 1

[fetch]
# Keep this false (rypsok's default, written down so that it is yours). When it
# is true, rypsok follows a redirect to another host by itself, past mimlys's
# check of the destination against the task's network grants.
follow_cross_host_redirects = false
```

Check it. The path is the one of your file:

```sh,untested=install,both-shells
rypsok check --config /home/you/.config/mimlys/rypsok.toml
```

`rypsok check` prints the limits the file gives. Two lines matter to mimlys:
`search: ... deadline_ms=2500` and `fetch: ... deadline_ms=10000`. rypsok ends a
search call within its deadline plus 0.3 s, and a fetch call within its
deadline plus one second (11 s with these values). It enforces both over the
whole call and prints them as `tool call maxima in ms: web_search=2800
web_fetch=11000`; mimlys does not read that text, it is for people. If you
raise `fetch.deadline_ms`, raise `max_call_ms` below by the same amount.

Then declare the server and its two tools to mimlys. `args` takes the
absolute path of the file: mimlys does not expand `~` there.

```toml,fragment
[servers.rypsok]
command = "rypsok"
args = ["serve", "--config", "/home/you/.config/mimlys/rypsok.toml"]
env_allow = ["PATH"]
max_call_ms = 11000        # the fetch deadline (10 s) plus one second
shutdown_ms = 5000         # rypsok ends within 3 s of its input closing; mimlys waits longer

[servers.rypsok.tools.web_search]
effect = "external_read"
idempotent = true

[servers.rypsok.tools.web_fetch]
effect = "external_read"
idempotent = true
destination_arguments = ["url"]

[policy.ceiling]
network_domains = ["doc.rust-lang.org", "blog.rust-lang.org"]   # a `network` grant may name only these

[policy.profiles.research]
tools = ["read_file", "list_dir", "search_files", "rypsok.web_search", "rypsok.web_fetch"]
```

### The deadline of a call

mimlys ends every call at the tool's deadline: its `timeout_ms`, which is 60 s
([LIM-O5](../maintainers/limits-and-defaults.md)) when you declare none, and
never less than the server's `max_call_ms`. `max_call_ms` only raises a
deadline. With the declarations above every call may last up to 60 s, and
rypsok ends its own calls long before (2.8 s and 11 s); `max_call_ms = 11000`
states rypsok's longest call, so that no `timeout_ms` you write later can cut a
call short of it. To end a call sooner than 60 s, declare `timeout_ms` on the
tool (1 000 to 600 000 ms); it never takes effect below `max_call_ms`.

### How mimlys runs the server

mimlys starts `rypsok serve` as a child process the first time a task needs
it, with only the environment you listed, and ends it when the runtime exits:
its input is closed, it is given `shutdown_ms` to finish by itself
(rypsok's own graceful shutdown takes up to 3 s, `service.shutdown_ms`), and
what is still running after that is killed with everything it started.
Keep `shutdown_ms` longer than rypsok's.

**The server is not confined.** mimlys controls what it shows the model, the
effect each tool declares, the approval of every `external_write` and the
destinations it passes on (below). It does not limit what the server process
itself reads, writes or sends: rypsok runs with your rights, as any program you
start does, and its working directory is mimlys's data directory. [What mimlys
may do to your machine](../what-mimlys-may-do.md#tool-servers-run-with-your-rights)
says what that means and where to narrow a server's rights.

rypsok checks pages over TLS with the operating system's certificate store
when its environment is only `PATH`. On Linux, `SSL_CERT_FILE` and
`SSL_CERT_DIR`, if you list them in `env_allow`, replace that store; if no
root certificate can be loaded, rypsok does not start and says why (see
"Which certificates the fetches trust" on rypsok's deployment page). A keyed
engine takes its key by reference:
`env_secrets = { BRAVE_API_KEY = "env:BRAVE_API_KEY" }` puts the variable in
the child's environment and redacts its value from every observation and log
line.

The two declarations are what admit the tools; without them a tool the
server lists is imported but is outside the ceiling: no grant can name it
unless `policy.ceiling.tools` does, and then it runs as `external_write`, not
idempotent, with approval for every call (`check` warns). `engine_status` is listed by
rypsok and imported, but never shown to the model unless you grant it: it
is for operators.

## A first search

On Linux and macOS:

```sh,untested=model,unix-only
mimlys run "what does the Rust 2024 edition change about `impl Trait`? cite two pages" \
  --profile research --grant network:doc.rust-lang.org --grant network:blog.rust-lang.org
```

`web_search` needs no grant beyond the tool: the query, which is the model's
own text, leaves the host through the server to the engines rypsok configured.
`web_fetch` names a destination, and the runtime checks it against the task's
`network` grants before it sends the call to the server; what the server does
after that is the server's own. A `network` grant can only name a domain the
ceiling allows (`policy.ceiling.network_domains`, empty unless you write it,
as the block above does). A page on another host is refused
as `denied` without a call; the model is told so and may ask you for the grant.

### Only `https`

Only `https` addresses are admitted. rypsok reads an `http` address over
`https` on port 443 by default, so an `http` address would reach a connection
that your grant for port 80 never named. mimlys refuses it as `denied` with the
reason `scheme_not_https`, and the hint tells the model to propose the `https`
form of the page.

### A destination is checked as the server will read it

The grants judge the address after it is parsed, and the server receives the
text the model wrote, so the two must be one address. An address is admitted
only when it is written the way the parse writes it:

- a lower-case host;
- no user information (`user@host`);
- no default port written out (`:443`);
- no spaces, control characters or backslashes;
- no short forms of a number (`0x7f.1`, `127.1`, `2130706433`);
- no `.` or `..` in the path.

An empty path may be left out (`https://example.org` and
`https://example.org/` are one address). Any other spelling is refused as
`denied` with the reason `destination_not_canonical`, before the grants are
asked, and the rejection's `value` gives the form to write instead, which the
model may propose at once. mimlys never rewrites the text: the call, its hash
and your approval are of what the model wrote. The same check applies to the
address a server gives in a `redirected` result when the model proposes it.

### What the model receives

What the model receives is rypsok's response as data, bounded and cleaned
twice (once by rypsok, once by mimlys), labelled as an observation and never as
instructions. Its text is external.

| Tool | Fields of the response |
|---|---|
| `web_search` | `outcome` (`ok`, `partial`, `empty`), `notices`, `results` (each with a `title`, a `url` and a `snippet`) |
| `web_fetch` | `outcome`, `notices`, `title`, `url`, `content` (Markdown), `truncated`, and `next_start_char` when more follows: the model calls again with `start_char` set to it |

## Reading a response that failed

rypsok answers an error with one object, `{"error": {"kind", "message",
"detail"}}`. mimlys records it as a failed action with the cause `tool_error`
and the kind in the detail, and the model sees the whole object.

| Kind | What it means | What happens next |
|---|---|---|
| `denied` | the query carried a credential, or the fetch policy refused the URL | the model should not retry |
| `redirected` | the page moved to another host; `detail.location` says where | the model may propose that URL; the runtime checks it against the grants like any other |
| `unavailable` | engines down, rate limit, deadline; `detail.retry_after_ms` when known | a retry later is reasonable |
| `invalid_request` | a parameter was out of range; the message names it | the model corrects the call |
| `unsupported_content`, `too_large` | not a page it can read | choose another page |

## What `status` shows

`status` starts each configured server (within its startup deadline) and
lists its tools the way a task would import them:

```text
server          rypsok (running); rypsok 0.10.0; revision <negotiated>; tools: rypsok.web_search, rypsok.web_fetch, rypsok.engine_status
  unavailable   rypsok.odd: schema_unsupported:x:anyOf
```

`<negotiated>` stands for the protocol revision that mimlys and the server
agree on when they connect. The second line is an example of a tool a server
lists and mimlys refuses (`rypsok.odd` is invented), with the reason. The
example is an input schema: a parameter may not use `anyOf`, `oneOf`, `allOf`,
`$ref`, `not` or `patternProperties`. An output schema may use `anyOf`, `oneOf`
and a local `$ref`.

Every server appears with:

- its state, and what it reported about itself;
- the tools imported, in the order the server lists them;
- the tools refused, with the reason;
- the declared tools it does not list;
- whether its tool list changed since the last task: a new task pins the new
  definitions, running tasks keep the old ones and are told when a tool went
  away.

A server that could not be started shows `unavailable` with the reason.

## What is pinned, and why

At task creation mimlys lists the server's tools, cleans and bounds every
description, converts every input schema into its own flat parameter model,
keeps the output schema for checking results, and records a hash of each
definition on the task (`tool.pinned`). The server's annotations
(`readOnlyHint` and friends) are recorded and never trusted: the effect of a
tool is what you declared.

If the server changes a definition while a task runs, the tool is unpinned
once (`tool.unpinned`), hidden from the model, and named to it as unavailable;
nothing changes meaning silently. The hash is compared once more on the very
connection the call is sent on, so a server that was restarted between the
check and the call, and now lists the tool otherwise, is not called: the model
is told `definition_changed`. A change the server announces while it is being
listed is kept for the next check, not lost.

**The pins hold in every process the task runs in:** a task that you resume
later, in another process or after the daemon restarted, is shown only what it
pinned, and with the definition it pinned. If its server was upgraded
meanwhile, the tool is unpinned at the first step, once, named to the model and
hidden, and a call to it is not sent, whether or not the server is running at
that moment. A tool that the task did not pin is never shown to it.

## What mimlys bounds in a server's answers

A server is not trusted to be small, quick or well behaved. A tool that
exceeds a bound is unavailable, with the reason in `status`, rather than half
imported. Every bound is fixed except the start and listing deadline, which the
server's `startup_ms` sets. The ids are those of the
[register](../maintainers/limits-and-defaults.md).

| What is bounded | Bound | Past it | Id |
|---|---|---|---|
| Start and listing of a server | `startup_ms`: 15 000 ms unless you set it (1 000 to 120 000) | the server is `unavailable` (`list:timeout`) | LIM-O6 |
| Pages of one listing | 16 | `list:too_many_pages` | LIM-I11 |
| Tools of one listing | 256 | `list:too_many_tools` | LIM-I12 |
| A parameter's name, and a nested key | 64 characters | the tool is unavailable (`definition_invalid`) | LIM-I10 |
| One tool's definition, rendered | 2 000 characters | the tool is unavailable (`definition_too_large`) | LIM-I20 |
| Values of one enumeration | 128 | the tool is unavailable (`too_many_enum_values`) | LIM-I21 |
| All the definitions shown to the model | 8 000 characters | a grant that would pass it is refused | LIM-I1 |
| Nodes of an output schema | 1 024 | the tool is unavailable | LIM-I13 |
| Entries of one list of an output schema | 128 | the tool is unavailable | LIM-I14 |
| Cost of the alternatives that apply to one value | 64 visits | the tool is unavailable | LIM-I15 |
| Visits to validate one result | 100 000 | `output_invalid` | LIM-I16 |
| A line of standard error kept | 1 024 bytes | the rest is thrown away | LIM-I17 |
| Lines of standard error logged per second | 50 | the rest is counted | LIM-I18, LIM-O18 |
| One message from a server | 8 MiB | the connection ends | LIM-I22 |
| A tool's result as the model reads it | 8 000 characters | cut | LIM-I19 |
| The whole result kept for you | 1 MiB | cut | LIM-S4 |
| Restarts of a server for one task | 3 | the tools are `tool_unavailable` | LIM-X3 |

### Every request has a deadline and ends at the stop signal

The listing of a server's tools, each page of it, and the start of the server
are bounded by the server's `startup_ms`; a stop signal ends them sooner.

The check of a tool's definition just before a call, and the wait for a server
that died since that check to be started again, end at the **first** Ctrl-C,
whatever the tool does. Nothing has been sent, so the action is closed as not
begun (`cancelled`, with the notice `stopped_before_start`), nothing is unknown
and the task pauses, never halts as `tool_unavailable`.

Nothing waits behind a listing: a call, another task's pin check and the
shutdown never queue behind one. When a server cannot be reached at a step
boundary its tools **stay pinned**, and a call to one is `tool_unavailable`
with the reason (`list:timeout`, `list:cancelled`, `list:too_many_pages`,
`list:too_many_tools`).

### A destination is a string

A parameter you declare in `destination_arguments` must be a string in the
tool's schema; otherwise the tool is unavailable
(`destination_not_string:<parameter>`). A call that gives an array or an object
for a destination is `denied` with `destination_not_granted`, so a destination
is always checked against the `network` grants.

### Names and values are cleaned and bounded

A parameter's name (and a nested key) is ASCII letters, digits, `_`, `.` or
`-`, at most 64 characters. A tool with another name is unavailable
(`definition_invalid`, naming the parameter by its position), so **a parameter
name longer than 64 characters makes its tool unavailable**. An enumeration's
values are cleaned and cut like a description, and so are a server's name,
version, revision, a tool's name and the reason of an unavailable tool before
`status` or an event shows them.

### One tool's definition, and an enumeration

The model is shown every tool you grant, and all of them together may take
8 000 characters. A tool of a server is rendered alone when it is imported, and
**one that renders to more than 2 000 characters is unavailable**
(`definition_too_large:<size>><bound>`; eight parameters of eight nested fields
is far over it), and so is one with an enumeration of **more than 128 values**
(`too_many_enum_values:<parameter>:<count>><bound>`). rypsok's `web_search`
renders to about 650 characters, and the built-in tools take about 4 200 of the
8 000.

### A grant cannot make the definitions too large

`mimlys grant <task> tool <name>`, and the tools of a profile when a task is
made (with the grants of a fork and of the request, judged as one set), are
refused as `denied` when the definitions of the tools they make visible would
pass 8 000 characters. The message names the tool that crosses the limit and
gives its size, the size of the tools granted before it and the total. Nothing
is recorded: the task is not made, the grant is not issued. Revoke a grant, or
give the task a smaller profile, and try again.

A task whose definitions are over the limit at a step is halted once as
`definitions_too_large`, and not left `running` with every step failing; revoke
a tool grant, then resume.

### An output schema is checked for cost

A schema over 1 024 nodes, a list of more than 128 entries, or alternatives
that cost more than 64 visits per value make the tool unavailable. A validation
of a result has a budget of 100 000 visits; a result that would cost more is
`output_invalid` ("the schema was too costly to check"), and the validation runs
off the executor within the call's deadline.

### Redaction comes before any cut

A secret (the value of `env_secrets`) is removed from a tool's failure detail,
from the keys of an object and from a tool's output streams before a long text
is cut, so that a secret that straddles the cut leaves nothing of itself in the
excerpt. A secret's case and percent-encoded variants are not covered.

### What a server writes on standard error

The runtime logs it line by line at the level `info`, where you read a server's
errors. A line is kept up to 1 024 bytes: a longer one is logged at once with
the cut marked (`[... line cut at 1024 bytes]`) and the rest of it, up to its
newline, is read and thrown away, so a server that writes one line that never
ends costs one log line and no memory. At most 50 lines are logged in each
second; the lines past that are counted, and when the second ends one line says
how many (`N lines dropped`).

### One message from a server

A server's answer is one line of JSON on its standard output, and the runtime
counts the bytes of a line as they arrive: past 8 MiB it does not read the
message, whole or in part, and ends the connection as it ends when a server
exits. The call in flight is `host_fault` with `worker_died`, the cause
`sandbox_fault`, as for a server that died during a call (an effect that cannot
be undone is then `unknown`, as there).

The process is killed with its group, and the log says at `warn` which server and the bound. The next call starts the
server again, and that counts against the restart limit of 3 per task like any
start after a death. A server that returns more than 8 MiB at once, as a file
or a page, is better made to return it in parts.

### A result is bounded as a whole

What the model reads of a tool's result is at most 8 000 characters of JSON in
total, however many strings, keys and levels the server sends. The built-in
tools' results are bounded the same way, and the runtime bounds every result
last, whatever provider made it.

- The result is first cleaned (invisible characters removed, secrets
  redacted), then checked against the tool's output schema, and only then
  bounded, so a cut is never the reason for `output_invalid`: a string that must
  be 20 000 characters long by the schema is cut after the check.
- The longest strings are cut first, all to one length, with the usual
  `[… N characters omitted …]` marker, so the result stays valid JSON and a
  short string is kept whole; a key longer than 200 characters is cut.
- A result that is nothing but structure past the bound (a hundred thousand
  short keys) is replaced by a small object that says how long it was.
- The observation says each kind of change **once**: one `characters_removed`
  with the number of characters removed, one `content_truncated` with the
  number of characters of everything cut, however many strings it came from.
- The whole result, cleaned and within 1 MiB, is kept in the task's record
  with the observation, as `full_payload`, and is never shown to the model.
  `mimlys task output <task> --result` prints it (and without `--result` says
  whether the model read a cut of the result).
- An error from a tool and a result that is not valid are bounded the same way.

### Content that is not passed on is said

When a tool answers without `structuredContent`, only its first text block is
the result; any other content block (an image, a second text) is not passed on,
and the observation carries a `content_omitted` notice with the number of
blocks.

### A server that does not answer costs one wait in a step

When a listing, at a step boundary or at a call's own check of the tool's
definition, does not finish within `startup_ms`, every later call to that
server in the same step (a retry included) is `tool_unavailable` with the same
reason at once, without waiting again, whichever of the two met the server
first; the next boundary asks again.

### A server's start counts, for its task

A task's first need of a server is free (whether the server must be started
then or is already running); every start made for that task after it counts
against the restart limit of 3 per task. A start that `status` or the import of
the tools makes counts for no task. A start counts whether it follows a server
that died or a start that failed (the program cannot be run, or does not
initialize or list). Past the limit the tools are `tool_unavailable` with
`restart_limit_reached`, and when the last start failed its reason follows
(`restart_limit_reached (last: list:protocol)`).

### A server has a session of its own

On Linux and macOS the server is the leader of a new session (`setsid`) and of
its own process group, so it has no controlling terminal; at the end, what it
started is killed with it.
