#!/usr/bin/env bash
# The test of scripts/check-panic-rule.sh (RFC 020, Amendment 1; external design 20.1; handoff
# 020b-2).
#
#   scripts/test-check-panic-rule.sh [<script under test>]   the verdicts
#   scripts/test-check-panic-rule.sh --mutants               each check removed, and the item and
#                                                            the text readers weakened: the
#                                                            verdicts must then fail
#
# The fixtures are scripts/panic-rule-fixtures/<name>/: a root of its own (crates/<crate>/src/...)
# and the verdict in `expect`: `pass`, or `refuse: <text>`, a text that the refusal must contain
# (the file and the line it names, and what is wrong there). One verdict is printed for each
# fixture. A script that is refused where it should pass, passes where it should be refused, or
# refuses for another reason, fails here, and so does a mutant that changes nothing, does not
# parse, or no longer accepts the control (`pass-plain`).
#
# The refusals: a `.lock()` (alone, on its own line, with the poison recovered by hand, after a
# `#[cfg(test)] mod tests;` in the middle of a file, under `#[cfg(not(test))]`, in a second crate,
# in a file named as the helper's but not its path); the poison by hand (`is_poisoned`,
# `clear_poison`); `.read()` and `.write()` of a lock; a `Condvar` wait of each of its three
# forms; `catch_unwind` and `resume_unwind`; the other ways a poison is met (`sync::TryLockError`,
# `TryLockError::Poisoned`, `Mutex::get_mut`, `Mutex::into_inner`, a `.get_mut()` or `.into_inner()`
# whose `Result` is handled on the spot); a lock field or type alias without its `Lock: <class>.
# <why>` line (none, a plain comment, no reason, a group's comment, a tuple struct of two, an enum
# variant's field, the field after a test-only field); a lock after a test-only field.
# The passes: the helpers' own methods; a `#[cfg(test)]` module and a `#[cfg(any(test, ..))]`
# item; a file named `tests.rs` or `*_tests.rs` and a `tests` directory; comments and strings;
# the standard streams' `.lock()`, tokio's `.lock().await` and a child's `.wait()`; the helper's
# own file; lock fields that say their class (a doc comment, an attribute between, a multi-line
# type, a tuple, a variant, an alias, `tokio`'s), lock fields in test code, what is not a lock field,
# and a file lock (`std::fs::TryLockError`, `try_lock_shared`) with `get_mut` and `into_inner` of
# other types.
set -Eeuo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
mode=verdicts
under_test="$root/scripts/check-panic-rule.sh"
case "${1:-}" in
  --mutants) mode=mutants ;;
  '') ;;
  *) under_test="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")" ;;
esac
fixtures="$root/scripts/panic-rule-fixtures"

tmp="$(mktemp -d "${TMPDIR:-/tmp}/test-check-panic-rule.XXXXXX")"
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
for check in lock rwlock wait poison catch trylock lockpath lockresult lockfield lockalias; do
  sed "/# CHECK:$check\$/d" "$under_test" > "$tmp/mutant-$check.sh"
  judge "the $check check removed" "$tmp/mutant-$check.sh"
done
# Weakened: a `#[cfg(test)]` item hides the rest of the file, not only the item.
sed 's/for k in range(m.start(), j):/for k in range(m.start(), len(code)):/' "$under_test" > "$tmp/mutant-rest.sh"
judge 'a test attribute hides the rest of the file' "$tmp/mutant-rest.sh"
# Weakened: `#[cfg(not(test))]` is read as test code.
sed 's/(?:any\\s\*\\(\\s\*)?test\\b/(?:any\\s*\\(\\s*|not\\s*\\(\\s*)?test\\b/' "$under_test" > "$tmp/mutant-not.sh"
judge '`cfg(not(test))` read as test code' "$tmp/mutant-not.sh"
# Weakened: a lock field's line needs no reason after the class.
sed 's/ok = re.search(r"\[A-Za-z0-9\]", why) is not None/ok = True/' "$under_test" > "$tmp/mutant-reason.sh"
judge "a lock field's line needs no reason" "$tmp/mutant-reason.sh"
# Weakened: a plain comment (not a doc comment) above a field says its class.
sed 's#if t.startswith("///"):#if t.startswith("//"):#' "$under_test" > "$tmp/mutant-plain.sh"
judge "a plain comment above a field says its class" "$tmp/mutant-plain.sh"
# Weakened: the doc of a tuple struct is the field's of any tuple.
sed 's/if not named and len(fields) == 1:/if not named:/' "$under_test" > "$tmp/mutant-tuple.sh"
judge "the doc of a tuple struct is the field's, of two as of one" "$tmp/mutant-tuple.sh"
# Weakened: a tokio lock field is read as a std one.
sed 's/startswith("tokio::")/startswith("never::")/g' "$under_test" > "$tmp/mutant-tokio.sh"
judge 'a tokio lock field is read as a std lock' "$tmp/mutant-tokio.sh"
# Weakened: a test-only field (or variant) ends only where an item does, and hides what follows.
sed 's/ and field:$/ and False:/' "$under_test" > "$tmp/mutant-field.sh"
judge 'a test-only field hides what follows' "$tmp/mutant-field.sh"
# Weakened: comments and strings are read as code.
sed 's/without_test_items(blank(text))/without_test_items(text)/' "$under_test" > "$tmp/mutant-text.sh"
judge 'comments and strings read as code' "$tmp/mutant-text.sh"
# Weakened: the files of tests are production code.
sed 's/ or base == "tests.rs" or base.endswith("_tests.rs")//' "$under_test" > "$tmp/mutant-tests.sh"
judge 'a tests.rs file is production code' "$tmp/mutant-tests.sh"
# Weakened: the helper's exemption is any file named guard.rs.
sed 's#rel not in NOT_PRODUCTION and rel != HELPER#rel not in NOT_PRODUCTION and base != "guard.rs"#' "$under_test" > "$tmp/mutant-helper.sh"
judge "the helper's exemption is any guard.rs" "$tmp/mutant-helper.sh"
[ "$survived" -eq 0 ] || { echo "$survived mutant(s) survived" >&2; exit 1; }
echo 'every mutant was caught'
