#!/usr/bin/env bash
# Starts and stops the engine of a model job (RFC 019 decision 6; external design 22.5; handoff 019d,
# item 4): llama.cpp's `llama-server` or Ollama, on this runner's CPU, serving the one pinned model
# at the engine's usual address. Run from the repository root, in a bash step.
#
#   scripts/model-engine.sh start ENGINE     ENGINE is `llama-server` or `ollama`
#   scripts/model-engine.sh log              print what the engine said (for a step that always runs)
#   scripts/model-engine.sh stop             stop the engine (it ends the job's engine whatever happened)
#
# `start` takes the engine's archive and the model from scripts/model-job-pins.txt through
# scripts/model-pins.sh: each file is downloaded to a temporary name (or found in the cache folder
# and read again), checked against its size and SHA-256, and only then unpacked or used. A file that
# does not match stops the job here, before anything runs. Nothing is sent with a download.
#
# The engine is started in the background at its usual address, with the model and the 16 384-token
# context mimlys needs:
#   llama-server  127.0.0.1:8080, `--jinja` (the chat template that carries tool calls), one slot,
#                 `-ngl 0` (the CPU), the model listed as `small`;
#   ollama        127.0.0.1:11434, the model made from the GGUF file by a `Modelfile` that names the
#                 file (`FROM <path>`), never pulled from a registry; its own models folder; listed as
#                 `model-job-small:latest`, on the CPU (`num_gpu 0`, as llama-server's `-ngl 0`: on a
#                 macOS runner Ollama's own choice took 49 s for a token).
# `start` then waits for the engine to answer (a bound of ten minutes for the load of the model), and
# fails with the engine's log when it does not. It writes MIMLYS_MODEL_JOB, MIMLYS_M4_BACKEND_URL and
# MIMLYS_M4_MODEL to $GITHUB_ENV (printed when there is none) for the steps after it.
#
# The folder is $MODEL_JOB_DIR (default: $RUNNER_TEMP/model-job): `downloads/` (the default of both download folders below),
# `engine/`, `data/`, the logs and the engine's process id. The pins are $MODEL_JOB_PINS (default:
# scripts/model-job-pins.txt) and the model's pin id is $MODEL_JOB_MODEL_ID (default: `model`).
set -euo pipefail

pins="${MODEL_JOB_PINS:-scripts/model-job-pins.txt}"
model_id="${MODEL_JOB_MODEL_ID:-model}"
base="${MODEL_JOB_DIR:-${RUNNER_TEMP:-/tmp}/model-job}"
windows=
case "${RUNNER_OS:-$(uname -s)}" in
  Windows | MINGW* | MSYS* | CYGWIN*) windows=1 ;;
esac
# Paths as a native program on Windows reads them (`D:/a/_temp/...`), and as bash reads them.
native() { if [ -n "$windows" ]; then cygpath -m "$1"; else printf '%s\n' "$1"; fi; }
if [ -n "$windows" ]; then base="$(cygpath -u "$base")"; fi
mkdir -p "$base"
base="$(cd "$base" && pwd)"

die() { echo "model-engine: $*" >&2; exit 1; }

platform_ids() {
  case "${RUNNER_OS:-$(uname -s)}" in
    Linux) llama_id=llama-cpp-linux-x64; ollama_id=ollama-linux-amd64 ;;
    macOS | Darwin) llama_id=llama-cpp-macos-arm64; ollama_id=ollama-macos ;;
    Windows | MINGW* | MSYS* | CYGWIN*) llama_id=llama-cpp-windows-x64; ollama_id=ollama-windows-amd64 ;;
    *) die "no pinned engine for this platform: ${RUNNER_OS:-$(uname -s)}" ;;
  esac
}

