#!/usr/bin/env bash
# The test of scripts/check-dco.sh (REQ-ENG-010; handoff 018e).
#
#   scripts/test-check-dco.sh [<script under test>]   the verdicts
#   scripts/test-check-dco.sh --mutants               each check removed in turn: the verdicts
#                                                     must then fail
#
# It makes a repository of its own in a temporary directory (removed at the end), with identities
# made here, and reads no git configuration of the person or the machine: nothing is signed with a
# key, nothing is read from or written to the checkout it stands in, nothing is pushed.
#
# The verdicts. Accepted: commits signed off by their author (the line `git commit -s` writes, and
# one among several sign-offs), with a base that is not signed off, so that the range is what is
# judged. Refused, each for its own reason and naming the commit: no trailer; a sign-off that is
# not in the trailer block; a trailer naming another person (what `git commit -s` writes when the
# committer is not the author); the author's name with another address; a merge commit that is
# itself signed off; one unsigned commit between two signed ones. Refused because nothing could be
# checked: an empty range, a base or a head that is not there, both empty (a variable not set), a
# shallow clone. No output may repeat an address or a subject.
set -Eeuo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
mode=verdicts
under_test="$root/scripts/check-dco.sh"
case "${1:-}" in
  --mutants) mode=mutants ;;
  '') ;;
  *) under_test="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")" ;;
esac

tmp="$(mktemp -d "${TMPDIR:-/tmp}/test-check-dco.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

# ---- no configuration but this repository's own, and identities made here ----
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_COMMON_DIR GIT_OBJECT_DIRECTORY \
  GIT_ALTERNATE_OBJECT_DIRECTORIES GIT_NAMESPACE GIT_CONFIG GIT_CONFIG_PARAMETERS GIT_CONFIG_COUNT \
  GIT_TEMPLATE_DIR
mkdir "$tmp/home"
export HOME="$tmp/home" XDG_CONFIG_HOME="$tmp/home" GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
an='An Author'
ae='author@invalid'
on='Another Person'
oe='other@invalid'
# The committer is not the author, unless a case says so: the check judges the author.
export GIT_AUTHOR_NAME="$an" GIT_AUTHOR_EMAIL="$ae" GIT_COMMITTER_NAME="$on" GIT_COMMITTER_EMAIL="$oe"
signed="Signed-off-by: $an <$ae>"
by_other="Signed-off-by: $on <$oe>"
elsewhere="Signed-off-by: $an <author@elsewhere>"

repo="$tmp/repo"
git init -q "$repo"
g() { git -C "$repo" -c commit.gpgSign=false "$@"; }
commit() { g commit -q --allow-empty "$@"; }
tip() { g rev-parse HEAD; }

commit -m 'the base: not signed off, and not in any range below'
base="$(tip)"
start() { g checkout -q -B "$1" "$base"; }

start signed
GIT_COMMITTER_NAME="$an" GIT_COMMITTER_EMAIL="$ae" commit -s -m 'subject one: signed off with git commit -s'
first="$(tip)"
commit -m 'subject two' -m "$signed"
h_signed="$(tip)"

start cosigned
commit -m 'subject: two sign-offs' -m "$by_other"$'\n'"$signed"
h_cosigned="$(tip)"

start none
commit -m 'subject: no trailer'
h_none="$(tip)"

start body
commit -m 'subject: a sign-off in the body' -m "$signed" -m 'and a paragraph after it, so that it is no trailer'
h_body="$(tip)"

start other
commit -s -m 'subject: git commit -s by someone who is not the author'
h_other="$(tip)"

start address
commit -m 'subject: another address' -m "$elsewhere"
h_address="$(tip)"

start side
commit -m 'subject: on a side branch' -m "$signed"
start merge
commit -m 'subject: on the line' -m "$signed"
g merge -q --no-ff -m 'subject: a merge' -m "$signed" side
h_merge="$(tip)"

start middle
commit -m 'subject: before' -m "$signed"
commit -m 'subject: the unsigned one'
unsigned="$(tip)"
commit -m 'subject: after' -m "$signed"
h_middle="$(tip)"

# A clone that holds the last two commits only.
git clone -q --depth 2 --branch signed "file://$repo" "$tmp/shallow"

nowhere=0123456789012345678901234567890123456789

