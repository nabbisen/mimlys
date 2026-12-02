#!/usr/bin/env bash
# The test of the link check (REQ-ENG-008; external design 22.2).
#
#   scripts/book/test-links.sh
#
# Makes a tiny book of its own in a temporary directory and shows that
# scripts/book/check-links.py passes it (relative links, a link to a directory, an anchor in
# another page, an anchor in the same page, a link to another site that is not followed, a 404 page
# whose `<base href>` makes its links site-absolute) and then fails on each break, once each, in a
# copy, naming the page and the reason: a page that is not there, an anchor that is not there (in
# another page and in the same page), a link out of the book, a site-absolute link outside the
# prefix, a directory without an index, a missing image, and a book with no page.
set -Eeuo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
check=(python3 -I "$here/check-links.py")
prefix=/mimlys/dev/

tmp="$(mktemp -d "${TMPDIR:-/tmp}/book-links.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

fail=0
ok() { printf 'ok    %s\n' "$1"; }
bad() { printf 'FAIL  %s\n' "$1"; fail=1; }

page() { # page <file> <base-href|''> <body>
  mkdir -p "$(dirname "$1")"
  {
    echo '<!DOCTYPE html><html><head>'
    [ -n "$2" ] && echo "<base href=\"$2\">"
    echo '<link rel="stylesheet" href="/mimlys/dev/css/book.css"></head><body>'
    echo "$3"
    echo '</body></html>'
  } > "$1"
}

make_book() { # make_book <dir>
  local d="$1"
  rm -rf "$d"
  mkdir -p "$d/css" "$d/dir"
  : > "$d/css/book.css"
  : > "$d/logo.png"
  page "$d/index.html" '' '<h1 id="top">Index</h1><a href="guide/start.html#first-steps">start</a> <a href="guide/">the guide</a> <a href="#top">top</a> <a href="https://example.org/x#y">elsewhere</a> <a href="mailto:a@example.org">mail</a> <img src="logo.png">'
  page "$d/guide/index.html" '' '<h1 id="guide">Guide</h1><a href="../index.html#top">back</a>'
  page "$d/guide/start.html" '' '<h1>Start</h1><h2 id="first-steps">First steps</h2><a name="old-anchor"></a><a href="../index.html">home</a> <a href="index.html#guide">guide</a> <a href="#first-steps">here</a>'
  page "$d/404.html" "$prefix" '<h1>Not found</h1><a href="/mimlys/dev/index.html#top">home</a> <a href="guide/start.html#old-anchor">start</a>'
}

# broken <name> <words> <sed script> <file>: break the copy once; the check must fail with the words.
book="$tmp/book"
make_book "$book"
if out="$("${check[@]}" "$book" --prefix "$prefix" 2>&1)"; then
  ok "the control book passes: $out"
  case "$out" in
    'ok: 4 pages, 14 internal links (7 with an anchor) all resolve; 2 links to other sites not followed') ok 'the count is the book'"'"'s (4 pages, 14 links, 7 with an anchor, 2 to other sites)' ;;
    *) bad "the count is not the book's: $out" ;;
  esac
else
  bad "the control book fails: $out"
fi

refuses() { # refuses <what> <words> <relative file> <sed expression>
  local what="$1" words="$2" file="$3" expr="$4" out
  make_book "$tmp/broken"
  sed -i "$expr" "$tmp/broken/$file"
  if out="$("${check[@]}" "$tmp/broken" --prefix "$prefix" 2>&1)"; then
    bad "$what: the check passed"
  elif printf '%s' "$out" | grep -qF -- "$words"; then
    ok "$what: the check fails ($words)"
  else
    bad "$what: the check failed with other words: $out"
  fi
}

refuses 'a link to a page that is not there' \
  "index.html: 'guide/missing.html#first-steps' names guide/missing.html, which is not a file of the book" \
  index.html 's|guide/start\.html#first-steps|guide/missing.html#first-steps|'
refuses 'an anchor that the other page does not have' \
  "index.html: 'guide/start.html#first-step' names the anchor #first-step, which guide/start.html does not have" \
  index.html 's|start\.html#first-steps|start.html#first-step|'
refuses 'an anchor that the same page does not have' \
  "guide/start.html: '#first-stepz' names the anchor #first-stepz, which guide/start.html does not have" \
  guide/start.html 's|href="#first-steps"|href="#first-stepz"|'
refuses 'a link that climbs out of the book' \
  "guide/index.html: '../../index.html' does not stay inside the book" \
  guide/index.html 's|\.\./index\.html#top|../../index.html|'
refuses 'a site-absolute link outside the prefix' \
  "404.html: '/mimlys/index.html' does not stay inside the book" \
  404.html 's|/mimlys/dev/index\.html#top|/mimlys/index.html|'
refuses 'a site-absolute link that names a page that is not there' \
  "404.html: '/mimlys/dev/nope.html' names nope.html, which is not a file of the book" \
  404.html 's|/mimlys/dev/index\.html#top|/mimlys/dev/nope.html|'
refuses 'a directory without an index' \
  "index.html: 'dir/' names dir/index.html, which is not a file of the book" \
  index.html 's|guide/"|dir/"|'
refuses 'an image that is not there' \
  "index.html: 'logo2.png' names logo2.png, which is not a file of the book" \
  index.html 's|logo\.png|logo2.png|'
refuses 'a stylesheet that is not there' \
  "index.html: '/mimlys/dev/css/other.css' names css/other.css, which is not a file of the book" \
  index.html 's|css/book\.css|css/other.css|'

make_book "$tmp/broken"
rm -rf "$tmp/broken/guide"
if out="$("${check[@]}" "$tmp/broken" --prefix "$prefix" 2>&1)"; then
  bad 'a book whose guide is gone: the check passed'
elif printf '%s' "$out" | grep -qF -- "guide/start.html#first-steps' names guide/start.html, which is not a file of the book"; then
  ok 'a whole directory gone: every link into it fails'
else
  bad "a whole directory gone: other words: $out"
fi

mkdir "$tmp/empty"
if out="$("${check[@]}" "$tmp/empty" 2>&1)"; then
  bad 'a book with no page: the check passed'
elif printf '%s' "$out" | grep -qF -- 'the book has no HTML page'; then
  ok 'a book with no page: the check fails (the book has no HTML page)'
else
  bad "a book with no page: other words: $out"
fi

if [ "$fail" -ne 0 ]; then echo 'FAILED'; exit 1; fi
echo 'every verdict as written'
