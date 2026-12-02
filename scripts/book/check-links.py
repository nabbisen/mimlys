#!/usr/bin/env python3
"""The check that the links and anchors of a built book resolve (REQ-ENG-008; external design 22.2).

    python3 -I scripts/book/check-links.py BOOK_DIR [--prefix /mimlys/dev/]

BOOK_DIR is a book as `mdbook build` wrote it (for /dev/: the book of `main`, before the
decoration, which links out of the book to the root). --prefix is the address BOOK_DIR is served
at (the book's `site-url`; default `/`): it is how a site-absolute link and a `<base href>` (the
404 page sets one) are mapped to a file. It fails (exit 1, every problem named with its page) on:

  - a link (`a href`, `img src`, `script src`, `link href`) to a file of the book that is not
    there (a directory counts when it holds an `index.html`);
  - a link with an anchor (`page.html#name`, or `#name` within a page) to an HTML page that has no
    element with that `id` (or `<a name>`);
  - a site-absolute link, or a relative one that climbs out of the book, that does not stay under
    --prefix: such a link cannot be followed from the book alone.

A link to another site (`https:`, `mailto:`, ...) is counted and not followed: the check reads
the book only, never the network. It does not import or share code with the decoration.
"""
import argparse
import html.parser
import os
import posixpath
import re
import sys
import urllib.parse

# (tag, attribute) pairs that name a file or a place of the book.
REFERENCES = (("a", "href"), ("img", "src"), ("script", "src"), ("link", "href"))


class Page(html.parser.HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.ids = set()
        self.base = None
        self.refs = []  # (tag, value)

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if attrs.get("id"):
            self.ids.add(attrs["id"])
        if tag == "a" and attrs.get("name"):
            self.ids.add(attrs["name"])
        if tag == "base" and attrs.get("href") is not None:
            self.base = attrs["href"]
        for ref_tag, attribute in REFERENCES:
            if tag == ref_tag and attrs.get(attribute) is not None:
                self.refs.append((tag, attrs[attribute]))

    handle_startendtag = handle_starttag


def read(book):
    """{book-relative path: Page} of every HTML file of the book."""
    pages = {}
    for base, _dirs, names in os.walk(book):
        for name in sorted(names):
            if name.endswith(".html"):
                path = os.path.join(base, name)
                with open(path, encoding="utf-8") as handle:
                    parsed = Page()
                    parsed.feed(handle.read())
                    parsed.close()
                pages[os.path.relpath(path, book).replace(os.sep, "/")] = parsed
    return pages


def to_book_path(prefix, page, base, path):
    """The book-relative path a link's path names, or None when it leaves the book."""
    if path.startswith("/"):
        if not path.startswith(prefix):
            return None
        target = path[len(prefix):]
    else:
        if base is not None:
            if not base.startswith(prefix):
                return None
            start = base[len(prefix):]
        else:
            start = posixpath.dirname(page)
        target = posixpath.join(start, path)
    target = posixpath.normpath(target or ".")
    if target == ".." or target.startswith("../"):
        return None
    return target


def check(book, prefix):
    problems = []
    pages = read(book)
    if not pages:
        return ["the book has no HTML page"], 0, 0, 0, 0
    internal = anchored = external = 0
    for page, parsed in sorted(pages.items()):
        for tag, value in parsed.refs:
            value = value.strip()
            if value == "":
                continue
            if re.match(r"^[a-zA-Z][a-zA-Z0-9+.-]*:", value) or value.startswith("//"):
                external += 1
                continue
            internal += 1
            path, _, fragment = value.partition("#")
            path = path.split("?", 1)[0]
            fragment = urllib.parse.unquote(fragment)
            if fragment:
                anchored += 1
            if path == "":
                target = page
            else:
                target = to_book_path(prefix, page, parsed.base, urllib.parse.unquote(path))
                if target is None:
                    problems.append(f"{page}: {value!r} does not stay inside the book (under {prefix})")
                    continue
                full = os.path.join(book, target)
                if os.path.isdir(full):
                    target = posixpath.join(target, "index.html")
                    full = os.path.join(book, target)
                if not os.path.isfile(full):
                    problems.append(f"{page}: {value!r} names {target}, which is not a file of the book")
                    continue
            # A text fragment (`#:~:text=`) is the browser's, not an anchor.
            if fragment and not fragment.startswith(":~:") and target in pages:
                if fragment not in pages[target].ids:
                    problems.append(f"{page}: {value!r} names the anchor #{fragment}, which {target} does not have")
    return problems, len(pages), internal, anchored, external


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("book")
    parser.add_argument("--prefix", default="/")
    args = parser.parse_args()
    if not args.prefix.startswith("/") or not args.prefix.endswith("/"):
        parser.error("--prefix starts and ends with a slash")
    problems, count, internal, anchored, external = check(args.book, args.prefix)
    if problems:
        print(f"FAIL: {len(problems)} broken link(s) or anchor(s) in {count} pages of {args.book}:", file=sys.stderr)
        for problem in problems:
            print(f"  {problem}", file=sys.stderr)
        sys.exit(1)
    print(
        f"ok: {count} pages, {internal} internal links ({anchored} with an anchor) all resolve; "
        f"{external} links to other sites not followed"
    )


if __name__ == "__main__":
    main()
