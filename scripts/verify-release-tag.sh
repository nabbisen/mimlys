#!/usr/bin/env bash
# The first job of the release workflow (REQ-ENG-007; external design 22.1, step 1; RFC 018
# decision 7): decides whether a tag may be built into release archives.
#
#   scripts/verify-release-tag.sh <tag>
#
# Run it inside the repository that holds the tag, with RELEASE_KEY_FINGERPRINT set to the
# pinned primary-key fingerprint (the workflow writes it). It exits 0 and says `accepted: ...`
# on one line, or exits 1 and says `refused: ...` on one line that names the reason. It refuses:
#
#   - a tag whose name is not X.Y.Z or X.Y.Z-<pre> (no `v`);
#   - a tag that is not annotated;
#   - a signature that is missing, bad, or not by the pinned key. The pin is two things that
#     must agree: the public key in .github/release-signing-key.asc (imported into an empty
#     keyring of this run, never into the runner's own), and the fingerprint in
#     RELEASE_KEY_FINGERPRINT. What decides is the `VALIDSIG` line of `git verify-tag --raw`
#     (gpg's machine-readable status): its primary-key fingerprint, field 12, must equal the pin.
#     The human-readable output (a name, an email, "Good signature from ...") is never read:
#     anyone can make a key with the owner's name in its user id;
#   - a tag whose name is not the workspace version in Cargo.toml at the tag's commit;
#   - a tag whose commit is not on origin/main.
#
# Bash, git and gpg only; no GNU-only option is used.
set -Eeuo pipefail

main_ref='refs/remotes/origin/main'

# What is shown of a name that came from outside: printable ASCII only, so that a hostile tag
# name can neither fill the line nor move the terminal.
shown() { printf '%s' "$1" | LC_ALL=C tr -c 'A-Za-z0-9._+-' '?' | cut -c1-80; }

tag_arg="${1:-}"
refuse() {
  printf 'refused: tag %s: %s\n' "$(shown "$tag_arg")" "$1" >&2
  exit 1
}
trap 'refuse "the check itself failed at line $LINENO (no verdict is a refusal)"' ERR

tmp=''
cleanup() {
  if [ -n "$tmp" ] && [ -d "$tmp" ]; then
    # The agent gpg may have started for this keyring, and the keyring itself.
    GNUPGHOME="$tmp/gnupg" gpgconf --kill all >/dev/null 2>&1 || true
    rm -rf "$tmp"
  fi
}
trap cleanup EXIT

[ "$#" -eq 1 ] && [ -n "$tag_arg" ] || refuse 'usage: scripts/verify-release-tag.sh <tag>'
tag="$tag_arg"

# The name.
printf '%s' "$tag" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z][0-9A-Za-z.-]*)?$' \
  || refuse 'the name is not X.Y.Z or X.Y.Z-<pre> (no v)'

# The pin: the fingerprint the workflow writes, and the key file beside this script's repository.
pin="${RELEASE_KEY_FINGERPRINT:-}"
printf '%s' "$pin" | grep -Eq '^[0-9A-F]{40}$' \
  || refuse 'RELEASE_KEY_FINGERPRINT is not set to 40 upper-case hex digits'
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
keyfile="$here/../.github/release-signing-key.asc"
[ -f "$keyfile" ] || refuse 'the pinned public key .github/release-signing-key.asc is missing'

# 1. Annotated, and named inside as it is named outside.
git rev-parse --verify --quiet "refs/tags/$tag" >/dev/null || refuse 'there is no such tag in this repository'
kind="$(git cat-file -t "refs/tags/$tag")"
[ "$kind" = tag ] || refuse 'the tag is not annotated (a lightweight tag carries no signature)'
object="$(git cat-file tag "refs/tags/$tag")"
inside="$(printf '%s\n' "$object" | sed -n 's/^tag //p;/^$/q')"
[ "$inside" = "$tag" ] || refuse "the tag object inside is named $(shown "$inside"), not as the ref is (a signed tag moved to another name)"

# 2. The signature, by the pinned key, in a keyring of its own.
tmp="$(mktemp -d "${TMPDIR:-/tmp}/verify-release-tag.XXXXXX")"
mkdir -m 700 "$tmp/gnupg"
export GNUPGHOME="$tmp/gnupg"
gpg --batch --no-tty --quiet --import "$keyfile" 2>/dev/null || refuse 'the pinned public key file does not import'
status="$tmp/status"
rc=0
git -c gpg.program=gpg -c gpg.format=openpgp verify-tag --raw "refs/tags/$tag" >/dev/null 2>"$status" || rc=$?
# gpg's status lines, which start with `[GNUPG:] `; nothing else of the output is read.
# Two layers refuse a signature that does not hold (a tag altered after it was signed gives BADSIG):
# this one, which names the reason, and the next ones, which want exactly one VALIDSIG, so that
# a gpg that said nothing of the kind would still refuse. The test shows both
# (scripts/test-verify-release-tag.sh, the tampered tag and the `badsig` mutant).
if grep -Eq '^\[GNUPG:\] (BADSIG|EXPSIG|EXPKEYSIG|REVKEYSIG) ' "$status"; then refuse 'the signature is bad, or its key is expired or revoked'; fi # CHECK:badsig
if grep -q '^\[GNUPG:\] ERRSIG ' "$status"; then
  refuse 'the signature is not by the pinned key (its key is not the one in .github/release-signing-key.asc)'
fi
count="$(grep -c '^\[GNUPG:\] VALIDSIG ' "$status" || true)"
if [ "$rc" -ne 0 ] || [ "$count" -ne 1 ]; then
  if printf '%s\n' "$object" | grep -Eq '^-----BEGIN (PGP|SSH) SIGNATURE-----$'; then
    refuse 'the signature cannot be verified with the pinned key'
  fi
  refuse 'the tag is not signed'
fi
# VALIDSIG <signing-key fingerprint> <date> <timestamp> <expiry> <version> <reserved> <pk algo>
# <hash algo> <class> <primary-key fingerprint>: after the two leading words, the 10th field.
signer="$(awk '$1 == "[GNUPG:]" && $2 == "VALIDSIG" { print $12 }' "$status")"
printf '%s' "$signer" | grep -Eq '^[0-9A-F]{40}$' || refuse 'the signature status carries no primary-key fingerprint'
[ "$signer" = "$pin" ] || refuse "the signature is by key $signer, not by the pinned key" # CHECK:fingerprint

# 3. The name is the workspace version at the tag's commit.
commit="$(git rev-parse --verify "refs/tags/$tag^{commit}")" || refuse 'the tag does not point at a commit'
version="$(git show "$commit:Cargo.toml" | awk -F'"' '/^\[/ { ws = ($0 == "[workspace.package]") } ws && $1 ~ /^version[ \t]*=[ \t]*$/ { print $2; exit }')"
[ -n "$version" ] || refuse 'the workspace version cannot be read from Cargo.toml at the tag'"'"'s commit'
[ "$tag" = "$version" ] || refuse "the name is not the workspace version $(shown "$version") in Cargo.toml at the tag's commit" # CHECK:version

# 4. The commit is on main.
git rev-parse --verify --quiet "$main_ref" >/dev/null || refuse 'origin/main is not available here, so the commit cannot be placed on main'
git merge-base --is-ancestor "$commit" "$main_ref" || refuse "the tag's commit ${commit} is not on main" # CHECK:main

printf 'accepted: tag %s, commit %s, signed by the pinned key %s, workspace version %s, on main\n' "$tag" "$commit" "$signer" "$version"
