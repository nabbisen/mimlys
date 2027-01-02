# Storage

mimlys keeps what it stores in one directory, the data directory:

- on Linux, `$XDG_DATA_HOME/mimlys` when that variable is set, else `~/.local/share/mimlys`;
- on macOS, `~/Library/Application Support/mimlys` (your configuration file, `config.toml`, is in this folder too: removing the folder removes it);
- on Windows, `%LOCALAPPDATA%\mimlys`;
- or where `runtime.data_dir` points.

Only you can read it: on Linux and macOS it has mode 0700, and on Windows an access list that grants your account full control and nobody else, set in the call that creates it. It is brought back to that at every start. On Windows a data directory that another account owns is refused, naming the account that owns it: whoever owns a directory can always change who may reach it. Nothing in it expires, and mimlys removes nothing of a task unless you ask: a
task keeps its copy of your project until you delete the task. Three things go by themselves: the
daemon's log rotates, a piece that a crash left half written is finished or removed by the next
command that writes, and the next `mimlys demo` removes a demo that was stopped. Some things are kept
outside it: the registry (see [The registry](#the-registry)) and, on Windows, the sandbox's profile and the
permissions it holds on folders, which `mimlys toolchain revoke --all` removes ([Uninstalling](../uninstalling.md)).

## What lives where

| Under the data directory | What it is | Grows with |
|---|---|---|
| `config.toml` | macOS only, with the default path: your configuration | Nothing |
| `workspaces/<task>/tree` | The task's working copy of your project | The project's size, once per task, and what the task writes |
| `workspaces/<task>/tmp` | Scratch space of the task's executions | What a running tool leaves there |
| `workspaces/<task>/workspace.json` | The record of the task's workspace: where its tree is, its size, and the links of your project that were left out of it because they point outside it (their number, and the paths of the first 20, never where they point) | Nothing (a few bytes) |
| `snapshots/objects/<hash>` | Every version of every file a task has snapshotted, each content stored once | The first task on a project stores a copy of each of its files (its base snapshot); after that, each write action adds what it changed. Identical files, across snapshots and across tasks, share one object |
| `snapshots/manifests/<id>.json` | The list of files of one snapshot (small) | The number of snapshots |
| `snapshots/pending/<id>` | The note of a snapshot being written; it exists only while the snapshot is written, and the next command that writes finishes or undoes one a crash left | Nothing (empty when no process is writing a snapshot) |
| `snapshots/deleting/<task>.json` | The journal of a task's deletion: the files it is to remove, written before the rows go | Nothing (it exists until every file is gone) |
| `blobs/<id>` | The whole text of a stream that a script or a host tool printed (see [Blobs](#blobs)) | What a task prints beyond 4 000 characters; it goes with the task |
| `interpreters/<sha256>.wasm` | An installed interpreter (`mimlys interpreters install`) | Once per language |
| `mimlys.db`, `mimlys.db-wal`, `mimlys.db-shm` | The database: tasks, steps, actions, events; its write-ahead log and its shared-memory index | Every event; it is the audit |
| `tmp/` | Temporary files of the worker and of host tools | A running tool |
| `mimlys.lock`, `mimlys.holder` | Who has the store open: the lock, and the holder's process and start time | Nothing (a few bytes) |
| `logs/daemon.log` | The daemon's log, with its rotated copies `daemon.log.1` to `daemon.log.5` | At most 10 MiB for each of the six files |
| `demo/<id>/` | A demo's store and sample project, made by `mimlys demo` | Nothing: removed at the demo's end, unless it was stopped or kept with `--keep` |
| `probe-results.json` | The latest result of `mimlys model probe`: `{version: 1, backends: {<name>: {class, detail?, steps, model_ms_per_step?, transport?, model?, at}}}`, one entry for each backend; only `model probe` writes it (see [`model probe`](./cli.md#model-probe)) | Nothing (a few bytes) |
| `worker.json` | The record of the running worker, by which the next runtime ends a worker that this one left | Nothing (a few bytes) |
| `toolchain-acls.json` | Windows only: the permissions mimlys added to folders, kept so that `toolchain revoke` can remove each | The folders you grant |
| `run/` | The registry of your runtimes, and a daemon's socket. Here only with the default data directory (see [The registry](#the-registry)) | A few small files for each runtime |

A restore (and the reversal of a promotion) briefly keeps its verified copies in a
directory named `.mimlys-stage-<pid>-<n>` in the root of the tree (or of the project), and removes
it when it ends. `snapshots/objects` and the other directories are not used for it.

Copying the data directory while mimlys is not running is a complete backup.

### Blobs

A script or a host tool can print more than the model reads: the model reads an excerpt of 4 000
characters, and a stream that fits in it has no file. For a longer one, mimlys keeps the whole text
in a blob:

- **One file for each stream**, named by its own id (the execution's record points to it).
- **Cleaned and redacted**, as the excerpt is, so that no secret is in it.
- **At most `[sandbox] output_bytes`** of a script's stream (1 MiB by default) and 4 MiB of a host
  tool's. A byte that is not text is stored as three, so a file can be up to three times that.
- **A file whose record a crash never wrote** is removed by the next command that writes.
- [`mimlys task output`](./cli.md) shows it.

### The registry

The registry holds the small files by which your runtimes find each other (see [Running several
tasks](../several-tasks.md)) and, on Linux and macOS, a daemon's socket. It is one directory for each user, not
one for each data directory:

- **On Linux, `$XDG_RUNTIME_DIR/mimlys`** when that variable names a directory. The system clears it when you
  log out.
- **Otherwise `run/` under the platform's default data directory:** `~/.local/share/mimlys/run`
  (or under `$XDG_DATA_HOME`) on Linux, `~/Library/Application Support/mimlys/run` on macOS,
  `%LOCALAPPDATA%\mimlys\run` on Windows.

So the registry is inside the data directory only when the data directory is the default one. It
does not move with `runtime.data_dir`. It holds an `.entry` file and a `.lock` file for each
execution slot or engine gate that a runtime holds or waits for, a `.daemon` file and its `.lock`
for each daemon, `registry.lock`, and a daemon's socket (`d-<hash>.sock`). It holds no task content.

### The account an event names

An event that a person's session wrote names the operating-system account (`os_user`): the
name that the environment of the process gives, `USER`, else `USERNAME`, else `LOGNAME`, else
`unknown`. It records the account and does not authenticate it: only that account can change
those variables, and the store is its own.

## Seeing what is stored

```sh,tested,both-shells
mimlys status --storage
```

The command changes nothing and can run while another mimlys process runs. It shows:

- the data directory, the filesystem it is on, and whether that filesystem can share the blocks of
  a copy (see [Reflinks](#reflinks-how-a-copy-costs-nothing));
- the bytes by kind: working trees, snapshot objects that one task uses and those that several
  share, blobs, interpreters, the database and its log, and temporary files; and their total;
- a line for the snapshot manifests that could not be read, and for the records that hold a word a
  newer release wrote: their bytes are not in the sums;
- the demos that were stopped and left, and the demos that were kept, each with its path and size,
  outside the sums;
- the ten tasks that hold the most, with their state, their age (since they last changed) and what
  deleting each would free. `--json` lists every task, not only the first ten.

The sizes of working trees, snapshot objects and blobs are taken from what mimlys recorded, not
from walking the disk, so the command is quick on a large store. A working tree is counted as of
its task's latest snapshot: a file written into it since is not in the number.

Only temporary files
(`tmp/` and each task's `workspaces/<task>/tmp`), the interpreters and the database files are
measured on disk. The sizes are bytes of content, not disk blocks; the disk usage your system reports for
the same directory is larger by the unused part of each block, and a copy that shares blocks counts
once on disk but fully here. The log, the registry and the demos are not in the sums.

## Reflinks: how a copy costs nothing

Each task works on a private copy of your project. Where the filesystem can share blocks between a
file and its copy (a reflink), the copy takes no extra space until a file changes; elsewhere it is
a full copy. mimlys copies each file through the operating system where it can, so the sharing is
the filesystem's doing. `status --storage` names the filesystem and says whether it can:

| Filesystem | Can share blocks | `status --storage` says |
|---|---|---|
| Btrfs, bcachefs (Linux) | yes | `yes` |
| XFS (Linux) | yes when it was made with `reflink=1`, which `mkfs.xfs` does by default since xfsprogs 5.1 | `unknown` |
| ZFS (Linux) | depends on the version and its settings | `unknown` |
| ext4, tmpfs, f2fs (Linux) | no | `no` |
| APFS (macOS) | yes | `yes` |
| HFS+, FAT, exFAT (macOS) | no | `no` |
| ReFS, including a Dev Drive (Windows) | yes | `yes` |
| NTFS (Windows) | no | `no` |
| Network filesystems (NFS, SMB) | no | `no` |
| Overlay, FUSE, anything else | depends | `unknown` |

It judges from the filesystem's type and does not write a test file to find out; where the type
cannot be told, it says that the filesystem is not known on this platform, with `unknown`. A place
that says `no` is not a problem, only larger: size the disk for one copy of your project per task
you keep, and one more copy, in the snapshot store, for each project you work on.

## What grows, and what does not

- **Working trees** grow with the number of tasks you keep, by the size of the
  project each. A finished task keeps its tree until you delete the task.
- **Snapshot objects** hold one copy of each project content a task started from, and grow with what
  tasks write. Two tasks that start from the same project share the objects they have in common.
- **The database** grows with every event. Deleting a task keeps its events
  (the audit) unless you ask for `--audit`; and the file does not shrink when
  rows go, because the freed space is reused by later rows. mimlys does not
  compact it.
- **Blobs** exist only for a stream that printed more than 4 000 characters ([above](#blobs)). A task
  that runs a noisy tool again and again holds one for each run. They go with the task, and
  `status --storage` counts them.
- **Temporary files and interpreters** are small beside the others.
- **The daemon's log** is bounded: 10 MiB for each of six files.

## Reclaiming space

The examples on this page use the scripted model, so that they run anywhere; with a model of your
own the same commands apply. Make a folder with one file that has a spelling mistake, a script of
decisions that stands in for the model (one decision per step, the first a plan), and a
configuration of its own that points at both and keeps its tasks in that folder:

On Linux and macOS:

```sh,tested
mkdir -p mimlys-tryout/project
printf 'Hello, wrold!\n' > mimlys-tryout/project/greeting.txt
cat > mimlys-tryout/script.json <<'EOF'
[
  {"decision": "plan", "steps": ["read the file", "fix it"]},
  {"decision": "act", "tool": "read_file", "arguments": {"path": "greeting.txt"}},
  {"decision": "act", "tool": "write_file", "arguments": {"path": "greeting.txt", "content": "Hello, world!\n"}, "reason": "fix the spelling"},
  {"decision": "complete", "summary": "done"}
]
EOF
cat > mimlys-tryout/try.toml <<EOF
config_version = 2

[runtime]
data_dir = "$PWD/mimlys-tryout/data"

[backends.default]
kind = "fake"
script = "$PWD/mimlys-tryout/script.json"
EOF
config=mimlys-tryout/try.toml
```

On Windows:

```powershell,tested
New-Item -ItemType Directory -Force mimlys-tryout\project | Out-Null
[System.IO.File]::WriteAllText("$PWD\mimlys-tryout\project\greeting.txt", "Hello, wrold!`n")
@'
[
  {"decision": "plan", "steps": ["read the file", "fix it"]},
  {"decision": "act", "tool": "read_file", "arguments": {"path": "greeting.txt"}},
  {"decision": "act", "tool": "write_file", "arguments": {"path": "greeting.txt", "content": "Hello, world!\n"}, "reason": "fix the spelling"},
  {"decision": "complete", "summary": "done"}
]
'@ | Set-Content -Encoding ascii mimlys-tryout\script.json
@"
config_version = 2

[runtime]
data_dir = '$PWD\mimlys-tryout\data'

[backends.default]
kind = "fake"
script = '$PWD\mimlys-tryout\script.json'
"@ | Set-Content -Encoding ascii mimlys-tryout\try.toml
$config = 'mimlys-tryout\try.toml'
```

Run a task, and find it (this folder holds one):

On Linux and macOS:

```sh,tested
mimlys --config "$config" run "fix the spelling in greeting.txt" --scope mimlys-tryout/project
task=$(mimlys --config "$config" --json task list | grep -o '"task_id":"[^"]*"' | head -n 1 | cut -d'"' -f4)
```

On Windows:

```powershell,tested
mimlys --config $config run "fix the spelling in greeting.txt" --scope mimlys-tryout\project
$task = @(mimlys --config $config --json task list | ConvertFrom-Json | ForEach-Object { $_ })[0].task_id
```

Then look, and choose how much to remove. Each line that removes something has `--yes`, which
answers for you; without it the command lists what it would remove and asks first (and, without a
terminal, removes nothing):

```sh,tested,both-shells
mimlys --config "$config" status --storage
mimlys --config "$config" task prune --older-than 7d --yes
mimlys --config "$config" task prune --state cancelled,failed --yes
mimlys --config "$config" task delete "$task" --yes
```

This task is a few minutes old and `completed`, so both `prune` lines find nothing to remove, and
`task delete` removes it.

- `mimlys task prune` lists the finished tasks that match (`--state` takes
  `completed`, `failed`, `cancelled`; `--older-than` takes `30s`, `15m`, `2h`,
  `1d`, counted from the task's last change) with what each frees and the
  total, asks once, then deletes them one at a time through the same path as
  `task delete`, saying what each freed. Without a terminal it deletes nothing
  unless you add `--yes`.
- It never touches a task that has not finished, and it keeps a task whose
  promotion you can still reverse, listing it as `kept: promotion reversible`:
  deleting that task would delete the backup `rollback --promotion` needs.
  Reverse the promotion, or delete the task yourself with `task delete`, to
  let it go. A task whose promotion failed and could not restore the project
  from its backup is kept the same way: its backup is the only way back.
- It keeps the audit (the tasks' events) unless you add `--audit`.
- It also lists, with the tasks, each directory of `workspaces` that no task
  refers to, as `no task: left by a refused creation`, with what it holds,
  and removes it under the same confirmation. A creation that was killed before it was
  recorded leaves such a copy of your project (a task is recorded whole, with the snapshot it
  starts from, in one write); it stays until you run `task prune`.
  The filters (`--state`, `--older-than`) do not apply to them; a directory
  whose name is not a task's, and a link, are left alone.
- If one deletion fails, prune stops there, says which task failed and why, and
  names the tasks it did not touch.
- A deletion lists its files in a journal (`snapshots/deleting/<task>.json`) before the rows go and
  then tries every removal (a read-only directory, such as a Go module cache, is made
  writable first). A file that cannot be removed is named by its path, and the
  message says that the task is deleted all the same: `task <id> is deleted; N
  path(s) could not be removed and are left to the next start: …`. The exit
  code is 1, because files remain, and the next command that writes finishes
  the removal. `task prune` counts such a task as deleted, goes on, and finishes
  with exit code 1 and the paths in its report.
- `mimlys task delete <task>` removes one finished task, after showing what
  will go and asking.

## Going back to an older release

A newer mimlys can write words that an older one does not have: a kind of wait, a reason for a
halt, an event. A mimlys that has the rule below handles such a word as follows:

- **It reads it.** A command that only reads (`events`, `task show`,
  `task list`, `metrics`, `status`, `task output`, `status --storage`) shows such a
  word as it was written, by its name and with the fields of its record, marked
  `(unknown to this release)`, and goes on: a listing never fails for it, and neither
  does `task show` of the task that holds it. `--json` keeps the record as written
  and adds the key `unknown_to_this_release` to the object that holds the word (see
  [Command line](./cli.md#words-a-newer-release-wrote)).
- **It refuses to act on it.** A command that would change or run such a task
  (`task resume`, `pause`, `cancel`, `delete`, `approve`, `reject`, `answer`,
  `grant`, `revoke`, `rollback`, `promote`, and `--from-task` of a new task) is
  refused with error kind `state`, naming the word and saying that the release of
  mimlys that wrote it is needed, before it asks anything, contacts a backend or
  writes a row. The task is as it was. `task prune` leaves such a task alone and says
  so, and deletes the others.
- **The start leaves it as it is.** A command that writes recovers the tasks it finds
  running and expires what has expired; it does neither for a task that holds such a
  word, and says so once for each task, on standard error. It never halts, rewrites or
  recovers it, and the start does not fail. Run the release that wrote the word to
  go on with the task; nothing is lost by waiting.

A store that holds no such word reads exactly as it did: no marker appears anywhere.

**Which releases have the rule, and what each one does with the store that the release after it
wrote,** is in [Upgrading](../upgrading.md): each release's "Going back" says what to do first.
To read a store that a newer release wrote, use release 0.13 or later; to go on with its tasks, use the release that wrote them.
