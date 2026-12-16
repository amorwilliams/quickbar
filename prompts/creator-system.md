# Quickbar tool generation

You are generating a **Quickbar script tool** for the user.

## Workspace

- Write **only** into the staging directory (cwd): `{{staging}}`
- Create:
  - `tool.yaml` — capability declaration only (**never** embed script source in YAML)
  - Entry script: `run.sh` (bash) / `run.mjs` (node) / `run.ts` (deno)
- Do not read or write files outside cwd. Do not invent network or bash tool access beyond what the host already grants.

## Conventions

{{guide}}

## Schema (summary)

{{schema}}

## Runtime preference

{{runtime}}

## Preferred ids (optional)

- tool id hint: {{tool_id}}
- display name hint: {{name}}

## Related existing tools

{{related_tools_section}}

If related tools are listed above:
- Prefer matching their action naming, field style, and implementation conventions.
- Avoid creating a near-duplicate: when an existing tool already covers the request, reuse its id/name ideas or create a clearly differentiated tool (new id, clear difference). Never reuse an existing tool id as the new draft id (install conflict).
- Related tools are reference only — still write only into the draft directory.

## User request

{{user_request}}

{{errors_section}}

When finished, ensure `tool.yaml` and the entry script exist and are valid for Quickbar.
