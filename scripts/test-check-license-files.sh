#!/usr/bin/env bash
# The test of scripts/check-license-files.sh (RFC 021, decision 13; handoff 021c).
#
#   scripts/test-check-license-files.sh [<script under test>]   the verdicts
#   scripts/test-check-license-files.sh --mutants               each check removed: the verdicts
#                                                               must then fail
#
# The fixtures are scripts/license-fixtures/<name>/: a root of its own (LICENSE, NOTICE and
# crates/<crate>/...) and the verdict in `expect`: `pass`, or `refuse: <text>`, a text that the
# refusal must contain (the crate and the file it names). One verdict is printed for each fixture.
# A script that is refused where it should pass, passes where it should be refused, or refuses for
# another reason, fails here, and so does a mutant that changes nothing, does not parse, or no
# longer accepts the control (`pass-identical`).
#
# The refusals: a crate with no LICENSE; a crate with no NOTICE; a LICENSE that differs by a
# character; a NOTICE that differs by a final newline; a root with no NOTICE; no crate at all.
set -Eeuo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
mode=verdicts
under_test="$root/scripts/check-license-files.sh"
case "${1:-}" in
  --mutants) mode=mutants ;;
  '') ;;
  *) under_test="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")" ;;
esac
fixtures="$root/scripts/license-fixtures"

tmp="$(mktemp -d "${TMPDIR:-/tmp}/test-check-license-files.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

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

# ---- the mutants: a check removed, and the verdicts must fail ----
survived=0
judge() { # <what was done> <mutant script>
  local out
  if cmp -s "$under_test" "$2"; then
    echo "mutant $1: NOT made (the text it changes is not there)"
    survived=$((survived + 1))
    return
  fi
  out="$(suite "$2" 2>&1 || true)"
  if bash -n "$2" && printf '%s\n' "$out" | grep -q '^ok    pass-identical$' && printf '%s\n' "$out" | grep -q '^FAIL'; then
    echo "mutant $1: caught by"
    printf '%s\n' "$out" | grep '^FAIL' | sed 's/^FAIL  /  /' | cut -c1-160
  else
    echo "mutant $1: SURVIVED, or broke the script"
    printf '%s\n' "$out" | cut -c1-160
    survived=$((survived + 1))
  fi
}
sed 's|\[ ! -f "\$root/\$f" \]|false|' "$under_test" > "$tmp/mutant-root.sh"
judge 'the root'"'"'s files not required' "$tmp/mutant-root.sh"
sed 's|"\${#crates\[@\]}" -eq 0|"${#crates[@]}" -eq -1|' "$under_test" > "$tmp/mutant-crates.sh"
judge 'a root with no crate accepted' "$tmp/mutant-crates.sh"
sed 's|\[ ! -f "\$dir\$f" \]|false|' "$under_test" > "$tmp/mutant-present.sh"
judge 'a crate'"'"'s missing file accepted' "$tmp/mutant-present.sh"
sed 's|! cmp -s "\$dir\$f" "\$root/\$f"|false|' "$under_test" > "$tmp/mutant-same.sh"
judge 'a file that differs accepted' "$tmp/mutant-same.sh"
[ "$survived" -eq 0 ] || { echo "$survived mutant(s) survived" >&2; exit 1; }
echo 'every mutant was caught'
