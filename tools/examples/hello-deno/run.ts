const args = Deno.args;
const tool = Deno.env.get("QUICKBAR_TOOL_ID") ?? "?";
const action = Deno.env.get("QUICKBAR_ACTION_ID") ?? "?";
if (args.includes("--env")) {
  console.log(`QUICKBAR_TOOL_DIR=${Deno.env.get("QUICKBAR_TOOL_DIR") ?? ""}`);
  Deno.exit(0);
}
console.log(`hello from deno · tool=${tool} action=${action}`);
