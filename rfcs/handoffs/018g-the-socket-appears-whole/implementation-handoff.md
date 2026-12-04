# Handoff 018g — The daemon's socket appears whole (a defect found on `main`)

**Status (2026-12-04): landed at `ded05e8`** (`.git-exclude/reviewed/handoff-018g/README.md`); **018g-2 is ready** (below).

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

**Status (2026-12-04): ready;** items 5 and 6 were added the same day, after `main` went red at `800d8d6`. One PR, on `main` at or after the commit that carries this section. §19 is amended first: the look before the rename; "A dead daemon"; `daemon stop`; and the table's row.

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
