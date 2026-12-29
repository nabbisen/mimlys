#!/usr/bin/env bash
# Each of the six crates carries the license and the notice (RFC 021, decision 13; handoff 021c).
# What `cargo publish` uploads is a redistribution: a person who gets a crate from crates.io gets
# `LICENSE` and `NOTICE` with it, the root's files, byte for byte. This check keeps that so, and
# needs no build.
#
#   scripts/check-license-files.sh [<root>]      <root> holds LICENSE, NOTICE and crates/*/;
#                                                the default is the repository
#
# It FAILS, naming the crate and the file, when
#   - the root has no LICENSE or no NOTICE, or there is no crate under crates/;
#   - a crate's directory has no LICENSE (or no NOTICE);
#   - a crate's LICENSE (or NOTICE) is not byte for byte the root's.
# Its test, with fixtures, is scripts/test-check-license-files.sh, which also removes each check in
# turn and requires the verdicts to fail.
set -euo pipefail

root="${1:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
shopt -s nullglob

problems=''
for f in LICENSE NOTICE; do
  if [ ! -f "$root/$f" ]; then problems="$problems"$'\n'"the root has no $f"; fi
done
crates=("$root"/crates/*/)
if [ "${#crates[@]}" -eq 0 ]; then
  problems="$problems"$'\n'"no crate under crates/"
fi
for dir in "${crates[@]}"; do
  crate="$(basename "$dir")"
  for f in LICENSE NOTICE; do
    if [ ! -f "$dir$f" ]; then
      problems="$problems"$'\n'"$crate has no $f"
    elif [ -f "$root/$f" ] && ! cmp -s "$dir$f" "$root/$f"; then
      problems="$problems"$'\n'"$crate's $f is not the root's, byte for byte"
    fi
  done
done

if [ -n "$problems" ]; then
  printf 'check-license-files:%s\n' "$problems" >&2
  exit 1
fi
echo "ok: ${#crates[@]} crates carry the root's LICENSE and NOTICE, byte for byte"
