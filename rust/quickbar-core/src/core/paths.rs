use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub const ENV_TOOLS: &str = "QUICKBAR_TOOLS";
pub const ENV_USER_TOOLS: &str = "QUICKBAR_USER_TOOLS";
pub const DEFAULT_HOME_TOOLS_DISPLAY: &str = "~/.quickbar/tools";
/// Legacy alias used by older call sites / docs.
pub const DEFAULT_USER_TOOLS_DISPLAY: &str = DEFAULT_HOME_TOOLS_DISPLAY;

/// macOS data directory.
///
/// The legacy name ended in `.app` (`…/Application Support/com.quickbar.app`),
/// which Finder and LaunchServices treat as an application bundle — the folder
/// showed up with a document icon and `open` refused it as「可能已损坏」.
pub const MACOS_DATA_DIR_NAME: &str = "com.quickbar.desktop";
/// Old, `.app`-suffixed directory; migrated once at startup.
pub const LEGACY_MACOS_DATA_DIR_NAME: &str = "com.quickbar.app";

fn macos_app_support(home: &Path) -> PathBuf {
    home.join("Library/Application Support")
}

/// Move a legacy data dir to the new name once (same volume → rename).
pub(crate) fn migrate_legacy_data_dir(new: &Path, legacy: &Path) {
    if new.exists() || !legacy.exists() {
        return;
    }
    if let Some(parent) = new.parent() {
        let _ = fs::create_dir_all(parent);
    }
    // Rename can fail across volumes; fall back to leaving the legacy dir in
    // place so nothing is lost, and let the caller create the new one.
    let _ = fs::rename(legacy, new);
}

/// Resolve application data directory for preferences / usage stats.
/// Priority: `QUICKBAR_DATA` → macOS Application Support → `~/.quickbar` → `./.quickbar`.
pub fn resolve_data_dir() -> PathBuf {
    if let Ok(p) = env::var("QUICKBAR_DATA") {
        let path = PathBuf::from(p);
        if !path.as_os_str().is_empty() {
            return path;
        }
    }

    // Unit tests must never read or migrate the developer's real Application Support.
    #[cfg(test)]
    {
        return test_fallback_data_dir();
    }

    #[cfg(not(test))]
    {
        resolve_data_dir_from_home()
    }
}

#[cfg(not(test))]
fn resolve_data_dir_from_home() -> PathBuf {
    let home = env::var_os("HOME").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    if let Some(home) = &home {
        let support = macos_app_support(home);
        let new = support.join(MACOS_DATA_DIR_NAME);
        migrate_legacy_data_dir(&new, &support.join(LEGACY_MACOS_DATA_DIR_NAME));
        return new;
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(ad) = env::var("APPDATA") {
            return PathBuf::from(ad).join(MACOS_DATA_DIR_NAME);
        }
    }
    if let Some(home) = home {
        return home.join(".quickbar");
    }
    PathBuf::from(".quickbar")
}

#[cfg(test)]
fn test_fallback_data_dir() -> PathBuf {
    use std::sync::OnceLock;
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = env::temp_dir().join(format!("qb-test-data-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        dir
    })
    .clone()
}

pub fn prefs_path() -> PathBuf {
    resolve_data_dir().join("preferences.json")
}

pub fn runtime_path() -> PathBuf {
    resolve_data_dir().join("runtime.json")
}

/// Unix domain socket path for CLI ↔ daemon IPC.
pub fn socket_path() -> PathBuf {
    resolve_data_dir().join("quickbar.sock")
}

fn expand_tilde(raw: &str) -> PathBuf {
    let s = raw.trim();
    if s == "~" {
        if let Some(home) = env::var_os("HOME") {
            return PathBuf::from(home);
        }
    }
    if let Some(rest) = s.strip_prefix("~/") {
        if let Some(home) = env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(s)
}

/// Built-in / bundled tools directory (ignores `QUICKBAR_TOOLS`).
/// Priority: cwd/tools → next to executable → cargo manifest ../tools → `tools`.
pub fn resolve_builtin_tools_dir() -> PathBuf {
    if let Ok(cwd) = env::current_dir() {
        let candidate = cwd.join("tools");
        if candidate.is_dir() {
            return candidate;
        }
        // When running from rust/ or a nested crate dir
        let candidate = cwd.join("../tools");
        if candidate.is_dir() {
            return candidate.canonicalize().unwrap_or(candidate);
        }
    }

    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [
                dir.join("tools"),
                dir.join("../tools"),
                dir.join("../../tools"),
                dir.join("../Resources/tools"),
            ] {
                if candidate.is_dir() {
                    return candidate.canonicalize().unwrap_or(candidate);
                }
            }
        }
    }

    // Dev: Cargo.toml lives in rust/quickbar-core/ (2 levels to repo root)
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    for rel in ["../tools", "../../tools"] {
        let candidate = manifest.join(rel);
        if candidate.is_dir() {
            return candidate.canonicalize().unwrap_or(candidate);
        }
    }

    PathBuf::from("tools")
}

