# Handoff 018g — The daemon's socket appears whole (a defect found on `main`)

**Status (2026-12-04): landed at `ded05e8`** (`.git-exclude/reviewed/handoff-018g/README.md`); **018g-2 landed at `6165bd2`** (`.git-exclude/reviewed/handoff-018g-2/README.md`); **018g-3 and 018g-4 landed together at `9b480fd`** (`.git-exclude/reviewed/handoff-018g-3/README.md`, `.git-exclude/reviewed/handoff-018g-4/README.md`). Nothing further is open in this handoff.

**Not a phase of RFC 018.** This is a defect of 0.14's daemon (RFC 014), found on `main` during 0.15. It ships in 0.15.

**Specification:**
- **REQ-SEC-016** (the daemon's transport: a socket of mode 0600, checked by both ends);
- **REQ-CLI-008** (two commands at once leave one daemon);
- **external design §19**, the Unix transport, amended at `a8a214f`: "The socket appears at its path whole".

**Embargo:** none. It is not a way past a boundary: the socket's directory is the user's own, mode 0700, checked by both ends, so no other user can reach the socket in the window. It is a fault of correctness, and its message misleads.

**Independent of 018b-6, 018d-6 and 018e-2.**

## What was seen

- **Where:** `main` at `fcd2497`, CI run 46997119172, job "check (macos-latest)".
- **What failed:** `req_cli_008_two_clients_at_once_leave_one_daemon_and_both_go_through_it` (`crates/mimlys/tests/daemon_on_demand.rs:233`).
- **What one client printed:**

  ```text
  {"error":{"detail":{"path":".../run/d-56c83d4aa149.sock","reason":"untrusted_place"},"kind":"denied","message":".../d-56c83d4aa149.sock: the socket has mode 0755, not the 0600 the daemon's socket needs; mimlys will not use it, and nothing was sent or read: remove the file (the daemon makes it again when it starts), then run the command again"}}
  ```

- **Later runs:** `main`'s runs at `b98ba4e` and `c67c855` passed the same test.

## Today

As read on `main` at `a8a214f`; check it.

- **`daemon/server.rs`, `bind`:**
  1. `UnixListener::bind(&path)`;
  2. then `set_permissions(&path, 0600)`;
  3. then `check_socket_file`.

  Between steps 1 and 2, the socket is at its final path with the mode the umask gave it (0755 under umask 022).
- **`daemon/connect.rs`, `locate`:** a client that finds a socket at the path checks it. In that window it refuses with `denied`, `untrusted_place`.
- **Its advice is wrong for this case:** "remove the file". Removing a starting daemon's socket leaves that daemon running and unreachable. The two-clients test makes the race likely on purpose; a user who starts two commands at once meets it by chance.
- **Linux has the same code.** macOS showed it first.

## Items

1. **Bind under a temporary name, then rename** (§19):
   - **The temporary name:** `n-<hash>.sock`, beside `d-<hash>.sock` in the same directory, and of the same length. The platform's path limit, already checked for the final name, then holds for it too.
   - **The order:**
     1. bind at the temporary name;
     2. set mode 0600;
     3. `check_socket_file` on it;
     4. `rename` to the final name.

     The socket is never at the final path in another mode.
   - **A file left at the temporary name** by a daemon that was killed is removed, under the store's lock, as the stale final socket is today.
   - **If a step fails,** the temporary file is removed, and the daemon fails as today, saying which step.
   - **What the daemon removes when it ends** is unchanged: the final path.
2. **The rename keeps the socket reachable.** A Unix socket stays bound to its file when the file is renamed. Show it on Linux and macOS: a client connects through the final name after the rename.
3. **Windows is unchanged.** The named pipe is created as its first instance, with its DACL, in one call. Say so in the request after reading `pipe.rs`; change nothing.
4. **The client's refusal stays.** After item 1, a socket of another mode at the final path is never the daemon's own in the making, so `untrusted_place` is right for it.

## Tests

- **The socket is never seen at the final path in another mode.** A timing race is not a test, so make the window long:
  - a test-only pause between the bind and the rename, through a test seam of the kind `daemon/command.rs` already has (`MIMLYS_ON_DEMAND_SPAWN_AT_MS`, `MIMLYS_DAEMON_START_FAILS`). Name it, and honour it in a debug build only, as those are;
  - during the pause, the test finds:
    - no socket at the final path;
    - the temporary one at mode 0600;
  - after the rename, it finds the final one at mode 0600, and connects.
- **A stale temporary file** is removed by the next daemon, which then starts.
- **The two-clients test, repeated:** run it 50 times on macOS and on Linux in a throwaway PR, at the base and at your head. Give the counts. The base is expected to fail some of the time, and the head never. Close the throwaway when its counts are in the request.

## Mutations

1. **The mode set after the rename** (today's order): the pause test fails.
2. **The stale temporary file not removed:** its test fails.

## Return

- **The review request** at `.git-exclude/review-requests/018g-the-socket-appears-whole/README.md`, citing REQ-SEC-016, REQ-CLI-008 and §19.
- **What it holds:** the two repeated runs, the mutations, and CI's run, with every skip against its baseline (28, 28, 21, 25; 0, 0, 0, 2; 0, 0, 0, 2).
- **A CHANGELOG entry** under `### Fixed`: two commands started at once could find the daemon's socket before its mode was set, refuse it, and advise removing it.
- **Every commit is signed off** (`git commit -s`).

## After review: 018g-2

**Status (2026-12-05): done** (landed at `6165bd2`). Items 5 and 6 were added on 2026-12-04, after `main` went red at `800d8d6`. One PR, on `main` at or after the commit that carries this section. §19 is amended first: the look before the rename; "A dead daemon"; `daemon stop`; and the table's row.

1. **A client removes a dead daemon's socket only while it holds the store's lock** (018g's question 3).
   - **Today:** `connect.rs`, `reach` with `remove_dead`, probes the lock, then removes the socket. A daemon that took the lock and placed its socket in between would lose it.
   - **Needed:**
     - an embedded command that writes removes the stale socket after it has taken the store's lock (it takes the lock anyway);
     - a command that takes no lock leaves the socket;
     - `daemon not running` is still said once per command.
   - **Name the commands that pass `remove_dead` today,** and say what each does now.
2. **The daemon's own removal of a stale socket is tested** (the lead's mutation survived).
   - **The finding:** with `bind`'s removal of a stale socket at the final path taken out, all 69 daemon tests passed, because a client had always removed it first.
   - **After item 1:** `daemon start` over a killed daemon's socket reaches the daemon's removal.
   - **The test:** kill a daemon (SIGKILL), leaving `d-<hash>.sock`; `daemon start` succeeds, and one socket is left, mode 0600.
3. **`daemon stop` says the daemon stopped only when the store's lock is free** (018g's question 2, confirmed in the code).
   - **Today:** `stop_daemon`, `daemon/command.rs`, leaves its wait for the lock when LIM-O23 passes, and reports `running: false` either way. Meanwhile the loser of two on-demand starts, which waits LIM-O3 for the lock, can take the store a moment after the first daemon ends, and serve.
   - **Needed:**
     - when the stopped daemon has ended and another holds the store, `daemon stop` stops that one too, and names both pids, in text and in `--json`;
     - if the store is still held when the wait ends, the command fails (`unavailable`), naming the holder's pid when it can be read, and does not say `running: false`.
   - **Say whether a better cure exists at the source:** a waiting daemon that gets the lock only after the daemon it waited on has ended. If one does, propose it as a question; do not build it.
4. **Question 1 (the look before the rename):** accepted, and written into §19, the open instant included. No change.
5. **A peer whose credentials cannot be read, because it closed, reads on macOS as on Linux** (added 2026-12-04: `main` at `800d8d6` was red; §19, "Reading its credentials, too").
   - **What was seen:** CI run 47311129001, `check (macos-latest)`. `daemon_lifecycle::req_sec_016_the_daemon_refuses_a_peer_of_another_user` failed: `the daemon's socket cannot be used: reading the daemon's credentials failed (not connected)`. The re-run of the job passed.
   - **The cause** (the lead's reading, and the architect's; check it): the daemon refuses the client and closes. On macOS, reading the credentials of a peer that has closed answers `ENOTCONN`, which `is_peer_gone` (`daemon/socket.rs`) does not know. `EINVAL`, which it knows, is read as `Connected::Silent`, which differs from Linux too: there, the credentials are read, and the greeting meets the end of the stream ("did not greet").
   - **Needed:**
     - one event has one outcome on Linux and macOS. A daemon that accepted and closed without a word is "did not greet" on both, `unavailable`, and nothing is sent;
     - **measure, on macOS,** which call answers which code, for a peer that closed before and after `accept`. A peer that never accepted (a daemon ending) may rightly stay `Silent`: say which events each code stands for, from the measurement, before you choose;
     - the message never says `not connected`.
   - **The test:** with the daemon's refusal made slow or fast through a debug-build seam, the client meets the closed peer before reading its credentials, and the outcome is the same as on Linux. On Linux the same test passes unchanged.
6. **The tests wait for the final socket's name** (the lead's finding). `Env::sockets()` (`tests/daemon_lifecycle.rs`) matches any `.sock` file, so a wait on it can end at `n-<hash>.sock`, before the rename. Wait for `d-<hash>.sock`. Name every test that used it, and where else, if anywhere, a test matches `*.sock`.

