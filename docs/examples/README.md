# Script tool examples

Canonical copies live under [`tools/examples/`](../../tools/examples/) (`hello-bash`, `hello-node`, `hello-deno`).  
They are **not** auto-loaded as builtins (builtin scan is flat-only; `*.example.yaml` is also skipped).

## Install into your user tools dir

```bash
mkdir -p ~/.quickbar/tools
cp -R tools/examples/hello-bash ~/.quickbar/tools/
cp -R tools/examples/hello-node ~/.quickbar/tools/   # needs node
cp -R tools/examples/hello-deno ~/.quickbar/tools/   # needs deno
# Reload panel or: quickbar list
```

Layout:

```
~/.quickbar/tools/hello-bash/
  tool.yaml      # capability / metadata only
  run.sh         # implementation
  status.sh      # optional status probe
```

See the main README § Script tools for protocol, permissions, timeout, and confirm.
