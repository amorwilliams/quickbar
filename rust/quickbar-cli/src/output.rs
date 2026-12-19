//! Human/JSON output helpers for CLI commands.
use crate::args::Cli;
use crate::client::ApiError;
use serde_json::{json, Value};

pub fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string())
}


pub fn emit_err(cli: &Cli, msg: &str) {
    if cli.json {
        eprintln!("{}", json!({ "ok": false, "error": msg }));
    } else {
        eprintln!("error: {msg}");
    }
}


pub fn print_load_errors(v: &Value) {
    let Some(arr) = v.as_array() else {
        return;
    };
    if arr.is_empty() {
        return;
    }
    println!("== load errors ({}) ==", arr.len());
    for e in arr {
        let path = e.get("path").and_then(|x| x.as_str()).unwrap_or("?");
        let msg = e.get("message").and_then(|x| x.as_str()).unwrap_or("?");
        println!("  {path}: {msg}");
    }
}


pub fn print_tools(v: &Value) {
    let Some(arr) = v.as_array() else {
        println!("{v}");
        return;
    };
    for t in arr {
        let id = t.get("id").and_then(|x| x.as_str()).unwrap_or("?");
        let name = t.get("name").and_then(|x| x.as_str()).unwrap_or("");
        let ty = t.get("type").and_then(|x| x.as_str()).unwrap_or("");
        let pinned = t.get("pinned").and_then(|x| x.as_bool()).unwrap_or(false);
        let score = t.get("usage_score").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let score = if score.abs() < 1e-9 { 0.0 } else { score };
        let st = t.get("status");
        let label = st
            .and_then(|s| s.get("label"))
            .and_then(|x| x.as_str())
            .unwrap_or("");
        let detail = st
            .and_then(|s| s.get("detail"))
            .and_then(|x| x.as_str())
            .map(|d| format!(" · {d}"))
            .unwrap_or_default();
        let group = t
            .get("group")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty());
        let group_s = group.map(|g| format!(" [{g}]")).unwrap_or_default();
        let pin = if pinned { "★" } else { " " };
        let source = t
            .get("source")
            .and_then(|x| x.as_str())
            .unwrap_or("?");
        println!(
            "{pin} {id}  {name}  [{ty}/{source}]{group_s}  score={score:.2}  {label}{detail}"
        );
        if let Some(actions) = t.get("actions").and_then(|a| a.as_array()) {
            for a in actions {
                let aid = a.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                let al = a.get("label").and_then(|x| x.as_str()).unwrap_or("");
                println!("  - {aid}  {al}");
            }
        }
    }
}

pub fn print_status(v: &Value) {
    let arr = if let Some(a) = v.as_array() {
        a.clone()
    } else {
        vec![v.clone()]
    };
    for s in arr {
        let id = s.get("tool_id").and_then(|x| x.as_str()).unwrap_or("?");
        let label = s.get("label").and_then(|x| x.as_str()).unwrap_or("");
        let released = s
            .get("weights_released")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        let label = if released && label == "运行中" {
            "已休眠".to_string()
        } else {
            label.to_string()
        };
        let detail = s
            .get("detail")
            .and_then(|x| x.as_str())
            .map(|d| format!(" ({d})"))
            .unwrap_or_default();
        let model = s
            .get("model")
            .and_then(|x| x.as_str())
            .map(|m| format!(" model={m}"))
            .unwrap_or_default();
        println!("{id}  {label}{detail}{model}");
    }
}

pub fn print_models(v: &Value) {
    let Some(arr) = v.as_array() else {
        println!("{v}");
        return;
    };
    if arr.is_empty() {
        println!("(no models — set splash-models-root: quickbar config set splash-models-root <path>)");
    }
    for m in arr {
        let mark = if m.get("active").and_then(|x| x.as_bool()).unwrap_or(false) {
            "*"
        } else {
            " "
        };
        let id = m.get("id").and_then(|x| x.as_str()).unwrap_or("?");
        let label = m.get("label").and_then(|x| x.as_str()).unwrap_or("");
        let model = m.get("model").and_then(|x| x.as_str()).unwrap_or("");
        println!("{mark} {id}  {label}  [{model}]");
    }
    println!("(* = currently running)");
}

