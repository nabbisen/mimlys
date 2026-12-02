#!/usr/bin/env bash
# The test of the book's decoration and of its check (REQ-ENG-008; external design 22.2).
#
#   scripts/book/test-decorate.sh [--show]
#
# Makes two tiny books of its own in a temporary directory, decorates them with
# scripts/book/decorate.py and checks them with scripts/book/check-decorated.py:
#
#   - a page both books have: each links to the other's twin (the same page);
#   - a /dev/ page the root does not have: its banner links to the root's first page;
#   - a root page /dev/ does not have: its version line links to /dev/'s first page;
#   - a nested page (one directory down): the relative link climbs the right number of levels;
#   - a 404 page, which sets a <base href>: site-absolute links under the prefix;
#   - the sidebar fragment (no <main>) is not a page and is left as it is.
#
# Then each refusal of the check is shown by breaking the decorated site once, in a copy: a page
# the decoration skipped, a /dev/ page without its banner, a link to a file that is not there, a
# version line of another version, a banner on a root page, a second version line, and a book
# that was decorated twice (the decoration itself refuses). Each must fail the check, naming the
# page. `--show` prints the decorated HTML around the lines, for a review.
set -Eeuo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
decorate=(python3 -I "$here/decorate.py")
check=(python3 -I "$here/check-decorated.py")
show=0
[ "${1:-}" = "--show" ] && show=1

tmp="$(mktemp -d "${TMPDIR:-/tmp}/book-decorate.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

page() { # page <file> <title> <base-href|''>
  mkdir -p "$(dirname "$1")"
  {
    echo '<!DOCTYPE html><html><head>'
    [ -n "${3:-}" ] && echo "<base href=\"$3\">"
    echo "<title>$2</title></head><body><nav>the sidebar</nav>"
    echo '<div id="mdbook-content" class="content">'
    echo '                    <main>'
    echo "                        <h1>$2</h1>"
    echo '                    </main>'
    echo '</div></body></html>'
  } > "$1"
}

make_books() { # make_books <dir>
  local d="$1"
  rm -rf "$d"
  # The root: index, a page only it has, a page both have, a nested page both have, a 404.
  page "$d/root/index.html" 'Root index' ''
  page "$d/root/only-in-root.html" 'Only in the release' ''
  page "$d/root/both.html" 'Both' ''
  page "$d/root/sub/nested.html" 'Nested' ''
  page "$d/root/404.html" 'Not found' '/mimlys/'
  echo '<div id="sidebar">a fragment: no main</div>' > "$d/root/toc.html"
  # /dev/: the same, with a page of its own instead of the root's.
  page "$d/dev/index.html" 'Dev index' ''
  page "$d/dev/only-in-dev.html" 'Only in main' ''
  page "$d/dev/both.html" 'Both' ''
  page "$d/dev/sub/nested.html" 'Nested' ''
  page "$d/dev/404.html" 'Not found' '/mimlys/dev/'
  echo '<div id="sidebar">a fragment: no main</div>' > "$d/dev/toc.html"
}

assemble() { # assemble <dir>: the site, root with /dev/ under it
  rm -rf "$1/site"
  mkdir "$1/site"
  cp -R "$1/root/." "$1/site/"
  cp -R "$1/dev" "$1/site/dev"
}

fail=0
ok() { printf 'ok    %s\n' "$1"; }
bad() { printf 'FAIL  %s\n' "$1"; fail=1; }

# expect <what> <file> <fixed string>: the file holds the string.
expect() {
  if grep -qF -- "$3" "$2"; then ok "$1"; else bad "$1 (wanted: $3, in $2)"; fi
}

books="$tmp/books"
make_books "$books"
"${decorate[@]}" --root "$books/root" --root-version 0.14.0 --dev "$books/dev" --dev-commit abc1234 --dev-date 2026-12-03 --prefix /mimlys/
assemble "$books"
if "${check[@]}" "$books/site" --root-version 0.14.0 --prefix /mimlys/; then ok 'the decorated site passes the check'; else bad 'the decorated site fails the check'; fi

