#!/usr/bin/env bash
# The Rust items of the six crates are not covered by semantic versioning (external design 22.6;
# RFC 019 Amendment 2; handoff 019f). This check keeps that so, mechanically. It needs no build.
#
#   scripts/check-hidden.sh [<root>]      <root> holds crates/*/src; the default is the repository
#
# It reads each crates/*/src/lib.rs and FAILS, naming the file and the line, when
#   - an item at the root of the crate is `pub` (not `pub(crate)`, `pub(super)` or `pub(in ...)`)
#     and is not preceded by `#[doc(hidden)]`. Other attributes, comments and blank lines may stand
#     between the attribute and the item, but no other item: the attribute hides the item that
#     follows it, and no more;
#   - the crate's top-level documentation (`//!` lines) lacks the marker "Part of the mimlys
#     program, not a library.";
# and when the word `macro_export` appears anywhere in crates/*/src, whether as `#[macro_export]`
# or inside another attribute such as `#[cfg_attr(…, macro_export)]` (a macro exported by a crate
# is reachable from outside whatever the root says; a comment that names the word is refused too,
# and costs a reworded comment).
#
# Only the root needs the attribute: an item can be reached from outside only through the crate's
# root. The root's lines are read by their depth of brackets, so that the lines of a multi-line
# `pub use a::{ ... };` or of an attribute that spans lines are not taken for items of their own.
# Its test, with fixtures, is scripts/test-check-hidden.sh, which also removes each check in turn.
# A check carries a marker at the end of its line (`# CHECK:<name>`) for that test.
set -euo pipefail

root="${1:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
marker='Part of the mimlys program, not a library.'
shopt -s nullglob

libs=("$root"/crates/*/src/lib.rs)
if [ "${#libs[@]}" -eq 0 ]; then
  echo "check-hidden: no crates/*/src/lib.rs under $root" >&2
  exit 1
fi

problems=''
macros=''
for lib in "${libs[@]}"; do
  rel="${lib#"$root"/}"

  # The items at the root: each `pub` item must follow `#[doc(hidden)]`.
  items="$(awk -v file="$rel" '
    BEGIN { PUB = "^pub[[:space:]]"; depth = 0; hidden = 0 }
    {
      code = $0
      sub(/^[ \t]+/, "", code)
      stripped = code
      sub(/\/\/.*$/, "", stripped)
      gsub(/"([^"\\]|\\.)*"/, "", stripped)
      top = (depth == 0)
      rest = stripped
      if (top) {
        # the attributes at the start of the line (one line each); an item may follow them
        while (match(rest, /^#!?\[[^]]*\][ \t]*/)) {
          attr = substr(rest, 1, RLENGTH)
          if (attr ~ /^#\[doc\(hidden\)\]/) hidden = 1
          rest = substr(rest, RLENGTH + 1)
        }
        if (rest != "" && rest !~ /^#/) {
          if (rest ~ PUB && !hidden) printf "%s:%d: a public item at the root is not preceded by #[doc(hidden)]: %s\n", file, NR, code  # CHECK:hidden
          hidden = 0
        }
      }
      n = length(stripped)
      for (i = 1; i <= n; i++) {
        c = substr(stripped, i, 1)
        if (c == "{" || c == "(" || c == "[") depth++
        else if (c == "}" || c == ")" || c == "]") depth--
      }
    }
  ' "$lib")"
  problems+="$items"$'\n'

  # The statement that opens the crate's documentation.
  awk -v m="$marker" '/^\/\/!/ && index($0, m) { found = 1 } END { exit !found }' "$lib" || problems+="$rel: the top-level documentation (//!) lacks \"$marker\""$'\n'  # CHECK:marker
done

# No macro is exported, in any file of the crates.
macros="$(grep -rn 'macro_export' --include='*.rs' "$root"/crates/*/src 2>/dev/null | sed "s|^$root/||; s|\$|: macro_export exports a macro whatever the root hides|" || true)"  # CHECK:macro
problems+="$macros"

problems="$(printf '%s\n' "$problems" | sed '/^$/d')"
if [ -n "$problems" ]; then
  printf '%s\n' "$problems" >&2
  echo "check-hidden: refused (external design 22.6; docs/src/maintainers/repository-guards.md)" >&2
  exit 1
fi
echo "check-hidden: ${#libs[@]} crate roots: every public item hidden, every crate says it is part of the program, no exported macro"
