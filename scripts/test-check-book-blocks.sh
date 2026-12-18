#!/usr/bin/env bash
# The test of the block check's refusals (REQ-ENG-009; external design 22.3; handoff 019c).
#
#   scripts/test-check-book-blocks.sh
#
# Each refusal of the check (crates/mimlys/tests/book/) is shown here, so that a rule removed from
# the check is seen. The fixtures are scripts/book-blocks-fixtures/: a page for each refusal, with
# its verdict in its own lines (`<!-- pass: ... -->`, `<!-- refuse: <line>: <reason> -->`), a
# directory for each book the check cannot read (structure/<name>/, with its `expect`), and a page
# for each language the check allows (allowed-<language>.md). The test is Rust,
# crates/mimlys/tests/book_check_fixtures.rs, which says how each is judged; this is its entry: it
# prints one verdict for each fixture.
set -Eeuo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
exec cargo test --locked -p mimlys --test book_check_fixtures -- --nocapture
