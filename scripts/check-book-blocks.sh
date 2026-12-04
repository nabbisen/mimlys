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
# Neither GitHub nor the book shows a block's language, so a command block is exactly one of:
#
#   - one block for both shells, when the command is the same in both: a `sh` block marked
#     `both-shells`, with no twin and no label (`sh,tested,both-shells`);
#   - twins, when the command differs: a `sh` block followed by its `powershell` twin (the next
#     command block of the page), each under its label;
#   - a block for one platform: `unix-only` on a `sh` block or `windows-only` on a `powershell`
#     block, under its label.
#
# A platform word (`both-shells`, `unix-only`, `windows-only`) is written last. A command block
# holds printable ASCII, tabs and line ends only: what a reader cannot see, or cannot tell from a
# space, would make two commands look the same or a copied one fail.
#
# The label is a paragraph of its own, the last one before the block: exactly `On Linux and
# macOS:` before a `sh` block and exactly `On Windows:` before a `powershell` one, after an empty
# line, indented as the block's fence. Between the label and the fence only empty lines and one
# `<!-- tested -->` line (crates/mimlys/tests/book_examples.rs), indented the same, may stand.
# Output and configuration blocks are not command blocks and carry no label. A label stands over
# its own block only: only what shows no words (empty lines, comments, link and footnote
# definitions, empty list items and quotes, tags) may stand between it and a command block.
#
# The check fails, naming the file and the line, on:
#
#   - a command block with no mark, or with two marks;
#   - a reason outside the set, or an `untested=` with none;
#   - a missing twin;
#   - a `unix-only` block next to a `windows-only` one (the next command block) of the same text,
#     compared as twins are;
#   - twins whose text is the same: byte for byte what is inside the fences (the fence's own
#     indentation aside), and also when they differ only in blanks at the end of a line or in
#     empty lines at either end, which no reader sees as another command;
#   - a twin, or a block for one platform, without its label, or under the other one;
#   - a `both-shells` block under a label (also one that is only the last line of a paragraph or
#     list item before it, a heading, in emphasis, or separated from the block by what shows no
#     words, such as a comment or a link definition);
#   - a label (a paragraph of its own that is exactly one) over an output block, over another
#     label, or over nothing: anything else that shows words, or the end of the page;
#   - a near-label over a command block: a paragraph of one line that is a label in another case,
#     without its colon, or in emphasis (`*` or `_`);
#   - a platform word that is not the last word of the info string;
#   - in a command block, a character that is not printable ASCII, a tab or a line end, named by
#     its code point (`U+00A0`), and a byte that is no part of a UTF-8 character. A carriage
#     return at the end of a line is a line end. One refusal for a line, for its first such
#     character;
#   - `both-shells` on a `powershell` block, or beside `unix-only` or `windows-only`;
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
#   - a `<!--` that its line does not close, unless it starts a comment of several lines at the
#     margin: in a quote, a list item, raw HTML or after another comment, GitHub (where the
#     README is read) drops what follows up to the next `-->`, so that a label is gone and the
#     block under it still shows. mdbook 0.5.4 closes such a comment itself and hides nothing.
#     One in a paragraph's own text would show as text; it is refused with the others;
#   - an mdbook `{{#...}}` directive other than `{{#title }}`;
#   - a byte order mark, and a carriage return inside a line.
#
# The runner that executes the `tested` blocks reads the blocks of an accepted page the same way:
# its parser is tested in crates/mimlys/tests/book_blocks.rs, on the fixtures that pass here too.
# Plain awk, no GNU-only feature, reading bytes (LC_ALL=C). CI runs it with gawk; a NUL byte,
# which not every awk can hold in a line, has been tried with gawk only.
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
# block, pairs the command blocks and looks at the label before each. It prints, per good command
# block, one line `tested` or `untested`, a line `both` if it is for both shells, and a line `runs
# unix` and `runs windows` for each platform that runs it, then `pairs <n>`, and a `FAIL` line on
# standard error for each refusal.
total=0
tested=0
untested=0
both=0
pairs=0
runs_unix=0
runs_windows=0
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
    # A line of a block as the page shows it: without the indentation of its fence (`n` columns;
    # what is left of a tab that straddles them is spaces) and without blanks at its end.
    function shown(s, n,   i, c, col) {
      col = 0
      for (i = 1; i <= length(s) && col < n; i++) {
        c = substr(s, i, 1)
        if (c == " ") col++
        else if (c == "\t") col += 4 - col % 4
        else break
      }
      s = substr(s, i)
      while (col > n) { s = " " s; col-- }
      sub(/[ \t]+$/, "", s)
      return s
    }
    # The character that starts at byte `i` of `s`, by its code point, or the byte itself where it
    # starts no UTF-8 character (a stray, missing or overlong continuation, a surrogate).
    function named(s, i,   b, c, k, more, min, code) {
      b = ord[substr(s, i, 1)] + 0
      code = b; more = 0; min = 0
      # (F8 and up start nothing: with three continuations they pass 10FFFF.)
      if (b >= 240) { more = 3; code = b - 240; min = 65536 }
      else if (b >= 224) { more = 2; code = b - 224; min = 2048 }
      else if (b >= 192) { more = 1; code = b - 192; min = 128 }
      else if (b >= 128) min = 256   # a continuation byte starts nothing: no byte is that high
      # A sequence cut short has a value below its minimum.
      for (k = 1; k <= more; k++) {
        c = ord[substr(s, i + k, 1)] + 0
        if (c < 128 || c > 191) break
        code = code * 64 + c - 128
      }
      if (code < min || (code >= 55296 && code <= 57343) || code > 1114111) return sprintf("the byte 0x%02X, which is not UTF-8,", b)
      return sprintf("the character U+%04X", code)
    }
    # A line of a command block holds printable ASCII and tabs. (A carriage return is a line end,
    # taken off before this; one inside a line is refused with its own reason.)
    function ascii(s,   i, b) {
      for (i = 1; i <= length(s); i++) {
        b = ord[substr(s, i, 1)] + 0
        if (b == 9 || b == 13 || (b >= 32 && b <= 126)) continue
        refuse(NR, named(s, i) " in a command block, which holds printable ASCII, tabs and line ends only")
        return
      }
    }
    # The text of a block without the empty lines at either end.
    function bare(s) { sub(/^\n+/, "", s); sub(/\n+$/, "", s); return s }
    # Does the line `s` leave a comment open?
    function opencomment(s,   i) {
      while ((i = index(s, "<!--"))) {
        s = substr(s, i + 2)   # `<!-->` is a whole comment
        if (!(i = index(s, "-->"))) return 1
        s = substr(s, i + 3)
      }
      return 0
    }
    # `s` without its inline code: what a paragraph shows as code is no HTML.
    function nocode(s) { gsub(/\\`/, "", s); gsub(/`[^`]*`/, "", s); return s }
    function unclosed() {
      refuse(NR, "a `<!--` that its line does not close, and that is not a comment of several lines at the margin: it can hide what follows from the reader; close it on this line")
    }
    # Is `t` the label `want`? Exactly: its case and its colon are part of it.
    function is_label(t, want) { return t == want }
    function a_label(t) { return is_label(t, unix_label) || is_label(t, windows_label) }
    # The last line at or before `j` that is not empty.
    function back(j) { while (j >= 1 && kind[j] == "blank") j--; return j }
    # The paragraph of one line that stands right before a fence of line `n` indented `c` columns,
    # a `<!-- tested -->` line aside; "" if there is none. It is a paragraph of its own when an
    # empty line (or the top of the page) precedes it, and it belongs where the fence belongs (the
    # same list item, or none) when it is indented as the fence is. What kind of line it is needs no
    # look: a label inside a block or a comment has the closing line of that block between it and
    # the fence, and raw HTML ends at the empty line before the label.
    function paragraph_before(n, c,   j) {
      j = back(n - 1)
      if (j >= 1 && kind[j] == "marker" && column[j] == c) j = back(j - 1)
      if (j >= 1 && column[j] == c && (j == 1 || kind[j - 1] == "blank")) return trim(text[j])
      return ""
    }
    # The words line `j` shows where it stands, for looking past what shows none: "" for an empty
    # line, a comment, a marker, a link or footnote definition, tags, `&nbsp;`, an empty list item
    # or quote.
    function seen(j,   t) {
      if (kind[j] == "blank" || kind[j] == "comment" || kind[j] == "marker") return ""
      t = unindent(text[j])
      if (kind[j] == "text" && t ~ /^\[[^]]*\]:/) return ""
      if (kind[j] == "raw") gsub(/<[^>]*>/, "", t)
      t = trim(content(t))
      return t ~ /^(&nbsp;[ \t]*)+$/ ? "" : t
    }
    # The label a reader sees last before the fence of line `n`, however it is written there: a
    # line of a paragraph, of a list item or of a quote, a heading, or in emphasis. What shows no
    # words between them is looked past. "" if the last words shown are not a label.
    function label_above(n,   j, t) {
      for (j = n - 1; j >= 1; j--) {
        if (kind[j] == "fence") break
        # The line under a heading of the other kind.
        if (kind[j] == "text" && unindent(text[j]) ~ /^(=+|-+)[ \t]*$/ && kind[j - 1] == "text") continue
        t = seen(j)
        if (t == "") continue
        if (t ~ /^#+([ \t]|$)/) {   # a heading, with its closing marks and its attributes
          sub(/^#+[ \t]*/, "", t)
          sub(/[ \t]*[{][^{}]*[}]$/, "", t)
          sub(/[ \t]+#+$/, "", t)
        }
        gsub(/^[*_]+|[*_]+$/, "", t)   # emphasis changes how a label looks, not what it says
        return a_label(t) ? t : ""
      }
      return ""
    }
    # Is line `j` the first of a paragraph? Not after a line of text, but after a heading, a line
    # under a heading, a thematic break or a link definition.
    function begins(j) { return kind[j - 1] != "text" || text[j - 1] ~ /^[ \t]*(#+([ \t]|$)|=+[ \t]*$|([-*_][ \t]*)+$|\[[^]]*\]:)/ }
    # Does the paragraph of line `j` end with it? A list item, a quote or a heading ends it too.
    function ends(j) { return kind[j + 1] != "text" || text[j + 1] ~ /^[ \t]*([-+*][ \t]+[^ \t]|1[.)][ \t]+[^ \t]|>|#+([ \t]|$))/ }
    # A label as it reads without emphasis, colon and case.
    function loose(t) { gsub(/[*_]/, "", t); sub(/:$/, "", t); return tolower(t) }
    # The label that `t` is nearly: "" if `t` is a label, or nothing like one.
    function nearly(t) {
      if (a_label(t)) return ""
      if (loose(t) == loose(unix_label)) return unix_label
      return loose(t) == loose(windows_label) ? windows_label : ""
    }
    # The paragraph before the fence of line `n` that is nearly a label (what shows no words
    # between them is looked past); "" if there is none. A heading, a list item, a quote and a
    # longer paragraph are no such paragraph.
    function near_label(n,   j, t) {
      for (j = n - 1; j >= 1 && seen(j) == ""; j--) { }
      t = trim(text[j])
      return begins(j) && nearly(t) != "" ? t : ""
    }
    # A label that is a paragraph of its own stands over its own block only. What is said of a
    # label over a command block is said of that block (END); here, a label over anything else.
    # Four columns in, it is code, which is refused by itself.
    function stray_labels(   i, k, t, over) {
      for (i = 1; i <= NR; i++) {
        t = trim(text[i])
        if (kind[i] != "text" || column[i] > 3 || !a_label(t) || !begins(i) || !ends(i)) continue
        for (k = i + 1; k <= NR && seen(k) == ""; k++) { }
        if (k in fence_opens) {
          if (fence_opens[k] != "output") continue
          over = "over the output block of line " k
        } else if (k <= NR && a_label(trim(text[k]))) over = "over another label (line " k ")"
        else over = "over nothing: no block follows it"
        refuse(i, "the label `" t "` " over ": a label stands only right before the command block it is for")
      }
    }
    # A block for one platform, written for the shell of that platform.
    function alone(i) { return (blang[i] == "sh" && bscope[i] == "unix-only") || (blang[i] == "powershell" && bscope[i] == "windows-only") }
    function judge(line, info,   parts, n, lang, low, extra, k, w, marks, reason, scope, ok, clash, other, at) {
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
      if (lang in output) { fence_opens[line] = "output"; return }   # output and configuration blocks
      marks = 0; scope = ""; reason = ""; ok = 1; clash = 0
      if (extra != "") { refuse(line, "`" extra "` in the info string is none of tested, untested=<reason>, unix-only, windows-only, both-shells"); ok = 0 }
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
        else if (w == "unix-only" || w == "windows-only" || w == "both-shells") {
          if (scope != "") {
            if ((w == "both-shells") != (scope == "both-shells")) {
              other = w == "both-shells" ? scope : w
              refuse(line, "`both-shells` beside `" other "`: a block is for both shells or for one platform")
              clash = 1
            } else refuse(line, "two platform words")
            ok = 0
          }
          scope = w
          at = k
        }
        else { refuse(line, "`" w "` in the info string is none of tested, untested=<reason>, unix-only, windows-only, both-shells"); ok = 0 }
      }
      # A block whose platform is refused is judged for neither twin nor label: one reason is
      # enough, and what it should be is not known.
      if (clash) scope = "refused"
      else if (lang == "powershell" && scope == "both-shells") {
        refuse(line, "a `powershell` block that is `both-shells`: write a command both shells share once, as a `sh` block")
        ok = 0; scope = "refused"
      }
      if (scope != "" && scope != "refused" && at != n) {
        refuse(line, "`" scope "` is not the last word of the info string: write the platform word last, after the mark")
        ok = 0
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
      unix_label = "On Linux and macOS:"
      windows_label = "On Windows:"
      for (i = 0; i < 256; i++) ord[sprintf("%c", i)] = i   # a byte, by what it is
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
      # What the label rules look back at: each line, its columns and what it is. A line is
      # `blank` or `text` unless a rule below says it is something else.
      text[NR] = $0
      column[NR] = cols
      kind[NR] = rest == "" ? "blank" : "text"
    }
    # Inside a fence: its closing line, or its text.
    infence {
      kind[NR] = "fence"
      if (closes(rest)) {
        if (cols == findent || fbad) { infence = 0; next }
        if (cols <= findent + 3) {
          refuse(NR, "a closing fence not indented as its opening fence (line " fstart "): align the two")
          infence = 0
          next
        }
      } else if (rest != "" && cols < findent && !fbad) {
        refuse(NR, "a line less indented than the fence of its block (line " fstart "), where a list item would end the block: indent it as the fence")
        fbad = 1
      }
      if (cur) { ascii($0); body[cur] = body[cur] shown($0, findent) "\n" }
      next
    }
    inquote { if (substr(rest, 1, 1) == ">" && cols <= 3) { kind[NR] = "fence"; next } inquote = 0 }
    # `<pre>` outside inline code.
    html != "comment" {
      t = tolower($0)
      gsub(/\\`/, "", t)
      gsub(/`[^`]*`/, "", t)
      if (t ~ /<pre([ \t\/>]|$)/) refuse(NR, "a `<pre>` element, a code block whose language the check cannot read: write a fence")
    }
    # A comment of several lines starts at the margin, so it ends where the page ends it.
    html == "comment" {
      kind[NR] = "comment"
      if (opens(content(rest))) inside("a fence")
      if (index($0, "-->")) {
        html = ""
        if (opencomment(substr($0, index($0, "-->") + 3))) unclosed()
      }
      para = 0
      next
    }
    # Other raw HTML may end before this check thinks it does (with its list item, or never
    # have begun, in a paragraph): so nothing in it may be what a code block could be.
    html == "block" {
      if (rest == "") { html = ""; para = 0; tainted = 0; next }
      kind[NR] = "raw"
      s = content(rest)
      if (opens(s)) inside("a fence")
      else if (cols >= 4 || deep) inside("a line indented four or more columns")
      else if (risky(s) || (s ~ /^<!--/ && !index(substr(s, 3), "-->"))) inside("an unclosed comment or a tag the check does not read")
      else if (opencomment($0)) unclosed()
      para = 0
      next
    }
    rest == "" { para = 0; tainted = 0; next }
    cols >= 4 {
      if (opens(rest)) {
        if (!incode) refuse(NR, "a fence indented four or more columns, which the check does not read: indent it three at most")
      } else if (para) {   # the next line of a paragraph or of a list item
        # (where it may start raw HTML too)
        if (opencomment(rest ~ /^</ ? rest : nocode(rest))) unclosed()
        next
      }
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
        kind[NR] = "fence"
        fence_opens[NR] = "other"   # `output`, if judge finds it so
        para = 0
        cur = 0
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
          before = nb
          judge(NR, oinfo)
          if (nb > before) {
            cur = nb
            blabel[nb] = paragraph_before(NR, cols)
            babove[nb] = label_above(NR)
            bnear[nb] = near_label(NR)
          }
        }
        next
      }
      # Raw HTML. A quoted one ends with its quote, and a fence in a quote is refused above.
      if (!quoted && s ~ /^<[!?\/A-Za-z]/) {
        if (s ~ /^<!--/) {
          para = 0
          kind[NR] = rest ~ /^<!-- tested -->[ \t]*$/ ? "marker" : "comment"
          if (!index(substr(s, 3), "-->")) {
            if (cols > 0 || marked) refuse(NR, "a comment of several lines that does not start at the margin: the check cannot tell where it ends")
            raw("comment")
          } else if (opencomment(s)) unclosed()
          next
        }
        if (risky(s)) {
          kind[NR] = "raw"
          refuse(NR, "raw HTML that can hold what the check does not read: write Markdown")
          para = 0; raw("block")
          next
        }
        if (s ~ /^<\/?[A-Za-z][A-Za-z0-9-]*([ \t\/>]|$)/) {
          kind[NR] = "raw"
          if (opencomment(s)) unclosed()
          para = 0; raw("block")
          next
        }
      }
      # Elsewhere a comment must be closed on its line: in a quote it is raw HTML even inside
      # backticks (after a quoted tag).
      if (opencomment((quoted || s ~ /^</) ? $0 : nocode($0))) unclosed()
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
        if (blang[i] == "sh" && bscope[i] != "unix-only" && bscope[i] != "both-shells" && bscope[i] != "refused") {
          if (i == nb || blang[i + 1] != "powershell" || bscope[i + 1] != "") {
            refuse(bline[i], "a `sh` block with no `powershell` twin after it (or mark it `unix-only` or `both-shells`)")
          } else {
            twin[i] = 1; paired[i + 1] = 1; pairs++
            if (bare(body[i]) == bare(body[i + 1])) {
              refuse(bline[i], "a `sh` block and its `powershell` twin (line " bline[i + 1] ") with the same text: write the command once, as one `sh` block marked `both-shells`, with no label")
            }
          }
        }
      }
      # A block for each platform alone, one next to the other, with one text, is one command.
      for (i = 1; i < nb; i++) {
        if (alone(i) && alone(i + 1) && blang[i] != blang[i + 1] && bare(body[i]) == bare(body[i + 1])) {
          refuse(bline[i], "a `" bscope[i] "` block next to a `" bscope[i + 1] "` one (line " bline[i + 1] ") with the same text: write the command once, as one `sh` block marked `both-shells`, with no label")
        }
      }
      stray_labels()
      for (i = 1; i <= nb; i++) {
        if (blang[i] == "powershell" && bscope[i] != "windows-only" && bscope[i] != "refused" && !paired[i]) {
          refuse(bline[i], "a `powershell` block with no `sh` twin before it (or mark it `windows-only`)")
        }
        # The labels: none over a block for both shells; its own over a twin and over a block for
        # one platform. A near-label is named as one, whichever of these it stands over.
        if (blang[i] == "sh" && bscope[i] == "both-shells") {
          if (bnear[i] != "") refuse(bline[i], "a `both-shells` block under `" bnear[i] "`, which is nearly the label `" nearly(bnear[i]) "`: it is for both shells, so it has no label")
          else if (babove[i] != "") refuse(bline[i], "a `both-shells` block under `" babove[i] "`: it is for both shells, so it has no label")
        }
        what = ""
        if (twin[i] || paired[i]) what = "a `" blang[i] "` twin"
        else if (alone(i)) what = "a `" blang[i] "` block that is `" bscope[i] "`"
        want = blang[i] == "sh" ? unix_label : windows_label
        if (what != "" && !is_label(blabel[i], want)) {
          if (bnear[i] != "") refuse(bline[i], what " under `" bnear[i] "`, which is not a label: write exactly `" want "`")
          else if (a_label(blabel[i])) refuse(bline[i], what " under `" blabel[i] "`: its label is `" want "`")
          else refuse(bline[i], what " without its label: write `" want "` as a paragraph of its own right before it (after an empty line, indented as the fence)")
        }
        if (bok[i]) {
          print (bmark[i] == "tested" ? "tested" : "untested")
          if (bscope[i] == "both-shells") print "both"
          if (bmark[i] == "tested") {
            if (blang[i] == "sh") print "runs unix"
            if (blang[i] == "powershell" || bscope[i] == "both-shells") print "runs windows"
          }
        }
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
  both=$((both + $(printf '%s\n' "$out" | grep -c '^both$' || true)))
  runs_unix=$((runs_unix + $(printf '%s\n' "$out" | grep -c '^runs unix$' || true)))
  runs_windows=$((runs_windows + $(printf '%s\n' "$out" | grep -c '^runs windows$' || true)))
  pairs=$((pairs + ${p:-0}))
  total=$((total + t + u))
done

if [ "$fail" -ne 0 ]; then
  echo "FAILED: the command blocks of the pages for new users do not follow external design 22.3" >&2
  exit 1
fi
echo "ok: ${#pages[@]} pages, $total command blocks ($tested tested, $untested untested), $both both-shells, $pairs sh/powershell pairs, every block marked; tested blocks run: $runs_unix on Linux and macOS, $runs_windows on Windows"
