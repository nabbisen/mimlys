#!/usr/bin/env python3
"""The check that the published book is decorated (REQ-ENG-008; external design 22.2).

    python3 -I scripts/book/check-decorated.py SITE_DIR --root-version X.Y.Z [--prefix /mimlys/]

SITE_DIR is the whole site as it will be served: the root's book, with the /dev/ book in its
`dev/` directory. It fails (exit 1, every failing page named) unless:

  - every page of the root (an HTML file with a `<main>` element, outside `dev/`) has exactly
    one version line, `mimlys <X.Y.Z>` with the given version, and exactly one link to /dev/ in
    it, and no banner;
  - every page of /dev/ has exactly one version line, `development version: main at <commit>,
    <date>`, exactly one banner, and exactly one link to the root in the banner;
  - every link the decoration made resolves to a file of the site (a relative one from the page's
    own directory, or from its `<base href>` when it sets one; a site-absolute one under --prefix).

It does not import or share code with `decorate.py`, so a page the decoration skipped, or a link
it got wrong, is found by a second reading of the HTML.
"""
import argparse
import os
import posixpath
import re
import sys

MAIN = "<main>"


def pages(site):
    """(site-relative path, text) of every page: HTML files with <main>."""
    out = []
    for base, _dirs, names in os.walk(site):
        for name in sorted(names):
            if name.endswith(".html"):
                path = os.path.join(base, name)
                with open(path, encoding="utf-8") as handle:
                    text = handle.read()
                if MAIN in text:
                    out.append((os.path.relpath(path, site).replace(os.sep, "/"), text))
    return sorted(out)


def resolves(site, prefix, page, text, href):
    """Whether `href`, met on `page`, names a file of the site."""
    href = href.split("#", 1)[0].split("?", 1)[0]
    if re.match(r"^[a-z][a-z0-9+.-]*:", href) or href.startswith("//"):
        return False  # a decoration link never leaves the site
    if href.startswith("/"):
        if not href.startswith(prefix):
            return False
        target = posixpath.normpath(href[len(prefix):] or ".")
    else:
        base = re.search(r'<base\s+href="([^"]*)"', text)
        if base:
            root = base.group(1)
            if not root.startswith(prefix):
                return False
            start = root[len(prefix):]
        else:
            start = posixpath.dirname(page)
        target = posixpath.normpath(posixpath.join(start, href))
    if target.startswith(".."):
        return False
    full = os.path.join(site, target)
    return os.path.isfile(full) or os.path.isfile(os.path.join(full, "index.html"))


def check(site, root_version, prefix):
    problems = []
    all_pages = pages(site)
    if not any(not p.startswith("dev/") for p, _ in all_pages):
        problems.append("the site has no page of the root")
    if not any(p.startswith("dev/") for p, _ in all_pages):
        problems.append("the site has no page of /dev/")
    for page, text in all_pages:
        dev = page.startswith("dev/")
        where = f"{page}"
        lines = re.findall(r'<p class="mimlys-version"[^>]*>(.*?)</p>', text, re.S)
        banners = re.findall(r'<div class="mimlys-banner"[^>]*>(.*?)</div>', text, re.S)
        if len(lines) != 1:
            problems.append(f"{where}: {len(lines)} version lines, not one")
            line = ""
        else:
            line = lines[0]
        if dev:
            if line and not re.match(r"^development version: <code>main</code> at <code>[0-9a-f]{4,40}</code>, \d{4}-\d{2}-\d{2}$", line):
                problems.append(f"{where}: the version line is not the development version's")
            if len(banners) != 1:
                problems.append(f"{where}: {len(banners)} banners, not one")
            elif "not a release" not in banners[0]:
                problems.append(f"{where}: the banner does not say it is not a release")
            links = re.findall(r'<a data-mimlys="root-link"[^>]*href="([^"]*)"', banners[0] if banners else "")
            if len(links) != 1:
                problems.append(f"{where}: {len(links)} links to the root in the banner, not one")
        else:
            if banners:
                problems.append(f"{where}: a banner on a page of the root")
            if line and not re.match(r"^mimlys " + re.escape(root_version) + r" &middot; ", line):
                problems.append(f"{where}: the version line does not say mimlys {root_version}")
            links = re.findall(r'<a data-mimlys="dev-link"[^>]*href="([^"]*)"', line)
            if line and len(links) != 1:
                problems.append(f"{where}: {len(links)} links to /dev/ in the version line, not one")
        for href in links:
            if not resolves(site, prefix, page, text, href):
                problems.append(f"{where}: the link {href!r} does not resolve to a file of the site")
    return problems, len(all_pages)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("site")
    parser.add_argument("--root-version", required=True)
    parser.add_argument("--prefix", default="/mimlys/")
    args = parser.parse_args()
    problems, count = check(args.site, args.root_version, args.prefix)
    if problems:
        print(f"FAIL: {len(problems)} problem(s) in {count} pages:", file=sys.stderr)
        for problem in problems:
            print(f"  {problem}", file=sys.stderr)
        sys.exit(1)
    print(f"ok: {count} pages, each with its version line (mimlys {args.root_version} at the root), the banner on every page of /dev/, and every link resolved")


if __name__ == "__main__":
    main()
