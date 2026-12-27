#!/usr/bin/env bash
# The panic rule (RFC 020, Amendment 1; external design 20.1; handoff 020b-2), held mechanically.
# It needs no build.
#
#   scripts/check-panic-rule.sh [<root>]    <root> holds crates/*/src; the default is the repository
#
# In production code, it FAILS, naming the file and the line, on
#   - a `.lock()` that is not `mimlys_core::guard`'s (`.recovered()`, `.recovered_if(..)`,
#     `.ending()`), a `.read()` or `.write()` with no argument (a `RwLock`), a `Condvar` wait that
#     is not the helper's (`.wait(x)`, `.wait_timeout(..)`, `.wait_while(..)`,
#     `.wait_timeout_while(..)`);
#   - the poison handled by hand (`PoisonError`, `.is_poisoned()`, `.clear_poison()`): a lock's
#     poison is the helper's;
#   - `catch_unwind`, which only `mimlys_core::guard::contain` calls (`resume_unwind` too: a panic
#     that was caught is not raised again).
# `.lock()` of a standard stream (`stdin()`, `stdout()`, `stderr()`), `.lock().await` (tokio's lock,
# which does not poison) and `child.wait()` (no argument) are not locks of `std::sync`.
#
# Production code is the code of a crate's `src` that is not test code: a file under a `tests`
# directory, a file named `tests.rs` or `*_tests.rs`, the items under `#[cfg(test)]` and
# `#[cfg(any(test, ...))]` (the next item, to its end), and the test doubles and test programs
# that are not part of a release (listed below). Strings and comments are not read as code.
# The helper's own file is the one place that takes the locks and catches the panics.
# Its test, with fixtures, is scripts/test-check-panic-rule.sh, which also removes each check in
# turn. A check carries a marker at the end of its line (`# CHECK:<name>`) for that test.
set -euo pipefail

root="${1:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
exec python3 -I - "$root" <<'PYTHON'
import os
import re
import sys

root = sys.argv[1]

# The helper's file, and the files that are test doubles or test programs: they are compiled for
# the tests (`test-support`, `mock-server`, `test-server`, `test-bins`) and no release ships them.
HELPER = "crates/mimlys-core/src/guard.rs"
NOT_PRODUCTION = {
    "crates/mimlys-core/src/fake_admission.rs",
    "crates/mimlys-model/src/mock.rs",
    "crates/mimlys-mcp/src/testserver.rs",
    "crates/mimlys/src/bin/mimlys-probe-tool.rs",
    "crates/mimlys/src/bin/mimlys-testloop.rs",
}

# name, pattern, what is wrong: one line each, with the marker the test removes.
CHECKS = [
    ("lock", re.compile(r"(?<!\bstdin\(\))(?<!\bstdout\(\))(?<!\bstderr\(\))\.\s*lock\s*\(\s*\)(?!\s*\.\s*await)"), "a `.lock()` of a `std::sync` mutex: take it through `mimlys_core::guard` (`.recovered()` or `.ending()`)"),  # CHECK:lock
    ("rwlock", re.compile(r"\.\s*(?:read|write)\s*\(\s*\)"), "a `.read()` or `.write()` of a lock: there is no `RwLock` in the program; take a `Mutex` through `mimlys_core::guard`"),  # CHECK:rwlock
    ("wait", re.compile(r"\.\s*(?:wait\s*\(\s*[^\s)]|wait_timeout\s*\(|wait_while\s*\(|wait_timeout_while\s*\()"), "a `Condvar` wait that is not the helper's: use `wait_recovered`, `wait_timeout_while_recovered`, `wait_ending` or `wait_timeout_while_ending`"),  # CHECK:wait
    ("poison", re.compile(r"\bPoisonError\b|\.\s*is_poisoned\s*\(|\.\s*clear_poison\s*\("), "the poison of a lock handled by hand: it is `mimlys_core::guard`'s"),  # CHECK:poison
    ("catch", re.compile(r"\bcatch_unwind\b|\bresume_unwind\b"), "`catch_unwind` outside `mimlys_core::guard::contain`, the one containment"),  # CHECK:catch
]


