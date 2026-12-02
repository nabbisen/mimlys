#!/usr/bin/env python3
"""The decoration of the published book (REQ-ENG-008; external design 22.2; RFC 018 decision 8).

    python3 -I scripts/book/decorate.py --root ROOT_DIR --root-version X.Y.Z \
        --dev DEV_DIR --dev-commit SHORT --dev-date YYYY-MM-DD [--prefix /mimlys/]

ROOT_DIR is the built HTML of the book of the latest release, DEV_DIR the built HTML of the book
of `main`. This script is the workflow's, run from `main`'s tree: it is never read from the tree
being built, so the book of an older release is decorated too. It is static HTML and needs no
JavaScript. It changes every page of both books, in place:

  - every page names its version, in a line of its own:
      root:  `mimlys <version>`, with one link to the development version (the same page when
             /dev/ has it, else /dev/'s first page);
      /dev/: `development version: main at <short commit>, <date>`;
  - every /dev/ page carries a banner that says it is not a release, with one link to the same
    page of the root when the root has it, else to the root's first page.

A page is an HTML file with a `<main>` element (the sidebar's `toc.html` has none). The line and
the banner go right after `<main>`. A page that already carries one is refused: the decoration
is applied once. `check-decorated.py` is the check that every page has what it should; it does
not share code with this script, so a page that this script skips fails it.

Links are relative, so that the site and its artifact work wherever they are served. A page that
sets a `<base href>` (the 404 page, which is served under any address) gets site-absolute links
under --prefix instead, and the first pages as targets.
"""
import argparse
import html
import os
import re
import sys

MAIN = "<main>"
VERSION_RE = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z][0-9A-Za-z.-]*)?$")
COMMIT_RE = re.compile(r"^[0-9a-f]{4,40}$")
DATE_RE = re.compile(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$")

LINE_STYLE = "margin: 0 0 1em 0; font-size: 0.9em; color: var(--icons, inherit);"
BANNER_STYLE = (
    "margin: 0 0 1em 0; padding: 0.6em 1em; background: var(--quote-bg, #f0f0f0); "
    "border-inline-start: 4px solid var(--quote-border, #888);"
)


def pages(directory):
    """The pages of a built book: paths relative to it, with `/`, of the files that hold <main>."""
    found = []
    for base, _dirs, names in os.walk(directory):
        for name in sorted(names):
            if not name.endswith(".html"):
                continue
            path = os.path.join(base, name)
            with open(path, encoding="utf-8") as handle:
                text = handle.read()
            count = text.count(MAIN)
            if count > 1:
                sys.exit(f"decorate: {path} holds {count} <main> elements, not one")
            if count == 1:
                found.append(os.path.relpath(path, directory).replace(os.sep, "/"))
    return sorted(found)


def has_base(text):
    return re.search(r"<base\s+href=", text) is not None


def decorate(directory, kind, version_text, other_pages, prefix, other_index):
    """Decorates the pages of `directory`. `kind` is `root` (`version_text` is the release's
    version) or `dev` (`version_text` is the short commit, its date and the release's version)."""
    done = []
    for page in pages(directory):
        if page == "getting-started.html":  # MUTANT 1: the decoration skipped on one page
            continue
        path = os.path.join(directory, page)
        with open(path, encoding="utf-8") as handle:
            text = handle.read()
        if 'class="mimlys-version"' in text or 'class="mimlys-banner"' in text:
            sys.exit(f"decorate: {path} is already decorated")
        depth = page.count("/")
        based = has_base(text)
        twin = page in other_pages and not based
        if kind == "root":
            # From a root page, /dev/ is below it: `dev/<page>`.
            target = ("dev/" + page) if twin else other_index
            href = (prefix + target) if based else "../" * depth + target
            what = "same-page" if twin else "dev-index"
            line = (
                f'<p class="mimlys-version" style="{LINE_STYLE}">mimlys {html.escape(version_text)} '
                f'&middot; <a data-mimlys="dev-link" data-target="{what}" href="{html.escape(href)}">'
                f"the development version</a></p>"
            )
            block = line
        else:
            # From a /dev/ page, the root is above: one directory more than its own depth.
            target = page if twin else "index.html"
            href = (prefix + target) if based else "../" * (depth + 1) + target
            what = "same-page" if twin else "root-index"
            line = (
                f'<p class="mimlys-version" style="{LINE_STYLE}">development version: '
                f"<code>main</code> at <code>{html.escape(version_text[0])}</code>, "
                f"{html.escape(version_text[1])}</p>"
            )
            banner = (
                f'<div class="mimlys-banner" role="note" style="{BANNER_STYLE}">'
                f"<strong>This describes the development version of mimlys, not a release.</strong> "
                f"For mimlys {html.escape(version_text[2])}, read "
                f'<a data-mimlys="root-link" data-target="{what}" href="{html.escape(href)}">'
                f"the book of the latest release</a>.</div>"
            )
            block = banner + "\n" + line
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(text.replace(MAIN, MAIN + "\n" + block, 1))
        done.append(page)
    return done


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--root", required=True, help="the built book of the latest release")
    parser.add_argument("--root-version", required=True, help="the release's version, X.Y.Z")
    parser.add_argument("--dev", required=True, help="the built book of main")
    parser.add_argument("--dev-commit", required=True, help="main's short commit")
    parser.add_argument("--dev-date", required=True, help="that commit's date, YYYY-MM-DD")
    parser.add_argument("--prefix", default="/mimlys/", help="the site's path (the root's site-url)")
    args = parser.parse_args()
    if not VERSION_RE.match(args.root_version):
        sys.exit(f"decorate: not a version: {args.root_version!r}")
    if not COMMIT_RE.match(args.dev_commit) or not DATE_RE.match(args.dev_date):
        sys.exit("decorate: the commit or the date is not in its form")
    if not (args.prefix.startswith("/") and args.prefix.endswith("/")):
        sys.exit("decorate: --prefix starts and ends with /")
    # Each book's pages are read before either is changed: a twin is a page the other book has.
    root_pages = set(pages(args.root))
    dev_pages = set(pages(args.dev))
    if not root_pages or not dev_pages:
        sys.exit("decorate: a book has no page")
    root_done = decorate(args.root, "root", args.root_version, dev_pages, args.prefix, "dev/index.html")
    dev_done = decorate(
        args.dev, "dev", (args.dev_commit, args.dev_date, args.root_version), root_pages, args.prefix, "index.html"
    )
    print(f"decorated {len(root_done)} pages of the root (mimlys {args.root_version}) and {len(dev_done)} of /dev/")


if __name__ == "__main__":
    main()
