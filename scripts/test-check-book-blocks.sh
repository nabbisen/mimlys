#!/usr/bin/env bash
# The test of the block check's refusals (REQ-ENG-009; external design 22.3).
#
#   scripts/test-check-book-blocks.sh
#
# Each refusal of scripts/check-book-blocks.sh is shown here, so that a rule removed from the
# check is seen. The fixtures are in scripts/book-blocks-fixtures/, of two kinds.
#
# Pages (*.md): each is made the one page (docs/src/page.md) of a small repository of its own,
# the check is run on it, and the verdict is compared with the page's verdict lines. These are
# its first lines, or, where a page needs its first line for itself, its last (they are found
# anywhere):
#
#   <!-- pass: <the check's last line, whole> -->     the check passes, and says exactly that;
#   <!-- refuse: <line>: <reason> -->                 the check fails and refuses that line of
#                                                     that page with that reason; one such line
#                                                     for each refusal.
#
# A page that is refused must be refused with exactly the reasons its header names and no other,
# and the check must exit 1. Two of them are also run with CRLF line ends.
#
# Structures (structure/<name>/): each is a repository the check cannot read as the book's; the
# check must exit 1 and its `FAIL:` lines must be exactly those of the file `expect`.
#
# The languages the check allows are read from the check itself (`command_languages`,
# `output_languages`): each needs a page `allowed-<language>.md` that holds a block of it and
# passes, so that a language added to the check without a fixture fails here. The job prints
# one verdict for each fixture.
set -Eeuo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
check="$here/check-book-blocks.sh"
fixtures="$here/book-blocks-fixtures"

tmp="$(mktemp -d "${TMPDIR:-/tmp}/book-blocks-test.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

fail=0
ok() { printf 'ok    %s\n' "$1"; }
bad() { printf 'FAIL  %s\n' "$1"; fail=1; }

version="$(awk -W version 2>&1 < /dev/null || true)"
echo "awk: ${version%%$'\n'*}"

# The allowed languages, each list read once from the check.
allowed=()
for list in command_languages output_languages; do
  said="$(sed -n "s/^$list=\"\([^\"]*\)\"\$/\1/p" "$check")"
  if [ -z "$said" ] || [ "$(grep -c "^[[:space:]]*$list=" "$check")" -ne 1 ]; then
    echo "FAIL  the list $list was not found, once, in $check" >&2
    exit 1
  fi
  read -r -a words <<< "$said"
  allowed+=("${words[@]}")
done
for lang in "${allowed[@]}"; do
  name="allowed-$lang.md"
  if [ -f "$fixtures/$name" ] && grep -q '^<!-- pass: ' "$fixtures/$name" && grep -qE "^\`\`\`$lang(,|\$)" "$fixtures/$name"; then
    ok "a fixture for the allowed language $lang: $name"
  else
    bad "no fixture for the allowed language $lang (wanted $name: a page that passes, with a block of it)"
  fi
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

verdict() { # verdict <name> <page> <fixture whose header says what to expect>
  local name="$1" code=0 out fails passes refusals wanted=0 good=1 want line reason got
  make_repo "$tmp/repo" "$2"
  out="$("$check" --root "$tmp/repo" 2>&1)" || code=$?
  fails="$(printf '%s\n' "$out" | grep '^FAIL:' || true)"
  passes="$(sed -n 's/^<!-- pass: \(.*\) -->$/\1/p' "$3")"
  # The byte order mark of one fixture stands before its header.
  refusals="$(LC_ALL=C sed -n 's/^\(\xef\xbb\xbf\)\{0,1\}<!-- refuse: \(.*\) -->$/\2/p' "$3")"
  if [ -n "$passes" ] && [ -z "$refusals" ]; then
    if [ "$code" -eq 0 ] && [ -z "$fails" ] && [ "$(printf '%s\n' "$out" | tail -n1)" = "$passes" ]; then
      ok "$name: passes (exit 0): $passes"
    else
      bad "$name: wanted a pass saying '$passes', got exit $code: $out"
    fi
  elif [ -n "$refusals" ] && [ -z "$passes" ]; then
    if [ "$code" -ne 1 ]; then
      bad "$name: wanted exit 1, got $code: $out"
      return
    fi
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
    bad "$name: its verdict lines say neither '<!-- pass: ... -->' nor '<!-- refuse: ... -->' (or both)"
  fi
}

pages=0
for fixture in "$fixtures"/*.md; do
  pages=$((pages + 1))
  verdict "$(basename "$fixture")" "$fixture" "$fixture"
done

# A page saved with CRLF line ends is read the same. (Made here: the repository keeps LF.)
for name in control-good.md lang-ksh.md; do
  awk '{ printf "%s\r\n", $0 }' "$fixtures/$name" > "$tmp/crlf.md"
  verdict "$name, with CRLF line ends" "$tmp/crlf.md" "$fixtures/$name"
done

structures=0
for dir in "$fixtures"/structure/*/; do
  [ -f "$dir/expect" ] || { bad "no fixture of the book's structure (a directory with a file 'expect')"; continue; }
  structures=$((structures + 1))
  name="structure/$(basename "$dir")"
  code=0
  out="$("$check" --root "$dir" 2>&1)" || code=$?
  fails="$(printf '%s\n' "$out" | grep '^FAIL:' || true)"
  if [ "$code" -eq 1 ] && [ "$fails" = "$(cat "$dir/expect")" ]; then
    ok "$name: refused (exit 1), with its own reason: $(printf '%s' "$fails" | sed 's/^FAIL: //' | tr '\n' ';')"
  else
    bad "$name: wanted exit 1 and '$(cat "$dir/expect")', got exit $code: $out"
  fi
done

if [ "$pages" -eq 0 ]; then bad "no fixture page in $fixtures"; fi
if [ "$fail" -ne 0 ]; then echo "FAILED: the check of the command blocks does not do what its fixtures say"; exit 1; fi
echo "every verdict as written: $pages fixture pages, 2 of them also with CRLF line ends, $structures structures"
