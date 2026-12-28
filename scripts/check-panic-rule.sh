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
#     that was caught is not raised again);
#   - the other ways a `std` lock's poison is met (handoff 020b-3): `sync::TryLockError` and
#     `TryLockError::Poisoned` (`std::fs::TryLockError`, the file lock's, is not these),
#     `Mutex::get_mut`, `RwLock::get_mut`, `Mutex::into_inner`, `RwLock::into_inner` in a path, and
#     `.get_mut()` or `.into_inner()` whose `Result` is handled on the spot (`?`, `.unwrap()`,
#     `.expect(..)`, `.unwrap_or_else(..)`, `.map_err(..)`, `.ok()`);
#   - a FIELD whose type is a `std` `Mutex<..>` or `RwLock<..>` (a `tokio::` one is not) and whose own
#     doc comment has no `Lock: recovered.` or `Lock: ending.` line with a reason after it: the class
#     of every lock is said where the lock is, one line for each field (a comment above a group of
#     fields does not count, and neither does a comment that is not a doc comment); a type alias of
#     such a lock is held to the same.
# What it cannot see, there being no type checker: a `.try_lock()` or a `.get_mut()` whose result is
# bound and read later; a lock that is a `static`, a local or a parameter (not a field); a `Mutex`
# that is named by an alias or imported under another name; a bare `Mutex<` that is tokio's because
# of its `use` (the program has none: its tokio locks are written `tokio::sync::Mutex`).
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
    ("trylock", re.compile(r"\bsync::TryLockError\b|\bsync::\{[^}]*\bTryLockError\b|\bTryLockError::Poisoned\b"), "the poison of a lock met by hand (`sync::TryLockError`, `TryLockError::Poisoned`): take the lock through `mimlys_core::guard`"),  # CHECK:trylock
    ("lockpath", re.compile(r"\b(?:Mutex|RwLock)::(?:get_mut|into_inner)\b"), "`Mutex::get_mut` or `Mutex::into_inner` (the poison comes back in a `Result`): take the lock through `mimlys_core::guard`"),  # CHECK:lockpath
    ("lockresult", re.compile(r"\.\s*(?:get_mut|into_inner)\s*\(\s*\)\s*(?:\?|\.\s*(?:unwrap|expect|unwrap_or_else|unwrap_or_default|map_err|ok)\b)"), "`.get_mut()` or `.into_inner()` whose `Result` is handled on the spot: for a `Mutex` that is its poison met by hand; take the lock through `mimlys_core::guard`"),  # CHECK:lockresult
]

LOCK_TYPE = re.compile(r"(?<![\w])((?:\w+\s*::\s*)*)(?:Mutex|RwLock)\s*<")
LOCK_LINE = re.compile(r"^\s*(?:\*\*)?Lock:\s*(recovered|ending)\b")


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


ITEM_WORDS = {"fn", "mod", "impl", "use", "struct", "enum", "type", "trait", "static", "const", "macro_rules", "union", "extern", "unsafe", "async"}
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
        # an item (`fn`, `mod`, `impl`, ...) ends at its `;` or the `}` that closes its first `{`; a
        # field or an enum variant ends at its `,`; and none goes past the `}` of what holds it
        word = re.match(r"\s*(?:pub\s*(?:\([^)]*\))?\s*)?([A-Za-z_]\w*)", code[i:])
        field = not (word and word.group(1) in ITEM_WORDS)
        depth, j = 0, i
        while j < len(code):
            if code[j] in "{([":
                depth += 1
            elif code[j] in "})]":
                if depth == 0:  # the end of what holds the item: it is not the item's
                    break
                depth -= 1
                if depth == 0 and code[j] == "}" and not field:
                    j += 1
                    break
            elif code[j] == ";" and depth == 0:
                j += 1
                break
            elif code[j] == "," and depth == 0 and field:
                j += 1
                break
            j += 1
        for k in range(m.start(), j):
            if out[k] != "\n":
                out[k] = " "
    return "".join(out)


