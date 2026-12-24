#!/usr/bin/env bash
# The test of scripts/model-pins.sh (handoff 019d, item 1; external design 22.5): a file whose hash does
# not match its pin is refused, and nothing is left in place; an archive that does not match is not
# unpacked; a pins file that cannot be read is refused; and the repository's own pins file reads.
#
#   scripts/test-model-pins.sh
#
# The "downloads" are `file://` addresses of files made here (MIMLYS_PINS_ALLOW_FILE=1, which the
# script reads for this test only), so the test needs no network. Run from anywhere.
set -uo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
script="$root/scripts/model-pins.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export MIMLYS_PINS_ALLOW_FILE=1 MIMLYS_PINS_RETRIES=0

fails=0
ok() { echo "ok:   $*"; }
bad() { echo "FAIL: $*" >&2; fails=$((fails + 1)); }

sha256_of() {
  if command -v sha256sum > /dev/null 2>&1; then sha256sum < "$1" | cut -d' ' -f1; else shasum -a 256 < "$1" | cut -d' ' -f1; fi
}
size_of() { wc -c < "$1" | tr -d ' '; }

# The files that stand for downloads.
src="$work/src"
mkdir -p "$src/tree"
printf 'the engine, as a test has it\n' > "$src/tree/engine"
printf 'the model, as a test has it\n' > "$src/model.gguf"
tar -czf "$src/engine.tar.gz" -C "$src/tree" engine
model_sha="$(sha256_of "$src/model.gguf")"
model_size="$(size_of "$src/model.gguf")"
arch_sha="$(sha256_of "$src/engine.tar.gz")"
arch_size="$(size_of "$src/engine.tar.gz")"
# The same hash with one digit changed.
flip() { local h="$1"; local c="${h:0:1}"; if [ "$c" = "0" ]; then c=1; else c=0; fi; printf '%s%s\n' "$c" "${h:1}"; }

pins="$work/good.pins"
cat > "$pins" <<PINS
# a test's pins
meta model.licence Apache-2.0
file model $model_size $model_sha file://$src/model.gguf
file engine $arch_size $arch_sha file://$src/engine.tar.gz
PINS

# 1. A file that matches: downloaded, verified, in place, no part left.
d="$work/get1"
if out="$("$script" get "$pins" model "$d" 2> "$work/err")" && [ "$out" = "$d/model.gguf" ] && [ -f "$d/model.gguf" ] && [ ! -e "$d/model.gguf.part" ]; then
  ok "a file that matches is downloaded and put in place"
else
  bad "a file that matches was not put in place: $out $(cat "$work/err")"
fi
if "$script" check "$pins" model "$d/model.gguf" > /dev/null; then ok "check accepts it"; else bad "check refused a good file"; fi
# Asked again, it is read again and used.
# The output is captured and then matched, not piped into `grep -q`: under `pipefail`, `grep -q` leaves at the
# line it wants, the script's last line (the file's path) then meets a closed pipe (SIGPIPE, 141), and the
# condition is false though the line was found (a race, seen on macOS).
again="$("$script" get "$pins" model "$d" 2>&1)" || again="(exit $?) $again"
if grep -q 'in place and verified' <<< "$again"; then ok "a file in place is checked again and used"; else bad "a file in place was not used: $again"; fi

# 2. A byte of the pinned hash changed (mutation 1 of the handoff): refused, nothing left.
mut="$work/mutated.pins"
sed "s/$model_sha/$(flip "$model_sha")/" "$pins" > "$mut"
d="$work/get2"
if "$script" get "$mut" model "$d" 2> "$work/err"; then
  bad "a file whose hash does not match the pin was accepted"
else
  if [ ! -e "$d/model.gguf" ] && [ ! -e "$d/model.gguf.part" ]; then
    ok "a hash that does not match is refused, and nothing is left in place"
  else
    bad "a refused download left a file: $(ls "$d")"
  fi
  grep -q "$model_sha" "$work/err" && grep -q "$(flip "$model_sha")" "$work/err" && ok "the refusal says both hashes" || bad "the refusal does not say both hashes: $(cat "$work/err")"
