# AI tool authoring

Quickbar exposes a **CLI tool-maker interface** for external agents (pi, Cursor, etc.). There is no built-in LLM.

Canonical agent skill: [`skills/quickbar-tool-maker/SKILL.md`](../skills/quickbar-tool-maker/SKILL.md).

## Commands

| Command | Role |
|---------|------|
| `quickbar ai-guide [--json]` | Schema, protocol, runtimes, dir priority, tools, load errors |
| `quickbar schema [--json]` | tool.yaml JSON Schema only |
| `quickbar validate <path> [--json]` | Errors → exit ≠ 0 |
| `quickbar test <path> [action] [--all-actions] [--yes] [--json]` | Run without install |
| `quickbar install <path> [--dir home\|data\|path] [--force] [--json]` | Validate → backup → copy → reload |
| `quickbar uninstall <id> [--json]` | Home/data only; backup; reload |
| `quickbar run` / `list` / `doctor` | Live daemon; list/doctor expose `source` + load errors |

## Priority

`builtin` < data-dir `…/com.quickbar.app/tools` < `~/.quickbar/tools` (home).

## Conventions

- YAML declares; scripts live in sibling files.
- Script env: `QUICKBAR_TOOL_ID`, `QUICKBAR_TOOL_DIR`, `QUICKBAR_ACTION_ID`, `QUICKBAR_TOOL_YAML`.
- Ask the user before installing or running tools with dangerous permissions or `confirm: true`.
