#!/usr/bin/env bash
# The test of scripts/check-doc-rules.sh (RFC 021, decision 2, rule 11; handoff 021b).
#
#   scripts/test-check-doc-rules.sh [<script under test>]   the verdicts
#   scripts/test-check-doc-rules.sh --mutants               each check removed: the verdicts
#                                                           must then fail
#
# The fixtures are scripts/doc-rules-fixtures/<name>/: a root of its own (README.md,
# CONTRIBUTING.md, docs/src/..., and scripts/doc-rules-allow.txt where the fixture has an
# allow-list) and the verdict in `expect`: `pass`, or `refuse: <text>`, a text that the refusal
# must contain (the file and the line, or the rule it names). One verdict is printed for each
# fixture. A script that is refused where it should pass, passes where it should be refused, or
# refuses for another reason, fails here, and so does a mutant that changes nothing, does not
# parse, or no longer accepts the control (`pass-clean`).
#
# The refusals: a release aside; each word of the work; a path a clone lacks; a promise of 1.0;
# a page of any depth; the root files; a word of the work on the page that may name a release;
# an allow-list entry for another page; a stale entry. The passes: the records, the page that
# may name a release, and a line the allow-list names.
set -Eeuo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
mode=verdicts
under_test="$root/scripts/check-doc-rules.sh"
case "${1:-}" in
  --mutants) mode=mutants ;;
  '') ;;
  *) under_test="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")" ;;
esac
fixtures="$root/scripts/doc-rules-fixtures"

tmp="$(mktemp -d "${TMPDIR:-/tmp}/test-check-doc-rules.XXXXXX")"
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
        if [ "$rc" -eq 0 ]; then echo "ok    $name"; else echo "FAIL  $name: refused where it should pass: $(printf '%s' "$out" | tail -n 1)"; fi
        ;;
      'refuse: '*)
        want="${expect#refuse: }"
        if [ "$rc" -eq 0 ]; then
          echo "FAIL  $name: passed where it should be refused ($want)"
        elif printf '%s\n' "$out" | grep -qF -- "$want"; then
          echo "ok    $name"
        else
          echo "FAIL  $name: refused, but not for \"$want\": $(printf '%s' "$out" | tail -n 1)"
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
  if bash -n "$2" && printf '%s\n' "$out" | grep -q '^ok    pass-clean$' && printf '%s\n' "$out" | grep -q '^FAIL'; then
    echo "mutant $1: caught by"
    printf '%s\n' "$out" | grep '^FAIL' | sed 's/^FAIL  /  /' | cut -c1-160
  else
    echo "mutant $1: SURVIVED, or broke the script"
    printf '%s\n' "$out" | cut -c1-160
    survived=$((survived + 1))
  fi
}
# each line of the `checks` table removed in turn
for pattern in 'a release aside' 'handoff (rule 5)' 'an amendment' '"the owner"' '"the architect"' '"the lead"' \
  '.git-exclude (rule 6)' 'archive" (rule 6)' '"in v1"' '"until 1.0"' '"Baseline 1.0"'; do
  PAT="$pattern" awk 'index($0, "  '"'"'") == 1 && index($0, ENVIRON["PAT"]) > 0 { next } { print }' "$under_test" > "$tmp/mutant.sh"
  judge "the check \"$pattern\" removed" "$tmp/mutant.sh"
done
sed 's|\[ "\$rel" = docs/src/upgrading.md \] \&\& \[ "\$name" = .a release aside (rule 1). \]|false|' "$under_test" > "$tmp/mutant-upgrading.sh"
judge 'the release asides refused on the page that may name a release' "$tmp/mutant-upgrading.sh"
sed 's|docs/src/maintainers/\*-report.md \| docs/src/maintainers/milestones.md \| docs/src/maintainers/threat-reviews.md|docs/src/maintainers/none.md|' "$under_test" > "$tmp/mutant-records.sh"
judge 'the records looked at' "$tmp/mutant-records.sh"
sed 's|\[ "\$apath" = "\$rel" \] \&\& ||' "$under_test" > "$tmp/mutant-allow-page.sh"
judge 'an allow-list entry accepted on any page' "$tmp/mutant-allow-page.sh"
sed 's|if \[ "\${used\["\$key"\]}" -eq 0 \]|if false|' "$under_test" > "$tmp/mutant-stale.sh"
judge 'a stale allow-list entry accepted' "$tmp/mutant-stale.sh"
sed 's|for f in README.md CONTRIBUTING.md SECURITY.md|for f in README.md SECURITY.md|' "$under_test" > "$tmp/mutant-contributing.sh"
judge 'CONTRIBUTING.md not looked at' "$tmp/mutant-contributing.sh"
sed 's|docs/src/\*\*/\*.md|docs/src/*.md|' "$under_test" > "$tmp/mutant-depth.sh"
judge 'only the pages of the top folder looked at' "$tmp/mutant-depth.sh"
[ "$survived" -eq 0 ] || { echo "$survived mutant(s) survived" >&2; exit 1; }
echo 'every mutant was caught'