fi

# 3. A size that does not match (the hash does): refused.
mut="$work/size.pins"
sed "s/ $model_size / $((model_size + 1)) /" "$pins" > "$mut"
d="$work/get3"
if "$script" get "$mut" model "$d" 2> /dev/null || [ -e "$d/model.gguf" ] || [ -e "$d/model.gguf.part" ]; then bad "a size that does not match was accepted"; else ok "a size that does not match is refused, and nothing is left"; fi

# 4. A file in place that does not match (a cache entry gone bad) is not trusted: removed, and, the
#    source being bad too, nothing is left.
d="$work/get4"
mkdir -p "$d"
printf 'not the model\n' > "$d/model.gguf"
mut="$work/mutated2.pins"
sed "s/$model_sha/$(flip "$model_sha")/" "$pins" > "$mut"
if "$script" get "$mut" model "$d" 2> /dev/null || [ -e "$d/model.gguf" ]; then bad "a bad file in place was used or kept"; else ok "a file in place that does not match is not used, and is removed"; fi
# ... and with a good source it is replaced.
if out="$("$script" get "$pins" model "$d" 2> /dev/null)" && cmp -s "$d/model.gguf" "$src/model.gguf"; then ok "a file in place that does not match is replaced by the pinned one"; else bad "a bad file in place was not replaced"; fi

# 5. Unpack: a good archive is unpacked; one that does not match is not.
d="$work/get5"
"$script" get "$pins" engine "$d" > /dev/null 2>&1
if "$script" unpack "$pins" engine "$d" "$work/out5" 2> /dev/null && [ -f "$work/out5/engine" ]; then ok "an archive that matches is unpacked"; else bad "an archive that matches was not unpacked"; fi
mut="$work/arch.pins"
sed "s/$arch_sha/$(flip "$arch_sha")/" "$pins" > "$mut"
if "$script" unpack "$mut" engine "$d" "$work/out6" 2> /dev/null || [ -e "$work/out6" ]; then bad "an archive that does not match was unpacked"; else ok "an archive that does not match is not unpacked, and nothing is made"; fi

# 6. A pins file that cannot be read is refused (exit 2), never taken for an empty one.
refuse() { # name, text
  printf '%b' "$2" > "$work/p.pins"
  "$script" ids "$work/p.pins" > /dev/null 2>&1
  local code=$?
  if [ "$code" -eq 2 ]; then ok "$1 is refused"; else bad "$1 was not refused (exit $code)"; fi
}
refuse "a SHA-256 of the wrong length" "file a 5 abc https://example.org/a\n"
refuse "an address that is not https" "file a 5 $model_sha http://example.org/a\n"
refuse "a size that is not a number" "file a x $model_sha https://example.org/a\n"
refuse "an id given twice" "file a 5 $model_sha https://example.org/a\nfile a 5 $model_sha https://example.org/b\n"
refuse "a line of another kind" "pin a 5 $model_sha https://example.org/a\n"
if "$script" ids "$work/missing.pins" > /dev/null 2>&1; then bad "a missing pins file was accepted"; else ok "a missing pins file is refused"; fi
if MIMLYS_PINS_ALLOW_FILE= "$script" ids "$pins" > /dev/null 2>&1; then bad "a file:// address was accepted without the test's switch"; else ok "without the test's switch only https addresses are read"; fi

