//! Ollama process ensure, embedding model list/pull, and HTTP helpers.
//!
//! Never downloads models unless the user explicitly pulls. Never kills an
//! existing Ollama process — only detached `ollama serve` when the API is down.

use crate::core::logging;
use crate::core::platform::enriched_path;
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::json;
use std::fs::{self, OpenOptions};
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

/// Default model stay-loaded duration for `/api/embed` (avoids 5m unload thrash).
pub const DEFAULT_KEEP_ALIVE: &str = "30m";
pub const RECOMMENDED_QWEN: &str = "qwen3-embedding:0.6b";
pub const RECOMMENDED_BGE: &str = "bge-m3";
const READY_TIMEOUT: Duration = Duration::from_secs(5);
const READY_POLL: Duration = Duration::from_millis(200);

static ENSURE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static SPAWNING: AtomicBool = AtomicBool::new(false);
static LAST_AUTO_START: Mutex<Option<Instant>> = Mutex::new(None);

fn ensure_lock() -> &'static Mutex<()> {
    ENSURE_LOCK.get_or_init(|| Mutex::new(()))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecommendedEmbeddingModel {
    pub id: String,
    pub label: String,
    pub size_hint: String,
}

pub fn recommended_models() -> Vec<RecommendedEmbeddingModel> {
    vec![
        RecommendedEmbeddingModel {
            id: RECOMMENDED_QWEN.into(),
            label: "Qwen3 Embedding 0.6B（推荐）".into(),
            size_hint: "约 639MB".into(),
        },
        RecommendedEmbeddingModel {
            id: RECOMMENDED_BGE.into(),
            label: "BGE-M3".into(),
            size_hint: "约 1.2GB".into(),
        },
    ]
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OllamaEnsureResult {
    pub running: bool,
    pub binary_found: bool,
    pub auto_started: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub base: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OllamaPullResult {
    pub ok: bool,
    pub model: String,
    pub log: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Resolve Ollama HTTP base (`OLLAMA_HOST` / test override).
pub fn ollama_base() -> String {
    if let Ok(v) = std::env::var("QUICKBAR_OLLAMA_BASE") {
        let t = v.trim().trim_end_matches('/');
        if !t.is_empty() {
            return t.to_string();
        }
    }
    // Unit tests must not probe a live Ollama on the developer machine / CI host.
    #[cfg(test)]
    {
        return "http://127.0.0.1:1".into();
    }
    #[cfg(not(test))]
    {
        std::env::var("OLLAMA_HOST")
            .unwrap_or_else(|_| "http://127.0.0.1:11434".into())
            .trim()
            .trim_end_matches('/')
            .to_string()
    }
}

pub fn keep_alive_value(prefs_override: Option<&str>) -> String {
    if let Some(v) = prefs_override.map(str::trim).filter(|s| !s.is_empty()) {
        return v.to_string();
    }
    if let Ok(v) = std::env::var("QUICKBAR_OLLAMA_KEEP_ALIVE") {
        let t = v.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    DEFAULT_KEEP_ALIVE.into()
}

/// Reject shell metacharacters / path traversal; allow `name:tag` and org/name.
pub fn validate_model_name(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("模型名不能为空".into());
    }
    if s.len() > 128 {
        return Err("模型名过长".into());
    }
    if s.starts_with('-') || s.contains("..") {
        return Err("非法模型名".into());
    }
    if !s
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':' | '/'))
    {
        return Err("模型名含非法字符".into());
    }
    Ok(s.to_string())
}

fn auto_spawn_enabled() -> bool {
    // Lib unit tests default off so lexical tests never detach-spawn a real serve.
    #[cfg(test)]
    {
        return std::env::var("QUICKBAR_OLLAMA_AUTOSTART")
            .map(|v| v != "0" && !v.is_empty())
            .unwrap_or(false);
    }
    #[cfg(not(test))]
    {
        std::env::var("QUICKBAR_OLLAMA_AUTOSTART")
            .map(|v| v != "0")
            .unwrap_or(true)
    }
}

pub fn find_ollama_bin() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("QUICKBAR_OLLAMA_BIN") {
        let t = p.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("none") {
            return None;
        }
        let pb = PathBuf::from(t);
        // Explicit override: do not fall through to PATH if missing.
        return pb.is_file().then_some(pb);
    }
    which_in_enriched("ollama")
}

