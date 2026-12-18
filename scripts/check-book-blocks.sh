#!/usr/bin/env bash
# The check of the command blocks in the book's pages (REQ-ENG-009; external design 22.3;
# RFC 018 decision 8; RFC 019 decision 5; handoff 019c, item 1).
#
#   scripts/check-book-blocks.sh [--root DIR]
#
# Run from anywhere; DIR is the repository (default: the one this script is in; a different one is
# for trying the check on pages of its own). The pages are README.md, docs/src/introduction.md and
# every page that docs/src/SUMMARY.md links, in every part (from 0.16; through 0.15, the pages for
# new users only).
#
# This is the entry only. The check is a Rust program, crates/mimlys/tests/book_check.rs, which
# reads the pages with the Markdown parser mdbook renders with (pulldown-cmark, a dev-dependency of
# crates/mimlys, never a dependency of a published crate), and with the very code the runner
# (tests/book_blocks.rs) and the guard (tests/book_guard.rs) read them with: crates/mimlys/tests/book/.
# So the check, the runner and the guard cannot disagree on what a block is. Its rules, and why,
# are external design 22.3; the fixtures of each refusal are scripts/book-blocks-fixtures/, and
# scripts/test-check-book-blocks.sh runs them.
#
# It prints a `FAIL: <page>:<line>: <reason>` line on standard error for each rule a page does not
# follow and exits 1; otherwise it prints, last, `ok: <n> pages, <n> command blocks (...), ...`.
# The language lists it allows are in crates/mimlys/tests/book/mod.rs (`COMMAND_LANGUAGES`,
# `OUTPUT_LANGUAGES`); a new one is added there on purpose, with its fixture
# scripts/book-blocks-fixtures/allowed-<name>.md.
set -Eeuo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [ "${1:-}" = "--root" ]; then
  [ -n "${2:-}" ] || { echo "usage: scripts/check-book-blocks.sh [--root DIR]" >&2; exit 2; }
  dir="$(cd "$2" && pwd)"
  shift 2
  [ "$#" -eq 0 ] || { echo "usage: scripts/check-book-blocks.sh [--root DIR]" >&2; exit 2; }
elif [ "$#" -ne 0 ]; then
  echo "usage: scripts/check-book-blocks.sh [--root DIR]" >&2
  exit 2
else
  dir="$root"
fi
cd "$root"
code=0
cargo test --quiet --locked -p mimlys --test book_check -- --root "$dir" || code=$?
# A test target that fails is cargo's 101; the check's own refusal is 1.
[ "$code" -ne 101 ] || code=1
exit "$code"
