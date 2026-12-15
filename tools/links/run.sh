#!/usr/bin/env bash
set -euo pipefail
case "${1:-}" in
  github)
    open "https://github.com"
    echo "opened https://github.com"
    ;;
  brew)
    open "https://brew.sh"
    echo "opened https://brew.sh"
    ;;
  docs-tauri)
    open "https://v2.tauri.app"
    echo "opened https://v2.tauri.app"
    ;;
  *)
    echo "unknown link: ${1:-}" >&2
    exit 2
    ;;
esac
