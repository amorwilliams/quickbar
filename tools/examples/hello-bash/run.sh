#!/usr/bin/env bash
set -euo pipefail
case "${1:-}" in
  --fail)
    echo "intentional failure" >&2
    exit 2
    ;;
  --confirm)
    echo "confirmed action for $QUICKBAR_TOOL_ID"
    ;;
  *)
    echo "hello from bash · tool=$QUICKBAR_TOOL_ID action=$QUICKBAR_ACTION_ID dir=$QUICKBAR_TOOL_DIR"
    ;;
esac
