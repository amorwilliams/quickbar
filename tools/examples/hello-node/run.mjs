#!/usr/bin/env node
const args = process.argv.slice(2);
const tool = process.env.QUICKBAR_TOOL_ID || "?";
const action = process.env.QUICKBAR_ACTION_ID || "?";
if (args.includes("--json")) {
  console.log(JSON.stringify({ ok: true, message: `node json ok · ${tool}/${action}` }));
  process.exit(0);
}
console.log(`hello from node · tool=${tool} action=${action}`);
