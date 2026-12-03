#!/usr/bin/env bash
# The sign-off check (REQ-ENG-010; handoff 018e; RFC 018 decision 9): every commit of a pull
# request carries a `Signed-off-by:` trailer naming its own author, and none is a merge commit.
#
#   scripts/check-dco.sh <base> <head>    the commits reachable from <head> and not from <base>
#
# In CI the two are the pull request's base and head commits (not the merge commit GitHub checks
# out). By hand, on a branch: scripts/check-dco.sh origin/main HEAD
#
# A commit passes when it has one parent (or none) and one of its `Signed-off-by:` trailers is
# `<author name> <author email>`, exactly as the commit records its author. Trailers are the ones
# git reads as trailers (the last paragraph of the message): a line quoted in the body is not one.
# Others may sign too.
#
# What cannot be judged is refused, so that the check never passes with nothing checked: a shallow
# checkout, a base or head that is not a commit here, a range that cannot be listed, an empty range.
#
# The output names a commit by its id and a reason, never its subject, author or address: what a
# contributor wrote is not repeated into a log.
#
# Exit status: 0 every commit passes; 1 something is refused; 2 not called as above.
# scripts/test-check-dco.sh is its test; it removes each line marked `# CHECK:<name>` in turn, and
# weakens the comparison one property at a time.
set -euo pipefail
export GIT_NO_REPLACE_OBJECTS=1

[ "$#" -eq 2 ] || { echo 'usage: scripts/check-dco.sh <base> <head>' >&2; exit 2; }

stop() { printf 'refused: %s\n' "$1"; exit 1; }

shallow="$(git rev-parse --is-shallow-repository)" || stop 'not a git repository: nothing was checked'
[ "$shallow" = false ] || stop 'a shallow checkout, which may not hold every commit of the range (fetch-depth: 0): nothing was checked' # CHECK:shallow
base="$(git rev-parse --verify --quiet --end-of-options "$1^{commit}")" || stop 'the base is not a commit here: nothing was checked'
head="$(git rev-parse --verify --quiet --end-of-options "$2^{commit}")" || stop 'the head is not a commit here: nothing was checked'
commits="$(git rev-list --reverse "$base..$head")" || stop 'the commits between the base and the head cannot be listed: nothing was checked'
[ -n "$commits" ] || stop 'no commit between the base and the head: nothing was checked' # CHECK:empty

count=0
refused=0
refuse() { printf 'refused  %s: %s\n' "$1" "$2"; refused=$((refused + 1)); }
show() { git show --no-patch --no-show-signature --format="$1" "$2"; }

for commit in $commits; do
  count=$((count + 1))
  parents="$(show '%P' "$commit")"
  case "$parents" in *' '*) refuse "$commit" 'a merge commit (history is linear: rebase, do not merge)'; continue ;; esac # CHECK:merge
  author="$(show '%an <%ae>' "$commit")"
  signoffs="$(show '%(trailers:key=Signed-off-by,valueonly,unfold)' "$commit")"
  [ -n "$signoffs" ] || { refuse "$commit" 'no Signed-off-by trailer'; continue; }
  printf '%s\n' "$signoffs" | grep -Fx -- "$author" >/dev/null || { refuse "$commit" "no Signed-off-by trailer names the commit's author"; continue; } # CHECK:author
  printf 'ok       %s\n' "$commit"
done

if [ "$refused" -ne 0 ]; then
  echo "$refused of $count commit(s) did not pass. Each commit is signed off by its author: 'git commit -s'"
  echo "(the last commit: 'git commit --amend -s --no-edit'; a whole branch: 'git rebase --signoff <base>')."
  echo 'See CONTRIBUTING.md.'
  exit 1
fi
echo "accepted: $count commit(s), each signed off by its author, no merge commit"