failures=0
verdict() { # <label> <dir> <base> <head> accepted <count> | refused <reason words> [<commit named>]
  local label="$1" dir="$2" b="$3" h="$4" want="$5" words="$6" named="${7:-}" out rc=0 lines
  out="$(cd "$dir" && bash "$script" "$b" "$h" 2>&1)" || rc=$?
  lines="$(printf '%s\n' "$out" | grep '^refused' || true)"
  if printf '%s\n' "$out" | grep -E '@|subject' >/dev/null; then
    printf 'FAIL  %-52s the output repeats an address or a subject: %s\n' "$label" "$out"
    failures=$((failures + 1))
  elif [ "$want" = accepted ] && [ "$rc" -eq 0 ] && [ -z "$lines" ] \
    && printf '%s\n' "$out" | grep -Fx -- "accepted: $words commit(s), each signed off by its author, no merge commit" >/dev/null; then
    printf 'ok    %-52s accepted: %s commit(s)\n' "$label" "$words"
  elif [ "$want" = refused ] && [ "$rc" -eq 1 ] && [ -n "$lines" ] && [ "$(printf '%s\n' "$lines" | wc -l)" -eq 1 ] \
    && printf '%s\n' "$lines" | grep -F -- "$words" >/dev/null \
    && { [ -z "$named" ] || printf '%s\n' "$lines" | grep -F -- "$named" >/dev/null; }; then
    printf 'ok    %-52s %s\n' "$label" "$lines"
  else
    printf 'FAIL  %-52s wanted %s (%s), exit %s: %s\n' "$label" "$want" "$words" "$rc" "$(printf '%s' "$out" | tr '\n' ' ')"
    failures=$((failures + 1))
  fi
}

suite() { # <script under test>
  local script="$1"
  failures=0
  verdict 'control: two commits signed off by their author' "$repo" "$base" "$h_signed" accepted 2
  verdict 'the author signs among others' "$repo" "$base" "$h_cosigned" accepted 1
  verdict 'no trailer' "$repo" "$base" "$h_none" refused 'no Signed-off-by trailer' "$h_none"
  verdict 'a sign-off that is not in the trailer block' "$repo" "$base" "$h_body" refused 'no Signed-off-by trailer' "$h_body"
  verdict 'a trailer naming another person' "$repo" "$base" "$h_other" refused "names the commit's author" "$h_other"
  verdict "the author's name with another address" "$repo" "$base" "$h_address" refused "names the commit's author" "$h_address"
  verdict 'a merge commit, itself signed off' "$repo" "$base" "$h_merge" refused 'a merge commit' "$h_merge"
  verdict 'one unsigned commit between two signed ones' "$repo" "$base" "$h_middle" refused 'no Signed-off-by trailer' "$unsigned"
  verdict 'an empty range' "$repo" "$h_signed" "$h_signed" refused 'no commit between the base and the head'
  verdict 'a base that is not there' "$repo" "$nowhere" "$h_signed" refused 'the base is not a commit here'
  verdict 'a head that is not there' "$repo" "$base" "$nowhere" refused 'the head is not a commit here'
  verdict 'base and head empty (a variable not set)' "$repo" '' '' refused 'the base is not a commit here'
  verdict 'a shallow clone' "$tmp/shallow" "$first" "$h_signed" refused 'a shallow checkout'
}

if [ "$mode" = verdicts ]; then
  suite "$under_test"
  [ "$failures" -eq 0 ] || { echo "$failures verdict(s) failed" >&2; exit 1; }
  echo 'all verdicts as written'
  exit 0
fi

# ---- the mutants: a check removed, and the verdicts must fail ----
# Each check carries a marker at the end of its line (`# CHECK:<name>`). A mutant that does not
# parse, or that no longer accepts the control, proves nothing and fails too.
survived=0
for check in author merge empty shallow; do
  mutant="$tmp/mutant-$check.sh"
  sed "/# CHECK:$check\$/d" "$under_test" > "$mutant"
  if cmp -s "$under_test" "$mutant"; then
    echo "mutant $check check removed: NOT made (no line is marked)"
    survived=$((survived + 1))
    continue
  fi
  out="$(suite "$mutant" 2>&1 || true)"
  if bash -n "$mutant" && printf '%s\n' "$out" | grep '^ok    control:' >/dev/null && printf '%s\n' "$out" | grep '^FAIL' >/dev/null; then
    echo "mutant $check check removed: caught by"
    printf '%s\n' "$out" | grep '^FAIL' | sed 's/^FAIL  /  /' | cut -c1-200
  else
    echo "mutant $check check removed: SURVIVED, or broke the script"
    printf '%s\n' "$out" | cut -c1-200
    survived=$((survived + 1))
  fi
done
[ "$survived" -eq 0 ] || { echo "$survived mutant(s) survived" >&2; exit 1; }
echo 'every mutant was caught'
