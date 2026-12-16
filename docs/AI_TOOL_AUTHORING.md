# AI tool authoring

Quickbar exposes a **CLI tool-maker interface** and an in-app **Spotlight「创建工具」** window. There is no built-in LLM; generation goes through `ToolGenerationProvider` (first: `pi` + Splash).

Canonical agent skill: [`skills/quickbar-tool-maker/SKILL.md`](../skills/quickbar-tool-maker/SKILL.md).

## In-app creator

- Hotkey default: `Cmd/Ctrl+Shift+K` (tray / panel ⊕ also open the `creator` window)
- Drafts under `<QUICKBAR_DATA>/drafts/`; closing the window keeps running jobs
- After generation Quickbar validates, optional test, then install → `~/.quickbar/tools` + daemon reload
- Prompt templates: repo [`prompts/`](../prompts/) (bundled as `Resources/prompts/`). Runtime fills `{{staging}}` / `{{user_request}}` / `{{errors}}` / … and writes `drafts/<id>/prompt.md` for pi. No `~/.quickbar/prompts` override.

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
