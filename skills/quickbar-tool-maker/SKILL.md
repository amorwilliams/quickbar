---
name: quickbar-tool-maker
description: >-
  Author, validate, test, and install Quickbar script tools (YAML + bash/node/deno)
  for external agents such as pi. Use when the user wants a new Quickbar tool,
  to fix a broken tool.yaml, or to follow the AI tool-maker workflow.
---

# Quickbar tool maker

Quickbar does **not** embed an LLM. You (pi / Cursor / other agent) generate tools
via the CLI authoring surface, then install into the user's extension dirs.

## Hard rules

1. **Never embed script bodies in YAML** — YAML only declares capability; put code in `run.sh` / `run.mjs` / `run.ts`.
2. **Dangerous permissions or `confirm: true`** — summarize to the user and get explicit approval before `install` / `test --yes` / `run --yes`.
3. **Do not bump version, push, or tag** unless the user asks.
4. Prefer a **temp directory** (`mktemp -d`) for authoring; only `quickbar install` after validate + test pass.

## Workflow

```text
read requirements
  → quickbar ai-guide --json
  → mktemp -d && write tool.yaml + entry script
  → quickbar validate <dir> --json   # fix errors until ok
  → quickbar test <dir> [--action id] [--yes] --json
  → summarize for user (id / actions / permissions / confirm)
  → quickbar install <dir> [--dir home|data] [--force] --json
  → quickbar run <id> <action> [--yes] --json
  → report paths + commands
```

### 1. Context

```bash
quickbar ai-guide --json
# optional: quickbar schema --json
```

Use the returned schema, script protocol, runtime availability, dir priority
(`builtin < data tools < home ~/.quickbar/tools`), load errors, and command cheat-sheet.

### 2. Scaffold in a temp dir

```bash
DIR=$(mktemp -d /tmp/qb-tool-XXXXXX)
mkdir -p "$DIR/my-tool"
# write $DIR/my-tool/tool.yaml and entry script (chmod +x for bash)
```

Minimal script tool:

```yaml
id: my-tool
name: My Tool
icon: 🧰
type: script
runtime: bash
entry: ./run.sh
timeout: 30
group: 自定义
actions:
  - id: run
    label: Run
```

`run.sh` should print a short message (or JSON `{"ok":true,"message":"..."}`) and exit 0.

Or start from `quickbar new my-tool --runtime bash --dir "$DIR"` then edit.

### 3. Validate

```bash
quickbar validate "$DIR/my-tool" --json
# exit ≠ 0 when errors[]; fix path/message issues and re-run
```

Checks: required fields, id shape, actions, entry exists, runtime on PATH, bash executable bit (warn), permissions shape, icon path (warn).

### 4. Test (no install)

```bash
quickbar test "$DIR/my-tool" --json
quickbar test "$DIR/my-tool" --action fail --json          # expect failure
quickbar test "$DIR/my-tool" --all-actions --yes --json    # confirm actions need --yes
```

Result shape: `{ ok, message, output, error, exitCode, durationMs, availableActions }`.

Default action = first **non-confirm** action.

### 5. User summary (required before install)

Tell the user:

- tool `id` and install target (`home` = `~/.quickbar/tools`, or `data`)
- actions and which have `confirm: true`
- Deno permissions if any (`allow_all` / `write` / `run` are dangerous)

Wait for approval when anything is dangerous or confirm-gated.

### 6. Install

```bash
quickbar install "$DIR/my-tool" --dir home --json
# --force replaces an existing id after backing up to <tools>/.quickbar-backup/<id>-<ts>
```

Then:

```bash
quickbar run <id> run --json
# or --yes when confirm/dangerous
```

### 7. Uninstall (extensions only)

```bash
quickbar uninstall <id> --json
```

Refuses builtin tools. Backs up then removes home/data copies; reloads daemon when running.

## Protocol reminders

| Item | Detail |
|------|--------|
| cwd | Tool directory |
| env | `QUICKBAR_TOOL_ID`, `QUICKBAR_TOOL_DIR`, `QUICKBAR_ACTION_ID`, `QUICKBAR_TOOL_YAML` |
| stdout | Plain text or `{"ok":bool,"message":"..."}` |
| exit | 0 ok; non-zero error |
| priority | builtin < Application Support `…/tools` < `~/.quickbar/tools` |

Examples in-repo (not auto-loaded): `tools/examples/hello-{bash,node,deno}/`.

## Isolation for agents

Use temp `HOME` / `QUICKBAR_DATA` when experimenting so you do not pollute the user's real tools:

```bash
export HOME=/tmp/qb-home-$$
export QUICKBAR_DATA=/tmp/qb-data-$$
mkdir -p "$HOME" "$QUICKBAR_DATA"
```