**Tests:**
- **Item 1:** a unit test of `reach`. With the store's lock held by the test, a stale socket is not removed by a command that takes no lock.
- **Item 2:** as above.
- **Item 3:** two daemons, the second waiting for the lock through a test seam. `daemon stop` ends both, names both, and the store's lock is free when it returns. With the second held past the wait, the command fails, naming it.

**Mutations:**
1. the removal back before the lock is taken: item 1's test fails;
2. `bind`'s removal of a stale final socket taken out: item 2's test fails;
3. `stop_daemon` reporting `running: false` after its wait runs out: item 3's test fails;
4. `ENOTCONN` read as before (a socket said to be unusable): item 5's test fails on macOS.

**Return:** `.git-exclude/review-requests/018g-2-after-review/README.md`, with CI's skips against the baseline. A CHANGELOG line under `### Fixed` for item 3, and one for item 5: on macOS, a daemon that refused a client could be reported as a socket that cannot be used, saying `not connected`.

## After review: 018g-3

**Status (2026-12-05): done,** landed with 018g-4 at `9b480fd`. One PR, on `main` at or after the commit that carries this section. **Specification**, amended first:
- §19, on-demand start: "A daemon that finds the store held by a daemon exits at once", and "A daemon met while it ends";
- §19, `daemon stop`: "The wait has one bound", a `stop` that finds no daemon answering, and `toolchain revoke --all`;
- §18: `daemon stop` and `daemon restart` among the commands with a report of their own;
- REQ-CLI-008: who removes a stale socket, and when `stop` reports a stop.

