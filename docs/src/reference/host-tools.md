# Host tools: fixing a failing test

A model that fixes a failing test has to run the test. The test runner is
the project's own toolchain, native code that executes project code with
your privileges, so mimlys runs it only under the confinement contract of
this machine, and never otherwise. This chapter sets up `cargo test`. On
Windows `cargo test` does not run as a host tool: see
[`cargo` and the `NUL` device](#cargo-and-the-nul-device).

## The tier line

```sh,tested,both-shells
mimlys status
```

On a desktop session of Linux, the tier lines look like this:

```text
tier            full
clause F filesystem   enforced (landlock_resolve_unix)
clause N network      enforced (seccomp+landlock_net+landlock_resolve_unix)
clause E environment  enforced (explicit_environment)
clause K termination  enforced (cgroup_kill)
clause P privilege    enforced (no_new_privs+seccomp)
clause M memory       best effort (rlimit_as (memory.max: permission denied))
clause C count        best effort (wall_clock)
clause C cpu          unavailable: cgroup_cpu_not_delegated
```

`full` means every mandatory clause (F, N, E, K, P) is enforced by the
kernel: host tools are available. `core` means one is not, and the line
says which and why; host tools are then invisible to the model, not merely
refused. M and C may be best effort; F, N, E, K and P may not.

The table above is a desktop session. The kernel lets the worker create its
own cgroup, so every process a host tool starts is in it and dies with one
`cgroup.kill`, while the session refuses the memory and process-count
controllers, so those two are best effort. Where the kernel offers less the
primitives change (`subreaper` for K) and the line still says so.

N names each of its layers when the kernel has them:

- the seccomp filter: no socket outside `AF_UNIX`, and no `io_uring`, which
  would create sockets the filter never sees;
- from Landlock ABI 4 (Linux 6.7), a rule set that denies TCP `bind` and
  `connect`;
- last, the primitive that keeps Unix sockets inside the tool's write set (see
  "Unix sockets" below).

On an older kernel without the Landlock rule set the TCP layer is the filter's
alone, and complete all the same. The probe is a real worker's report of its
own confinement, not a guess.

The last line, `clause C cpu`, is the CPU part of clause C: it is listed
beside the clauses, it is not one of them, and it never changes the tier (see
"The CPU share" below).

## Unix sockets

**A host tool reaches no Unix socket outside its write set,** on every
platform. A pathname Unix socket is a way to ask another program of yours, a
service of your session for one, to do what the tool itself may not, so the
confinement closes it. On Linux the tier line says which primitive carries the
rule.

- Where the kernel's Landlock is ABI 9 or later (Linux 7.1), Landlock refuses
  the connection to any socket outside the tool's write set, and the tier line
  reads `landlock_resolve_unix` for F, and the same word at the end of N.
- Where the kernel's Landlock is older than ABI 9 (`mimlys status` shows the
  rung), a seccomp rule refuses `socket(AF_UNIX, …)` altogether, so **a host
  tool cannot create a Unix socket at all, not even in its own workspace**
  (`socketpair` stays allowed). F reads `landlock+seccomp_no_unix_socket`, and
  N ends with `seccomp_no_unix_socket`. `cargo test --offline` and the
  dependency step need no Unix socket (measured); a tool that does need one
  has to wait for a kernel with ABI 9. A kernel older than Linux 7.1 is on
  this rung.
- If neither holds (no Landlock ABI 9 and no seccomp), F and N read
  `unavailable: no_unix_socket_guard` and host tools are not offered. This hole
  can never be accepted with `accept_best_effort`.
- On macOS the profile allows Unix sockets only under the write set; a tool's
  own socket path must stay within the system's 104-byte limit for a socket
  path, which a long path in the task's workspace can exceed (bind a relative
  name).
- On Windows the container reaches no Unix socket it is not granted.

## Where a host tool writes

**A host tool writes only its own task's workspace.** Of the data directory a
tool can write its task's tree and its execution's own temporary directory
(which is also its `HOME` and `TMPDIR`: made for the execution and removed
after it), and nothing of any other task. `<data>/tmp` is readable, not
writable, by a tool.

- On Linux each tool gets a layer of its own.
- On macOS a sandboxed process cannot apply a second profile, so mimlys starts
  a worker for one task, and the first execution of another task replaces it (a
  restart of the worker on a task switch is the price).