fn which_in_enriched(name: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let sep = ';';
    #[cfg(not(target_os = "windows"))]
    let sep = ':';
    for dir in enriched_path().split(sep) {
        if dir.is_empty() {
            continue;
        }
        let cand = PathBuf::from(dir).join(name);
        if cand.is_file() {
            return Some(cand);
        }
        #[cfg(target_os = "windows")]
        {
            let exe = PathBuf::from(dir).join(format!("{name}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

pub fn probe_reachable(base: &str) -> bool {
    let url = format!("{}/api/tags", base.trim_end_matches('/'));
    ureq::get(&url)
        .set("Accept", "application/json")
        .timeout(Duration::from_secs(1))
        .call()
        .is_ok()
}

fn ollama_log_path() -> PathBuf {
    crate::core::logging::logs_dir().join("ollama.log")
}

fn append_ollama_log(line: &str) {
    let path = ollama_log_path();
    let _ = fs::create_dir_all(path.parent().unwrap_or(Path::new(".")));
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{line}");
    }
}

#[derive(Debug, Clone)]
pub struct EnsureOpts {
    pub base: Option<String>,
    /// `None` → discover via PATH; `Some(None)` → force missing; `Some(Some(path))` → use path.
    pub bin_override: Option<Option<PathBuf>>,
    /// `None` → follow [`auto_spawn_enabled`]; `Some(false)` never spawn.
    pub allow_spawn: Option<bool>,
}

impl Default for EnsureOpts {
    fn default() -> Self {
        Self {
            base: None,
            bin_override: None,
            allow_spawn: None,
        }
    }
}

/// Ensure Ollama HTTP API is up; optionally detached-spawn `ollama serve` once.
pub fn ensure_running() -> OllamaEnsureResult {
    ensure_running_with(EnsureOpts::default())
}

pub fn ensure_running_with(opts: EnsureOpts) -> OllamaEnsureResult {
    let _guard = ensure_lock().lock();
    let base = opts.base.unwrap_or_else(ollama_base);
    let binary = match opts.bin_override {
        Some(v) => v,
        None => find_ollama_bin(),
    };
    let binary_found = binary.is_some();
    let allow_spawn = opts.allow_spawn.unwrap_or_else(auto_spawn_enabled);

    if probe_reachable(&base) {
        return OllamaEnsureResult {
            running: true,
            binary_found,
            auto_started: false,
            detail: Some("Ollama 服务已在运行".into()),
            base,
        };
    }

    // Avoid rapid re-spawn storms (single-flight + cooldown).
    if let Some(t) = *LAST_AUTO_START.lock() {
        if t.elapsed() < Duration::from_secs(8) && SPAWNING.load(Ordering::SeqCst) {
            let ready = wait_until_ready(&base, READY_TIMEOUT);
            return OllamaEnsureResult {
                running: ready,
                binary_found,
                auto_started: true,
                detail: Some(if ready {
                    "正在等待刚拉起的 Ollama…".into()
                } else {
                    "Ollama 启动中，尚未就绪".into()
                }),
                base,
            };
        }
    }

    let Some(bin) = binary else {
        return OllamaEnsureResult {
            running: false,
            binary_found: false,
            auto_started: false,
            detail: Some("未找到 ollama 二进制（已查 enriched PATH）；将使用 lexical fallback".into()),
            base,
        };
    };

    if !allow_spawn {
        return OllamaEnsureResult {
            running: false,
            binary_found: true,
            auto_started: false,
            detail: Some("Ollama 未运行（自动拉起已禁用）；将使用 lexical fallback".into()),
            base,
        };
    }

    match spawn_serve(&bin) {
        Ok(()) => {
            *LAST_AUTO_START.lock() = Some(Instant::now());
            let ready = wait_until_ready(&base, READY_TIMEOUT);
            logging::info(
                "ollama_ensure",
                json!({
                    "auto_started": true,
                    "ready": ready,
                    "bin": bin.display().to_string(),
                }),
            );
            OllamaEnsureResult {
                running: ready,
                binary_found: true,
                auto_started: true,
                detail: Some(if ready {
                    "已自动拉起 Ollama 服务".into()
                } else {
                    format!(
                        "已尝试拉起 Ollama（日志 {}），但仍未就绪；将使用 lexical fallback",
                        ollama_log_path().display()
                    )
                }),
                base,
            }
        }
        Err(e) => {
            logging::warn("ollama_ensure_failed", json!({ "error": e }));
            OllamaEnsureResult {
                running: false,
                binary_found: true,
                auto_started: false,
                detail: Some(format!("拉起 Ollama 失败：{e}；将使用 lexical fallback")),
                base,
            }
        }
    }
}

fn spawn_serve(bin: &Path) -> Result<(), String> {
    if SPAWNING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let log_path = ollama_log_path();
    let _ = fs::create_dir_all(log_path.parent().unwrap_or(Path::new(".")));
    append_ollama_log(&format!(
        "---- spawn ollama serve {} ----",
        chrono_stamp()
    ));
    let log_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|e| format!("open ollama.log: {e}"))?;
    let log_err = log_file
        .try_clone()
        .map_err(|e| format!("clone ollama.log: {e}"))?;

    let mut cmd = Command::new(bin);
    cmd.arg("serve")
        .env("PATH", enriched_path())
        .stdin(Stdio::null())
        .stdout(Stdio::from(log_file))
        .stderr(Stdio::from(log_err));

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Detach from controlling terminal / process group so we never reap/kill it.
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }

    match cmd.spawn() {
        Ok(_child) => {
            // Intentionally leak/drop without kill — leave Ollama running.
            SPAWNING.store(false, Ordering::SeqCst);
            Ok(())
        }
        Err(e) => {
            SPAWNING.store(false, Ordering::SeqCst);
            Err(format!("spawn ollama serve: {e}"))
        }
    }
}

fn wait_until_ready(base: &str, timeout: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if probe_reachable(base) {
            return true;
        }
        thread::sleep(READY_POLL);
    }
    probe_reachable(base)
}

fn chrono_stamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Parse `/api/tags` JSON and keep embedding-looking model names.
pub fn filter_embedding_model_names(tags_json: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(arr) = tags_json.get("models").and_then(|m| m.as_array()) {
        for m in arr {
            let name = m
                .get("name")
                .or_else(|| m.get("model"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            if name.is_empty() {
                continue;
            }
            if is_embedding_model_name(name) {
                out.push(name.to_string());
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

pub fn is_embedding_model_name(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.contains("embed")
        || l.contains("bge")
        || l.contains("nomic")
        || l.contains("e5-")
        || l.contains("minilm")
}

pub fn list_embedding_models_http(base: &str) -> Vec<String> {
    let url = format!("{}/api/tags", base.trim_end_matches('/'));
    let Ok(resp) = ureq::get(&url)
        .set("Accept", "application/json")
        .timeout(Duration::from_secs(2))
        .call()
    else {
        return vec![];
    };
    let Ok(text) = resp.into_string() else {
        return vec![];
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return vec![];
    };
    filter_embedding_model_names(&v)
}

pub fn list_embedding_models() -> Vec<String> {
    let ensure = ensure_running();
    if !ensure.running {
        return vec![];
    }
    list_embedding_models_http(&ensure.base)
}

/// Build `ollama pull <model>` argv (tests / dry-run).
pub fn pull_argv(bin: &Path, model: &str) -> Result<Vec<String>, String> {
    let m = validate_model_name(model)?;
    Ok(vec![
        bin.display().to_string(),
        "pull".into(),
        m,
    ])
}

/// Max chars kept for a single progress chunk (ollama status lines can be huge).
pub const PULL_CHUNK_MAX_CHARS: usize = 512;

/// Structured fields parsed from an ollama pull progress line / JSON blob.
#[derive(Debug, Clone, PartialEq)]
pub struct PullProgressInfo {
    pub status: String,
    pub percent: Option<f64>,
    pub total: Option<u64>,
    pub completed: Option<u64>,
}

/// Parse CLI text or JSON progress into structured fields for the UI.
pub fn parse_pull_progress_line(line: &str) -> PullProgressInfo {
    let trimmed = line.trim();
    let bare = trimmed.strip_prefix("[err] ").unwrap_or(trimmed).trim();
    if bare.is_empty() {
        return PullProgressInfo {
            status: String::new(),
            percent: None,
            total: None,
            completed: None,
        };
    }
    if let Some(info) = parse_pull_progress_json(bare) {
        return info;
    }
    let mut percent = extract_percent(bare);
    let (completed, total) = extract_byte_pair(bare);
    if percent.is_none() {
        if let (Some(c), Some(t)) = (completed, total) {
            if t > 0 {
                percent = Some((c as f64) * 100.0 / (t as f64));
            }
        }
    }
    let status = extract_status_label(bare);
    PullProgressInfo {
        status,
        percent,
        total,
        completed,
    }
}

fn parse_pull_progress_json(raw: &str) -> Option<PullProgressInfo> {
    let v: serde_json::Value = serde_json::from_str(raw).ok()?;
    if !v.is_object() {
        return None;
    }
    let status = v
        .get("status")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let total = v.get("total").and_then(|x| x.as_u64());
    let completed = v.get("completed").and_then(|x| x.as_u64());
    let mut percent = v
        .get("percent")
        .and_then(|x| x.as_f64())
        .or_else(|| v.get("percentage").and_then(|x| x.as_f64()));
    if percent.is_none() {
        if let (Some(c), Some(t)) = (completed, total) {
            if t > 0 {
                percent = Some((c as f64) * 100.0 / (t as f64));
            }
        }
    }
    Some(PullProgressInfo {
        status: if status.is_empty() {
            "downloading".into()
        } else {
            status
        },
        percent,
        total,
        completed,
    })
}

fn extract_percent(line: &str) -> Option<f64> {
    // Prefer the first `NN%` / `NN.N%` token (ollama progress bars).
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            if i < bytes.len() && bytes[i] == b'%' {
                let num = &line[start..i];
                if let Ok(v) = num.parse::<f64>() {
                    return Some(v.clamp(0.0, 100.0));
                }
            }
        }
        i += 1;
    }
    None
}

fn extract_byte_pair(line: &str) -> (Option<u64>, Option<u64>) {
    // Match patterns like `450 MB/999 MB` or `4.1 GB/4.1 GB`.
    let lower = line.to_ascii_lowercase();
    let re_units = ["gb", "mb", "kb", "b"];
    // Simple scan: number + unit + '/' + number + unit
    let chars: Vec<char> = lower.chars().collect();
    let mut idx = 0;
    while idx < chars.len() {
        if let Some((n1, unit1, next)) = read_size_token(&chars, idx) {
            let mut j = next;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j < chars.len() && chars[j] == '/' {
                j += 1;
                while j < chars.len() && chars[j].is_whitespace() {
                    j += 1;
                }
                if let Some((n2, unit2, _)) = read_size_token(&chars, j) {
                    if re_units.contains(&unit1) && re_units.contains(&unit2) {
                        return (Some(to_bytes(n1, unit1)), Some(to_bytes(n2, unit2)));
                    }
                }
            }
            idx = next;
            continue;
        }
        idx += 1;
    }
    (None, None)
}

fn read_size_token(chars: &[char], start: usize) -> Option<(f64, &'static str, usize)> {
    let mut i = start;
    if i >= chars.len() || !(chars[i].is_ascii_digit()) {
        return None;
    }
    let num_start = i;
    while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
        i += 1;
    }
    let num: f64 = chars[num_start..i].iter().collect::<String>().parse().ok()?;
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    let unit_start = i;
    while i < chars.len() && chars[i].is_ascii_alphabetic() {
        i += 1;
    }
    if unit_start == i {
        return None;
    }
    let unit_raw: String = chars[unit_start..i].iter().collect();
    let unit = match unit_raw.as_str() {
        "g" | "gb" | "gib" => "gb",
        "m" | "mb" | "mib" => "mb",
        "k" | "kb" | "kib" => "kb",
        "b" | "byte" | "bytes" => "b",
        _ => return None,
    };
    Some((num, unit, i))
}

fn to_bytes(n: f64, unit: &str) -> u64 {
    let mul = match unit {
        "gb" => 1_000_000_000.0,
        "mb" => 1_000_000.0,
        "kb" => 1_000.0,
        _ => 1.0,
    };
    (n * mul).round().max(0.0) as u64
}

fn extract_status_label(line: &str) -> String {
    let cleaned = line
        .trim()
        .trim_start_matches("[err] ")
        .chars()
        .take(80)
        .collect::<String>();
    // Prefer leading words before `%` / bar glyphs.
    let cut = cleaned
        .find('%')
        .map(|i| cleaned[..i].trim_end_matches(|c: char| c.is_ascii_digit() || c == '.' || c.is_whitespace()))
        .unwrap_or(cleaned.as_str());
    let cut = cut
        .trim()
        .trim_end_matches(':')
        .trim()
        .chars()
        .take(48)
        .collect::<String>();
    if cut.is_empty() {
        "downloading".into()
    } else {
        cut
    }
}

/// Split buffered ollama pull output on `\n` and `\r` (progress rewrites).
/// Leaves any incomplete trailing fragment in `buffer`.
pub fn take_pull_chunks(buffer: &mut String) -> Vec<String> {
    let mut out = Vec::new();
    loop {
        let Some(pos) = buffer.find(['\n', '\r']) else {
            break;
        };
        let chunk = buffer[..pos].to_string();
        let delim = buffer.as_bytes()[pos];
        buffer.drain(..=pos);
        // Treat `\r\n` as one separator.
        if delim == b'\r' && buffer.starts_with('\n') {
            buffer.remove(0);
        }
        if !chunk.is_empty() {
            out.push(truncate_pull_chunk(&chunk));
        }
    }
    out
}

fn truncate_pull_chunk(chunk: &str) -> String {
    if chunk.chars().count() <= PULL_CHUNK_MAX_CHARS {
        return chunk.to_string();
    }
    let mut out: String = chunk.chars().take(PULL_CHUNK_MAX_CHARS).collect();
    out.push('…');
    out
}

/// Run `ollama pull` after ensure; optional line callback for UI progress.
pub fn pull_model(
    model: &str,
    mut on_line: Option<&mut dyn FnMut(&str)>,
) -> Result<OllamaPullResult, String> {
    let model = validate_model_name(model)?;
    let ensure = ensure_running();
    if !ensure.running {
        return Ok(OllamaPullResult {
            ok: false,
            model: model.clone(),
            log: ensure.detail.clone().unwrap_or_default(),
            error: Some(
                ensure
                    .detail
                    .unwrap_or_else(|| "Ollama 不可用，无法下载模型".into()),
            ),
        });
    }
    let Some(bin) = find_ollama_bin() else {
        return Ok(OllamaPullResult {
            ok: false,
            model,
            log: String::new(),
            error: Some("未找到 ollama 二进制".into()),
        });
    };
    let argv = pull_argv(&bin, &model)?;
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..])
        .env("PATH", enriched_path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("spawn ollama pull: {e}"))?;

    let mut log = String::new();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    // Live line callbacks via channel so stderr/stdout both stream promptly.
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let out_handle = stdout.map(|out| {
        let tx = tx.clone();
        thread::spawn(move || drain_pull_stream(out, false, Some(tx)))
    });
    let err_handle = stderr.map(|err| {
        let tx = tx.clone();
        thread::spawn(move || drain_pull_stream(err, true, Some(tx)))
    });
    drop(tx);
    while let Ok(row) = rx.recv() {
        if let Some(cb) = on_line.as_mut() {
            cb(&row);
        }
        log.push_str(&row);
        log.push('\n');
    }
    if let Some(h) = out_handle {
        let _ = h.join();
    }
    if let Some(h) = err_handle {
        let _ = h.join();
    }

    let status = child.wait().map_err(|e| format!("wait ollama pull: {e}"))?;
    if status.success() {
        Ok(OllamaPullResult {
            ok: true,
            model,
            log,
            error: None,
        })
    } else {
        Ok(OllamaPullResult {
            ok: false,
            model,
            log: log.clone(),
            error: Some(format!(
                "ollama pull 失败（exit {:?}）",
                status.code()
            )),
        })
    }
}

/// Drain stdout/stderr, splitting on `\n` and `\r` so progress rewrites emit promptly.
fn drain_pull_stream(
    stream: impl Read,
    is_err: bool,
    line_tx: Option<std::sync::mpsc::Sender<String>>,
) -> String {
    let mut log = String::new();
    let mut reader = BufReader::new(stream);
    let mut pending = String::new();
    let mut buf = [0u8; 4096];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                pending.push_str(&String::from_utf8_lossy(&buf[..n]));
                for chunk in take_pull_chunks(&mut pending) {
                    emit_pull_chunk(&chunk, is_err, &line_tx, &mut log);
                }
            }
            Err(_) => break,
        }
    }
    if !pending.is_empty() {
        let chunk = truncate_pull_chunk(pending.trim_end_matches(['\r', '\n']));
        if !chunk.is_empty() {
            emit_pull_chunk(&chunk, is_err, &line_tx, &mut log);
        }
    }
    log
}