1. **The cure at the source** (018g-2's question, accepted). A daemon that finds the store's lock held by a daemon (the holder's record matches a daemon's record in the registry) exits at once, naming it; its client connects to the holder. A holder that is no daemon is waited for, LIM-O3, as today. A lock taken for an instant by a reader's probe is retried briefly, and not taken for a daemon's: say how long, and why that is enough.
   - **Then say what 018g-2's settle time** (LIM-O3 + 100 ms after each `stop`) still guards. If nothing, remove it, and `daemon stop` is 1.1 s faster again. If something, keep it and name what.
2. **`daemon stop` has one bound** (the lead's finding in 018g-2): LIM-O23 from the first daemon's answer, not counted again for each daemon it stops. Under `on_demand`, commands that keep coming cannot keep a `stop` going. A daemon that holds the store when the bound is reached is named, and the command fails, as in 018g-2.
3. **A `daemon stop` that finds no daemon answering while a daemon holds the store** (018g-2's question 2) fails the same way, naming it. A store held by an embedded command is no daemon: `stop` says that no daemon runs, and names the command's pid.
4. **`toolchain revoke --all`** (Windows, 018g-2's question 3) stops the daemon through the same wait, and reports its outcome in the same words and fields.
5. **A daemon met while it ends.** Since 018g-2, a daemon that closed without a word is "did not greet", on Linux and macOS alike. A command that meets a daemon as it ends (its idle exit, or a `stop`) must not fail for that. It runs as it would have with no daemon: embedded under `manual`, or it starts one under `on_demand`.
   - **Measure first,** on Linux and macOS: in what order a daemon ending closes its listener, removes its socket and releases the store's lock, and which of 018g-2's events a client can meet in each window.
   - **Then choose** how the client tells the two apart: a daemon that refused the client (it holds the store) from one that is ending (the store is free, or is freed within a short wait). A refusal must stay "did not greet", and 018g-2's three tests of item 5 must still pass. If no clean rule exists, say so as a question, and change nothing.
6. **Tests the lead's mutations asked for:**
   - **which line is said** of a dead daemon's socket: `this command runs embedded` for an embedded command, and not under `on_demand` or `--detach`;
   - **`init` removes a dead daemon's socket** after taking the lock.

**Not needed:** a test of a stop that stops a daemon twice. It needs a daemon that still answers after its answer to `stop`, and no seam makes one. 018g-2's `Stopped::add` test covers the merged task lists.

**Tests:** a unit test of each rule of items 1 to 4, on the fake clock of `stop_wait` where it applies. For item 1, an integration test: two on-demand starts at once, with the first daemon stopped while the second would have waited. The second has exited, and the lock is free when `stop` returns, with no settle time if item 1 removes it. For item 5, a test per event that the measurement shows a client can meet.

**Mutations:**
1. a daemon that finds a daemon holding the store waits, as before: item 1's test fails;
2. the bound counted again for each daemon stopped: item 2's test fails;
3. a `stop` with no daemon answering and the store held by a daemon reports `running: false`: item 3's test fails;
4. a daemon met while it ends read as "did not greet": item 5's test fails.

**Return:** `.git-exclude/review-requests/018g-3-after-review/README.md`, with CI's skips against the baseline. A CHANGELOG line under `### Fixed` for items 2 and 5; item 1 amends 018g-2's entry for `daemon stop` if the settle time goes. Every commit is signed off (`git commit -s`).

## After review: 018g-4

**Status (2026-12-05): done** (landed at `9b480fd`). On PR #288, after 018g-3's commits. **First rebase onto `main`** once Wasmtime 50.0.4 has landed there (the architect's PR #291), so that the audit job passes. 018g-3 and 018g-4 land together. §19 is amended first: "A daemon met while it ends", "What a command says when the daemon goes away under it", "What reports, never waits", and the Windows limit.

1. **Measure side by side, before anything else** (the lead's item 4). In one job, on one machine, run the "four commands beside `daemon stop`, `on_demand`" scenario at `main` and at the head, interleaved, 100 rounds each, on Linux and macOS. Count:
   - the rounds that left more tasks than successful commands;
   - each kind of failure.

   **If the head leaves more such rounds than `main`,** find why, and fix it before anything below. Give the counts, and the logs of three such rounds.
2. **The record goes last** (the lead's item 1, confirmed in the code). `serve` drops the registry record after `app.close()`, but the store's lock goes only when the app is dropped, later. In that moment the store reads as held by no daemon. Release the store first, then the record. Give a test with a seam at that moment: a second daemon started there names the first and exits; it does not wait LIM-O3.
3. **What reports, never waits** (018g-3's decision 3, not accepted). `status` and `daemon status` beside a daemon that holds the store and does not answer look once (LIM-O14) and say so at once. They name it, as starting or ending, with its pid, in text and in `--json`. Two minutes for a status is not a status. Decision 2 (a command that would act waits up to LIM-O23, saying so) is accepted.
4. **What a command says when the daemon goes away under it** (questions 1 and 2, decided; §19). Do not add marks, a timing rule or a transport fallback. Instead:
   - **Nothing was sent** (the transport never wrote the request): under `manual`, run as with no daemon. Under `on_demand`, if the daemon it started is gone before it greeted (a `daemon stop` in progress), fail `unavailable`, with the reason `not_sent`, saying that nothing was done and that it can be run again.
   - **Sent, and its answer lost:** fail `unavailable`, with the reason `answer_lost`, saying that the request may have taken effect, and naming the command that shows whether it did. Never run it again by itself.

   Say which of the transport's paths can tell "not sent" from "sent". The request's id and its one resend after a broken connection stay as they are.
5. **Tests the lead asked for:** on Windows, the text of `toolchain revoke --all` with the store held: it does not say "daemon stopped".
6. **The words.** The CHANGELOG, `cli.md` and `running-as-a-daemon.md` say what §19 now says. In particular, a command beside a `daemon stop` can fail, and says whether it acted.

**Answered:**
- **Decisions 1, 2, 4 to 8:** accepted.
- **Decision 3:** not accepted (item 3).
- **The settle time kept:** accepted, for the reasons given.
- **Question 3 (Windows, the first look at a closing pipe):** not in 0.15. §19 names it as a known limit.
- **The two surviving mutations of the look-again rule:** accepted as equivalent in every order a test can force.
- **The registry record of another version, and the directory check of the early record:** left, as the lead says.

**Tests:**
- item 1's counts;
- item 2's seam test;
- item 3: a unit test of each report, and an integration test with a daemon held at the store that answers nothing. `daemon status` returns within LIM-O14 plus a second;
- item 4: one test per reason, forced by a seam on each side of the write;
- item 5.

**Mutations:**
1. the record dropped before the store: item 2's test fails;
2. `daemon status` waiting as before: item 3's test fails;
3. a lost answer reported as `not_sent`: item 4's test fails;
4. a request not sent, under `manual`, failing instead of running embedded: item 4's test fails.

**Return:** `.git-exclude/review-requests/018g-4-after-review/README.md`, covering 018g-3 and 018g-4 together, with CI's skips against the baseline. Every commit is signed off (`git commit -s`).