pub fn print_stats(v: &Value) {
    let Some(arr) = v.as_array() else {
        println!("{v}");
        return;
    };
    for s in arr {
        let pin = if s.get("pinned").and_then(|x| x.as_bool()).unwrap_or(false) {
            "★"
        } else {
            " "
        };
        let id = s.get("tool_id").and_then(|x| x.as_str()).unwrap_or("?");
        let score = s.get("score").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let events = s.get("events").and_then(|x| x.as_u64()).unwrap_or(0);
        println!("{pin} {id:<16} score={score:.3}  events={events}");
    }
}


pub fn print_audit(v: &Value) {
    let Some(arr) = v.as_array() else {
        println!("{v}");
        return;
    };
    if arr.is_empty() {
        println!("(no audit records)");
        return;
    }
    for row in arr {
        let ts = row.get("ts_end").or_else(|| row.get("ts_start")).unwrap_or(&Value::Null);
        let tool = row.get("tool_id").and_then(|x| x.as_str()).unwrap_or("?");
        let action = row.get("action_id").and_then(|x| x.as_str()).unwrap_or("?");
        let outcome = row.get("outcome").and_then(|x| x.as_str()).unwrap_or("?");
        let source = row.get("source").and_then(|x| x.as_str()).unwrap_or("?");
        let ms = row.get("duration_ms").and_then(|x| x.as_u64()).unwrap_or(0);
        println!("{ts}  {source:5}  {outcome:7}  {tool}/{action}  {ms}ms");
        if let Some(err) = row.get("error").and_then(|e| e.as_str()) {
            println!("         error: {err}");
        }
    }
}

pub fn print_history_hits(v: &Value) {
    let items = v
        .get("items")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    if items.is_empty() {
        println!("(no history matches)");
        return;
    }
    let provider = v.get("provider").and_then(|x| x.as_str()).unwrap_or("?");
    let degraded = v.get("degraded").and_then(|x| x.as_bool()).unwrap_or(false);
    println!(
        "history search  provider={provider}{}",
        if degraded { " (degraded)" } else { "" }
    );
    for row in &items {
        let tool = row
            .get("toolId")
            .or_else(|| row.get("tool_id"))
            .and_then(|x| x.as_str())
            .unwrap_or("?");
        let action = row
            .get("actionId")
            .or_else(|| row.get("action_id"))
            .and_then(|x| x.as_str())
            .unwrap_or("?");
        let kind = row
            .get("matchKind")
            .or_else(|| row.get("match_kind"))
            .and_then(|x| x.as_str())
            .unwrap_or("?");
        let score = row.get("score").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let occ = row
            .get("occurrences")
            .and_then(|x| x.as_u64())
            .unwrap_or(1);
        let ts = row
            .get("tsEnd")
            .or_else(|| row.get("ts_end"))
            .unwrap_or(&Value::Null);
        println!("{ts}  {kind:8}  {score:.2}  {tool}/{action}  ×{occ}");
    }
}

pub fn print_metrics(v: &Value) {
    println!(
        "pid {}  uptime {}s  tools {}",
        v.get("pid").and_then(|x| x.as_u64()).unwrap_or(0),
        v.get("uptime_secs").and_then(|x| x.as_u64()).unwrap_or(0),
        v.get("tool_count").and_then(|x| x.as_u64()).unwrap_or(0)
    );
    println!(
        "actions  ok={} fail={} denied={}",
        v.get("actions_ok").and_then(|x| x.as_u64()).unwrap_or(0),
        v.get("actions_fail").and_then(|x| x.as_u64()).unwrap_or(0),
        v.get("actions_denied").and_then(|x| x.as_u64()).unwrap_or(0)
    );
    if let Some(p) = v.get("audit_path").and_then(|x| x.as_str()) {
        let n = v.get("audit_bytes").and_then(|x| x.as_u64()).unwrap_or(0);
        println!("audit   {p}  ({n} bytes)");
    }
    if let Some(p) = v.get("daemon_log_path").and_then(|x| x.as_str()) {
        let n = v.get("daemon_log_bytes").and_then(|x| x.as_u64()).unwrap_or(0);
        println!("log     {p}  ({n} bytes)");
    }
    if let Some(p) = v.get("socket").and_then(|x| x.as_str()) {
        println!("socket  {p}");
    }
}