# Starts a program in the background, its output in a log, its process id in a file. On Windows a
# program started by `&` from a step's shell is not safe to count on once the step ends, so it is
# started through PowerShell, detached.
spawn() { # name, program, args...
  local name="$1" prog="$2"
  shift 2
  if [ -n "$windows" ]; then
    local args="" a
    for a in "$@"; do args="$args,'$a'"; done
    args="${args#,}"
    local out err pid
    out="$(native "$base/$name.log")"
    err="$(native "$base/$name.err.log")"
    # PowerShell's own output goes to a file, never to a pipe: the engine inherits PowerShell's
    # handles, and a command substitution would wait for the engine to end (the job hung there).
    powershell.exe -NoProfile -NonInteractive -Command "\$p = Start-Process -FilePath '$(native "$prog")' -ArgumentList $args -RedirectStandardOutput '$out' -RedirectStandardError '$err' -WindowStyle Hidden -PassThru; \$p.Id" > "$base/$name.spawn" 2>&1 < /dev/null
    pid="$(tr -d '\r' < "$base/$name.spawn" | tail -n 1)"
    printf '%s\n' "$pid" > "$base/$name.pid"
  else
    nohup "$prog" "$@" > "$base/$name.log" 2>&1 < /dev/null &
    printf '%s\n' "$!" > "$base/$name.pid"
  fi
}

alive() { # name
  local pid
  pid="$(cat "$base/$1.pid" 2> /dev/null || true)"
  [ -n "$pid" ] || return 1
  if [ -n "$windows" ]; then
    powershell.exe -NoProfile -NonInteractive -Command "if (Get-Process -Id $pid -ErrorAction SilentlyContinue) { exit 0 } else { exit 1 }" > /dev/null 2>&1
  else
    kill -0 "$pid" 2> /dev/null
  fi
}

