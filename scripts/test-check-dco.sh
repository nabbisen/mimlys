#!/usr/bin/env bash
# The test of scripts/check-dco.sh (REQ-ENG-010; handoff 018e).
#
#   scripts/test-check-dco.sh [<script under test>]   the verdicts
#   scripts/test-check-dco.sh --mutants               each check removed, and the comparison
#                                                     weakened, in turn: the verdicts must then fail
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
# itself signed off; one unsigned commit between two signed ones. Refused because the sign-off comes
# near the author's line and is not equal to it: a longer name that ends with the author's, words
# after the line, a part of the line, the name or the address in another case, a line that the
# author's matches when read as a pattern, the name a .mailmap gives the author, a trailer continued
# on a second line. Refused because nothing could be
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

# One commit by the author whose only sign-off comes near the author's line without being it.
near() { # <branch> <what> <trailer>
  start "$1"
  commit -m "subject: $2" -m "$3"
}
near longer 'a longer name' "Signed-off-by: Not $an <$ae>"
h_longer="$(tip)"
near after 'words after the line' "$signed (for another)"
h_after="$(tip)"
near part 'a part of the line' "Signed-off-by: Author <$ae>"
h_part="$(tip)"
near name-case 'the name in another case' "Signed-off-by: an author <$ae>"
h_name_case="$(tip)"
near address-case 'the address in another case' "Signed-off-by: $an <Author@invalid>"
h_address_case="$(tip)"
near folded 'a continued trailer' "$signed"$'\n and a second line'
h_folded="$(tip)"
# As a pattern, the dot of this author's name matches the "b" of the sign-off.
start pattern
GIT_AUTHOR_NAME='A. Author' commit -m 'subject: matched only as a pattern' -m "Signed-off-by: Ab Author <$ae>"
h_pattern="$(tip)"
# An author whom a .mailmap names as another, signed off as that other. The file maps this address
# alone, so no other commit here is touched.
start mailmap
GIT_AUTHOR_NAME='Mapped Author' GIT_AUTHOR_EMAIL='mapped@invalid' commit -m 'subject: signed as the mailmap names' -m "$by_other"
h_mailmap="$(tip)"
printf '%s <%s> <mapped@invalid>\n' "$on" "$oe" > "$repo/.mailmap"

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
  local not="names the commit's author"
  verdict 'a longer name that ends with the author name' "$repo" "$base" "$h_longer" refused "$not" "$h_longer"
  verdict "words after the author's line" "$repo" "$base" "$h_after" refused "$not" "$h_after"
  verdict "only a part of the author's line" "$repo" "$base" "$h_part" refused "$not" "$h_part"
  verdict "the author's name in another case" "$repo" "$base" "$h_name_case" refused "$not" "$h_name_case"
  verdict "the author's address in another case" "$repo" "$base" "$h_address_case" refused "$not" "$h_address_case"
  verdict 'equal to the author only when read as a pattern' "$repo" "$base" "$h_pattern" refused "$not" "$h_pattern"
  verdict 'the name a .mailmap gives the author' "$repo" "$base" "$h_mailmap" refused "$not" "$h_mailmap"
  verdict 'a trailer continued on a second line' "$repo" "$base" "$h_folded" refused "$not" "$h_folded"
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

# ---- the mutants: a check removed or weakened, and the verdicts must fail ----
# Each check carries a marker at the end of its line (`# CHECK:<name>`). A mutant that changes
# nothing, that does not parse, or that no longer accepts the control, proves nothing and fails too.
survived=0
judge() { # <what was done> <mutant script>
  local out
  if cmp -s "$under_test" "$2"; then
    echo "mutant $1: NOT made (the text it changes is not there)"
    survived=$((survived + 1))
    return
  fi
  out="$(suite "$2" 2>&1 || true)"
  if bash -n "$2" && printf '%s\n' "$out" | grep '^ok    control:' >/dev/null && printf '%s\n' "$out" | grep '^FAIL' >/dev/null; then
    echo "mutant $1: caught by"
    printf '%s\n' "$out" | grep '^FAIL' | sed 's/^FAIL  /  /' | cut -c1-200
  else
    echo "mutant $1: SURVIVED, or broke the script"
    printf '%s\n' "$out" | cut -c1-200
    survived=$((survived + 1))
  fi
}
for check in author merge empty shallow; do
  sed "/# CHECK:$check\$/d" "$under_test" > "$tmp/mutant-$check.sh"
  judge "$check check removed" "$tmp/mutant-$check.sh"
done
# The comparison, one property of "equal to the commit's own author" lost at a time.
weaken() { # <what is lost> <file name> <sed script>
  sed "$3" "$under_test" > "$tmp/mutant-$2.sh"
  judge "$1" "$tmp/mutant-$2.sh"
}
weaken 'whole line not required (grep -F for grep -Fx)' contains 's/grep -Fx /grep -F /'
weaken 'case ignored (grep -Fxi)' case 's/grep -Fx /grep -Fxi /'
weaken 'the author read as a pattern (grep -x)' pattern 's/grep -Fx /grep -x /'
weaken 'the author taken through the mailmap (%aN, %aE)' mailmap 's/%an <%ae>/%aN <%aE>/'
weaken 'a continued trailer not unfolded' unfold 's/,unfold)/)/'
[ "$survived" -eq 0 ] || { echo "$survived mutant(s) survived" >&2; exit 1; }
echo 'every mutant was caught'
