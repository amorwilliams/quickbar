use crate::core::paths::{ensure_dir, ToolsPaths};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ToolType {
    Command,
    App,
    Url,
    Builtin,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolAction {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub app: Option<String>,
    /// Optional fixed model key (legacy); splash prefers runtime discovery.
    #[serde(default)]
    pub model: Option<String>,
}

/// Discovered or declared Splash model profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplashModel {
    /// Short stable id / slug (e.g. `qwen4-35b-a3b`).
    pub id: String,
    pub label: String,
    /// API model id passed to `splash serve --model` (e.g. `local/qwen4-35b-a3b`).
    pub model: String,
    pub model_dir: String,
    #[serde(default)]
    pub mmproj: Option<String>,
    #[serde(default)]
    pub draft_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusSpec {
    #[serde(rename = "type")]
    pub kind: String,
    pub check: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tool {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(rename = "type")]
    pub tool_type: ToolType,
    /// Builtin plugin id, e.g. `splash`.
    #[serde(default)]
    pub plugin: Option<String>,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub binary: Option<String>,
    /// Directory of local Splash model folders (scanned at runtime).
    #[serde(default)]
    pub models_root: Option<String>,
    /// Hugging Face hub cache root for DFlash2 drafts.
    #[serde(default)]
    pub draft_root: Option<String>,
    /// Optional static models (usually empty; discovery fills runtime list).
    #[serde(default)]
    pub models: Vec<SplashModel>,
    /// Extra `--served-model-name` aliases keyed by model slug / id / `local/...`.
    /// Example: `qwen4-35b-a3b: local/qwen4` so old clients keep working.
    #[serde(default)]
    pub served_aliases: HashMap<String, String>,
    #[serde(default)]
    pub actions: Vec<ToolAction>,
    #[serde(default)]
    pub status: Option<StatusSpec>,
    /// Source YAML path (filled after load).
    #[serde(skip)]
    pub source_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Default)]
pub struct ToolRegistry {
    pub tools: Vec<Tool>,
    /// Primary / builtin (or QUICKBAR_TOOLS override) directory.
    pub tools_dir: PathBuf,
    /// Data-dir extension tools (`…/com.quickbar.app/tools`), when merge mode is active.
    pub data_tools_dir: Option<PathBuf>,
    /// Home extension directory (`~/.quickbar/tools`), when merge mode is active.
    pub user_tools_dir: Option<PathBuf>,
    /// True when `QUICKBAR_TOOLS` forces a single-directory load.
    pub override_only: bool,
}

#[derive(Debug, Error)]
pub enum RegistryError {
    #[error("tools directory not found: {0}")]
    MissingDir(PathBuf),
    #[error("failed to read {0}: {1}")]
    Io(PathBuf, #[source] std::io::Error),
    #[error("failed to parse {0}: {1}")]
    Parse(PathBuf, String),
}

/// Load YAML tools from a single directory. Invalid files are skipped (logged), not fatal.
pub fn load_tools_from_dir(tools_dir: &Path) -> Result<Vec<Tool>, RegistryError> {
    if !tools_dir.is_dir() {
        return Err(RegistryError::MissingDir(tools_dir.to_path_buf()));
    }

    let entries =
        fs::read_dir(tools_dir).map_err(|e| RegistryError::Io(tools_dir.to_path_buf(), e))?;

    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("yaml") || ext.eq_ignore_ascii_case("yml"))
                .unwrap_or(false)
        })
        .collect();
    paths.sort();

    let mut tools = Vec::new();
    for path in paths {
        let raw = match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("quickbar: skip tool {}: read failed: {e}", path.display());
                continue;
            }
        };
        let mut tool: Tool = match serde_yaml::from_str(&raw) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("quickbar: skip tool {}: parse failed: {e}", path.display());
                continue;
            }
        };
        if tool.id.trim().is_empty() {
            eprintln!("quickbar: skip tool {}: empty id", path.display());
            continue;
        }
        tool.source_path = Some(path);
        tools.push(tool);
    }
    Ok(tools)
}

