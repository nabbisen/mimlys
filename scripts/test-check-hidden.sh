#!/usr/bin/env bash
# The test of scripts/check-hidden.sh (external design 22.6; handoff 019f).
#
#   scripts/test-check-hidden.sh [<script under test>]   the verdicts
#   scripts/test-check-hidden.sh --mutants               each check removed, and the item pattern
#                                                        weakened to `pub mod`: the verdicts must
#                                                        then fail
#
# The fixtures are scripts/hidden-fixtures/<name>/: a root of its own (crates/<crate>/src/...) and
# the verdict in `expect`: `pass`, or `refuse: <text>`, a text that the refusal must contain (the
# file and the line it names, or the sentence about the documentation). One verdict is printed for
# each fixture. A script that is refused where it should pass, passes where it should be refused,
# or refuses for another reason, fails here, and so does a mutant that changes nothing, does not
# parse, or no longer accepts the control (`pass-plain`).
#
# The refusals: a `pub mod`, a `pub use` (on one line and on several), a `pub fn`, a `pub const`
# and a `pub struct` that follow no `#[doc(hidden)]`; an attribute that hides one item and not the
# next; another item between the attribute and the item; an item under `#[cfg]`, on its own line
# and on the attribute's; an item after a multi-line item; one crate of two; the statement missing,
# or only in a comment and in an item's documentation; a `#[macro_export]` in a module, or one inside a `cfg_attr`.
# The passes: an attribute and the item with `#[cfg]`, other attributes, comments, a documentation
# comment and blank lines between them; a multi-line `pub use`; `pub(crate)`, `pub(super)` and
# `pub(in ...)`; a `pub fn` inside a private module; an inner attribute that spans lines; an
# attribute and its item on one line.
set -Eeuo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
mode=verdicts
under_test="$root/scripts/check-hidden.sh"
case "${1:-}" in
  --mutants) mode=mutants ;;
  '') ;;
  *) under_test="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")" ;;
esac
fixtures="$root/scripts/hidden-fixtures"

tmp="$(mktemp -d "${TMPDIR:-/tmp}/test-check-hidden.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

failures=0
# <script> : one verdict for each fixture; "ok    <name>" or "FAIL  <name>: <why>"
suite() {
  local script="$1" dir name expect out rc want
  for dir in "$fixtures"/*/; do
    name="$(basename "$dir")"
    expect="$(head -n 1 "$dir/expect")"
    rc=0
    out="$(bash "$script" "$dir" 2>&1)" || rc=$?
    case "$expect" in
      pass)
        if [ "$rc" -eq 0 ]; then echo "ok    $name"; else echo "FAIL  $name: refused where it should pass: $(printf '%s' "$out" | head -n 1)"; fi
        ;;
      'refuse: '*)
        want="${expect#refuse: }"
        if [ "$rc" -eq 0 ]; then
          echo "FAIL  $name: passed where it should be refused ($want)"
        elif printf '%s\n' "$out" | grep -qF -- "$want"; then
          echo "ok    $name"
        else
          echo "FAIL  $name: refused, but not for \"$want\": $(printf '%s' "$out" | head -n 1)"
        fi
        ;;
      *) echo "FAIL  $name: its expect file says \"$expect\"" ;;
    esac
  done
}

if [ "$mode" = verdicts ]; then
  out="$(suite "$under_test")"
  printf '%s\n' "$out"
  failures="$(printf '%s\n' "$out" | grep -c '^FAIL' || true)"
  [ "$failures" -eq 0 ] || { echo "$failures verdict(s) failed" >&2; exit 1; }
  echo 'all verdicts as written'
  exit 0
fi

# ---- the mutants: a check removed or weakened, and the verdicts must fail ----
survived=0
judge() { # <what was done> <mutant script>
  local out
  if cmp -s "$under_test" "$2"; then
    echo "mutant $1: NOT made (the text it changes is not there)"
    survived=$((survived + 1))
    return
  fi
  out="$(suite "$2" 2>&1 || true)"
  if bash -n "$2" && printf '%s\n' "$out" | grep -q '^ok    pass-plain$' && printf '%s\n' "$out" | grep -q '^FAIL'; then
    echo "mutant $1: caught by"
    printf '%s\n' "$out" | grep '^FAIL' | sed 's/^FAIL  /  /' | cut -c1-160
  else
    echo "mutant $1: SURVIVED, or broke the script"
    printf '%s\n' "$out" | cut -c1-160
    survived=$((survived + 1))
  fi
}
for check in hidden marker macro; do
  sed "/# CHECK:$check\$/d" "$under_test" > "$tmp/mutant-$check.sh"
  judge "the $check check removed" "$tmp/mutant-$check.sh"
done
# Weakened: only `pub mod` is read as a public item (what an attribute on every module alone would
# satisfy): the fixtures with a `pub use`, a `pub fn`, a `pub const` must then fail.
sed 's/PUB = "^pub\[\[:space:\]\]"/PUB = "^pub[[:space:]]+mod[[:space:]]"/' "$under_test" > "$tmp/mutant-pub-mod.sh"
judge 'only "pub mod" read as an item' "$tmp/mutant-pub-mod.sh"
# Weakened: the attribute is taken to hide every item after it, not the next one only.
sed 's/          hidden = 0$/          hidden = hidden/' "$under_test" > "$tmp/mutant-sticky.sh"
judge 'the attribute hides every item after it' "$tmp/mutant-sticky.sh"
[ "$survived" -eq 0 ] || { echo "$survived mutant(s) survived" >&2; exit 1; }
echo 'every mutant was caught'
