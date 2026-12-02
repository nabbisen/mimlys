#!/usr/bin/env bash
# The test of the block check's refusals (REQ-ENG-009; external design 22.3).
#
#   scripts/test-check-book-blocks.sh
#
# scripts/check-book-blocks.sh refuses a command block with no mark or two, a reason outside the
# set, a missing twin and a block of another language. This test shows each refusal, so that a
# rule removed from the check is seen: every page of scripts/book-blocks-fixtures/ is made the one
# page (docs/src/page.md) of a small repository of its own, the check is run on it, and the verdict
# is compared with the page's first lines, which say what the check must do:
#
#   <!-- pass: <the check's last line, whole> -->     the check passes, and says exactly that;
#   <!-- refuse: <line>: <reason> -->                 the check fails and refuses the block on
#                                                     that line of that page with that reason;
#                                                     one such line for each refusal.
#
# A page that is refused must be refused with exactly the reasons its header names and no other
# (each refusal is seen with its own reason), and the check must exit 1. One page is the control
# that passes. A page of another language must exist for every language the check refuses (read
# from the check itself), so that a language added to the refused ones without a fixture fails
# here, and one removed from them fails on its fixture. The job prints one verdict for each page.
set -Eeuo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
check="$here/check-book-blocks.sh"
fixtures="$here/book-blocks-fixtures"

tmp="$(mktemp -d "${TMPDIR:-/tmp}/book-blocks-test.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

fail=0
ok() { printf 'ok    %s\n' "$1"; }
bad() { printf 'FAIL  %s\n' "$1"; fail=1; }

# The refused languages, read from the check: `lang ~ /^(bash|console|...|)$/`.
langs="$(sed -n 's|^.*lang ~ /^(\(.*\))\$/.*$|\1|p' "$check")"
if [ -z "$langs" ] || [ "$(printf '%s\n' "$langs" | wc -l)" -ne 1 ]; then
  echo "FAIL  the list of refused languages was not found, once, in $check" >&2
  exit 1
fi
IFS='|' read -r -a refused <<< "$langs|"
# The empty last alternative of the pattern is a block with no language.
for lang in "${refused[@]}"; do
  name="lang-${lang:-none}.md"
  if [ -f "$fixtures/$name" ]; then ok "a fixture for the refused language ${lang:-none}: $name"; else bad "no fixture for the refused language ${lang:-none} (wanted $name)"; fi
done

# The repository of one page: the three pages the check reads and the page of the fixture.
make_repo() { # make_repo <dir> <fixture>
  rm -rf "$1"
  mkdir -p "$1/docs/src"
  echo '# mimlys' > "$1/README.md"
  echo '# Introduction' > "$1/docs/src/introduction.md"
  printf '%s\n' '# Summary' '' '[Introduction](introduction.md)' '' '# For new users' '' '- [The page](page.md)' > "$1/docs/src/SUMMARY.md"
  cp "$2" "$1/docs/src/page.md"
}

count=0
for fixture in "$fixtures"/*.md; do
  name="$(basename "$fixture")"
  count=$((count + 1))
  make_repo "$tmp/repo" "$fixture"
  code=0
  out="$("$check" --root "$tmp/repo" 2>&1)" || code=$?
  fails="$(printf '%s\n' "$out" | grep '^FAIL: docs/src/page.md:' || true)"
  passes="$(sed -n 's/^<!-- pass: \(.*\) -->$/\1/p' "$fixture")"
  refusals="$(sed -n 's/^<!-- refuse: \(.*\) -->$/\1/p' "$fixture")"
  if [ -n "$passes" ] && [ -z "$refusals" ]; then
    if [ "$code" -eq 0 ] && [ -z "$fails" ] && [ "$(printf '%s\n' "$out" | tail -n1)" = "$passes" ]; then
      ok "$name: passes (exit 0): $passes"
    else
      bad "$name: wanted a pass saying '$passes', got exit $code: $out"
    fi
  elif [ -n "$refusals" ] && [ -z "$passes" ]; then
    if [ "$code" -ne 1 ]; then
      bad "$name: wanted exit 1, got $code: $out"
      continue
    fi
    wanted=0
    good=1
    while IFS= read -r want; do
      wanted=$((wanted + 1))
      line="${want%%: *}"
      reason="${want#*: }"
      # Exactly one refusal of that line with that reason.
      if [ "$(printf '%s\n' "$fails" | grep -cF -- "FAIL: docs/src/page.md:$line: $reason" || true)" -ne 1 ]; then
        bad "$name: no refusal of line $line with the reason '$reason'; the check said: $fails"
        good=0
      fi
    done <<< "$refusals"
    got="$(printf '%s\n' "$fails" | grep -c . || true)"
    if [ "$got" -ne "$wanted" ]; then
      bad "$name: wanted $wanted refusal(s), got $got: $fails"
      good=0
    fi
    if [ "$good" -eq 1 ]; then
      ok "$name: refused (exit 1), with its own reason: $(printf '%s' "$fails" | sed 's/^FAIL: docs\/src\/page\.md://' | tr '\n' ';')"
    fi
  else
    bad "$name: the first lines say neither '<!-- pass: ... -->' nor '<!-- refuse: ... -->' (or both)"
  fi
done

if [ "$count" -eq 0 ]; then bad "no fixture page in $fixtures"; fi
if [ "$fail" -ne 0 ]; then echo "FAILED: the check of the command blocks does not do what its fixtures say"; exit 1; fi
echo "every verdict as written: $count fixture pages"