/// Legacy: load only one directory into a registry.
pub fn load_tools(tools_dir: &Path) -> Result<ToolRegistry, RegistryError> {
    let tools = load_tools_from_dir(tools_dir)?;
    Ok(ToolRegistry {
        tools,
        tools_dir: tools_dir.to_path_buf(),
        data_tools_dir: None,
        user_tools_dir: None,
        override_only: true,
    })
}

/// Merge layers low → high: later layers override same `id`.
fn merge_layers(layers: Vec<Vec<Tool>>) -> Vec<Tool> {
    let mut map: HashMap<String, Tool> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for layer in layers {
        for t in layer {
            if !map.contains_key(&t.id) {
                order.push(t.id.clone());
            }
            map.insert(t.id.clone(), t);
        }
    }
    order
        .into_iter()
        .filter_map(|id| map.remove(&id))
        .collect()
}

fn load_dir_soft(dir: &Path, label: &str) -> Vec<Tool> {
    if !dir.is_dir() {
        return Vec::new();
    }
    load_tools_from_dir(dir).unwrap_or_else(|e| {
        eprintln!("quickbar: {label} tools load failed: {e}");
        Vec::new()
    })
}

/// Load builtin < data-dir tools < home tools (home wins), or `QUICKBAR_TOOLS` alone.
/// Ensures both extension directories exist when not in override mode.
pub fn load_tools_merged(paths: &ToolsPaths) -> Result<ToolRegistry, RegistryError> {
    if let Some(override_dir) = &paths.override_dir {
        let tools = load_tools_from_dir(override_dir)?;
        return Ok(ToolRegistry {
            tools,
            tools_dir: override_dir.clone(),
            data_tools_dir: None,
            user_tools_dir: None,
            override_only: true,
        });
    }

    let builtin = if paths.builtin_dir.is_dir() {
        load_tools_from_dir(&paths.builtin_dir)?
    } else {
        eprintln!(
            "quickbar: builtin tools dir missing: {}",
            paths.builtin_dir.display()
        );
        Vec::new()
    };

    let data_dir = ensure_dir(&paths.data_dir, "数据目录工具目录").map_err(|e| {
        RegistryError::Io(
            paths.data_dir.clone(),
            std::io::Error::new(std::io::ErrorKind::Other, e),
        )
    })?;
    let home_dir = ensure_dir(&paths.home_dir, "家目录工具目录").map_err(|e| {
        RegistryError::Io(
            paths.home_dir.clone(),
            std::io::Error::new(std::io::ErrorKind::Other, e),
        )
    })?;

    let data = load_dir_soft(&data_dir, "data-dir");
    let home = load_dir_soft(&home_dir, "home");

    Ok(ToolRegistry {
        tools: merge_layers(vec![builtin, data, home]),
        tools_dir: paths.builtin_dir.clone(),
        data_tools_dir: Some(data_dir),
        user_tools_dir: Some(home_dir),
        override_only: false,
    })
}

