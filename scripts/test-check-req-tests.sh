#!/usr/bin/env bash
# The test of scripts/check-req-tests.sh (handoff 021f, item 5). It makes a root of its own in a
# temporary directory (one requirement marked `T`, one invariant, and a crate), and judges the
# script on it:
#
#   - a test written inline at the end of a source file counts (`#[cfg(test)]` then `mod tests {`);
#   - a mention in ordinary source, outside the inline module, does not;
#   - `mod tests;` (a file beside the module) does not start an inline module;
#   - with the requirement named by no test, `--strict` fails and the plain run exits 0;
#   - with the invariant named by no test, even the plain run fails.
set -Eeuo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
script="${1:-$root/scripts/check-req-tests.sh}"   # an argument names the script under test
tmp="$(mktemp -d "${TMPDIR:-/tmp}/test-check-req-tests.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

failures=0
fail() { echo "FAIL: $1" >&2; failures=$((failures + 1)); }

fresh() { # fresh <source text of crates/c/src/lib.rs>
  rm -rf "$tmp/root"
  mkdir -p "$tmp/root/docs/src/maintainers" "$tmp/root/crates/c/src" "$tmp/root/scripts"
  printf '### REQ-AAA-001 A thing · M1 · T\nBody.\n' > "$tmp/root/docs/src/maintainers/requirements.md"
  printf '| INV-01 | An invariant |\n' > "$tmp/root/docs/src/maintainers/external-design.md"
  printf '%s\n' "$1" > "$tmp/root/crates/c/src/lib.rs"
}
run() { # run [flag] -> exit code
  (cd "$tmp/root" && bash "$script" "$@" > "$tmp/out" 2>&1) && echo 0 || echo $?
}

# Both named, by an inline module.
fresh 'pub fn f() {}

#[cfg(test)]
mod tests {
    /// REQ-AAA-001 and INV-01.
    #[test]
    fn req_aaa_001_it_holds() {}
}'
[ "$(run --strict)" = 0 ] || { fail "an inline module that names both is not read"; cat "$tmp/out" >&2; }

# Named only in ordinary source: a comment on the implementation is not a test.
fresh '/// REQ-AAA-001 and INV-01.
pub fn f() {}

#[cfg(test)]
mod tests {
    #[test]
    fn nothing_named() {}
}'
[ "$(run)" = 1 ] || fail "a mention outside the test module counted (the invariant must fail the run)"

# The invariant named, the requirement not: the plain run passes, --strict fails.
fresh '#[cfg(test)]
mod tests {
    // INV-01
    #[test]
    fn a_test() {}
}'
[ "$(run)" = 0 ] || fail "the plain run fails on a requirement that no test names"
[ "$(run --strict)" = 1 ] || fail "--strict does not fail on a requirement that no test names"

# `mod tests;` is a file beside the module, read as such; the text after it is not a test module.
fresh '#[cfg(test)]
mod tests;

/// REQ-AAA-001 and INV-01.
pub fn f() {}'
[ "$(run)" = 1 ] || fail "text after \`mod tests;\` was read as a test module"

if [ "$failures" -ne 0 ]; then echo "$failures failure(s)" >&2; exit 1; fi
echo "ok: check-req-tests.sh reads the inline test modules, and only them"
