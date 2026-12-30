#!/usr/bin/env bash
# The check of rule 11 of RFC 021 (decision 2): the book says what holds for the release it
# describes, in words a reader has, and keeps no history and no words of the work. It needs no
# build.
#
#   scripts/check-doc-rules.sh [<root>]    <root> holds README.md, CONTRIBUTING.md, SECURITY.md,
#                                          docs/src/ and scripts/doc-rules-allow.txt; the default
#                                          is the repository
#
# It looks at: `README.md`, `CONTRIBUTING.md`, `SECURITY.md`, and every page under `docs/src/`
# but the records: the six reports (`docs/src/maintainers/*-report.md`), `milestones.md` and
# `threat-reviews.md`, which are dated by what they are. `upgrading.md` is the one page of the
# book that may name a release (rule 1: it holds what a person upgrading must do); the rules on
# the words of the work (5), on paths a clone does not have (6) and on 1.0 (9) hold there too.
#
# It FAILS, naming the file and the line, on:
#   - a release aside: `from 0.N`, `since 0.N`, `before 0.N`, `until 0.N`, `as of 0.N`   (rule 1)
#   - `handoff`, `Amendment N`, "the owner", "the architect", "the lead"                  (rule 5)
#   - `.git-exclude`, "owner's archive"                                                   (rule 6)
#   - `in v1`, `until 1.0`, `Baseline 1.0`                                                (rule 9)
# A line it must accept (a command that prints such words, quoted as printed; the rules'
# own text) is named in `scripts/doc-rules-allow.txt`, one line each:
#   <path>|<text the line contains>|<the reason>
# An entry that accepts no line is stale, and fails too. Its test, with fixtures, is
# scripts/test-check-doc-rules.sh, which also removes each check in turn and requires the
# verdicts to fail.
set -euo pipefail

root="${1:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
allow="$root/scripts/doc-rules-allow.txt"
shopt -s nullglob globstar

# rule name | pattern (extended, case-insensitive)
checks=(
  'a release aside (rule 1)|\b(from|since|before|until|as of) 0\.[0-9]+'
  'handoff (rule 5)|handoff'
  'an amendment (rule 5)|Amendment [0-9]'
  '"the owner" (rule 5)|the owner\b'
  '"the architect" (rule 5)|the architect\b'
  '"the lead" (rule 5)|the lead\b'
  '.git-exclude (rule 6)|\.git-exclude'
  '"owner'"'"'s archive" (rule 6)|owner.s archive'
  '"in v1" (rule 9)|\bin v1\b'
  '"until 1.0" (rule 9)|until 1\.0'
  '"Baseline 1.0" (rule 9)|Baseline 1\.0'
)
# upgrading.md may name a release: the first check does not apply to it.

files=()
for f in README.md CONTRIBUTING.md SECURITY.md; do
  [ -f "$root/$f" ] && files+=("$f")
done
for p in "$root"/docs/src/**/*.md; do
  rel="${p#"$root"/}"
  case "$rel" in
    docs/src/maintainers/*-report.md | docs/src/maintainers/milestones.md | docs/src/maintainers/threat-reviews.md) continue ;;
  esac
  files+=("$rel")
done
if [ "${#files[@]}" -eq 0 ]; then
  echo "check-doc-rules: no page to look at under $root" >&2
  exit 1
fi

declare -A used=()
problems=''
accepted=0
while IFS='|' read -r apath atext _reason || [ -n "${apath:-}" ]; do
  case "${apath:-}" in '' | '#'*) continue ;; esac
  used["$apath|$atext"]=0
done < <([ -f "$allow" ] && cat "$allow" || true)

for rel in "${files[@]}"; do
  for check in "${checks[@]}"; do
    name="${check%%|*}"
    pattern="${check#*|}"
    if [ "$rel" = docs/src/upgrading.md ] && [ "$name" = 'a release aside (rule 1)' ]; then continue; fi
    while IFS= read -r hit; do
      [ -n "$hit" ] || continue
      line="${hit#*:}"
      ok=0
      for key in "${!used[@]}"; do
        apath="${key%%|*}"
        atext="${key#*|}"
        if [ "$apath" = "$rel" ] && [[ "$line" == *"$atext"* ]]; then
          used["$key"]=$((${used["$key"]} + 1))
          ok=1
          break
        fi
      done
      if [ "$ok" -eq 1 ]; then
        accepted=$((accepted + 1))
      else
        problems="$problems"$'\n'"$rel:${hit%%:*}: $name: $(printf '%s' "$line" | cut -c1-160)"
      fi
    done < <(grep -n -E -i -- "$pattern" "$root/$rel" || true)
  done
done

for key in "${!used[@]}"; do
  if [ "${used["$key"]}" -eq 0 ]; then
    problems="$problems"$'\n'"scripts/doc-rules-allow.txt: stale entry, it accepts no line: ${key%%|*}|${key#*|}"
  fi
done

if [ -n "$problems" ]; then
  printf 'check-doc-rules:%s\n' "$(printf '%s' "$problems" | sort -u)" >&2
  exit 1
fi
echo "ok: ${#files[@]} files, no release aside, no word of the work, no path a clone lacks, no promise of 1.0 ($accepted lines accepted by the allow-list)"