def match_close(code, i):
    """The index of the bracket that closes the one at `code[i]`, or -1."""
    pairs = {"{": "}", "(": ")", "[": "]"}
    stack = []
    for j in range(i, len(code)):
        c = code[j]
        if c in pairs:
            stack.append(pairs[c])
        elif c in "})]":
            if not stack or stack.pop() != c:
                return -1
            if not stack:
                return j
    return -1


def split_fields(code, a, b):
    """The (start, end) of each field of the body `code[a:b]`: split at the commas of its own depth."""
    out, depth, start, j = [], 0, a, a
    while j < b:
        two = code[j:j + 2]
        c = code[j]
        if two in ("->", "=>"):
            j += 2
            continue
        if c in "([{<":
            depth += 1
        elif c in ")]}>":
            depth -= 1
        elif c == "," and depth == 0:
            out.append((start, j))
            start = j + 1
        j += 1
    out.append((start, b))
    return [(x, y) for x, y in out if code[x:y].strip()]


def struct_bodies(code):
    """(open, close, whether the fields are named, where the item starts) of the bodies of structs,
    tuple structs and struct-like enum variants."""
    bodies = []
    for m in re.finditer(r"\bstruct\s+[A-Za-z_]\w*", code):
        j = m.end()
        if j < len(code) and code[j:].lstrip().startswith("<"):  # generics: to the matching `>`
            k = code.index("<", j)
            depth = 0
            while k < len(code):
                if code[k:k + 2] == "->":
                    k += 2
                    continue
                if code[k] == "<":
                    depth += 1
                elif code[k] == ">":
                    depth -= 1
                    if depth == 0:
                        break
                k += 1
            j = k + 1
        # a `where` clause or the body: the first `{`, `(` or `;`
        n = re.compile(r"[{(;]").search(code, j)
        if not n or code[n.start()] == ";":
            continue
        close = match_close(code, n.start())
        if close > 0:
            bodies.append((n.start() + 1, close, code[n.start()] == "{", m.start()))
    for m in re.finditer(r"\benum\s+[A-Za-z_]\w*", code):
        n = code.find("{", m.end())
        close = match_close(code, n) if n >= 0 else -1
        if close < 0:
            continue
        for a, b in split_fields(code, n + 1, close):
            seg = code[a:b]
            v = re.match(r"\s*(?:#\[[^\]]*\]\s*)*[A-Za-z_]\w*\s*\{", seg)
            if v:
                o = a + v.end() - 1
                c = match_close(code, o)
                if c > 0:
                    bodies.append((o + 1, c, True, o))
    return bodies


def doc_above(lines, line):
    """The `///` lines of the item that starts on the 1-based `line`: the ones directly above it, with
    its one-line attributes (`#[..]`) among them, and no other line."""
    doc = []
    k = line - 2
    while k >= 0:
        t = lines[k].strip()
        if t.startswith("///"):
            doc.insert(0, lines[k].lstrip()[3:])
        elif not (t.startswith("#[") and t.endswith("]")):
            break
        k -= 1
    return doc