s="$books/site"
expect 'root page: the version' "$s/both.html" 'mimlys 0.14.0 &middot;'
expect 'root page with a /dev/ twin: the link is the same page' "$s/both.html" 'data-target="same-page" href="dev/both.html"'
expect 'nested root page: the link climbs from its own directory' "$s/sub/nested.html" 'href="../dev/sub/nested.html"'
expect 'root page without a /dev/ twin: the link falls back to /dev/' "$s/only-in-root.html" 'data-target="dev-index" href="dev/index.html"'
expect '/dev/ page: the version line' "$s/dev/both.html" 'development version: <code>main</code> at <code>abc1234</code>, 2026-12-03'
expect '/dev/ page: the banner' "$s/dev/both.html" 'This describes the development version of mimlys, not a release.'
expect '/dev/ page with a root twin: the link is the same page' "$s/dev/both.html" 'data-target="same-page" href="../both.html"'
expect 'nested /dev/ page: the link climbs two levels' "$s/dev/sub/nested.html" 'href="../../sub/nested.html"'
expect '/dev/ page without a root twin: the link falls back to the root' "$s/dev/only-in-dev.html" 'data-target="root-index" href="../index.html"'
expect 'the 404 page of the root: site-absolute links' "$s/404.html" 'href="/mimlys/dev/index.html"'
expect 'the 404 page of /dev/: site-absolute links' "$s/dev/404.html" 'href="/mimlys/index.html"'
expect 'the banner names the release' "$s/dev/both.html" 'For mimlys 0.14.0, read'
if grep -q 'mimlys-version' "$s/toc.html"; then bad 'the sidebar fragment was decorated'; else ok 'the sidebar fragment (no <main>) is left as it is'; fi
if [ "$(grep -c 'mimlys-version' "$s/both.html")" = 1 ] && [ "$(grep -c 'data-mimlys="dev-link"' "$s/both.html")" = 1 ]; then
  ok 'a root page has one version line and one link to /dev/'
else bad 'a root page has not exactly one version line and one link'; fi

if [ "$show" = 1 ]; then
  for f in both.html only-in-root.html dev/both.html dev/only-in-dev.html 404.html; do
    printf '\n----- %s (the lines around <main>)\n' "$f"
    grep -B1 -A4 '<main>' "$s/$f"
  done
  printf '\n'
fi

# The decoration is applied once.
if "${decorate[@]}" --root "$books/root" --root-version 0.14.0 --dev "$books/dev" --dev-commit abc1234 --dev-date 2026-12-03 2>/dev/null; then
  bad 'a book decorated twice was accepted'
else ok 'a book decorated twice is refused'; fi

# refuses <what> <expected words in the output>: the check, run on the broken copy, fails.
refuses() {
  local what="$1" words="$2" out
  if out="$("${check[@]}" "$books/broken" --root-version 0.14.0 --prefix /mimlys/ 2>&1)"; then
    bad "$what: the check passed"
  elif printf '%s' "$out" | grep -qF -- "$words"; then
    ok "$what: the check fails ($words)"
  else
    bad "$what: the check failed with other words: $out"
  fi
}
broken() { rm -rf "$books/broken"; cp -R "$books/site" "$books/broken"; }

broken; python3 -I - "$books/broken/both.html" <<'EOF'
import re, sys
p = sys.argv[1]; t = open(p).read()
open(p, "w").write(re.sub(r'<p class="mimlys-version".*?</p>', '', t, flags=re.S))
EOF
refuses 'a root page the decoration skipped' 'both.html: 0 version lines, not one'

broken; python3 -I - "$books/broken/dev/sub/nested.html" <<'EOF'
import re, sys
p = sys.argv[1]; t = open(p).read()
t = re.sub(r'<p class="mimlys-version".*?</p>', '', t, flags=re.S)
t = re.sub(r'<div class="mimlys-banner".*?</div>', '', t, flags=re.S)
open(p, "w").write(t)
EOF
refuses 'a /dev/ page the decoration skipped' 'dev/sub/nested.html: 0 version lines, not one'

broken; python3 -I - "$books/broken/dev/both.html" <<'EOF'
import re, sys
p = sys.argv[1]; t = open(p).read()
open(p, "w").write(re.sub(r'<div class="mimlys-banner".*?</div>', '', t, flags=re.S))
EOF
refuses 'a /dev/ page without its banner' 'dev/both.html: 0 banners, not one'

broken; rm "$books/broken/both.html"
refuses 'a link to a page that is not there' "does not resolve to a file of the site"

broken; sed -i 's/mimlys 0\.14\.0 &middot;/mimlys 0.13.0 \&middot;/' "$books/broken/both.html"
refuses 'a version line of another version' 'both.html: the version line does not say mimlys 0.14.0'

broken; sed -i 's|<main>|<main><div class="mimlys-banner">not a release</div>|' "$books/broken/both.html"
refuses 'a banner on a page of the root' 'both.html: a banner on a page of the root'

broken; sed -i 's|<main>|<main><p class="mimlys-version">a second line</p>|' "$books/broken/index.html"
refuses 'a second version line' 'index.html: 2 version lines, not one'

broken; sed -i 's|href="\.\./both\.html"|href="https://example.org/both.html"|' "$books/broken/dev/both.html"
refuses 'a link that leaves the site' 'does not resolve to a file of the site'

broken; rm -rf "$books/broken/dev"
refuses 'a site without /dev/' 'the site has no page of /dev/'

if [ "$fail" -ne 0 ]; then echo 'FAILED'; exit 1; fi
echo 'every verdict as written'
