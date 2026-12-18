#!/usr/bin/env bash
set -euo pipefail

TZ_NAME="America/New_York"
TZ_LABEL="纽约 (美东)"
ACTION="${QUICKBAR_ACTION_ID:-notify}"
case "$ACTION" in
  notify-ny)
    TZ_NAME="America/New_York"; TZ_LABEL="纽约 (美东)" ;;
  notify-la)
    TZ_NAME="America/Los_Angeles"; TZ_LABEL="洛杉矶 (美西)" ;;
  *)
    TZ_NAME="America/New_York"; TZ_LABEL="纽约 (美东)" ;;
esac

now="$(TZ="$TZ_NAME" date '+%Y-%m-%d %H:%M:%S')"
la="$(TZ="America/Los_Angeles" date '+%H:%M')"
ny="$(TZ="America/New_York" date '+%H:%M')"
chi="$(TZ="America/Chicago" date '+%H:%M')"

msg="${TZ_LABEL}: ${now}｜纽约 ${ny} · 芝加哥 ${chi} · 洛杉矶 ${la}"

# `notify` is the write/side-effect action; notify-ny / notify-la are readonly lookups.
if [[ "$ACTION" == "notify" ]]; then
  osascript -e "display notification \"${msg}\" with title \"美国时间\"" >/dev/null 2>&1 || true
fi

printf '{"ok":true,"message":"%s","timezone":"%s","readonly":%s}\n' \
  "${TZ_LABEL} ${now}（纽约 ${ny} / 芝加哥 ${chi} / 洛杉矶 ${la}）" \
  "$TZ_NAME" \
  "$([[ "$ACTION" == "notify" ]] && echo false || echo true)"
