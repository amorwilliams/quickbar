use serde_json::{json, Value};

pub const SCHEMA_VERSION: &str = "1";

/// JSON Schema (draft-07 style) for a Quickbar tool.yaml document.
pub fn tool_json_schema() -> Value {
    json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "$id": "https://quickbar.local/schemas/tool.schema.json",
        "title": "QuickbarTool",
        "description": "Quickbar tool.yaml declaration (script / command / app / url / builtin).",
        "type": "object",
        "required": ["id", "name", "type", "actions"],
        "additionalProperties": true,
        "properties": {
            "id": {
                "type": "string",
                "pattern": "^[A-Za-z][A-Za-z0-9_-]{0,63}$",
                "description": "Stable tool id; folder name when installed."
            },
            "name": { "type": "string", "minLength": 1 },
            "group": { "type": "string", "description": "Panel group label." },
            "icon": {
                "type": "string",
                "description": "Emoji, https URL, or path relative to YAML dir (png/svg/…)."
            },
            "type": {
                "type": "string",
                "enum": ["script", "command", "app", "url", "builtin"]
            },
            "plugin": { "type": "string", "description": "Builtin plugin id (e.g. splash)." },
            "runtime": {
                "type": "string",
                "enum": ["bash", "node", "deno"],
                "description": "Required for type: script."
            },
            "entry": {
                "type": "string",
                "description": "Script entry relative to YAML directory (e.g. ./run.sh). Do not embed script bodies in YAML."
            },
            "timeout": {
                "type": "integer",
                "minimum": 1,
                "description": "Default script timeout seconds (default 30)."
            },
            "permissions": {
                "type": "object",
                "description": "Deno grants (ignored by bash/node). Dangerous: allow_all, write, run.",
                "properties": {
                    "allow_all": { "type": "boolean" },
                    "read": { "type": "array", "items": { "type": "string" } },
                    "write": { "type": "array", "items": { "type": "string" } },
                    "net": { "type": "array", "items": { "type": "string" } },
                    "env": { "type": "array", "items": { "type": "string" } },
                    "run": { "type": "array", "items": { "type": "string" } }
                }
            },
            "actions": {
                "type": "array",
                "minItems": 1,
                "items": {
                    "type": "object",
                    "required": ["id", "label"],
                    "properties": {
                        "id": { "type": "string", "minLength": 1 },
                        "label": { "type": "string", "minLength": 1 },
                        "args": { "type": "array", "items": { "type": "string" } },
                        "confirm": {
                            "type": "boolean",
                            "description": "Require user confirm (CLI needs --yes)."
                        },
                        "readonly": {
                            "type": "boolean",
                            "description": "Read-only lookup with no side effects (passes AI ask mode)."
                        },
                        "timeout": { "type": "integer", "minimum": 1 },
                        "description": { "type": "string" },
                        "keywords": { "type": "array", "items": { "type": "string" } },
                        "aliases": { "type": "array", "items": { "type": "string" } },
                        "command": { "type": "string" },
                        "path": { "type": "string" },
                        "url": { "type": "string" },
                        "app": { "type": "string" },
                        "model": { "type": "string" }
                    }
                }
            },
            "status": {
                "type": "object",
                "properties": {
                    "type": { "type": "string" },
                    "entry": { "type": "string" },
                    "check": { "type": "string" }
                }
            }
        }
    })
}

pub fn field_docs_human() -> &'static str {
    r#"YAML fields
  id          required; [A-Za-z][A-Za-z0-9_-]{0,63}
  name        required display name
  type        script | command | app | url | builtin
  group       optional panel group
  icon        emoji | https://… | relative image path
  runtime     bash | node | deno (required for script)
  entry       script path relative to YAML dir (no inline scripts in YAML)
  timeout     default seconds (default 30)
  permissions Deno only: allow_all, read[], write[], net[], env[], run[]
  actions[]   id, label; optional args, confirm, readonly, timeout, description, command/path/url/app
  status      optional { type: script, entry: ./status.sh }

Script protocol
  cwd = tool directory; env QUICKBAR_TOOL_ID, QUICKBAR_TOOL_DIR, QUICKBAR_ACTION_ID, QUICKBAR_TOOL_YAML
  exit 0 = ok; non-zero = error
  stdout may be plain text or JSON {"ok":bool,"message":"..."} 
  stderr logged on failure; keep messages short for the panel

Permissions / confirm
  confirm: true on an action → panel prompt; CLI needs --yes
  Deno allow_all / write / run are dangerous → first-run ack
  Never put secrets or long script bodies inside YAML"#
}
