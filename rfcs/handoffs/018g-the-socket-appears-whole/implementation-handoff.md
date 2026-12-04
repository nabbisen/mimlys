# Handoff 018g — The daemon's socket appears whole (a defect found on `main`)

**Status (2026-12-03): ready.**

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
