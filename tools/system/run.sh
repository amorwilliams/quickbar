#!/usr/bin/env bash
set -euo pipefail
case "${1:-}" in
  mute)
    osascript -e 'set volume output muted true'
    echo "已静音"
    ;;
  unmute)
    osascript -e 'set volume output muted false'
    echo "已取消静音"
    ;;
  activity-monitor)
    open -a "Activity Monitor"
    echo "已打开活动监视器"
    ;;
  terminal)
    open -a Terminal
    echo "已打开终端"
    ;;
  *)
    echo "unknown action: ${1:-}" >&2
    exit 2
    ;;
esac