pub fn print_permissions(v: &Value) {
    let Some(arr) = v.as_array() else {
        println!("{v}");
        return;
    };
    for row in arr {
        let id = row.get("tool_id").and_then(|x| x.as_str()).unwrap_or("?");
        let rt = row
            .get("runtime")
            .and_then(|x| x.as_str())
            .unwrap_or("-");
        let danger = row
            .get("dangerous")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        let acked = row.get("acked").and_then(|x| x.as_bool()).unwrap_or(false);
        let perms = row
            .get("permissions")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let flag = if danger {
            if acked {
                "danger:acked"
            } else {
                "danger:need-confirm"
            }
        } else {
            "ok"
        };
        println!("{id:16}  runtime={rt:5}  {flag}  {perms}");
    }
}


pub fn print_config(v: &Value) {
    let models = v.get("splash_models_root");
    let draft = v.get("splash_draft_root");
    let mv = models
        .and_then(|m| m.get("value"))
        .and_then(|x| x.as_str())
        .unwrap_or("(unset)");
    let ms = models
        .and_then(|m| m.get("source"))
        .and_then(|x| x.as_str())
        .unwrap_or("?");
    let dv = draft
        .and_then(|m| m.get("value"))
        .and_then(|x| x.as_str())
        .unwrap_or("(unset)");
    let ds = draft
        .and_then(|m| m.get("source"))
        .and_then(|x| x.as_str())
        .unwrap_or("?");
    println!("splash-models-root  {mv}  [{ms}]");
    println!("splash-draft-root   {dv}  [{ds}]");
    if let Some(p) = v.get("prefs_path").and_then(|x| x.as_str()) {
        println!("prefs               {p}");
    }
    let bin_ok = v
        .get("binary_found")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let bin = v.get("binary").and_then(|x| x.as_str()).unwrap_or("(missing)");
    println!(
        "splash binary       {}{}",
        bin,
        if bin_ok { "" } else { "  ← 设置里安装 / brew install incoai/tap/splash" }
    );
}

pub fn print_probe(label: &str, v: &Value) {
    let found = v.get("found").and_then(|x| x.as_bool()).unwrap_or(false);
    let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("-");
    let ver = v.get("version").and_then(|x| x.as_str()).unwrap_or("-");
    if found {
        println!("{label:<10} ok  path={path}  version={ver}");
    } else {
        println!("{label:<10} MISSING");
    }
}