fn emit_pull_chunk(
    chunk: &str,
    is_err: bool,
    line_tx: &Option<std::sync::mpsc::Sender<String>>,
    log: &mut String,
) {
    let prefix = if is_err { "[err] " } else { "" };
    let row = format!("{prefix}{chunk}");
    append_ollama_log(&row);
    if let Some(tx) = line_tx {
        let _ = tx.send(row.clone());
    }
    log.push_str(&row);
    log.push('\n');
}

/// Build `/api/embed` JSON body including keep_alive.
pub fn embed_request_body(model: &str, texts: &[String], keep_alive: &str) -> serde_json::Value {
    json!({
        "model": model,
        "input": texts,
        "keep_alive": keep_alive,
    })
}

/// Light warmup: ensure + embed ping (never downloads).
pub fn warmup_embedding(model: Option<&str>, keep_alive: &str) -> Result<String, String> {
    let ensure = ensure_running();
    if !ensure.running {
        return Err(ensure
            .detail
            .unwrap_or_else(|| "Ollama 不可用".into()));
    }
    let models = list_embedding_models_http(&ensure.base);
    let chosen = model
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| models.first().cloned())
        .ok_or_else(|| "无可用 embedding 模型".to_string())?;
    let body = embed_request_body(&chosen, &[String::from("ping")], keep_alive);
    let url = format!("{}/api/embed", ensure.base);
    let payload = serde_json::to_string(&body).map_err(|e| e.to_string())?;
    let resp = ureq::post(&url)
        .set("Content-Type", "application/json")
        .timeout(Duration::from_secs(60))
        .send_string(&payload)
        .map_err(|e| format!("warmup embed: {e}"))?;
    let _ = resp.into_string();
    logging::info(
        "ollama_warmup",
        json!({ "model": chosen, "keep_alive": keep_alive }),
    );
    Ok(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_model_rejects_injection() {
        assert!(validate_model_name("qwen3-embedding:0.6b").is_ok());
        assert!(validate_model_name("bge-m3").is_ok());
        assert!(validate_model_name("nomic-ai/nomic-embed-text").is_ok());
        assert!(validate_model_name("bad;rm -rf").is_err());
        assert!(validate_model_name("x && reboot").is_err());
        assert!(validate_model_name("../etc/passwd").is_err());
        assert!(validate_model_name("").is_err());
        assert!(validate_model_name(&"a".repeat(200)).is_err());
    }

    #[test]
    fn filter_keeps_embedding_names() {
        let v = json!({
            "models": [
                {"name": "qwen3-embedding:0.6b"},
                {"name": "llama3.2:latest"},
                {"name": "bge-m3"},
                {"name": "nomic-embed-text"},
                {"name": "d3"},
            ]
        });
        let names = filter_embedding_model_names(&v);
        assert_eq!(
            names,
            vec![
                "bge-m3".to_string(),
                "nomic-embed-text".to_string(),
                "qwen3-embedding:0.6b".to_string(),
            ]
        );
    }

    #[test]
    fn embed_body_includes_keep_alive() {
        let body = embed_request_body("bge-m3", &[String::from("ping")], "30m");
        assert_eq!(body["keep_alive"], "30m");
        assert_eq!(body["model"], "bge-m3");
        assert_eq!(body["input"][0], "ping");
    }

    #[test]
    fn pull_argv_safe() {
        let bin = PathBuf::from("/usr/local/bin/ollama");
        let argv = pull_argv(&bin, "qwen3-embedding:0.6b").unwrap();
        assert_eq!(argv, vec!["/usr/local/bin/ollama", "pull", "qwen3-embedding:0.6b"]);
        assert!(pull_argv(&bin, "x;y").is_err());
    }

    #[test]
    fn ensure_when_unreachable_without_bin_falls_back() {
        let r = ensure_running_with(EnsureOpts {
            base: Some("http://127.0.0.1:1".into()),
            bin_override: Some(None),
            allow_spawn: Some(true),
        });
        assert!(!r.running);
        assert!(!r.binary_found);
        assert!(!r.auto_started);
    }

    #[test]
    fn ensure_skips_spawn_when_autostart_disabled() {
        let r = ensure_running_with(EnsureOpts {
            base: Some("http://127.0.0.1:1".into()),
            bin_override: Some(Some(PathBuf::from("/usr/local/bin/ollama"))),
            allow_spawn: Some(false),
        });
        assert!(!r.running);
        assert!(r.binary_found);
        assert!(!r.auto_started);
    }

    #[test]
    fn take_pull_chunks_splits_cr_and_lf() {
        let mut buf = String::from("pulling manifest\nDownloading 10%\rDownloading 50%\rDownloading 100%\nverifying\n");
        let chunks = take_pull_chunks(&mut buf);
        assert_eq!(
            chunks,
            vec![
                "pulling manifest".to_string(),
                "Downloading 10%".to_string(),
                "Downloading 50%".to_string(),
                "Downloading 100%".to_string(),
                "verifying".to_string(),
            ]
        );
        assert!(buf.is_empty());
    }

    #[test]
    fn take_pull_chunks_keeps_incomplete_tail() {
        let mut buf = String::from("done\npartial");
        let chunks = take_pull_chunks(&mut buf);
        assert_eq!(chunks, vec!["done".to_string()]);
        assert_eq!(buf, "partial");
    }

    #[test]
    fn take_pull_chunks_truncates_giant_line() {
        let mut buf = format!("{}\n", "x".repeat(PULL_CHUNK_MAX_CHARS + 40));
        let chunks = take_pull_chunks(&mut buf);
        assert_eq!(chunks.len(), 1);
        assert!(chunks[0].ends_with('…'));
        assert!(chunks[0].chars().count() <= PULL_CHUNK_MAX_CHARS + 1);
    }

    #[test]
    fn drain_pull_stream_emits_cr_progress() {
        use std::io::Cursor;
        let raw = b"a\rb\rc\nfinal\n";
        let (tx, rx) = std::sync::mpsc::channel();
        let log = drain_pull_stream(Cursor::new(&raw[..]), false, Some(tx));
        let rows: Vec<_> = rx.try_iter().collect();
        assert_eq!(rows, vec!["a", "b", "c", "final"]);
        assert!(log.contains("a\nb\nc\nfinal\n"));
    }

    #[test]
    fn parse_pull_progress_from_cli_percent() {
        let info = parse_pull_progress_line(
            "pulling 8a90fd7d... 45% ▕█████▏ 450 MB/999 MB 50 MB/s 11s",
        );
        assert!(info.status.contains("pulling"));
        assert_eq!(info.percent, Some(45.0));
        assert_eq!(info.completed, Some(450_000_000));
        assert_eq!(info.total, Some(999_000_000));
    }

    #[test]
    fn parse_pull_progress_from_json() {
        let info = parse_pull_progress_line(
            r#"{"status":"downloading","digest":"sha256:abc","total":1000,"completed":250}"#,
        );
        assert_eq!(info.status, "downloading");
        assert_eq!(info.total, Some(1000));
        assert_eq!(info.completed, Some(250));
        assert!((info.percent.unwrap() - 25.0).abs() < 0.01);
    }

    #[test]
    fn parse_pull_progress_phase_only() {
        let info = parse_pull_progress_line("pulling manifest");
        assert_eq!(info.status, "pulling manifest");
        assert!(info.percent.is_none());
        assert!(info.total.is_none());
    }
}
