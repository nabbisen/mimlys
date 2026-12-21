#!/usr/bin/env bash
# Reads the pins of the model jobs (scripts/model-job-pins.txt; RFC 019 decision 6; external design
# 22.5; handoff 019d, item 1) and downloads what they name, checked before anything is used.
#
#   scripts/model-pins.sh meta   PINS KEY            print a `meta` value
#   scripts/model-pins.sh field  PINS ID FIELD       print `size`, `sha256`, `url` or `name` of a file
#   scripts/model-pins.sh ids    PINS                print the id of every `file` line
#   scripts/model-pins.sh get    PINS ID DIR         make DIR/<name> hold the pinned file, and print its path
#   scripts/model-pins.sh check  PINS ID FILE        check a file against the pin (size, then SHA-256)
#   scripts/model-pins.sh unpack PINS ID DIR TARGET  check DIR/<name> again, then unpack it into TARGET
#
# `get` downloads to a temporary name beside the file (`<name>.part`), checks the size and the
# SHA-256 against the pin, and only then moves it into place. A file that is already in place is
# checked again and used when it matches (a cache entry is never trusted: its hash is read again),
# and downloaded again when it does not. A mismatch exits 1, says both hashes, and leaves nothing:
# no `.part`, and no file in place. `unpack` checks the archive once more and extracts it into a
# fresh TARGET only then (`.tar.gz` and `.tgz`, `.tar.zst`, `.zip`).
#
# The download resumes: a failed attempt is followed by another that continues the `.part` already
# received (`curl -C -`, up to MIMLYS_PINS_RETRIES more attempts within MIMLYS_PINS_TOTAL_SECS), a
# transfer slower than 100 KB/s for a minute is ended as failed, and the whole file is checked when it
# is complete. It sends nothing but the request: no token, no cookie, no header of ours. Only `https` addresses are followed; a test
# may set MIMLYS_PINS_ALLOW_FILE=1 to read `file://` addresses and MIMLYS_PINS_RETRIES=0 to fail at once
# (scripts/test-model-pins.sh).
#
# Exit status: 0 ok; 1 a file that does not match its pin, or a download that failed; 2 usage, or a
# pins file that cannot be read.
set -euo pipefail

die() {
  echo "model-pins: $*" >&2
  exit "${2:-1}"
}

usage() {
  sed -n '2,11p' "$0" | sed 's/^# \{0,1\}//' >&2
  exit 2
}

# The SHA-256 of a file, read from standard input so that a name with backslashes (a Windows
# runner's temporary directory) cannot prefix the output with `\`.
sha256_of() {
  if command -v sha256sum > /dev/null 2>&1; then
    sha256sum < "$1" | cut -d' ' -f1
  else
    shasum -a 256 < "$1" | cut -d' ' -f1
  fi
}

size_of() {
  wc -c < "$1" | tr -d ' '
}