# 6b. A download that resumes (019d-2): the part an interrupted transfer left is continued, not fetched
# again, and the whole file is checked either way. A file of 1 MB stands for the model.
seq 1 150000 > "$src/big.gguf"
big_size="$(size_of "$src/big.gguf")"
big_sha="$(sha256_of "$src/big.gguf")"
bigpins="$work/big.pins"
printf 'file model %s %s file://%s/big.gguf\n' "$big_size" "$big_sha" "$src" > "$bigpins"
cut_at=$((big_size / 3))
# (a) the start of the file: continued, and the result is the whole file, verified.
d="$work/resume-a"; mkdir -p "$d"
head -c "$cut_at" "$src/big.gguf" > "$d/big.gguf.part"
if out="$("$script" get "$bigpins" model "$d" 2> "$work/err")" && [ "$(sha256_of "$d/big.gguf")" = "$big_sha" ] && [ ! -e "$d/big.gguf.part" ]; then
  ok "a part that is the start of the file is continued, and the whole file is verified"
else
  bad "a part that is the start of the file was not completed: $out $(cat "$work/err")"
fi
# (b) a part that is not the start of the file: if it is continued (and not fetched again) the whole
# file does not match, is refused with both hashes, and nothing is left.
d="$work/resume-b"; mkdir -p "$d"
{ printf 'X'; head -c "$cut_at" "$src/big.gguf" | tail -c +2; } > "$d/big.gguf.part"
if "$script" get "$bigpins" model "$d" > /dev/null 2> "$work/err"; then
  bad "a wrong part was accepted (it was fetched again, not continued)"
elif grep -q "has SHA-256" "$work/err" && [ ! -e "$d/big.gguf" ] && [ ! -e "$d/big.gguf.part" ]; then
  ok "a part that is not the start of the file is continued, refused as a whole, and removed"
else
  bad "a wrong part was not refused cleanly: $(cat "$work/err")"
fi
# ... and the next run, with nothing left, downloads whole and verified.
if "$script" get "$bigpins" model "$d" > /dev/null 2>&1 && [ "$(sha256_of "$d/big.gguf")" = "$big_sha" ]; then ok "after a refused part the next run downloads the whole file"; else bad "the run after a refused part failed"; fi
# (c) a part longer than the pin cannot be the start of it: removed, and the file is fetched whole.
d="$work/resume-c"; mkdir -p "$d"
head -c $((big_size + 10)) /dev/zero > "$d/big.gguf.part"
if "$script" get "$bigpins" model "$d" > /dev/null 2> "$work/err" && [ "$(sha256_of "$d/big.gguf")" = "$big_sha" ] && grep -q "longer than the pin" "$work/err"; then
  ok "a part longer than the pin is removed and the file is fetched whole"
else
  bad "a part longer than the pin was not removed: $(cat "$work/err")"
fi

# 7. The repository's own pins file reads, and is what the jobs need.
real="$root/scripts/model-job-pins.txt"
ids="$(MIMLYS_PINS_ALLOW_FILE= "$script" ids "$real" 2> /dev/null | tr '\n' ' ')"
for want in llama-cpp-linux-x64 llama-cpp-macos-arm64 llama-cpp-windows-x64 ollama-linux-amd64 ollama-macos ollama-windows-amd64 model; do
  case " $ids" in *" $want "*) ;; *) bad "scripts/model-job-pins.txt has no file $want"; esac
done
[ "$fails" -eq 0 ] && ok "scripts/model-job-pins.txt reads (ids: $ids)"
licence="$(MIMLYS_PINS_ALLOW_FILE= "$script" meta "$real" model.licence 2> /dev/null || true)"
case "$licence" in "Apache-2.0" | "MIT") ok "the model's licence is named, and permissive ($licence)" ;; *) bad "the model's licence is not Apache-2.0 or MIT: '$licence'" ;; esac
rev="$(MIMLYS_PINS_ALLOW_FILE= "$script" meta "$real" model.revision 2> /dev/null || true)"
case "$rev" in [0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]*) [ "${#rev}" -eq 40 ] && ok "the model's revision is a commit ($rev)" || bad "the model's revision is not a 40-digit commit: '$rev'" ;; *) bad "the model's revision is not a commit: '$rev'" ;; esac

if [ "$fails" -ne 0 ]; then echo "$fails check(s) failed" >&2; exit 1; fi
echo "all checks of scripts/model-pins.sh passed"