impl ToolRegistry {
    pub fn get(&self, id: &str) -> Option<&Tool> {
        self.tools.iter().find(|t| t.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::{ENV_TOOLS, ENV_USER_TOOLS};
    use std::env;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn write_yaml(dir: &Path, name: &str, body: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(name), body).unwrap();
    }

    #[test]
    fn merge_user_overrides_builtin_same_id() {
        let _g = ENV_LOCK.lock().unwrap();
        env::remove_var(ENV_TOOLS);
        let root = std::env::temp_dir().join(format!("qb-merge-{}", std::process::id()));
        let builtin = root.join("builtin");
        let user = root.join("user");
        let _ = fs::remove_dir_all(&root);
        write_yaml(
            &builtin,
            "test.yaml",
            "id: test\nname: Built-in Test\ntype: command\nactions: []\n",
        );
        write_yaml(
            &user,
            "test.yaml",
            "id: test\nname: User Test\ntype: command\nactions: []\n",
        );
        write_yaml(
            &user,
            "extra.yaml",
            "id: extra\nname: Extra\ntype: command\nactions: []\n",
        );
        let data = root.join("data-tools");
        write_yaml(
            &data,
            "test.yaml",
            "id: test\nname: Data Test\ntype: command\nactions: []\n",
        );
        env::set_var(ENV_USER_TOOLS, &user);
        env::set_var("QUICKBAR_DATA", root.join("data-root"));
        // Point data tools via ToolsPaths directly (data_dir field).
        let paths = ToolsPaths {
            override_dir: None,
            builtin_dir: builtin,
            data_dir: data,
            home_dir: user.clone(),
            home_dir_source: "env",
        };
        let reg = load_tools_merged(&paths).unwrap();
        assert_eq!(reg.tools.len(), 2);
        let test = reg.get("test").unwrap();
        assert_eq!(test.name, "User Test"); // home > data > builtin
        assert!(reg.get("extra").is_some());
        env::remove_var(ENV_USER_TOOLS);
        env::remove_var("QUICKBAR_DATA");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn merge_priority_home_over_data_over_builtin() {
        let _g = ENV_LOCK.lock().unwrap();
        env::remove_var(ENV_TOOLS);
        let root = std::env::temp_dir().join(format!("qb-prio-{}", std::process::id()));
        let builtin = root.join("builtin");
        let data = root.join("data");
        let home = root.join("home");
        let _ = fs::remove_dir_all(&root);
        write_yaml(
            &builtin,
            "x.yaml",
            "id: x\nname: Builtin\ntype: command\nactions: []\n",
        );
        write_yaml(
            &data,
            "x.yaml",
            "id: x\nname: Data\ntype: command\nactions: []\n",
        );
        write_yaml(
            &home,
            "x.yaml",
            "id: x\nname: Home\ntype: command\nactions: []\n",
        );
        env::set_var(ENV_USER_TOOLS, &home);
        let paths = ToolsPaths {
            override_dir: None,
            builtin_dir: builtin,
            data_dir: data,
            home_dir: home,
            home_dir_source: "env",
        };
        let reg = load_tools_merged(&paths).unwrap();
        assert_eq!(reg.get("x").unwrap().name, "Home");
        env::remove_var(ENV_USER_TOOLS);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn invalid_yaml_is_skipped() {
        let dir = std::env::temp_dir().join(format!("qb-bad-yaml-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        write_yaml(&dir, "good.yaml", "id: good\nname: Good\ntype: command\nactions: []\n");
        write_yaml(&dir, "bad.yaml", ":::: not yaml\n");
        let tools = load_tools_from_dir(&dir).unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].id, "good");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn override_env_skips_user_merge() {
        let _g = ENV_LOCK.lock().unwrap();
        let root = std::env::temp_dir().join(format!("qb-ov-{}", std::process::id()));
        let ov = root.join("only");
        let user = root.join("user");
        let _ = fs::remove_dir_all(&root);
        write_yaml(
            &ov,
            "a.yaml",
            "id: only\nname: Only\ntype: command\nactions: []\n",
        );
        write_yaml(
            &user,
            "u.yaml",
            "id: user\nname: User\ntype: command\nactions: []\n",
        );
        let paths = ToolsPaths {
            override_dir: Some(ov.clone()),
            builtin_dir: root.join("builtin"),
            data_dir: root.join("data"),
            home_dir: user,
            home_dir_source: "env",
        };
        let reg = load_tools_merged(&paths).unwrap();
        assert!(reg.override_only);
        assert_eq!(reg.tools.len(), 1);
        assert_eq!(reg.tools[0].id, "only");
        let _ = fs::remove_dir_all(&root);
    }
}
