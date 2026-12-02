#!/usr/bin/env bash
# The test of scripts/verify-release-tag.sh (REQ-ENG-007; external design 22.1, step 1): what the
# dry run of the release workflow runs on a pull request, where there is no release tag to push.
#
#   scripts/test-verify-release-tag.sh [<script under test>]   the verdicts
#   scripts/test-verify-release-tag.sh --mutants               each check removed in turn: the
#                                                              verdicts must then fail
#
# Run it at the root of a checkout that holds the release tags and origin/main, with
# RELEASE_KEY_FINGERPRINT set as the workflow sets it. It pushes nothing and writes nothing but a
# temporary directory (removed at the end): the tags it makes are local to a repository of its own.
#
# The verdicts. The real pin (the owner's key file and fingerprint):
#   - the latest release tag of this repository is accepted;
#   - an unsigned annotated tag, a lightweight tag, a tag signed by a key made here (whose user
#     id carries the owner's name), and the same signature with the key file swapped for the made
#     key, are refused, each for its own reason.
# A made key standing in for the owner's, in a tree of its own (its key file, its fingerprint as the
# pin), so that a good signature reaches the later checks:
#   - a signed tag named as the workspace version, on main, is accepted (the control);
#   - a tag of another name, a signed tag moved to another name, a signed tag whose message was
#     altered after signing (a new tag object made by `git mktag` from the signed one's text with
#     a line added: the signature is bad), and a signed tag whose commit is not on main, are
#     refused, each for its own reason.
# --mutants removes each check in turn and the verdicts must fail. The refusal of a bad signature
# has two layers (BADSIG, which names the reason; and the count of VALIDSIG lines, which any
# signature that does not hold fails to reach): the verdict of the altered tag shows the first, and
# the `badsig` mutant (the first layer removed) shows the second still refusing it.
set -Eeuo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
mode=verdicts
under_test="$root/scripts/verify-release-tag.sh"
case "${1:-}" in
  --mutants) mode=mutants ;;
  '') ;;
  *) under_test="$1" ;;
esac
: "${RELEASE_KEY_FINGERPRINT:?RELEASE_KEY_FINGERPRINT must be the pinned fingerprint}"
real_pin="$RELEASE_KEY_FINGERPRINT"
owner_name='nabbisen <19984221+nabbisen@users.noreply.github.com>'

tmp="$(mktemp -d "${TMPDIR:-/tmp}/test-verify-release-tag.XXXXXX")"
cleanup() {
  GNUPGHOME="$tmp/signing" gpgconf --kill all >/dev/null 2>&1 || true
  rm -rf "$tmp"
}
trap cleanup EXIT

# ---- a key made here, with the owner's name in its user id, and a repository of its own ----
mkdir -m 700 "$tmp/signing"
GNUPGHOME="$tmp/signing" gpg --batch --no-tty --quiet --pinentry-mode loopback --passphrase '' \
  --quick-generate-key "$owner_name" ed25519 sign never 2>/dev/null
made_pin="$(GNUPGHOME="$tmp/signing" gpg --batch --with-colons --list-keys 2>/dev/null | awk -F: '$1 == "fpr" { print $10; exit }')"
GNUPGHOME="$tmp/signing" gpg --batch --armor --export "$made_pin" > "$tmp/made-key.asc"
[ "$made_pin" != "$real_pin" ] || { echo 'FAIL: the made key is the pinned key' >&2; exit 1; }

repo="$tmp/repo"
git init -q "$repo"
git -C "$repo" fetch -q --no-tags "$root" '+refs/remotes/origin/main:refs/remotes/origin/main' \
  || { echo 'FAIL: this checkout has no origin/main to test against' >&2; exit 1; }
