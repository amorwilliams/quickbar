#!/bin/bash
# Start Splash server only (no `pi` TUI).
# pi-splash run <model> always ends in `exec pi`, which is wrong for a tray action.
# This mirrors pi-splash's start/switch logic, then exits when Ready.
set -u

PORT="${SPLASH_PORT:-11435}"
BASE="http://127.0.0.1:${PORT}"
MODEL_KEY="${1:-qwen4}"

case "$MODEL_KEY" in
  qwen4|4) name=qwen4; model=local/qwen4 ;;
  qwen38|3.8|38) name=qwen38; model=local/qwen38 ;;
  *)
    echo "usage: splash-serve.sh [qwen4|qwen38]" >&2
    exit 2
    ;;
esac

export PATH="${HOME}/.local/bin:/opt/homebrew/bin:${PATH}"

current_model() {
  curl -s --noproxy '*' --max-time 2 "${BASE}/v1/models" 2>/dev/null \
    | python3 -c 'import sys,json; d=json.load(sys.stdin); print(d["data"][0]["id"])' 2>/dev/null
}

stop_splash() {
  local pids
  pids=$(pgrep -f 'server\.server.*--model local/qwen|splash serve-native|splash serve' 2>/dev/null | tr '\n' ' ')
  if [ -n "$pids" ]; then
    kill $pids 2>/dev/null || true
  fi
  for _ in $(seq 1 20); do
    curl -s --noproxy '*' --max-time 1 "${BASE}/v1/models" >/dev/null 2>&1 || break
    sleep 0.5
  done
  pids=$(pgrep -f 'server\.server.*--model local/qwen|splash serve-native|splash serve' 2>/dev/null | tr '\n' ' ')
  if [ -n "$pids" ]; then
    kill -9 $pids 2>/dev/null || true
    sleep 1
  fi
}

cur=$(current_model)
if [ "$cur" = "$model" ]; then
  echo "Splash already running (${model})"
  exit 0
fi

if [ -n "$cur" ]; then
  echo "Switching Splash to ${name} (stopping ${cur})..."
  stop_splash
else
  echo "Starting Splash ${name}..."
fi

launcher="${HOME}/.local/bin/splash-${name}"
if [ ! -x "$launcher" ]; then
  echo "missing launcher: $launcher" >&2
  exit 1
fi

log="/tmp/splash-${name}.log"
# Detach from the parent shell process group so CLI/tray `Command::output`
# (zsh -lc …) exiting does not SIGHUP the server.
(
  trap '' HUP INT TERM
  cd /
  export SPLASH_PORT="${PORT}"
  exec "$launcher"
) >"$log" 2>&1 </dev/null &
spid=$!
disown "$spid" 2>/dev/null || true

for _ in $(seq 1 480); do
  cur=$(current_model)
  if [ "$cur" = "$model" ]; then
    echo "Splash Ready (${model})"
    exit 0
  fi
  if ! kill -0 "$spid" 2>/dev/null; then
    echo "Splash start failed; log tail:" >&2
    tail -20 "$log" >&2
    exit 1
  fi
  sleep 0.5
done

echo "Splash Ready timeout (log $log)" >&2
tail -20 "$log" >&2
exit 1
