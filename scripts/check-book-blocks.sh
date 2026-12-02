#!/usr/bin/env bash
# The check of the command blocks in the pages for new users (REQ-ENG-009; external design 22.3;
# RFC 018 decision 8).
#
#   scripts/check-book-blocks.sh [--root DIR]
#
# Run from anywhere; DIR is the repository (default: the one this script is in; a different one
# is for trying the check on pages of its own). The pages for new users are README.md,
# docs/src/introduction.md and every page that docs/src/SUMMARY.md links under its part
# "For new users". In them, a command block a user may copy is a fenced block whose language is
# `sh` or `powershell`. Its info string carries exactly one mark:
#
#   sh,tested                      CI runs it (crates/mimlys/tests/book_blocks.rs)
#   sh,untested=<reason>           the reason is one of: install, model, machine, illustration
#
# and may carry `unix-only` (a `sh` block) or `windows-only` (a `powershell` block), written
# last: `sh,tested,unix-only`. A `sh` block is followed by its `powershell` twin (the next command
# block of the page), and a `powershell` block is preceded by its `sh` twin, unless the block is
# `unix-only` or `windows-only`. Output and configuration blocks (`text`, `toml`, `json`, ...)
# are not command blocks. The check fails, naming the file and the line of the block, on:
#
#   - a command block with no mark, or with two marks;
#   - a reason outside the set, or an `untested=` with none;
#   - a missing twin;
#   - a command block of another language (`bash`, `console`, `shell`, `ps1`, ... or none);
#   - a word in the info string that is none of the above, and `unix-only` on a `powershell`
#     block or `windows-only` on a `sh` block (a block cannot be written for a platform it
#     does not run on).
#
# The runner that executes the `tested` blocks reads the same blocks the same way: its own
# parser is tested in crates/mimlys/tests/book_blocks.rs. Plain awk, no GNU-only feature.
set -Eeuo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [ "${1:-}" = "--root" ]; then
  [ -n "${2:-}" ] || { echo "usage: scripts/check-book-blocks.sh [--root DIR]" >&2; exit 2; }
  root="$(cd "$2" && pwd)"
elif [ "$#" -ne 0 ]; then
  echo "usage: scripts/check-book-blocks.sh [--root DIR]" >&2
  exit 2
fi
cd "$root"

fail=0
pages=()
for f in README.md docs/src/introduction.md; do
  [ -f "$f" ] || { echo "FAIL: $f is not a file" >&2; fail=1; continue; }
  pages+=("$f")
done

# The pages of the part "For new users": every `](target.md)` between its heading and the next
# heading of the same level, relative to docs/src.
summary=docs/src/SUMMARY.md
if [ ! -f "$summary" ]; then
  echo "FAIL: $summary is not a file" >&2
  exit 1
fi
if ! grep -q '^# For new users$' "$summary"; then
  echo "FAIL: $summary has no part '# For new users'" >&2
  exit 1
