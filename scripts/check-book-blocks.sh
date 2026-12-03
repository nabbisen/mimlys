#!/usr/bin/env bash
# The check of the command blocks in the pages for new users (REQ-ENG-009; external design 22.3;
# RFC 018 decision 8).
#
#   scripts/check-book-blocks.sh [--root DIR]
#
# Run from anywhere; DIR is the repository (default: the one this script is in; a different one
# is for trying the check on pages of its own). The pages for new users are README.md,
# docs/src/introduction.md and every page that docs/src/SUMMARY.md links under its part
# "For new users".
#
# The languages of a fenced block in them are a list of what is allowed (`command_languages` and
# `output_languages` below; the check's test reads those two lines): a command block is `sh` or
# `powershell`, an output or configuration block `text`, `toml`, `json` or `diff`. Anything else
# is refused, and so is a block with no language. The spelling is exact.
#
# A command block's info string carries exactly one mark:
#
#   sh,tested                      CI runs it (crates/mimlys/tests/book_blocks.rs)
#   sh,untested=<reason>           the reason is one of: install, model, machine, illustration
#
# and may carry `unix-only` (a `sh` block) or `windows-only` (a `powershell` block), written
# last: `sh,tested,unix-only`. A `sh` block is followed by its `powershell` twin (the next command
# block of the page), and a `powershell` block is preceded by its `sh` twin, unless the block is
# `unix-only` or `windows-only`. The check fails, naming the file and the line, on:
#
#   - a command block with no mark, or with two marks;
#   - a reason outside the set, or an `untested=` with none;
#   - a missing twin;
#   - a block whose language is not on the list, or that has none;
#   - a word in the info string that is none of the above, and `unix-only` on a `powershell`
#     block or `windows-only` on a `sh` block (a block cannot be written for a platform it
#     does not run on);
#   - a page it cannot read as the book's structure: README.md or the introduction missing, no
#     SUMMARY.md, no "For new users" part or one that links no page, a line of that part that is
#     not one link, a link that is not the path of a .md file, a linked page that is not a file.
#
# The check reads Markdown line by line and does not parse all of it. What it cannot read as the
# page renders it, it refuses, so that no block passes unseen:
#
#   - an indented code block;
#   - a fence in a block quote, on the line of a list marker, or indented four or more columns;
#   - a closing fence not indented as its opening one, and a line of a block less indented than
#     its fence;
#   - a fence inside a comment or raw HTML; `<pre>`, `<script>`, `<style>`, `<textarea>`, and
#     `<?...` or `<!...` that is not a comment;
#   - an mdbook `{{#...}}` directive other than `{{#title }}`;
#   - a byte order mark, and a carriage return inside a line.
#
# The runner that executes the `tested` blocks reads the blocks of an accepted page the same way:
# its parser is tested in crates/mimlys/tests/book_blocks.rs, on the fixtures that pass here too.
# Plain awk, no GNU-only feature, reading bytes (LC_ALL=C).
set -Eeuo pipefail

# The languages a fenced block may have in the pages for new users (external design 22.3). A new
# one is added here on purpose, with its fixture scripts/book-blocks-fixtures/allowed-<name>.md.
command_languages="sh powershell"
output_languages="text toml json diff"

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

# The pages of the part "For new users", from its heading to the next heading of the same level.
summary=docs/src/SUMMARY.md
if [ ! -f "$summary" ]; then
  echo "FAIL: $summary is not a file" >&2
  exit 1
fi
if ! grep -q '^# For new users$' "$summary"; then
  echo "FAIL: $summary has no part '# For new users'" >&2
  exit 1