/// Data-dir extension tools: `{resolve_data_dir()}/tools` (respects `QUICKBAR_DATA`).
pub fn resolve_data_tools_dir() -> PathBuf {
    resolve_data_dir().join("tools")
}

/// Home extension tools directory: `QUICKBAR_USER_TOOLS` or `~/.quickbar/tools` (highest priority).
pub fn resolve_user_tools_dir() -> PathBuf {
    resolve_home_tools_dir()
}

pub fn resolve_home_tools_dir() -> PathBuf {
    if let Ok(p) = env::var(ENV_USER_TOOLS) {
        let path = expand_tilde(&p);
        if !path.as_os_str().is_empty() {
            return path;
        }
    }
    if let Some(home) = env::var_os("HOME") {
        return PathBuf::from(home).join(".quickbar").join("tools");
    }
    PathBuf::from(".quickbar").join("tools")
}

pub fn ensure_dir(dir: &Path, label: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("创建{label}失败 {}: {e}", dir.display()))?;
    Ok(dir.to_path_buf())
}

/// Ensure home user tools directory exists (`mkdir -p`).
/// Writes a README once if missing (never overwrites user files).
pub fn ensure_user_tools_dir() -> Result<PathBuf, String> {
    let dir = ensure_dir(&resolve_home_tools_dir(), "家目录工具目录")?;
    let readme = dir.join("README.txt");
    if !readme.exists() {
        let body = "\
Quickbar 用户工具目录
====================
把 *.yaml / *.yml 放在这里即可扩展/覆盖工具（最高优先级）。
也支持子目录：~/.quickbar/tools/<name>/tool.yaml（脚本工具推荐）。
脚本示例：应用内 tools/examples/hello-{bash,node,deno}/
普通模板：tools/examples/custom.example.yaml
system / links / test 已移出内置包；请把用户工具放在本目录（或从 examples 复制）。
数据目录 tools/ 仅在内置仍含可 seed 目录时同步（`.quickbar-seed.json`；未改动可升级，用户改过的不覆盖）。

type: script 需要 runtime + entry（实现文件与 YAML 同目录，勿把脚本嵌进 YAML）。
icon 支持：相对 YAML 目录的 png/svg/ico/webp、https URL、或 emoji。
不要把锁屏/睡眠/关机等危险动作放进默认可执行清单。
";
        let _ = fs::write(&readme, body);
    }
    Ok(dir)
}

/// Ensure data-dir tools directory exists.
pub fn ensure_data_tools_dir() -> Result<PathBuf, String> {
    ensure_dir(&resolve_data_tools_dir(), "数据目录工具目录")
}

/// Ensure both extension tool directories exist.
pub fn ensure_extension_tools_dirs() -> Result<(PathBuf, PathBuf), String> {
    let data = ensure_data_tools_dir()?;
    let home = ensure_user_tools_dir()?;
    Ok((data, home))
}

/// Layout of tool YAML sources.
/// Merge priority (low → high): builtin < data_dir/tools < home ~/.quickbar/tools.
#[derive(Debug, Clone)]
pub struct ToolsPaths {
    /// Directory used when `QUICKBAR_TOOLS` fully overrides loading.
    pub override_dir: Option<PathBuf>,
    pub builtin_dir: PathBuf,
    pub data_dir: PathBuf,
    pub home_dir: PathBuf,
    pub home_dir_source: &'static str,
}