fi
listed="$(awk '
  /^# / { inpart = ($0 == "# For new users"); next }
  inpart {
    line = $0
    while ((i = index(line, "](")) > 0) {
      line = substr(line, i + 2)
      j = index(line, ")")
      if (j == 0) break
      target = substr(line, 1, j - 1)
      line = substr(line, j + 1)
      sub(/^\.\//, "", target)
      if (target ~ /\.md$/ && target !~ /:\/\//) print target
    }
  }' "$summary")"
if [ -z "$listed" ]; then
  echo "FAIL: the part 'For new users' of $summary links no page" >&2
  exit 1
fi
while IFS= read -r page; do
  if [ -f "docs/src/$page" ]; then
    pages+=("docs/src/$page")
  else
    echo "FAIL: $summary links $page, which is not a file" >&2
    fail=1
  fi
done <<< "$listed"

# One awk program per page: finds the fenced blocks, judges each command block, and pairs them.
# It prints one line `<tested|untested|reason> ...` per good block for the counts, and a
# `FAIL` line on standard error for each refusal.
total=0
tested=0
untested=0
pairs=0
for page in "${pages[@]}"; do
  out="$(awk -v file="$page" '
    function refuse(line, msg) { printf "FAIL: %s:%d: %s\n", file, line, msg > "/dev/stderr"; bad = 1 }
    function trim(s) { sub(/^[ \t]+/, "", s); sub(/[ \t\r]+$/, "", s); return s }
    function is_fence(s,   t, c, n) {
      # A fence: three or more of ` or ~ at the start (after indentation). Sets fchar, flen, finfo.
      t = s; sub(/^[ \t]+/, "", t)
      c = substr(t, 1, 1)
      if (c != "`" && c != "~") return 0
      n = 0
      while (substr(t, n + 1, 1) == c) n++
      if (n < 3) return 0
      fchar = c; flen = n; finfo = trim(substr(t, n + 1))
      return 1
    }
    function closes(s,   t, n) {
      t = trim(s)
      if (substr(t, 1, 1) != fchar) return 0
      n = 0
      while (substr(t, n + 1, 1) == fchar) n++
      return n >= flen && n == length(t)
    }
    function judge(line, info,   parts, n, lang, k, w, marks, reason, scope, ok) {
      n = split(info, parts, ",")
      lang = trim(parts[1])
      sub(/[ \t].*$/, "", lang)
      if (lang ~ /^(bash|console|shell|ps1|zsh|fish|cmd|bat|pwsh|ps|shellsession|sh-session|)$/) {
        refuse(line, "a command block of another language (" (lang == "" ? "none" : lang) "): write it as `sh` or `powershell`, with its mark")
        return
      }
      if (lang != "sh" && lang != "powershell") return   # output and configuration blocks
      marks = 0; scope = ""; reason = ""; ok = 1
      for (k = 2; k <= n; k++) {
        w = trim(parts[k])
        if (w == "tested") { marks++; reason = "tested" }
        else if (w ~ /^untested=/) {
          marks++
          reason = substr(w, 10)
          if (reason !~ /^(install|model|machine|illustration)$/) {
            refuse(line, "the reason `" reason "` is not one of install, model, machine, illustration"); ok = 0
          }
          reason = "untested"
        }
        else if (w == "unix-only" || w == "windows-only") {
          if (scope != "") { refuse(line, "two platform words"); ok = 0 }
          scope = w
        }
        else { refuse(line, "`" w "` in the info string is none of tested, untested=<reason>, unix-only, windows-only"); ok = 0 }
      }
      if (marks == 0) { refuse(line, "a `" lang "` block with no mark: write `" lang ",tested` or `" lang ",untested=<reason>`"); ok = 0 }
      if (marks > 1) { refuse(line, "a `" lang "` block with " marks " marks, not one"); ok = 0 }
      if (lang == "sh" && scope == "windows-only") { refuse(line, "a `sh` block that is `windows-only`: it would run nowhere"); ok = 0 }
      if (lang == "powershell" && scope == "unix-only") { refuse(line, "a `powershell` block that is `unix-only`: it would run nowhere"); ok = 0 }
      nb++
      blang[nb] = lang; bscope[nb] = scope; bline[nb] = line; bok[nb] = ok; bmark[nb] = reason
    }
    { sub(/\r$/, "") }
    infence == 0 && is_fence($0) { infence = 1; fstart = NR; judge(NR, finfo); next }
    infence == 1 { if (closes($0)) infence = 0; next }
    END {
      if (infence) refuse(fstart, "a fenced block that is never closed")
      # Twins: a `sh` block that is not unix-only is followed by the next command block, a
      # `powershell` one that is not windows-only; a `powershell` block that is not windows-only
      # is the twin of the block before it.
      for (i = 1; i <= nb; i++) {
        if (blang[i] == "sh" && bscope[i] != "unix-only") {
          if (i == nb || blang[i + 1] != "powershell" || bscope[i + 1] != "") {
            refuse(bline[i], "a `sh` block with no `powershell` twin after it (or mark it `unix-only`)")
          } else { paired[i + 1] = 1; pairs++ }
        }
      }
      for (i = 1; i <= nb; i++) {
        if (blang[i] == "powershell" && bscope[i] != "windows-only" && !paired[i]) {
          refuse(bline[i], "a `powershell` block with no `sh` twin before it (or mark it `windows-only`)")
        }
        if (bok[i]) print (bmark[i] == "tested" ? "tested" : "untested")
      }
      if (nb == 0) print "none"
      print "pairs " pairs
      exit bad
    }' "$page" 2>&1)" || true
  # The refusals are the lines that start with FAIL; the rest are counts.
  refusals="$(printf '%s\n' "$out" | grep '^FAIL' || true)"
  if [ -n "$refusals" ]; then
    printf '%s\n' "$refusals" >&2
    fail=1
  fi
  t="$(printf '%s\n' "$out" | grep -c '^tested$' || true)"
  u="$(printf '%s\n' "$out" | grep -c '^untested$' || true)"
  p="$(printf '%s\n' "$out" | sed -n 's/^pairs //p' | head -n1)"
  tested=$((tested + t))
  untested=$((untested + u))
  pairs=$((pairs + ${p:-0}))
  total=$((total + t + u))
done

if [ "$fail" -ne 0 ]; then
  echo "FAILED: the command blocks of the pages for new users do not follow external design 22.3" >&2
  exit 1
fi
echo "ok: ${#pages[@]} pages, $total command blocks ($tested tested, $untested untested), $pairs sh/powershell pairs, every block marked"