show_logs() {
  local f
  for f in "$base"/*.log; do
    [ -f "$f" ] || continue
    echo "::group::$(basename "$f") (last 200 lines)"
    tail -n 200 "$f" || true
    echo "::endgroup::"
  done
}

wait_for() { # name, url, seconds
  local name="$1" url="$2" limit="$3" waited=0
  while [ "$waited" -lt "$limit" ]; do
    if ! alive "$name"; then
      show_logs
      die "$name ended before it answered at $url"
    fi
    if curl --silent --fail --max-time 5 "$url" > /dev/null 2>&1; then
      echo "model-engine: $name answers at $url after about ${waited}s"
      return 0
    fi
    sleep 2
    waited=$((waited + 2))
  done
  show_logs
  die "$name did not answer at $url within ${limit}s"
}

export_env() { # key value
  if [ -n "${GITHUB_ENV:-}" ]; then
    printf '%s=%s\n' "$1" "$2" >> "$GITHUB_ENV"
  else
    printf 'export %s=%q\n' "$1" "$2"
  fi
}

find_one() { # dir, name
  local found
  found="$(find "$1" -type f \( -name "$2" -o -name "$2.exe" \) | head -n 1)"
  [ -n "$found" ] || { find "$1" -maxdepth 3 | head -n 60 >&2; die "no $2 in the unpacked archive $1 (its layout is listed above)"; }
  printf '%s\n' "$found"
}

start() {
  local engine="$1"
  platform_ids
  # Two folders, because the job caches them apart: the model once for every platform and both engines
  # (MODEL_JOB_MODEL_DIR), and llama.cpp's archive, which is small (MODEL_JOB_ARCHIVE_DIR; Ollama's is
  # not cached, so its job leaves it unset and the archive is downloaded on each run). Both default to
  # one folder of this job.
  local downloads="${MODEL_JOB_ARCHIVE_DIR:-$base/downloads}" model_dir="${MODEL_JOB_MODEL_DIR:-$base/downloads}"
  mkdir -p "$downloads" "$model_dir"
  downloads="$(cd "$downloads" && pwd)"
  model_dir="$(cd "$model_dir" && pwd)"
  # The model, then the engine's archive: each checked before it is used.
  local model
  model="$(scripts/model-pins.sh get "$pins" "$model_id" "$model_dir")"
  local started
  started="$(date +%s)"
  case "$engine" in
    llama-server)
      scripts/model-pins.sh get "$pins" "$llama_id" "$downloads" > /dev/null
      scripts/model-pins.sh unpack "$pins" "$llama_id" "$downloads" "$base/engine"
      local bin
      bin="$(find_one "$base/engine" llama-server)"
      chmod +x "$bin" 2> /dev/null || true
      echo "model-engine: $("$bin" --version 2>&1 | head -n 3 | tr '\n' ' ')"
      spawn llama-server "$bin" -m "$(native "$model")" --host 127.0.0.1 --port 8080 -c 16384 -np 1 --jinja --alias small -ngl 0
      wait_for llama-server http://127.0.0.1:8080/health 600
      export_env MIMLYS_M4_BACKEND_URL http://127.0.0.1:8080/v1
      export_env MIMLYS_M4_MODEL small
      ;;
    ollama)
      scripts/model-pins.sh get "$pins" "$ollama_id" "$downloads" > /dev/null
      scripts/model-pins.sh unpack "$pins" "$ollama_id" "$downloads" "$base/engine"
      local bin
      bin="$(find_one "$base/engine" ollama)"
      chmod +x "$bin" 2> /dev/null || true
      # The engine's own folder for models and its usual address; no cloud, one request at a time.
      export OLLAMA_HOST=127.0.0.1:11434
      export OLLAMA_MODELS
      OLLAMA_MODELS="$(native "$base/ollama-models")"
      export OLLAMA_NO_CLOUD=1 OLLAMA_KEEP_ALIVE=1h OLLAMA_NUM_PARALLEL=1
      echo "model-engine: $("$bin" --version 2>&1 | head -n 3 | tr '\n' ' ')"
      spawn ollama "$bin" serve
      wait_for ollama http://127.0.0.1:11434/api/version 300
      # The model comes from the file, through a Modelfile: one hash pins it on both engines.
      printf 'FROM %s\nPARAMETER num_ctx 16384\nPARAMETER num_gpu 0\n' "$(native "$model")" > "$base/Modelfile"
      "$bin" create model-job-small -f "$(native "$base/Modelfile")" || { show_logs; die "ollama could not import the GGUF file through the Modelfile"; }
      curl --silent --fail --max-time 10 http://127.0.0.1:11434/v1/models | grep -q 'model-job-small:latest' \
        || { show_logs; die "ollama does not list model-job-small:latest after the import"; }
      export_env MIMLYS_M4_BACKEND_URL http://127.0.0.1:11434/v1
      export_env MIMLYS_M4_MODEL model-job-small:latest
      ;;
    *) die "the engine is llama-server or ollama, not '$engine'" ;;
  esac
  export_env MIMLYS_MODEL_JOB "$engine"
  echo "model-engine: $engine is up with the pinned model after $(($(date +%s) - started))s (downloads, unpack, start and load)"
}

stop() {
  local name pid
  for name in llama-server ollama; do
    pid="$(cat "$base/$name.pid" 2> /dev/null || true)"
    [ -n "$pid" ] || continue
    if [ -n "$windows" ]; then
      powershell.exe -NoProfile -NonInteractive -Command "& taskkill /PID $pid /T /F" > /dev/null 2>&1 || true
    else
      kill "$pid" 2> /dev/null || true
      sleep 2
      kill -9 "$pid" 2> /dev/null || true
    fi
    rm -f "$base/$name.pid"
    echo "model-engine: $name (process $pid) stopped"
  done
}

case "${1:-}" in
  start) [ "$#" -eq 2 ] || die "usage: model-engine.sh start llama-server|ollama"; start "$2" ;;
  log) show_logs ;;
  stop) stop ;;
  *) die "usage: model-engine.sh start ENGINE | log | stop" ;;
esac