impl ToolsPaths {
    pub fn resolve() -> Self {
        let override_dir = env::var(ENV_TOOLS).ok().and_then(|p| {
            let path = expand_tilde(&p);
            if path.is_dir() {
                Some(path)
            } else {
                None
            }
        });
        let home_dir = resolve_home_tools_dir();
        let home_dir_source = if env::var_os(ENV_USER_TOOLS).is_some() {
            "env"
        } else {
            "default"
        };
        Self {
            override_dir,
            builtin_dir: resolve_builtin_tools_dir(),
            data_dir: resolve_data_tools_dir(),
            home_dir,
            home_dir_source,
        }
    }

    /// Directories that should be watched for YAML changes.
    pub fn watch_dirs(&self) -> Vec<PathBuf> {
        if let Some(o) = &self.override_dir {
            return vec![o.clone()];
        }
        let mut dirs = vec![self.builtin_dir.clone()];
        if self.data_dir.is_dir() {
            dirs.push(self.data_dir.clone());
        }
        if self.home_dir.is_dir() {
            dirs.push(self.home_dir.clone());
        }
        dirs
    }

    /// Primary directory for legacy callers / icon fallback (builtin or override).
    pub fn primary_dir(&self) -> &Path {
        self.override_dir
            .as_deref()
            .unwrap_or(self.builtin_dir.as_path())
    }

    /// Back-compat: highest-priority user extension dir (home).
    pub fn user_dir(&self) -> &Path {
        &self.home_dir
    }
}

/// Resolve the tools directory (legacy helper).
/// When `QUICKBAR_TOOLS` is set and exists, that directory; otherwise builtin tools dir.
pub fn resolve_tools_dir() -> PathBuf {
    ToolsPaths::resolve().primary_dir().to_path_buf()
}

/// Serializes tests that mutate process env (`QUICKBAR_DATA`, `QUICKBAR_USER_TOOLS`,
/// `QUICKBAR_TOOLS`, …). All such tests across modules must take this lock.
#[cfg(test)]
pub static TEST_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    use super::TEST_ENV_LOCK as ENV_LOCK;

    #[test]
    fn user_tools_default_under_home_quickbar() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev = env::var_os(ENV_USER_TOOLS);
        env::remove_var(ENV_USER_TOOLS);
        let home = env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        let dir = resolve_home_tools_dir();
        assert_eq!(dir, PathBuf::from(home).join(".quickbar").join("tools"));
        match prev {
            Some(v) => env::set_var(ENV_USER_TOOLS, v),
            None => env::remove_var(ENV_USER_TOOLS),
        }
    }

    #[test]
    fn data_tools_under_data_dir() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-data-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);
        assert_eq!(resolve_data_tools_dir(), tmp.join("tools"));
        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn user_tools_env_override_expands_tilde() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-user-tools-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev = env::var_os(ENV_USER_TOOLS);
        env::set_var(ENV_USER_TOOLS, &tmp);
        assert_eq!(resolve_home_tools_dir(), tmp);
        match prev {
            Some(v) => env::set_var(ENV_USER_TOOLS, v),
            None => env::remove_var(ENV_USER_TOOLS),
        }
        let _ = fs::remove_dir_all(&tmp);
    }
}

#[cfg(test)]
mod data_dir_tests {
    use super::*;

    #[test]
    fn legacy_app_suffixed_dir_is_migrated_once() {
        let root = std::env::temp_dir().join(format!("qb-paths-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let legacy = root.join(LEGACY_MACOS_DATA_DIR_NAME);
        let current = root.join(MACOS_DATA_DIR_NAME);
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join("preferences.json"), "{}").unwrap();

        migrate_legacy_data_dir(&current, &legacy);

        assert!(current.join("preferences.json").exists(), "contents moved");
        assert!(!legacy.exists(), "legacy dir renamed away");

        // Idempotent: a second call must not clobber the current dir.
        fs::write(current.join("marker"), "keep").unwrap();
        migrate_legacy_data_dir(&current, &legacy);
        assert!(current.join("marker").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn current_dir_wins_when_both_exist() {
        let root = std::env::temp_dir().join(format!("qb-paths-both-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let legacy = root.join(LEGACY_MACOS_DATA_DIR_NAME);
        let current = root.join(MACOS_DATA_DIR_NAME);
        fs::create_dir_all(&legacy).unwrap();
        fs::create_dir_all(&current).unwrap();
        migrate_legacy_data_dir(&current, &legacy);
        assert!(legacy.exists(), "legacy left untouched when current exists");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn default_name_does_not_end_with_app() {
        assert!(!MACOS_DATA_DIR_NAME.ends_with(".app"));
    }
}