def blank(text):
    """The code of `text`: comments, strings and character literals replaced by spaces, newlines kept."""
    out = []
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        two = text[i:i + 2]
        if two == "//":
            j = text.find("\n", i)
            j = n if j < 0 else j
            out.append(" " * (j - i))
            i = j
        elif two == "/*":
            depth, j = 1, i + 2
            while j < n and depth:
                if text[j:j + 2] == "/*":
                    depth, j = depth + 1, j + 2
                elif text[j:j + 2] == "*/":
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            out.append("".join(ch if ch == "\n" else " " for ch in text[i:j]))
            i = j
        elif c == "r" and re.match(r'r#*"', text[i:i + 8]) and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")):
            hashes = len(re.match(r"r(#*)", text[i:]).group(1))
            close = '"' + "#" * hashes
            j = text.find(close, i + 2 + hashes)
            j = n if j < 0 else j + len(close)
            out.append("".join(ch if ch == "\n" else " " for ch in text[i:j]))
            i = j
        elif c == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            j = min(j + 1, n)
            out.append("".join(ch if ch == "\n" else " " for ch in text[i:j]))
            i = j
        elif c == "'":
            m = re.match(r"'(?:\\.[^']*|[^\\'])'", text[i:])
            if m:
                out.append(" " * m.end())
                i += m.end()
            else:  # a lifetime
                out.append(c)
                i += 1
        else:
            out.append(c)
            i += 1
    return "".join(out)


TEST_ATTRIBUTE = re.compile(r"#\[\s*cfg\s*\(\s*(?:any\s*\(\s*)?test\b[^\]]*\]")


def without_test_items(code):
    """`code` with each item under `#[cfg(test)]` or `#[cfg(any(test, ..))]` replaced by spaces."""
    out = list(code)
    for m in TEST_ATTRIBUTE.finditer(code):
        i = m.end()
        # other attributes, then the item: to the first `;`, or the matching `}` of the first `{`
        while True:
            a = re.match(r"\s*#\[[^\]]*\]", code[i:])
            if not a:
                break
            i += a.end()
        depth, j = 0, i
        while j < len(code):
            if code[j] == "{":
                depth += 1
            elif code[j] == "}":
                depth -= 1
                if depth == 0:
                    j += 1
                    break
            elif code[j] == ";" and depth == 0:
                j += 1
                break
            j += 1
        for k in range(m.start(), j):
            if out[k] != "\n":
                out[k] = " "
    return "".join(out)


def is_production(rel):
    parts = rel.split("/")
    base = parts[-1]
    if "tests" in parts[:-1] or base == "tests.rs" or base.endswith("_tests.rs"):
        return False
    return rel not in NOT_PRODUCTION and rel != HELPER


problems = []
crates = os.path.join(root, "crates")
if not os.path.isdir(crates):
    print(f"check-panic-rule: no crates under {root}", file=sys.stderr)
    sys.exit(1)
for dirpath, _, names in sorted(os.walk(crates)):
    for name in sorted(names):
        path = os.path.join(dirpath, name)
        rel = os.path.relpath(path, root).replace(os.sep, "/")
        if not name.endswith(".rs") or "/src/" not in rel or not is_production(rel):
            continue
        code = without_test_items(blank(open(path, encoding="utf-8").read()))
        for check, pattern, what in CHECKS:
            for m in pattern.finditer(code):
                line = code.count("\n", 0, m.start()) + 1
                problems.append(f"{rel}:{line}: {what}")
if problems:
    print("\n".join(sorted(set(problems))), file=sys.stderr)
    print(f"check-panic-rule: {len(set(problems))} place(s) outside the panic rule", file=sys.stderr)
    sys.exit(1)
print("ok: every lock of the program goes through the helpers, and catch_unwind is only the containment's")
PYTHON
