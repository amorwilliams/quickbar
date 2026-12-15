#!/usr/bin/env bash
set -euo pipefail
case "${1:-}" in
  notify)
    osascript -e 'display notification "Quickbar 测试工具运行成功" with title "Quickbar"'
    echo "已发送通知"
    ;;
  calculator)
    open -a Calculator
    echo "已打开计算器"
    ;;
  *)
    echo "unknown action: ${1:-}" >&2
    exit 2
    ;;
esac