# The pins file, read and judged: every `file` line has five fields, a size, a SHA-256 of 64
# lowercase hexadecimal digits and an `https` address, ids are unique, and a line of another kind is
# refused. A pins file that cannot be read is never taken for an empty one.
read_pins() {
  local pins="$1"
  [ -f "$pins" ] || die "no pins file: $pins" 2
  awk -v allow_file="${MIMLYS_PINS_ALLOW_FILE:-}" '
    /^[[:space:]]*(#.*)?$/ { next }
    $1 == "meta" {
      if (NF < 3) { printf "line %d: a meta line has a key and a value\n", NR; bad = 1 }
      next
    }
    $1 == "file" {
      if (NF != 5) { printf "line %d: a file line has an id, a size, a SHA-256 and an address\n", NR; bad = 1; next }
      if (seen[$2]++) { printf "line %d: the id %s is given twice\n", NR, $2; bad = 1 }
      if ($2 !~ /^[a-z0-9][a-z0-9.-]*$/) { printf "line %d: the id %s is not lower-case words\n", NR, $2; bad = 1 }
      if ($3 !~ /^[0-9]+$/ || $3 + 0 == 0) { printf "line %d: the size %s is not a number of bytes\n", NR, $3; bad = 1 }
      if ($4 !~ /^[0-9a-f]+$/ || length($4) != 64) { printf "line %d: the SHA-256 %s is not 64 lower-case hexadecimal digits\n", NR, $4; bad = 1 }
      if ($5 !~ /^https:\/\/[^ ]+$/ && !(allow_file != "" && $5 ~ /^file:\/\//)) { printf "line %d: the address %s is not an https address\n", NR, $5; bad = 1 }
      next
    }
    { printf "line %d: neither a meta line nor a file line: %s\n", NR, $0; bad = 1 }
    END { exit bad }
  ' "$pins" >&2 || die "$pins cannot be read as pins (said above)" 2
}

# The `file` line of an id, as `size sha256 url`.
file_line() {
  local pins="$1" id="$2"
  awk -v id="$id" '$1 == "file" && $2 == id { print $3, $4, $5; found = 1 } END { exit !found }' "$pins" \
    || die "$pins has no file $id" 2
}

name_of() {
  local url="$1"
  printf '%s\n' "${url##*/}"
}

cmd="${1:-}"
[ -n "$cmd" ] || usage
shift

case "$cmd" in
  meta)
    [ "$#" -eq 2 ] || usage
    read_pins "$1"
    awk -v key="$2" '$1 == "meta" && $2 == key { $1 = ""; $2 = ""; sub(/^ +/, ""); print; found = 1 } END { exit !found }' "$1" \
      || die "$1 has no meta $2" 2
    ;;
  ids)
    [ "$#" -eq 1 ] || usage
    read_pins "$1"
    awk '$1 == "file" { print $2 }' "$1"
    ;;
  field)
    [ "$#" -eq 3 ] || usage
    read_pins "$1"
    line="$(file_line "$1" "$2")"
    read -r size sha url <<< "$line"
    case "$3" in
      size) printf '%s\n' "$size" ;;
      sha256) printf '%s\n' "$sha" ;;
      url) printf '%s\n' "$url" ;;
      name) name_of "$url" ;;
      *) die "unknown field: $3 (size, sha256, url, name)" 2 ;;
    esac
    ;;
  check)
    [ "$#" -eq 3 ] || usage
    read_pins "$1"
    line="$(file_line "$1" "$2")"
    read -r size sha url <<< "$line"
    [ -f "$3" ] || die "$2: no file at $3"
    got_size="$(size_of "$3")"
    got_sha="$(sha256_of "$3")"
    if [ "$got_size" != "$size" ] || [ "$got_sha" != "$sha" ]; then
      die "$2: $3 has SHA-256 $got_sha and $got_size bytes, the pin is $sha and $size bytes"
    fi
    echo "model-pins: $2 verified ($sha, $size bytes)"
    ;;
  get)
    [ "$#" -eq 3 ] || usage
    pins="$1" id="$2" dir="$3"
    read_pins "$pins"
    line="$(file_line "$pins" "$id")"
    read -r size sha url <<< "$line"
    name="$(name_of "$url")"
    mkdir -p "$dir"
    final="$dir/$name"
    part="$final.part"
    # A file in place is read again, never trusted: a cache entry, or a file of an earlier run.
    if [ -f "$final" ]; then
      if [ "$(size_of "$final")" = "$size" ] && [ "$(sha256_of "$final")" = "$sha" ]; then
        echo "model-pins: $id in place and verified ($sha)" >&2
        printf '%s\n' "$final"
        exit 0
      fi
      echo "model-pins: $final does not match the pin of $id; it is removed and fetched again" >&2
      rm -f "$final"
    fi
    protos='=https'
    [ -z "${MIMLYS_PINS_ALLOW_FILE:-}" ] || protos='=https,file'
    # A `.part` is what an interrupted transfer left: it is continued, never started again (`-C -`),
    # and the whole file is checked below, so a part that is not the start of the pinned file ends
    # in a mismatch and is removed. One longer than the pin cannot be a part of it.
    if [ -f "$part" ] && [ "$(size_of "$part")" -gt "$size" ]; then
      echo "model-pins: $part is longer than the pin of $id; it is removed" >&2
      rm -f "$part"
    fi
    # Nothing of ours goes with the request: `--netrc` is not given, and no header is added. An
    # attempt ends when the transfer is slower than 100 KB/s for a minute (a stalled one) or after
    # MIMLYS_PINS_ATTEMPT_SECS; the next attempt continues the part. The attempts are bounded in
    # number (MIMLYS_PINS_RETRIES + 1) and in time (MIMLYS_PINS_TOTAL_SECS: no attempt starts after).
    attempts=$(( ${MIMLYS_PINS_RETRIES:-8} + 1 ))
    begun="$(date +%s)"
    attempt=1
    while :; do
      have=0
      [ ! -f "$part" ] || have="$(size_of "$part")"
      [ "$have" = "$size" ] && break
      if curl --fail --silent --show-error --location \
        --proto "$protos" --proto-redir '=https' \
        -C - --speed-limit 100000 --speed-time 60 --max-time "${MIMLYS_PINS_ATTEMPT_SECS:-1500}" \
        --output "$part" "$url"; then
        break
      fi
      if [ "$attempt" -ge "$attempts" ] || [ $(( $(date +%s) - begun )) -ge "${MIMLYS_PINS_TOTAL_SECS:-3300}" ]; then
        rm -f "$part"
        die "$id: the download of $url failed after $attempt attempt(s)"
      fi
      have=0
      [ ! -f "$part" ] || have="$(size_of "$part")"
      echo "model-pins: $id: attempt $attempt did not finish ($have of $size bytes); the next one continues it" >&2
      attempt=$((attempt + 1))
      sleep "${MIMLYS_PINS_PAUSE_SECS:-5}"
    done
    got_size="$(size_of "$part")"
    got_sha="$(sha256_of "$part")"
    if [ "$got_size" != "$size" ] || [ "$got_sha" != "$sha" ]; then
      rm -f "$part"
      die "$id: $url has SHA-256 $got_sha and $got_size bytes, the pin is $sha and $size bytes"
    fi
    mv "$part" "$final"
    echo "model-pins: $id downloaded and verified ($sha, $size bytes)" >&2
    printf '%s\n' "$final"
    ;;
  unpack)
    [ "$#" -eq 4 ] || usage
    pins="$1" id="$2" dir="$3" target="$4"
    read_pins "$pins"
    line="$(file_line "$pins" "$id")"
    read -r size sha url <<< "$line"
    name="$(name_of "$url")"
    archive="$dir/$name"
    # The archive is checked once more, here, and nothing is extracted before it matches.
    "$0" check "$pins" "$id" "$archive" > /dev/null || die "$id: $archive does not match the pin; nothing is unpacked"
    rm -rf "$target"
    mkdir -p "$target"
    case "$name" in
      *.tar.gz | *.tgz) tar -xzf "$archive" -C "$target" ;;
      *.tar.zst) zstd -dc "$archive" | tar -xf - -C "$target" ;;
      *.zip)
        if command -v unzip > /dev/null 2>&1; then
          unzip -q "$archive" -d "$target"
        elif [ -x "${SYSTEMROOT:-/nonexistent}/System32/tar.exe" ]; then
          # Windows without `unzip` (Git Bash): the system's bsdtar reads a zip archive.
          "${SYSTEMROOT}/System32/tar.exe" -xf "$(cygpath -w "$archive")" -C "$(cygpath -w "$target")"
        else
          rm -rf "$target"
          die "$id: neither unzip nor the system tar is here to read $name" 2
        fi
        ;;
      *) rm -rf "$target"; die "$id: $name is neither .tar.gz, .tgz, .tar.zst nor .zip" 2 ;;
    esac
    echo "model-pins: $id unpacked into $target" >&2
    ;;
  *)
    usage
    ;;
esac