main_commit="$(git -C "$repo" rev-parse refs/remotes/origin/main)"
# The workspace version at that commit, read as the script under test reads it.
version="$(git -C "$repo" show "$main_commit:Cargo.toml" | awk -F'"' '/^\[/ { ws = ($0 == "[workspace.package]") } ws && $1 ~ /^version[ \t]*=[ \t]*$/ { print $2; exit }')"
[ -n "$version" ] || { echo 'FAIL: cannot read the workspace version at origin/main' >&2; exit 1; }
off_main="$(git -C "$repo" -c commit.gpgSign=false -c user.name=release-check -c user.email=release-check@invalid \
  commit-tree "$main_commit^{tree}" -p "$main_commit" -m 'a commit that is not on main')"

g() { git -C "$repo" -c tag.gpgSign=false -c commit.gpgSign=false -c user.name=release-check -c user.email=release-check@invalid -c gpg.program=gpg -c "user.signingkey=$made_pin" "$@"; }
sign() { GNUPGHOME="$tmp/signing" g tag -s -m "test tag $1" "$1" "$2"; }

# A tree for a script to run in: the script, and the key file it finds beside its repository.
tree() { mkdir -p "$1/scripts" "$1/.github"; cp "$2" "$1/scripts/verify-release-tag.sh"; chmod +x "$1/scripts/verify-release-tag.sh"; cp "$3" "$1/.github/release-signing-key.asc"; }

failures=0
verdict() { # <label> <tree> <pin> <dir> <tag> <accepted|refused> <reason words>
  local label="$1" tr="$2" pin="$3" dir="$4" tag="$5" want="$6" words="${7:-}" out rc=0
  out="$(cd "$dir" && RELEASE_KEY_FINGERPRINT="$pin" "$tr/scripts/verify-release-tag.sh" "$tag" 2>&1)" || rc=$?
  if [ "$want" = accepted ] && [ "$rc" -eq 0 ] && [ "${out#accepted: }" != "$out" ] && [ "$(printf '%s\n' "$out" | wc -l)" -eq 1 ]; then
    printf 'ok    %-58s %s\n' "$label" "$out"
  elif [ "$want" = refused ] && [ "$rc" -eq 1 ] && [ "${out#refused: }" != "$out" ] && [ "$(printf '%s\n' "$out" | wc -l)" -eq 1 ] \
    && printf '%s' "$out" | grep -Fq -- "$words"; then
    printf 'ok    %-58s %s\n' "$label" "$out"
  else
    printf 'FAIL  %-58s wanted %s (%s), exit %s: %s\n' "$label" "$want" "$words" "$rc" "$out"
    failures=$((failures + 1))
  fi
}

suite() { # <script under test>
  local script="$1"
  failures=0
  rm -rf "$tmp/real" "$tmp/swapped" "$tmp/made"
  tree "$tmp/real" "$script" "$root/.github/release-signing-key.asc"
  tree "$tmp/swapped" "$script" "$tmp/made-key.asc"
  tree "$tmp/made" "$script" "$tmp/made-key.asc"

  # The latest release tag of this repository, with the real key file and the real pin.
  latest="$(git -C "$root" tag --list --sort=-version:refname | sed -n '/^[0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*$/{p;q;}')"
  [ -n "$latest" ] || { echo 'FAIL: this checkout has no release tag' >&2; failures=$((failures + 1)); }
  [ -z "$latest" ] || verdict "the latest release tag ($latest)" "$tmp/real" "$real_pin" "$root" "$latest" accepted

  # The real pin.
  g tag -a -m 'unsigned' "$version" "$main_commit"
  verdict 'an unsigned annotated tag' "$tmp/real" "$real_pin" "$repo" "$version" refused 'is not signed'
  g tag -d "$version" >/dev/null
  g tag "$version" "$main_commit"
  verdict 'a lightweight tag' "$tmp/real" "$real_pin" "$repo" "$version" refused 'is not annotated'
  g tag -d "$version" >/dev/null
  sign "$version" "$main_commit"
  verdict 'a tag signed by a key made in the job (real key file)' "$tmp/real" "$real_pin" "$repo" "$version" refused 'is not by the pinned key (its key'
  verdict 'the same, with the key file swapped for the made key' "$tmp/swapped" "$real_pin" "$repo" "$version" refused ', not by the pinned key'

  # The made key standing in for the owner's.
  verdict 'control: a signed tag named as the version, on main' "$tmp/made" "$made_pin" "$repo" "$version" accepted
  g tag -d "$version" >/dev/null
  sign 9.99.99 "$main_commit"
  verdict 'a signed tag whose name is not the workspace version' "$tmp/made" "$made_pin" "$repo" 9.99.99 refused 'is not the workspace version'
  g tag -d 9.99.99 >/dev/null
  sign "$version" "$main_commit"
  g update-ref refs/tags/9.99.98 "refs/tags/$version"
  verdict 'a signed tag moved to another name' "$tmp/made" "$made_pin" "$repo" 9.99.98 refused 'a signed tag moved to another name'
  g tag -d 9.99.98 "$version" >/dev/null
  # A signed tag whose message was altered after signing: the signed object's text with one line
  # added to the message (after its first line, before the signature block), made into a new tag
  # object by `git mktag`. Its header (object, type, tag, tagger) and its signature are the signed
  # ones; the bytes the signature covers are not.
  sign "$version" "$main_commit"
  g cat-file tag "refs/tags/$version" > "$tmp/signed-tag.txt"
  awk '{ print } /^test tag / && !done { print "a line added after signing"; done = 1 }' "$tmp/signed-tag.txt" > "$tmp/altered-tag.txt"
  if cmp -s "$tmp/signed-tag.txt" "$tmp/altered-tag.txt"; then echo 'FAIL  the altered tag text equals the signed one'; failures=$((failures + 1)); fi
  altered="$(g mktag < "$tmp/altered-tag.txt")"
  g tag -d "$version" >/dev/null
  g update-ref "refs/tags/$version" "$altered"
  verdict 'a signed tag whose message was altered after signing' "$tmp/made" "$made_pin" "$repo" "$version" refused 'the signature is bad'
  g tag -d "$version" >/dev/null
  sign "$version" "$off_main"
  verdict "a signed tag whose commit is not on main" "$tmp/made" "$made_pin" "$repo" "$version" refused 'is not on main'
  g tag -d "$version" >/dev/null
}

if [ "$mode" = verdicts ]; then
  suite "$under_test"
  [ "$failures" -eq 0 ] || { echo "$failures verdict(s) failed" >&2; exit 1; }
  echo 'all verdicts as written'
  exit 0
fi

# ---- the mutants: a check removed, and the verdicts must fail ----
# The checks carry a marker at the end of their line (`# CHECK:<name>`; the bad-signature layer is
# the one with its own expectation, below). Another mutant
# reads gpg's human-readable output instead of VALIDSIG, which a made key with the owner's name
# in its user id passes.
survived=0
mutant() { # <name> <file>
  local out
  out="$(suite "$2" 2>&1 || true)"
  if printf '%s\n' "$out" | grep -q '^FAIL'; then
    echo "mutant $1: caught by"
    printf '%s\n' "$out" | grep '^FAIL' | sed 's/^FAIL  /  /' | cut -c1-200
  else
    echo "mutant $1: SURVIVED (every verdict passed with the check removed)"
    survived=$((survived + 1))
  fi
}
for check in fingerprint version main; do
  sed "/# CHECK:$check\$/d" "$under_test" > "$tmp/mutant-$check.sh"
  mutant "$check check removed" "$tmp/mutant-$check.sh"
done
# The refusal of a bad signature has two layers. With the first (BADSIG, which names the reason)
# removed, the altered tag must STILL be refused, by the second (no VALIDSIG line), with that
# layer's reason: the verdict that wants the first layer's words fails, and it fails by a refusal,
# which is what is required here. Anything else (an acceptance, another verdict failing, another
# reason) is a failure.
sed "/# CHECK:badsig\$/d" "$under_test" > "$tmp/mutant-badsig.sh"
out="$(suite "$tmp/mutant-badsig.sh" 2>&1 || true)"
fails="$(printf '%s\n' "$out" | grep '^FAIL' || true)"
if [ "$(printf '%s' "$fails" | grep -c '^FAIL')" -eq 1 ] \
  && printf '%s' "$fails" | grep -Fq 'a signed tag whose message was altered after signing' \
  && printf '%s' "$fails" | grep -Fq 'exit 1: refused: tag ' \
  && printf '%s' "$fails" | grep -Fq 'the signature cannot be verified with the pinned key'; then
  echo 'mutant badsig check removed: the first layer is gone and the second still refuses the altered tag; the verdict changes from'
  echo '  the signature is bad  (BADSIG)'
  echo 'to'
  printf '%s\n' "$fails" | sed 's/^.* exit 1: /  /' | cut -c1-200
  echo '  (no VALIDSIG line: refused by the count, with the other reason; every other verdict as written)'
else
  echo "mutant badsig check removed: NOT as expected (the altered tag must still be refused, with the other reason, and nothing else may fail):"
  printf '%s\n' "$fails" | cut -c1-300
  survived=$((survived + 1))
fi
human='git -c gpg.program=gpg verify-tag "refs/tags/$tag" 2>&1 | grep -q '"'"'Good signature from "nabbisen '"'"' || refuse "the signer is not the owner by name"'
awk -v r="$human" '/# CHECK:fingerprint$/ { print r; next } { print }' "$under_test" > "$tmp/mutant-human.sh"
mutant "human-readable output read instead of VALIDSIG" "$tmp/mutant-human.sh"
[ "$survived" -eq 0 ] || { echo "$survived mutant(s) survived" >&2; exit 1; }
echo 'every mutant was caught'