- On Windows the worker is made for one task too, and the container holds a
  capability of that task alone, on its `tree` and its `tmp` (see [What a tool
  may do in the workspaces](#what-a-tool-may-do-in-the-workspaces)); a host
  tool of one task opens no other task's tree.

## How a host tool ends

**A host tool's processes end with it.** When the tool exits by itself, mimlys
ends the rest of its process tree, as it does on a cancel or a deadline; a
process that is still alive after 2 s ([LIM-O2](../maintainers/limits-and-defaults.md))
is logged at `warn` as `tree_kill_incomplete` on every platform. Nothing a tool
started writes to the workspace after its action has been recorded as
finished.

**A tool that overruns its deadline is recorded `deadline`.** The runtime waits
for the worker's answer for the tool's `timeout_ms` and two waits of 2 s each:
one for the worker to resolve and start the tool before the tool's own clock
begins, one for it to end the tool's tree after the deadline. A worker that is
still silent after that, while the deadline has passed, is ended and the action
is recorded `deadline` (not `worker_died`), with a note in the log; the worker
is replaced. At `debug` the log shows the request, the budget and the time each
frame came back, which is where a slow tool shows its timing.

## Declare the tool

```toml,fragment
[host_tools.cargo_test]
command = "~/.cargo/bin/cargo"
args = ["test", "--offline"]
allowed_args = ["--lib"]
arg_pattern = "[A-Za-z0-9_:]+"
max_args = 2
effect = "workspace_write"
read_paths = ["~/.cargo/bin", "~/.rustup"]
env = { RUSTUP_HOME = "~/.rustup", RUSTUP_TOOLCHAIN = "stable" }
```

The tool's `PATH` is built from the read paths that are themselves a `bin`
directory (`~/.cargo/bin`) or hold one, then `/usr/bin:/bin`, so `rustc` is
found with nothing more; a `PATH` in the declaration's `env` replaces the
built one. A `command` that is a name is looked up in the same directories.

The command and its fixed arguments are yours. The model may add a literal
from `allowed_args` or a test name matching `arg_pattern`, and nothing
else: no shell, no other flag, no path. The tool runs in the task's private
workspace with only the read set visible (every declared tool's `read_paths`, not
only its own, and the system directories; see [What `toolchain list`
shows](#what-toolchain-list-shows)), with no network, with the environment you declared and nothing inherited.

It writes `target/` inside the workspace. `target/` is among the paths that
`[policy.exclusions]` leaves out by default, so it is not copied into the
workspace from your project and `promote` does not copy it back. A host tool
writes nowhere else than its own task's workspace (see "Where a host tool
writes").

### Arguments that look like paths are refused

The rule holds on every platform, whatever `arg_pattern` admits. Each argument
the model adds is taken apart: the whole argument, each part between `=` signs
(`--manifest-path=../x` has the part `../x`), and what follows a short
option's letter (`-I../x` has `../x`). A part that holds a `..` component
(between `/` or `\`), or begins with `/`, `\` (so `\\server\share` too), `~` or
a drive (`C:`), is refused as `argument_not_allowed`, and the task goes on.
`foo..bar`, `1..5` and the `::` of a Rust path are not paths. The command's
fixed `args` are yours and are not looked at. The check reads the text, not the
file system: an argument such as `@/etc/x`, `file:///etc/x` or `-Wl,/x` passes it,
and what an argument can reach is decided by the confinement.

A tool that needs such arguments says so, and `check` and `status` show that it
does:

```toml,fragment
[host_tools.build]
command = "/usr/local/bin/build"
arg_pattern = "[A-Za-z0-9_./-]+"
allow_paths = true              # the model may pass paths, `..` included
max_args = 2
effect = "workspace_write"
```

`allow_paths = true` lifts the rule for that tool only; the pattern still has
to admit the argument, and the confinement still decides what the tool can
reach (a path outside the workspace and the read set is refused by the
operating system, not by mimlys).

A declaration whose `arg_pattern` names `/` or `\.`, or whose `allowed_args`
holds a literal that names a path, without `allow_paths = true`, fails
`mimlys check` and every command that loads the configuration, with the key,
the reason and the remedy:

```text
host_tools.build.arg_pattern: the pattern "[A-Za-z0-9_./-]+" names `/` or `\.`, …; if the tool needs such arguments, add allow_paths = true to [host_tools.build]; otherwise write a pattern without `/` and `\.`
```

It does not fail later, at run time, with a bare refusal.

### Grant it

The declaration admits the name; one grant makes it usable. A task with
`--grant host_tool:cargo_test` sees `run_host_tool` for that tool and
nothing more. To grant it to every task of a profile, write
`host_tools = ["cargo_test"]` under `[policy.profiles.<name>]`;
`run_host_tool` itself is never written in `tools`.

`approval_tools = ["run_host_tool"]` in the profile asks you before any host
tool runs.

On Linux and macOS:

```sh,untested=illustration,unix-only
mimlys run "the test in src/lib.rs fails: fix it" --scope . --grant host_tool:cargo_test \
  --completion-check '{"tool": "run_host_tool", "arguments": {"tool": "cargo_test"}}'
```

The completion check runs the test once more when the model declares the
task done, so the task ends `completed (verified by the completion check)`
only if the test passes.

A check never gets your approval. If the profile lists `run_host_tool` in
`approval_tools`, the check would need it: when the model declares the task
done, the task halts `policy`, and its line says that the completion check was
refused. To run such a check, leave `run_host_tool` out of the profile's
`approval_tools`.

## Offline, and the dependency step

Host tools cannot reach the network, loopback included. `cargo test
--offline` therefore needs the dependencies on disk already. Fetching them
is a separate declared tool with `network = true`:

```toml,fragment
[host_tools.cargo_fetch]
command = "~/.cargo/bin/cargo"
args = ["fetch"]
effect = "external_read"
network = true
read_paths = ["~/.cargo/bin", "~/.rustup"]
env = { RUSTUP_HOME = "~/.rustup" }
```

`effect` and `network` must agree: `external_read` exactly when `network =
true`, and any other pairing is a startup error that names the declaration
and the value to write (a tool that reaches the network is one that reads
from outside, and the file says so). The step runs with every other clause in
force. Its destinations are not bounded: `cargo fetch` reaches whatever the
manifests name, so grant it to a task knowingly, and `status` marks it
`network allowed`. Nothing else a host tool does ever leaves the host.

## What you may accept

Where this machine can enforce one of the mandatory clauses (F, N, E, K,
P) only as best effort, mimlys says so and keeps host tools unavailable,
unless you write that clause in `accept_best_effort` under `[policy]`, for
example `accept_best_effort = ["K"]`. None of the backends needs it on a
supported platform, macOS included (see "On macOS"). The tier line then
reads `full (K best-effort, accepted by policy.accept_best_effort)`, and so
does the `Tier` line of every approval of a host tool. Nothing is accepted
by default, and a clause that is unavailable can never be accepted.

## The CPU share

A test run or a build can take every core of the machine. mimlys therefore
limits the CPU a host tool's tree may take, to **half the machine's cores, and
never less than one core** (`[policy.ceiling] cpu_share = 50`, a whole percent
of the cores from 1 to 100; 100 is no limit in effect, every core). It is the
CPU part of clause C, listed by `mimlys status` as `clause C cpu` and, with
`--json`, as `cpu`.

**It is not a clause and it never changes the tier**: where it cannot be had,
the tier is what it was and host tools run all the same; the line says why. The
share is the same for every task: a task cannot ask for more than `cpu_share`
(the ceiling is the value in force).

What the line says depends on the system, because the systems offer different
things:

| System | The line | What it means |
|---|---|---|
| Linux, where the system allows the arrangement | `enforced (cgroup_cpu_max)` | a real bound: the tree runs under a CPU quota (`cpu.max`) of the share, in 100 ms periods |
| Linux, otherwise (the usual case) | `unavailable: <reason>` | no bound; the reason is the system's |
| Windows | `enforced (job_object)` | a real bound: the Job Object that holds the worker and every tool has a hard CPU rate |
| macOS | `best effort (priority)` | **not a bound**: the worker and its tools run at a lowered priority and nothing more |

### CPU share on Linux

The worker runs in a cgroup of its own with two leaves, `worker` for itself
and `tool` for every host tool's tree, and the quota is set on `tool` alone, so
the model's scripts and the worker itself are not slowed by it. (cgroup v2
passes a controller on to a cgroup's children only while that cgroup holds no
process of its own, which is why the worker has a leaf.) The kernel asks the
same of the cgroup above: it must pass `cpu` on, and it must hold no process.

The reason on the line says which part is missing:

| Reason | Means |
|---|---|
| `cgroup_cpu_not_enabled (the runtime's cgroup holds processes)` | the usual one: the cgroup the runtime lives in holds the runtime, so on a terminal's scope or a service, even one with delegation, the kernel will not pass `cpu` on |
| `cgroup_cpu_not_delegated` | the cgroup above does not offer `cpu` at all (the desktop session of the sample above) |
| `cgroup_not_delegated` | there is no cgroup to read the controllers of |
| `cgroup_not_writable` | the worker's cgroup could not be made (as on most CI runners) |

Expect `unavailable` on Linux: it is the honest report, and the tier is not
affected. **To bound the CPU anyway, bound the whole runtime** with the
system's own tool, which works on every Linux machine with systemd:

On Linux and macOS:

```sh,untested=machine,unix-only
systemd-run --user --scope -p CPUQuota=200% mimlys run "fix the failing test"
```

`CPUQuota=200%` is two cores (`CPUQuota=<n>00%` is *n* cores). The quota covers
everything the runtime starts, the worker and the engine's own work included,
and mimlys still says `unavailable` on that line because it did not set it. A
quota of half the cores is the one that was measured: the demonstration takes
about 1.5 times as long on four cores, and two bounded runtimes at once do not
slow each other (the [measurements](../maintainers/m7b-report.md)).

### CPU share on Windows

The rate of a Job Object is a share of the *whole machine*, not a number of
cores, so mimlys converts: half the cores is 50 % of the machine on any
machine, and one core is one *n*th of it on a machine of *n* cores. The job
holds the worker and the tools it starts, so the worker's own work is bounded
with them.

### CPU share on macOS

The system offers no CPU limit to a process without privileges. mimlys lowers
the priority of the worker (`nice` 10, set with `setpriority`, which its tools
inherit and cannot raise again), so the tree gives way to your own work when
the machine is busy, and says `best effort (priority)` so that nobody reads it
as a bound.

It was measured on a runner that a lowered priority did not make a build
slower on an idle machine (the tree still has every core), and that under
another process's load it gave the tree no smaller share. mimlys does **not**
use the background policy (`taskpolicy -b`): under load it starved a tree for
minutes, up to a hundred times slower than at normal priority, until the tool's
deadline ended it.

## On macOS

Host tools run on macOS. The confinement is verified on Apple silicon. The Intel archive is
tested under Rosetta 2 only (see [Install](../install.md)): its confinement is not tested
on Intel hardware. **No clause needs to be accepted**: the tier is
`full` with nothing in `accept_best_effort`, because every mandatory clause is
enforced by the system.

```text
tier            full
clause F filesystem   enforced (seatbelt)
clause N network      enforced (seatbelt)
clause E environment  enforced (explicit_environment)
clause K termination  enforced (seatbelt_membership)
clause P privilege    enforced (seatbelt)
clause M memory       best effort (rss_watchdog)
clause C count        best effort (process_count_watchdog)
clause C cpu          best effort (priority)
```

mimlys confines the worker with one Seatbelt profile, and every host tool
inherits it (a sandboxed process cannot apply a second one). That is why the
worker is made for one task: its profile holds only that task's workspace, and
the first execution of another task replaces the worker.

- **K is enforced** because the sandbox itself tells the worker which processes
  are its own: after a cancel, a deadline or the end of a tool, the worker ends
  every one of them, a process that detached itself and was adopted by
  `launchd` included.
- **M and C are watchdogs** that look at the tool's processes every 100 ms and
  kill them above 2 GiB or 64 processes (the execution ends `memory_limit` or
  `process_limit`, and the model is told which), so they are best effort (they
  may miss something shorter than a poll), as on Linux without a delegated
  cgroup.
- If the worker cannot verify the mechanism on a given macOS, K, M and C read
  `unavailable: membership_unverified: …` and host tools are not offered.

### When a tool kills its worker

A tool may signal the members of its own sandbox, and the worker and the small
process that cleans up after it are two of them, so a hostile tool can kill
both and leave its own processes running. The runtime, which is outside every
sandbox, therefore sweeps the worker's processes itself, whenever the worker
ends for any reason (it finished, was killed, crashed, or was replaced by
another task's), within two seconds, and the next start does the same for a
worker that a crashed runtime left.

It finds them through a rule that only that worker's profile holds (a name,
made new for each worker and recorded in `worker.json`), never by a process's
name or parent, and it never signals a process that is not in that sandbox:
yours, or another application's.

At each start the runtime checks the test on a process it knows is a member
(the worker it has just started) and on one it knows is not (itself). If the
test does not hold on some macOS, `status` says so in one line (`sweep
the sweep from outside the sandbox is unavailable (…)`, and
`outside_sweep_unavailable` in `--json`), the worker's own cleanup process
alone runs, and the tier does not change. What remains: a process of a tool
that outlives its worker and the runtime at once cannot be found before the
next start of mimlys.

### What to declare

The system's pieces a build needs are in the set already: `/usr`, `/bin`,
`/sbin`, two small files, the active developer directory (the Xcode or Command
Line Tools that `xcode-select -p` names; mimlys reads the link `xcode-select`
keeps, it does not run it), and the one cache file `xcrun` uses. Declare the
toolchain itself, and declare **the real `cargo`, not a shim**: Homebrew's
`rustup` puts `cargo` on the `PATH` as a link into `/opt/homebrew/Cellar/…`,
and a confinement matches the resolved path, so mimlys refuses such a command
when it loads the configuration, on every platform, and names the directory to
declare:

```toml,fragment
[host_tools.cargo_test]
command = "~/.rustup/toolchains/stable-aarch64-apple-darwin/bin/cargo"
args = ["test", "--offline"]
allowed_args = ["--lib"]
max_args = 1
effect = "workspace_write"
read_paths = ["~/.rustup"]
env = { PATH = "~/.rustup/toolchains/stable-aarch64-apple-darwin/bin:/usr/bin:/bin" }
```

(`~/.rustup` holds no credentials; do not declare `~/.cargo`.) The
toolchain's name (`stable-aarch64-apple-darwin`) is the one `ls ~/.rustup/toolchains`
shows. When a tool still fails with `Operation not permitted` on a file,
the observation's `stderr` names it: declare the narrowest directory that
holds it.

### What a host tool can read on a Mac

That, and nothing else: not `/System` as a whole, not `/etc` (only the OpenSSL
configuration file), not `/opt`, not any file of your home directory, not the
per-user temporary directory (only the one cache file by name), and not
another program's environment or arguments. A tool can learn that a path exists
(the loader needs that) and the **numbers** of the processes on the machine
(the price of the membership loop); it cannot learn their names, owners or
arguments.

### The dependency step on a Mac

The dependency step (`network = true`) runs in a worker of its own whose
profile adds three things to the offline one: outbound TCP to port 443, name
lookup through the system's one lookup socket, and the system's certificate
file. Registries over HTTPS work; a git dependency over SSH is not reachable,
and the offline tool cannot resolve a name at all.

### Nothing to do for `xcrun`

With an Xcode selected, `xcrun` keeps a cache file in the per-user temporary
directory that the tools need and cannot create inside the confinement. mimlys
makes it itself, outside the confinement, before its first worker starts (on a
Mac where `xcrun` has never run it takes about seven seconds, once). It asks
for the tools a Rust link and the `cc` crate's C builds run through the
`/usr/bin` shims (`clang`, `ld`, `ar`, `ranlib`, `strip`, `libtool`, `lipo`).
If it cannot, `check` and `status` say so in one line that names the file and
the command to run once:

```text
warning: xcrun's cache /var/folders/…/T/xcrun_db is missing and could not be made: host tools that build with Xcode will fail; run `env -i PATH=/usr/bin:/bin /usr/bin/xcrun --find clang` once
```

With the Command Line Tools selected there is no such file and no such line.

### One thing the system cannot give

A program of yours that is *not* confined can read the runtime's environment,
`env:`-referenced secrets included, with `sysctl KERN_PROCARGS2`; macOS has no
refusal for an unconfined reader, and removing a variable afterwards would not
help. A host tool is refused it by the profile.

## What a host tool can read

The read set: the `read_paths` of every declared tool, not only the one that runs, and the
system's directories (see [What `toolchain list` shows](#what-toolchain-list-shows)). On
Linux that is `/usr`, `/lib`, `/lib64`, `/bin`, `/sbin` and a few devices, and
**not `/etc` and not `/opt`**; on macOS the shorter list above. The home
directory is not among them, and neither is any file of another process:
`/proc` is not readable by a host tool, which keeps the command lines and
network tables of your other programs from project code.

On Linux the dependency step's worker adds files of `/etc`, and no other worker
does, each only where it exists:

- **Measured** (the step failed without them, on Ubuntu and on Arch):
  `/etc/resolv.conf` (without it a name does not resolve) and
  `/etc/ssl/certs/ca-certificates.crt` (without it the TLS handshake has no
  trust anchors).
- **Not measured:** `/etc/pki/tls/certs/ca-bundle.crt` (the Fedora and RHEL
  families) and `/etc/ssl/ca-bundle.pem` (openSUSE). They are the certificate
  bundles of those families' documented layout, public data, added so that the
  dependency step keeps working there; no failure on such a machine has been
  seen, and a report from one is welcome.

`mimlys status` lists both sets: `read_set` (the offline worker's) and
`dependency_step_read_set_extra` (what the step's worker adds, those that exist
on the machine).

### Declare the toolchain's own directories

Never declare a directory that holds credentials. `~/.cargo` holds
`credentials.toml` (your crates.io token) beside `bin`, so declaring `~/.cargo`
would let project code read it. mimlys refuses such a declaration when it loads
the configuration (`mimlys check` and every command), naming the entry it found
and the narrower path:

```text
configuration key `host_tools.cargo_test.read_paths`: "~/.cargo" directly
holds "credentials.toml" (REQ-CONF-011, LIM-H5: a read path must not expose
credentials); declare the subdirectory the tool needs, for example
"~/.cargo/bin"
```

mimlys refuses these declarations:

- a filesystem root, the home directory and its ancestors;
- the data directory, a path inside it and an ancestor of it (such as
  `~/.local/share` or `%LOCALAPPDATA%`): the tasks' trees and the store lie in
  the data directory, so a tool could read every task's files through such a
  path. A configuration that has one does not load; the message names the entry
  and the data directory, and a toolchain's own directories lie outside it;
- any directory that directly holds a name from the credential list:
  `credentials`, `credentials.*`, `.netrc`, `.npmrc`, `.pypirc`, `.docker/`,
  and the secret patterns of the workspace exclusions (`.env`, `.env.*`,
  `*.pem`, `*.key`, `id_*`, `.ssh/`, `.aws/`, `.gnupg/`).

Landlock has no deny rule, so the check is on the declaration, before anything
is granted. It is a guard on what the administrator wrote, looking one level
down: it is not a proof that a declared directory holds no credentials further
in, so declare the narrowest directory the tool needs.

### On Linux, `/etc` and `/opt` are not in the set

A tool that needs a file of `/etc` fails with the file's name
(`Permission denied`); declare that file in `read_paths` (a file is accepted;
the directory `/etc` may be refused, since it can hold files whose names are of
the credential patterns). The user and group names are not looked up, so `id`
shows numbers and says it cannot find the names; the system's Git configuration
is not read, and `git` says so once, as a warning. A tool installed under `/opt`
needs its directory declared: `command = "/opt/tool/bin/tool"` is refused at
load with `declare /opt/tool/bin in read_paths` until it is.

### When the toolchain needs a file outside the set

It fails with the file's name; the remedy is to declare the directory that
holds it. With `~/.rustup` left out, for instance, the observation's `stderr`
reads:

```text
error: could not read settings file: '/home/me/.rustup/settings.toml': Permission denied (os error 13)
```

and adding `"~/.rustup"` to `read_paths` is the fix. Declare the narrowest
directory that holds what the tool names, and nothing that sits beside
credentials.

### Dependencies offline

`cargo test --offline` needs the crates on disk, and a host tool cannot write
the user's `~/.cargo`. The way that works for any dependency is to vendor them
into the project: `cargo vendor` writes a `vendor/` directory and prints the
`[source]` section for the project's own `.cargo/config.toml`; the task copies
both like any file, and the tool reads them from its workspace.

The other way is to declare `~/.cargo/registry` and set `CARGO_HOME =
"~/.cargo"` in `env`. It works only for crates your own builds have already
unpacked under `registry/src`, because the registry is read-only to the tool,
and a crate that was downloaded but never unpacked fails with `failed to create
directory …/registry/src/…: Permission denied`. (The dependency step above runs
in a worker of its own; do not count on what it fetched being on disk for the
offline tool.)

## No core dump, no `ptrace`

On Linux, the runtime and the worker mark themselves non-dumpable at start, so a
same-user program that is not itself confined cannot read their memory,
environment or descriptors through `/proc` or `process_vm_readv`, and the
kernel writes no core dump of them. (A confined program, such as a host tool,
is already refused that by Landlock when the target is outside its domain.) On macOS and Windows they do
not (the macOS residual is under "One thing the system cannot give" above).

The price is the same for a debugger: you cannot attach to `mimlys` or
`mimlys-worker` as the same user unless you run it as root. `env:`-referenced
secrets sit in the runtime's environment, and removing a variable after reading
it would not hide it: `/proc/<pid>/environ` shows the environment a process
started with. A host tool or an MCP server child is a new program and dumpable
again; what protects their environments is the read set above.

## What `toolchain list` shows

```sh,tested,both-shells
mimlys toolchain list
```

With a tool declared, and on a machine of your own, it looks like this:

```text
read            /home/me/.cargo/bin
read            /home/me/.rustup
read            /usr
…
host tool       cargo_test: /home/me/.cargo/bin/cargo (offline)
  /home/me/.cargo/bin
  /home/me/.rustup
```

The read set is the union of the declared paths, mimlys's own `interpreters`
directory and `<data>/tmp` (read-only), **the worker binary and each configured interpreter module as
files** (not the folders that hold them), and the system directories; a host
tool sees nothing else, your home directory included, and nothing that happens
to lie beside mimlys.

**A tool beside mimlys needs its directory declared.** The worker's directory
is in no read set, so a tool installed next to mimlys, such as
`~/.cargo/bin/cargo` after `cargo install mimlys`, is judged like any other
`command`, against what you declared. A command that lies beside mimlys and is
not declared is refused at load, naming the directory:

```text
the command ~/.cargo/bin/cargo resolves to /home/me/.cargo/bin/cargo, which is
outside the read paths; declare /home/me/.cargo/bin in read_paths
```

The remedy is one line: add that directory to the tool's `read_paths`. A
configuration that already declares it (as the examples in this chapter do)
changes nothing.

## Windows

On Windows the worker runs in an AppContainer named after the data
directory, inside a Job Object with the memory and process limits, under a
restricted low-integrity token where the system accepts one with the
container.

A container reaches only what its SID is allowed to. mimlys grants it read on
its temporary directory and the interpreters directory, and the worker binary
and each interpreter module as files at startup (one entry on each file, which
nothing inherits: the folder that holds the worker is not written). The worker
may also read the system's own directories, which it takes from the
environment: `SystemRoot`, `ProgramFiles` and `ProgramFiles(x86)`. You grant
the toolchain. The workspaces are not granted to the container at all: [each
task has its own](#what-a-tool-may-do-in-the-workspaces).

```text
mimlys toolchain grant %USERPROFILE%\.cargo\bin
mimlys toolchain grant %USERPROFILE%\.rustup
```

What the two commands do. Both ask before they change anything (`--yes`
answers):

- `toolchain grant <path>` adds one inheritable read entry for the container to
  the directory and records it under the data directory. It refuses the
  directories that [the read set refuses](#what-a-host-tool-can-read) (a root,
  the home directory, the data directory or a path that covers it, one that
  holds credentials such as `%USERPROFILE%\.cargo` with its `credentials.toml`).
- `mimlys toolchain revoke <path>` removes exactly that entry (a directory on
  which the container holds no entry is left untouched, and the command says
  so).
- Until a declared path carries its entry the tool is unavailable: `status` and
  `toolchain list` say `acl_not_applied: <path>` with the command to run, and a
  `host_tool` grant for it is refused with the same reason, so nothing is
  granted that changes nothing.
- Only an entry of the directory's own, with the wanted rights, counts: a
  directory that merely inherits the container's permission from a parent you
  granted reads `acl_not_applied` too, and `mimlys toolchain grant <path>` adds
  the entry it lacks.

After a `grant` or a `revoke`, `icacls` prints the directory's inherited
entries with `(I)` where it may not have before: the write marks the security
descriptor auto-inherited, as every write through the Windows security
interface does, and the shell then shows the inherited flag the entries carried
all along. The entries themselves are what they were.

To see the two commands work without touching a folder of yours, make a folder of the example's
own, grant it, list, and revoke it. On Linux and macOS the kernel takes the declared paths from
the worker's specification, so both say `nothing to apply`; on Windows they add and remove the
container's permission on that folder, and on no other:

```sh,tested,both-shells
mkdir tc
mimlys toolchain grant tc --yes
mimlys toolchain list
mimlys toolchain revoke tc --yes
```

### What a tool may do in the workspaces

A host tool reaches **only its own task's workspace**. The worker is made for
one task (the first execution of another task replaces it, as on macOS), and
its token carries one capability derived from that task's identifier, which the
tools it starts inherit. The task's `tree` and `tmp` (never the task's
directory, which holds its workspace record) each carry one inheritable entry
for that capability, written when the workspace is made, while the directories
are empty.

So a tool of one task opens no other task's tree or temporary directory, to
read, write or list, cannot list `<data>/workspaces` (it learns no other task's
identifier), cannot list its own task's directory or write its workspace
record, and reads and writes its own tree. `<data>/tmp` is readable and not
writable. Nothing is needed from you.

The entry is read, write, execute and delete, and nothing more:
`FILE_GENERIC_READ`, `FILE_GENERIC_WRITE`, `FILE_GENERIC_EXECUTE` and `DELETE`
(the shell's "Modify"). Each is there for something a build does: reading
sources and listing directories; creating files and directories, writing,
appending and clearing a read-only attribute before replacing a file; running
the programs a build produces and entering directories; and removing, renaming
and replacing files (a rename needs `DELETE` on its source). It does **not**
hold the right to change a file's permissions (`WRITE_DAC`) or its owner
(`WRITE_OWNER`), so a tool cannot, for example, open the files of a task to
another local account; nor `GENERIC_ALL`, which holds both.

A task whose entries cannot be written is not made: the creation fails with
`acl_not_applied` and the reason, as the error kind `unavailable` with
`detail.component` `"permissions"` (see "The permission record and its locks"
below).

### The one-time move of an older layout

A data directory whose permissions were written in an older layout is moved
once, at the first start of mimlys on it, and the move is recorded in
`toolchain-acls.json`:

- the container is renamed after the data directory itself, not how it was
  spelled, so every spelling of one directory is one container (the container's
  SID changes once; the entries you granted with `toolchain grant` move to it,
  and the old container and its entries are removed);
- the container's entry on `<data>/workspaces` is removed, which rewrites the
  permissions of every file in every task's tree;
- each existing task's `tree` and `tmp` receive their task's entry, a task at
  a time;
- `<data>/tmp` becomes read-only to the container (the old, wider entry is
  replaced and said so in the log, `replacing the container's permissions on
  …`).

It was measured at under two seconds for 20 tasks of 1 000 files each (20 000
files, on a CI runner's disk), and it grows with the number of files, so **the
first start can take a while on a data directory with many tasks**. Until it has
finished, `status` says one line (`permissions     not yet moved to this
release's layout …`), and a start that is interrupted finishes it at the next
start, from where the directories are. It repeats and changes nothing once it
has finished.

`mimlys toolchain list` shows `per-task entries on N task(s)` (one line, not
one per task), and `mimlys toolchain revoke --all` removes them with everything
else (it finds the tasks on disk, since the record holds none); the next start
gives them back. A link or a junction in place of `workspaces`, `tmp` or
`interpreters` is refused at every start, naming the path: those directories
are never links.

### The permission record and its locks

The record of what `grant` added, `<data>/toolchain-acls.json`, is what lets
`revoke` leave a directory as it was. If the file is corrupt or cannot be read,
mimlys stops at the start (and for `status` and `toolchain list`) and says
which file and what to do, instead of reading it as empty and writing over it:

```text
the permission record <data>/toolchain-acls.json is corrupt (<reason>); mimlys stops here and does not change it. Remedy: move it aside (rename it to toolchain-acls.json.bad) and start again; …
```

Move the file aside, as the message says, and start again. The permissions
already on your directories stay as they are and are read from the
directories; the next start records mimlys's own directories again, and
`mimlys toolchain list` shows which declared paths need `mimlys toolchain
grant` again. The record is written by a replace (a temporary file, renamed
over it), so a crash leaves the old record or the new one.

Two more reasons carry the name `acl_not_applied`. They appear when mimlys
cannot take the lock that orders the writers of one directory's permissions
(two runtimes, two installations or two commands of one, would otherwise lose
one another's entry), for example on the directory your worker is installed in:

```text
acl_not_applied: the permissions of <dir> are being written by another runtime
acl_not_applied: the permissions lock of <dir> cannot be taken: <system error>
```

- **The first:** another runtime is writing the directory's permissions. A
  runtime that finds the directory busy writes one line to its log (`waiting
  for another runtime's write of the permissions of <dir>`) and waits up to a
  minute ([LIM-O7](../maintainers/limits-and-defaults.md)), for a write that
  has to reach every file below the directory can take several seconds; if the
  other runtime has not finished by then, nothing is written.
- **The second:** the system would not create the lock or wait on it, and
  nothing is written either, since a write without the lock could remove the
  other runtime's entry.

The command fails with the error kind `unavailable` and `detail.component`
`"permissions"` (`{"error": {"kind": "unavailable", "message":
"acl_not_applied: ...", "detail": {"component": "permissions"}}}` with
`--json`). `toolchain grant` and `revoke` print it and exit with an error, and
nothing was changed; at startup it stops the start, and the next start applies
mimlys's own directories.

What to do: retry. Wait for the other runtime's command or start to finish (it
is usually another `mimlys` running) and run the command again, or start mimlys
again. If the second reason repeats, the system error in it says why the lock is
refused.

### The tier line on Windows

On Windows `mimlys status` shows tier lines like these:

```text
tier            full
clause F filesystem   enforced (appcontainer)
clause N network      enforced (appcontainer)
clause E environment  enforced (explicit_environment)
clause K termination  enforced (job_object)
clause P privilege    enforced (appcontainer)
clause M memory       enforced (job_object)
clause C count        enforced (job_object)
clause C cpu          enforced (job_object)
```

Where the system refuses the restricted token together with the container,
the worker runs under the container's own lowbox token, which has no
privilege and cannot elevate, and `status` says `enforced (appcontainer)`
for clause P.

### The environment and the standard input

The profile paths a toolchain writes to (`USERPROFILE`, `LOCALAPPDATA`,
`APPDATA`, `TEMP`) point into the workspace's temporary directory, so
`cargo` keeps its caches there unless you declare `CARGO_HOME`. The
dependency step's worker carries the internet client capability; a container
never reaches loopback, so a `network = true` tool talks to the network, not
to a server on this machine.

**A host tool's standard input is closed**, on every platform: a tool that
reads it finds the end of the input at once. On Unix it is the null device; on
Windows it is a pipe whose writing end is closed before the tool starts (a
container cannot open `NUL`: see [`cargo` and the `NUL` device](#cargo-and-the-nul-device)). A tool that waits for input from the model
cannot be a host tool, and it does not wait for its deadline to find out. A
tool's exit code is whatever it returns: 259, the value Windows answers for a
process that is still running, included.

**Output past 4 MiB is discarded, not fatal.** Each output stream keeps its first 4 MiB
([LIM-H4](../maintainers/limits-and-defaults.md)); the rest is read and thrown away, the tool is
not stopped for it, and the observation's notice `output_truncated` says how much was kept.

### `cargo` and the `NUL` device

A process inside an AppContainer cannot open the `NUL` device (`Access is
denied`), and `cargo` opens it for the standard input of every `rustc` it
starts. So `cargo test` declared as a host tool fails at its first `rustc -vV`
on Windows (measured on Windows Server 2022 and 2025), and the observation's
`stderr` says so.

No way to lend the device to the container that keeps the confinement was
found. A tool that does not ask for a null standard input runs; the clause
suite verifies the confinement with its probe tool.

### Removing mimlys

On Windows mimlys changes the machine outside its data directory, so the
permissions it added must be removed before an uninstall: run `mimlys
toolchain revoke --all` first. [Uninstalling](../uninstalling.md) gives the
whole list, in order.