fi
# In that part, each line that is not empty is one link (a list item or not), a separator or a
# comment of one line: a line the check cannot read could link a page it would never see. It
# prints `page <path>` for each linked .md file and a `FAIL` line for what it cannot read.
parsed="$(LC_ALL=C awk -v summary="$summary" '
  { sub(/\r$/, "") }
  /^# / { inpart = ($0 == "# For new users"); next }
  !inpart || /^[ \t]*$/ || /^---+[ \t]*$/ || /^<!--.*-->[ \t]*$/ { next }
  !/^[ \t]*([-*+][ \t]+)?\[[^][]*\]\([^()]*\)[ \t]*$/ {
    printf "FAIL: %s:%d: a line of the part \"For new users\" that is not one link: write `- [title](page.md)`\n", summary, NR
    next
  }
  {
    target = substr($0, index($0, "](") + 2)
    sub(/\)[ \t]*$/, "", target)
    sub(/^\.\//, "", target)
    if (target == "" || target ~ /:\/\//) next   # a draft chapter; a link to another site
    if (target !~ /\.md$/) {
      printf "FAIL: %s:%d: the link `%s` is not the path of a .md file, so the check cannot read its page\n", summary, NR, target
      next
    }
    print "page " target
  }' < "$summary")"
if printf '%s\n' "$parsed" | grep '^FAIL' >&2; then
  fail=1
fi
listed="$(printf '%s\n' "$parsed" | sed -n 's/^page //p')"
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

# One awk program per page: finds the fenced blocks, judges each one's language and each command
# block, and pairs the command blocks. It prints one line `tested` or `untested` per good command
# block for the counts, then `pairs <n>`, and a `FAIL` line on standard error for each refusal.
total=0
tested=0
untested=0
pairs=0
for page in "${pages[@]}"; do
  code=0
  out="$(LC_ALL=C awk -v file="$page" -v commands="$command_languages" -v outputs="$output_languages" '
    function refuse(line, msg) { printf "FAIL: %s:%d: %s\n", file, line, msg > "/dev/stderr"; bad = 1 }
    function trim(s) { sub(/^[ \t]+/, "", s); sub(/[ \t]+$/, "", s); return s }
    function unindent(s) { sub(/^[ \t]+/, "", s); return s }
    # The columns of the white space a line starts with (a tab goes to the next multiple of 4).
    function indent(s,   i, c, n) {
      n = 0
      for (i = 1; i <= length(s); i++) {
        c = substr(s, i, 1)
        if (c == " ") n++
        else if (c == "\t") n += 4 - n % 4
        else break
      }
      return n
    }
    # Does `s` (indentation removed) open a fence: three or more ` or ~ ? A ` fence has no ` in
    # its info string (such a line is inline code). Sets ochar, olen, oinfo.
    function opens(s,   c, n, info) {
      c = substr(s, 1, 1)
      if (c != "`" && c != "~") return 0
      n = 0
      while (substr(s, n + 1, 1) == c) n++
      if (n < 3) return 0
      info = substr(s, n + 1)
      if (c == "`" && index(info, "`")) return 0
      ochar = c; olen = n; oinfo = trim(info)
      return 1
    }
    # Does `s` (indentation removed) close the open fence?
    function closes(s,   t, n) {
      t = trim(s)
      if (substr(t, 1, 1) != fchar) return 0
      n = 0
      while (substr(t, n + 1, 1) == fchar) n++
      return n >= flen && n == length(t)
    }
    # What a line holds after its block quote, list, definition and footnote markers. Sets
    # quoted, marked, and deep (what follows a marker is indented enough to be a code block).
    function content(s,   m) {
      quoted = 0; marked = 0; deep = 0
      while (s != "") {
        if (s ~ /^([-*_][ \t]*)+$/) break   # a thematic break, not a list
        if (substr(s, 1, 1) == ">") {
          quoted = 1; s = substr(s, 2)
          if (indent(s) >= 5 && unindent(s) != "") deep = 1
        } else if (match(s, /^([-+*:]|[0-9]+[.)])([ \t]+|$)/) || match(s, /^\[\^[^]]*\]:[ \t]*/)) {
          marked = 1
          m = substr(s, 1, RLENGTH)
          s = substr(s, RLENGTH + 1)
          sub(/^[^ \t]*/, "", m)
          if (s != "" && (length(m) >= 5 || index(m, "\t"))) deep = 1
        } else break
        s = unindent(s)
      }
      return s
    }
    function judge(line, info,   parts, n, lang, low, extra, k, w, marks, reason, scope, ok) {
      n = split(info, parts, ",")
      lang = n ? trim(parts[1]) : ""
      extra = ""
      if (match(lang, /[ \t]/)) { extra = trim(substr(lang, RSTART)); lang = substr(lang, 1, RSTART - 1) }
      if (lang == "") {
        refuse(line, "a block with no language: " choice)
        return
      }
      if (!(lang in command) && !(lang in output)) {
        low = tolower(lang)
        if (low in command || low in output) refuse(line, "the language `" lang "` is not spelled so: write `" low "`")
        else if (low == "bash") refuse(line, "the language `" lang "` is not on the list: write `sh`, with its mark")
        else refuse(line, "the language `" lang "` is not on the list: " choice)
        return
      }
      if (lang in output) return   # output and configuration blocks
      marks = 0; scope = ""; reason = ""; ok = 1
      if (extra != "") { refuse(line, "`" extra "` in the info string is none of tested, untested=<reason>, unix-only, windows-only"); ok = 0 }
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
    # A list of languages as words: `a`, `b` or `c`.
    function words(list, set,   w, n, i, said) {
      n = split(list, w, " ")
      said = ""
      for (i = 1; i <= n; i++) {
        set[w[i]] = 1
        said = said (i == 1 ? "" : (i == n ? " or " : ", ")) "`" w[i] "`"
      }
      return said
    }
    # Starts a stretch of raw HTML: `comment` until `-->`, or `block` until an empty line.
    function raw(kind) { html = kind; hstart = NR; htmlsaid = 0 }
    # Raw HTML that does not end at an empty line, so its extent here could differ from the
    # page. `s` is a line after its markers.
    function risky(s) { return tolower(s) ~ /^<(script|style|textarea)([ \t\/>]|$)/ || (s ~ /^<[!?]/ && s !~ /^<!--/) }
    function inside(what) {
      if (!htmlsaid) refuse(NR, what " inside a comment or raw HTML (from line " hstart "): move it out, and leave an empty line after raw HTML")
      htmlsaid = 1
    }
    BEGIN {
      choice = "write a command block as " words(commands, command) ", with its mark, and an output or configuration block as " words(outputs, output)
    }
    NR == 1 && substr($0, 1, 3) == "\357\273\277" {
      refuse(1, "a byte order mark: save the page without it")
      $0 = substr($0, 4)
    }
    {
      sub(/\r$/, "")
      if (index($0, "\r")) refuse(NR, "a carriage return inside a line, which a renderer takes for a line end")
      # An mdbook directive can bring in, anywhere in a page, blocks the check does not read.
      t = $0
      while (match(t, /[{][{][ \t]*(#|$)/)) {
        escaped = RSTART > 1 && substr(t, RSTART - 1, 1) == "\\"
        t = substr(t, RSTART + RLENGTH)
        if (!escaped && t !~ /^title[ \t]/) {
          refuse(NR, "an mdbook directive: the check does not read what it brings in")
          break
        }
      }
      cols = indent($0)
      rest = unindent($0)
    }
    # Inside a fence: its closing line, or its text.
    infence {
      if (closes(rest)) {
        if (cols == findent || fbad) infence = 0
        else if (cols <= findent + 3) {
          refuse(NR, "a closing fence not indented as its opening fence (line " fstart "): align the two")
          infence = 0
        }
      } else if (rest != "" && cols < findent && !fbad) {
        refuse(NR, "a line less indented than the fence of its block (line " fstart "), where a list item would end the block: indent it as the fence")
        fbad = 1
      }
      next
    }
    inquote { if (substr(rest, 1, 1) == ">" && cols <= 3) next; inquote = 0 }
    # `<pre>` outside inline code.
    html != "comment" {
      t = tolower($0)
      gsub(/\\`/, "", t)
      gsub(/`[^`]*`/, "", t)
      if (t ~ /<pre([ \t\/>]|$)/) refuse(NR, "a `<pre>` element, a code block whose language the check cannot read: write a fence")
    }
    # A comment of several lines starts at the margin, so it ends where the page ends it.
    html == "comment" {
      if (opens(content(rest))) inside("a fence")
      if (index($0, "-->")) html = ""
      para = 0
      next
    }
    # Other raw HTML may end before this check thinks it does (with its list item, or never
    # have begun, in a paragraph): so nothing in it may be what a code block could be.
    html == "block" {
      if (rest == "") { html = ""; para = 0; tainted = 0; next }
      s = content(rest)
      if (opens(s)) inside("a fence")
      else if (cols >= 4 || deep) inside("a line indented four or more columns")
      else if (risky(s) || (s ~ /^<!--/ && !index(substr(s, 3), "-->"))) inside("an unclosed comment or a tag the check does not read")
      para = 0
      next
    }
    rest == "" { para = 0; tainted = 0; next }
    cols >= 4 {
      if (opens(rest)) {
        if (!incode) refuse(NR, "a fence indented four or more columns, which the check does not read: indent it three at most")
      } else if (para) next   # the next line of a paragraph or of a list item
      else if (!incode) refuse(NR, "an indented code block (four or more columns), which has no language: write a fence")
      incode = 1; para = 0
      next
    }
    {
      incode = 0
      s = content(rest)
      if (deep) {
        refuse(NR, "an indented code block after a quote or list marker, which has no language: write a fence")
        para = 0
        next
      }
      if (opens(s)) {
        para = 0
        if (quoted) {
          refuse(NR, "a fence in a block quote, which the check does not read: write it outside the quote")
          inquote = 1
          next
        }
        fchar = ochar; flen = olen; fstart = NR; infence = 1; fbad = 0
        if (marked) {
          refuse(NR, "a fence on the line of a list marker, which the check does not read: give the fence a line of its own")
          findent = length($0) - length(s)
        } else {
          findent = cols
          judge(NR, oinfo)
        }
        next
      }
      # Raw HTML. A quoted one ends with its quote, and a fence in a quote is refused above.
      if (!quoted && s ~ /^<[!?\/A-Za-z]/) {
        if (s ~ /^<!--/) {
          para = 0
          if (!index(substr(s, 3), "-->")) {
            if (cols > 0 || marked) refuse(NR, "a comment of several lines that does not start at the margin: the check cannot tell where it ends")
            raw("comment")
          }
          next
        }
        if (risky(s)) {
          refuse(NR, "raw HTML that can hold what the check does not read: write Markdown")
          para = 0; raw("block")
          next
        }
        if (s ~ /^<\/?[A-Za-z][A-Za-z0-9-]*([ \t\/>]|$)/) {
          para = 0; raw("block")
          next
        }
      }
      # May a line indented four or more continue this one? Not after a heading, a rule, an
      # empty item, HTML, a table or a link definition (after the last two, until an empty line).
      if (index($0, "|") || s ~ /^[:| \t-]+$/ || s ~ /^\[[^]]*(\]:|$)/) tainted = 1
      para = !(tainted || s == "" || s ~ /^</ || s ~ /^#+([ \t]|$)/ || s ~ /^([-*_][ \t]*)+$/ || s ~ /^=+[ \t]*$/)
    }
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
      print "pairs " pairs + 0
      exit bad
    }' < "$page" 2>&1)" || code=$?
  # The refusals are the lines that start with FAIL; the rest are counts.
  refusals="$(printf '%s\n' "$out" | grep '^FAIL' || true)"
  if [ -n "$refusals" ]; then
    printf '%s\n' "$refusals" >&2
    fail=1
  fi
  # An awk that did not run to its end (an error in it, a page it cannot open) passes nothing.
  if ! printf '%s\n' "$out" | grep -q '^pairs ' || { [ "$code" -ne 0 ] && [ -z "$refusals" ]; }; then
    printf 'FAIL: %s: the check could not read it (awk, exit %s): %s\n' "$page" "$code" "$out" >&2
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