pub fn print_deps(v: &Value) {
    if let Some(s) = v.get("splash") {
        print_probe("splash", s);
    }
    if let Some(b) = v.get("brew") {
        print_probe("brew", b);
    }
    if let Some(n) = v.get("node") {
        print_probe("node", n);
    }
    if let Some(d) = v.get("deno") {
        print_probe("deno", d);
    }
    if !v
        .get("node")
        .and_then(|n| n.get("found"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false)
    {
        let cmd = v
            .get("nodeInstallCmd")
            .and_then(|x| x.as_str())
            .unwrap_or("brew install node");
        println!("node hint   {cmd}");
    }
    if !v
        .get("deno")
        .and_then(|d| d.get("found"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false)
    {
        let cmd = v
            .get("denoInstallCmd")
            .and_then(|x| x.as_str())
            .unwrap_or("brew install deno");
        println!("deno hint   {cmd}");
    }
    let splash_ok = v
        .get("splash")
        .and_then(|s| s.get("found"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    if !splash_ok {
        let cmd = v
            .get("splashInstallCmd")
            .and_then(|x| x.as_str())
            .unwrap_or("brew install incoai/tap/splash");
        println!("splash hint  {cmd}");
    }
    if let Some(plat) = v.get("platform") {
        let arch = plat.get("arch").and_then(|x| x.as_str()).unwrap_or("?");
        let ver = plat
            .get("osVersion")
            .and_then(|x| x.as_str())
            .unwrap_or("?");
        let ok = plat
            .get("splashBrewSupported")
            .and_then(|x| x.as_bool())
            .unwrap_or(true);
        println!("platform   {arch}  macos={ver}  brew_splash={}", if ok { "ok" } else { "unsupported" });
        if let Some(b) = plat.get("splashBrewBlocker").and_then(|x| x.as_str()) {
            println!("platform!  {b}");
        }
    }
    if !v
        .get("brew")
        .and_then(|b| b.get("found"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false)
    {
        if let Some(url) = v.get("brewInstallUrl").and_then(|x| x.as_str()) {
            println!("brew hint  install Homebrew: {url}");
        }
    }
}

pub fn print_pi_status(v: &Value) {
    if let Some(pi) = v.get("pi") {
        print_probe("pi", pi);
    }
    let dir = v.get("configDir").and_then(|x| x.as_str()).unwrap_or("-");
    let src = v
        .get("configDirSource")
        .and_then(|x| x.as_str())
        .unwrap_or("?");
    let path = v.get("modelsPath").and_then(|x| x.as_str()).unwrap_or("-");
    let exists = v
        .get("modelsExists")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let configured = v
        .get("splashConfigured")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let count = v
        .get("splashModelCount")
        .and_then(|x| x.as_u64())
        .unwrap_or(0);
    println!("config dir {dir}  [{src}]");
    println!(
        "models.json {}  {}",
        path,
        if exists { "exists" } else { "missing" }
    );
    println!(
        "splash      {}  models={count}",
        if configured { "configured" } else { "not configured" }
    );
    if let Some(ids) = v.get("splashModelIds").and_then(|x| x.as_array()) {
        for id in ids {
            if let Some(s) = id.as_str() {
                println!("  - {s}");
            }
        }
    }
    if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
        eprintln!("error: {err}");
    }
    if !v
        .get("pi")
        .and_then(|p| p.get("found"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false)
    {
        println!("hint       未检测到 pi（~/.local/bin/pi 或 PATH）");
    }
}

pub fn print_pi_configure(v: &Value) -> Result<(), ApiError> {
    let ok = v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false);
    let msg = v
        .get("message")
        .and_then(|x| x.as_str())
        .unwrap_or(if ok { "ok" } else { "failed" });
    if ok {
        println!("{msg}");
    } else {
        eprintln!("error: {msg}");
    }
    if let Some(path) = v.get("modelsPath").and_then(|x| x.as_str()) {
        println!("path       {path}");
    }
    if v.get("backedUp").and_then(|x| x.as_bool()).unwrap_or(false) {
        let bak = v
            .get("backupPath")
            .and_then(|x| x.as_str())
            .unwrap_or("(backup)");
        println!("backup     {bak}");
    }
    if let Some(ids) = v.get("modelIds").and_then(|x| x.as_array()) {
        println!("models     {}", ids.len());
        for id in ids {
            if let Some(s) = id.as_str() {
                println!("  - {s}");
            }
        }
    }
    if let Some(st) = v.get("status") {
        println!("-- status --");
        print_pi_status(st);
    }
    if !ok {
        return Err(ApiError::Message(msg.to_string()));
    }
    Ok(())
}

pub fn print_doctor(v: &Value) {
    if let Some(data) = v.get("dataDir").or_else(|| v.get("data_dir")).and_then(|x| x.as_str()) {
        println!("data_dir   {data}");
    }
    if let Some(prefs) = v.get("prefsPath").or_else(|| v.get("prefs_path")).and_then(|x| x.as_str()) {
        println!("prefs      {prefs}");
    }
    if let Some(store) = v.get("store") {
        let path = store
            .get("path")
            .and_then(|x| x.as_str())
            .unwrap_or("(unknown)");
        let schema = store
            .get("schema")
            .and_then(|x| x.as_str())
            .unwrap_or("?");
        let autos = store
            .get("automations")
            .and_then(|x| x.as_i64())
            .unwrap_or(0);
        let runs = store.get("runs").and_then(|x| x.as_i64()).unwrap_or(0);
        let meta = store.get("meta").and_then(|x| x.as_i64()).unwrap_or(0);
        println!("state_db   {path}");
        println!("schema     {schema}");
        println!("store      automations={autos}  runs={runs}  meta={meta}");
        if let Some(err) = store.get("error").and_then(|x| x.as_str()) {
            println!("store_err  {err}");
        }
    }
    if let Some(logs) = v
        .get("splashLogs")
        .or_else(|| v.get("splash_logs"))
        .and_then(|x| x.as_array())
    {
        if logs.is_empty() {
            println!("splash_log (none)");
        } else {
            for (i, log) in logs.iter().enumerate() {
                if let Some(p) = log.as_str() {
                    println!("splash_log[{i}] {p}");
                }
            }
        }
    }
    if let Some(deps) = v.get("deps") {
        println!("== deps ==");
        print_deps(deps);
    }
    if let Some(paths) = v.get("paths") {
        println!("== paths ==");
        let mr = paths.get("modelsRoot");
        let dr = paths.get("draftRoot");
        let mv = mr
            .and_then(|m| m.get("value"))
            .and_then(|x| x.as_str())
            .unwrap_or("(unset)");
        let ms = mr
            .and_then(|m| m.get("source"))
            .and_then(|x| x.as_str())
            .unwrap_or("?");
        let m_ok = paths
            .get("modelsRootExists")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        let dv = dr
            .and_then(|m| m.get("value"))
            .and_then(|x| x.as_str())
            .unwrap_or("(unset)");
        let ds = dr
            .and_then(|m| m.get("source"))
            .and_then(|x| x.as_str())
            .unwrap_or("?");
        let d_ok = paths
            .get("draftRootExists")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        println!(
            "models     {mv}  [{ms}]  {}",
            if m_ok { "exists" } else { "missing" }
        );
        println!(
            "draft      {dv}  [{ds}]  {}",
            if d_ok { "exists" } else { "missing" }
        );
    }
    if let Some(t) = v.get("tools") {
        println!("== tools ==");
        if let Some(p) = t.get("priority").and_then(|x| x.as_str()) {
            println!("priority   {p}");
        }
        let builtin = t.get("builtinDir").and_then(|x| x.as_str()).unwrap_or("-");
        let b_ok = t
            .get("builtinExists")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        let b_n = t
            .get("builtinYamlCount")
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        let data = t.get("dataDir").and_then(|x| x.as_str()).unwrap_or("-");
        let d_ok = t.get("dataExists").and_then(|x| x.as_bool()).unwrap_or(false);
        let d_n = t
            .get("dataYamlCount")
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        let home = t
            .get("homeDirDisplay")
            .or_else(|| t.get("userDirDisplay"))
            .and_then(|x| x.as_str())
            .or_else(|| t.get("homeDir").and_then(|x| x.as_str()))
            .or_else(|| t.get("userDir").and_then(|x| x.as_str()))
            .unwrap_or("-");
        let u_src = t
            .get("userDirSource")
            .and_then(|x| x.as_str())
            .unwrap_or("?");
        let u_ok = t
            .get("homeExists")
            .or_else(|| t.get("userExists"))
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        let u_n = t
            .get("homeYamlCount")
            .or_else(|| t.get("userYamlCount"))
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        println!(
            "builtin    {builtin}  {}  yaml={b_n}",
            if b_ok { "exists" } else { "missing" }
        );
        println!(
            "data       {data}  {}  yaml={d_n}",
            if d_ok { "exists" } else { "missing" }
        );
        println!(
            "home       {home}  [{u_src}]  {}  yaml={u_n}  (highest)",
            if u_ok { "exists" } else { "missing" }
        );
        if t.get("overrideOnly").and_then(|x| x.as_bool()).unwrap_or(false) {
            let ov = t
                .get("overrideDir")
                .and_then(|x| x.as_str())
                .unwrap_or("(set)");
            println!("override   QUICKBAR_TOOLS={ov}  (merge disabled)");
        }
    }
    if let Some(d) = v.get("daemon") {
        let running = d.get("running").and_then(|x| x.as_bool()).unwrap_or(false);
        let pid = d
            .get("pid")
            .and_then(|x| x.as_u64())
            .map(|p| p.to_string())
            .unwrap_or_else(|| "-".into());
        let sock = d.get("socket").and_then(|x| x.as_str()).unwrap_or("-");
        println!("== daemon ==");
        println!(
            "daemon     {}  pid={pid}  socket={sock}",
            if running { "up" } else { "down" }
        );
    }
    if let Some(errs) = v
        .get("loadErrors")
        .or_else(|| v.get("load_errors"))
    {
        print_load_errors(errs);
    }
}


pub fn abs_path(path: &std::path::Path) -> Result<String, ApiError> {
    let p = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| ApiError::Message(e.to_string()))?
            .join(path)
    };
    Ok(p.display().to_string())
}

pub fn print_validate(report: &Value) {
    let ok = report.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
    let files = report
        .get("files")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    println!(
        "validate  {}  ({} file{})",
        if ok { "ok" } else { "FAILED" },
        files.len(),
        if files.len() == 1 { "" } else { "s" }
    );
    for f in &files {
        if let Some(s) = f.as_str() {
            println!("  file  {s}");
        }
    }
    if let Some(errors) = report.get("errors").and_then(|v| v.as_array()) {
        for e in errors {
            let path = e.get("path").and_then(|x| x.as_str()).unwrap_or("?");
            let msg = e.get("message").and_then(|x| x.as_str()).unwrap_or("?");
            println!("  error  {path}: {msg}");
        }
    }
    if let Some(warnings) = report.get("warnings").and_then(|v| v.as_array()) {
        for w in warnings {
            let path = w.get("path").and_then(|x| x.as_str()).unwrap_or("?");
            let msg = w.get("message").and_then(|x| x.as_str()).unwrap_or("?");
            println!("  warn   {msg}: {path}");
        }
    }
}

pub fn print_test_result(r: &Value) {
    let tool_id = r.get("toolId").or_else(|| r.get("tool_id")).and_then(|v| v.as_str()).unwrap_or("?");
    let action_id = r.get("actionId").or_else(|| r.get("action_id")).and_then(|v| v.as_str()).unwrap_or("?");
    let ok = r.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
    let duration = r.get("durationMs").or_else(|| r.get("duration_ms")).and_then(|v| v.as_u64()).unwrap_or(0);
    println!(
        "test  {tool_id}/{action_id}  {}  ({duration}ms)",
        if ok { "ok" } else { "FAIL" }
    );
    if let Some(msg) = r.get("message").and_then(|v| v.as_str()) {
        if !msg.is_empty() {
            println!("  message  {msg}");
        }
    }
    if let Some(code) = r.get("exitCode").or_else(|| r.get("exit_code")).and_then(|v| v.as_i64()) {
        println!("  exit     {code}");
    }
    if !ok {
        if let Some(err) = r.get("error").and_then(|v| v.as_str()) {
            println!("  error    {err}");
        }
    }
    if let Some(actions) = r
        .get("availableActions")
        .or_else(|| r.get("available_actions"))
        .and_then(|v| v.as_array())
    {
        let joined: Vec<&str> = actions.iter().filter_map(|a| a.as_str()).collect();
        if !joined.is_empty() {
            println!("  actions  {}", joined.join(", "));
        }
    }
}

pub fn print_install(result: &Value) {
    let id = result.get("id").and_then(|v| v.as_str()).unwrap_or("?");
    let path = result.get("path").and_then(|v| v.as_str()).unwrap_or("?");
    let target = result.get("target").and_then(|v| v.as_str()).unwrap_or("?");
    println!("installed  {id} → {path}");
    println!("target     {target}");
    if let Some(b) = result.get("backup").and_then(|v| v.as_str()) {
        println!("backup     {b}");
    }
    if let Some(next) = result.get("next").and_then(|v| v.as_array()) {
        for n in next {
            if let Some(s) = n.as_str() {
                println!("next       {s}");
            }
        }
    }
    print_reload_line(result, "reload");
}

pub fn print_uninstall(result: &Value) {
    let id = result.get("id").and_then(|v| v.as_str()).unwrap_or("?");
    let source = result.get("source").and_then(|v| v.as_str()).unwrap_or("?");
    println!("uninstalled  {id} ({source})");
    if let Some(p) = result.get("removed").and_then(|v| v.as_str()) {
        println!("removed      {p}");
    }
    if let Some(b) = result.get("backup").and_then(|v| v.as_str()) {
        println!("backup       {b}");
    }
    print_reload_line(result, "reload");
}

pub fn print_reload_line(result: &Value, label: &str) {
    let reloaded = result
        .get("reloaded")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if reloaded {
        let pad = if label == "reload" { "     " } else { "       " };
        println!("{label}{pad}daemon registry refreshed");
    } else if let Some(err) = result.get("reloadError").and_then(|v| v.as_str()) {
        let pad = if label == "reload" { "     " } else { "       " };
        println!("{label}{pad}failed: {err}");
    } else {
        let pad = if label == "reload" { "     " } else { "       " };
        println!("{label}{pad}daemon not running");
    }
}