def lock_fields(code, lines):
    """The fields of `std` lock types that have no `Lock: <class>. <why>` line in their own doc comment."""
    found = []
    for a, b, named, item in struct_bodies(code):
        fields = split_fields(code, a, b)
        for x, y in fields:
            seg = code[x:y]
            if not any(not t.group(1).replace(" ", "").startswith("tokio::") for t in LOCK_TYPE.finditer(seg)):
                continue
            bare = re.sub(r"#\[[^\]]*\]", lambda t: "".join(c if c == "\n" else " " for c in t.group(0)), seg)
            first = x + (len(bare) - len(bare.lstrip()))  # the field itself, past its attributes
            line = code.count("\n", 0, first) + 1
            nm = re.search(r"([A-Za-z_]\w*)\s*:(?!:)", re.sub(r"#\[[^\]]*\]", " ", seg)) if named else None
            name = nm.group(1) if nm else "(a field of a tuple)"
            doc = doc_above(lines, line)
            if not named and len(fields) == 1:  # a tuple struct of the one lock: its own doc is the field's
                doc = doc_above(lines, code.count("\n", 0, item) + 1) + doc
            ok, cls, why = False, "", ""
            for i, d in enumerate(doc):
                m = LOCK_LINE.match(d)
                if m:
                    cls = m.group(1)
                    why = (re.sub(r"^\s*(?:\*\*)?Lock:\s*(?:recovered|ending)\b\.?\**", "", d) + " " + " ".join(doc[i + 1:])).strip()
                    ok = re.search(r"[A-Za-z0-9]", why) is not None
            found.append((line, name, ok, cls, re.sub(r"\s+", " ", why)))
    return found


def lock_aliases(code, lines):
    """A lock named by a type alias is a lock field of whatever holds it: the alias says its class."""
    found = []
    for m in re.finditer(r"\btype\s+([A-Za-z_]\w*)[^=;{]*=([^;]*);", code):
        if not any(not t.group(1).replace(" ", "").startswith("tokio::") for t in LOCK_TYPE.finditer(m.group(2))):
            continue
        line = code.count("\n", 0, m.start()) + 1
        doc = doc_above(lines, line)
        ok, cls, why = False, "", ""
        for i, d in enumerate(doc):
            lm = LOCK_LINE.match(d)
            if lm:
                cls = lm.group(1)
                why = (re.sub(r"^\s*(?:\*\*)?Lock:\s*(?:recovered|ending)\b\.?\**", "", d) + " " + " ".join(doc[i + 1:])).strip()
                ok = re.search(r"[A-Za-z0-9]", why) is not None
        found.append((line, "type " + m.group(1), ok, cls, re.sub(r"\s+", " ", why)))
    return found


def lock_field_problems(rel, text, code):
    """The refusals for the lock fields and aliases of a file; the ones that are fine go to `fields_seen`."""
    lines = text.split("\n")
    found = lock_fields(code, lines)
    found += lock_aliases(code, lines)  # CHECK:lockalias
    out = []
    for line, field, said, cls, why in found:
        if not said:
            out.append(f"{rel}:{line}: the lock field `{field}` has no `Lock: recovered.` or `Lock: ending.` line, with its reason, in its own doc comment")
        fields_seen.append((rel, line, field, cls, why))
    return out


def is_production(rel):
    parts = rel.split("/")
    base = parts[-1]
    if "tests" in parts[:-1] or base == "tests.rs" or base.endswith("_tests.rs"):
        return False
    return rel not in NOT_PRODUCTION and rel != HELPER


problems = []
fields_seen = []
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
        text = open(path, encoding="utf-8").read()
        code = without_test_items(blank(text))
        problems.extend(lock_field_problems(rel, text, code))  # CHECK:lockfield
        for check, pattern, what in CHECKS:
            for m in pattern.finditer(code):
                line = code.count("\n", 0, m.start()) + 1
                problems.append(f"{rel}:{line}: {what}")
if os.environ.get("CHECK_PANIC_RULE_LIST"):  # the table of the fields, for a request's evidence
    for rel, line, field, cls, why in sorted(fields_seen):
        print(f"{rel}:{line}\t{field}\t{cls}\t{why}")
    sys.exit(0)
if problems:
    print("\n".join(sorted(set(problems))), file=sys.stderr)
    print(f"check-panic-rule: {len(set(problems))} place(s) outside the panic rule", file=sys.stderr)
    sys.exit(1)
print(f"ok: every lock of the program goes through the helpers, catch_unwind is only the containment's, and each of the {len(fields_seen)} lock fields and aliases says its class")
PYTHON
