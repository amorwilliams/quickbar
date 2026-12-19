#!/usr/bin/env bash
# Launch a packaged Quickbar.app against a temp data dir so the installed
# copy can keep running. Never pkill Quickbar; this script only signals PIDs
# it started.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP="$ROOT/build/macos/Quickbar.app"
KEEP=0

usage() {
  cat <<'EOF'
usage: scripts/dev-run.sh [--app <path>] [--keep]
  --app <path>  app bundle (default: build/macos/Quickbar.app)
  --keep        keep the temp QUICKBAR_DATA dir and print the cleanup command
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --app)
      if [[ $# -lt 2 ]]; then
        echo "--app requires a path" >&2
        exit 1
      fi
      APP="$2"
      shift 2
      ;;
    --keep)
      KEEP=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "unknown arg: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

if [[ ! -d "$APP" ]]; then
  echo "missing app bundle: $APP" >&2
  echo "pack first: ./scripts/package-macos.sh --local" >&2
  exit 1
fi

APP="$(cd "$APP" && pwd)"
GUI="$APP/Contents/MacOS/Quickbar"
DAEMON="$APP/Contents/MacOS/quickbar-daemon"
if [[ ! -x "$GUI" ]]; then
  echo "missing GUI binary: $GUI" >&2
  exit 1
fi
if [[ ! -x "$DAEMON" ]]; then
  echo "missing daemon binary: $DAEMON" >&2
  exit 1
fi

DATA="$(mktemp -d /tmp/quickbar-dev-XXXXXX)"
SOCKET="$DATA/quickbar.sock"
LOG="$DATA/dev-run.log"
GUI_PID=""
DAEMON_PID=""

read_runtime_pid() {
  local file="$DATA/runtime.json"
  if [[ ! -f "$file" ]]; then
    return 0
  fi
  python3 -c 'import json,sys
p=sys.argv[1]
try:
    print(int(json.load(open(p)).get("pid") or 0))
except Exception:
    print(0)
' "$file"
}

kill_pid() {
  local pid="${1:-}"
  if [[ -z "$pid" || "$pid" == "0" ]]; then
    return 0
  fi
  if kill -0 "$pid" 2>/dev/null; then
    kill "$pid" 2>/dev/null || true
    local i
    for i in 1 2 3 4 5 6 7 8 9 10; do
      if ! kill -0 "$pid" 2>/dev/null; then
        return 0
      fi
      sleep 0.1
    done
    kill -9 "$pid" 2>/dev/null || true
  fi
}

cleanup() {
  local status=$?
  trap - EXIT INT TERM
  if [[ -n "$GUI_PID" ]]; then
    kill_pid "$GUI_PID"
    wait "$GUI_PID" 2>/dev/null || true
  fi
  if [[ -z "$DAEMON_PID" || "$DAEMON_PID" == "0" ]]; then
    DAEMON_PID="$(read_runtime_pid || true)"
  fi
  kill_pid "${DAEMON_PID:-}"
  if [[ "$KEEP" -eq 1 ]]; then
    echo "kept QUICKBAR_DATA=$DATA"
    echo "cleanup: rm -rf $(printf '%q' "$DATA")"
  else
    rm -rf "$DATA"
  fi
  exit "$status"
}

trap cleanup EXIT INT TERM

export QUICKBAR_DATA="$DATA"
export QUICKBAR_ALLOW_MULTI=1
export QUICKBAR_DAEMON_PATH="$DAEMON"

"$GUI" >"$LOG" 2>&1 &
GUI_PID=$!

echo "PID=$GUI_PID"
echo "socket=$SOCKET"
echo "QUICKBAR_DATA=$DATA"
echo "log=$LOG"

ready=0
for _ in $(seq 1 50); do
  if [[ -S "$SOCKET" ]]; then
    ready=1
    break
  fi
  if ! kill -0 "$GUI_PID" 2>/dev/null; then
    echo "Quickbar exited before the socket appeared; see $LOG" >&2
    if [[ -f "$LOG" ]]; then
      tail -n 40 "$LOG" >&2 || true
    fi
    exit 1
  fi
  sleep 0.2
done

DAEMON_PID="$(read_runtime_pid || true)"
if [[ -n "${DAEMON_PID:-}" && "$DAEMON_PID" != "0" ]]; then
  echo "daemon PID=$DAEMON_PID"
fi

if [[ "$ready" -ne 1 ]]; then
  echo "warning: socket not ready yet: $SOCKET" >&2
fi

if [[ "$KEEP" -eq 1 ]]; then
  echo "cleanup: kill $GUI_PID${DAEMON_PID:+ $DAEMON_PID}; rm -rf $(printf '%q' "$DATA")"
fi

echo "Ctrl-C stops only PID $GUI_PID (and this run's daemon pid from $DATA/runtime.json)"
wait "$GUI_PID"
