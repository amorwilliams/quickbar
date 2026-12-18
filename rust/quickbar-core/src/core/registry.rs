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
    Script,
    #[serde(other)]
    Unknown,
}

/// Where a loaded tool YAML came from (merge layers).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ToolSource {
    #[default]
    Builtin,
    Data,
    Home,
    Override,
}

impl ToolSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
            Self::Data => "data",
            Self::Home => "home",
            Self::Override => "override",
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ToolLoadError {
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ScriptRuntime {
    Bash,
    Node,
    Deno,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ScriptPermissions {
    /// When true, Deno gets `--allow-all` (ignore lists).
    #[serde(default)]
    pub allow_all: bool,
    #[serde(default)]
    pub read: Vec<String>,
    #[serde(default)]
    pub write: Vec<String>,
    #[serde(default)]
    pub net: Vec<String>,
    #[serde(default)]
    pub env: Vec<String>,
    #[serde(default)]
    pub run: Vec<String>,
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
    /// Extra argv passed to script entry after the entry path.
    #[serde(default)]
    pub args: Vec<String>,
    /// Panel/CLI should confirm before running.
    #[serde(default)]
    pub confirm: bool,
    /// True when the action is a read-only lookup (no side effects).
    /// Used by the AI permission gateway under `ask` mode.
    #[serde(default)]
    pub readonly: bool,
    /// Per-action timeout seconds (overrides tool.timeout).
    #[serde(default)]
    pub timeout: Option<u64>,
    /// Optional search blurb for action-level indexing.
    #[serde(default)]
    pub description: Option<String>,
    /// Extra search tokens (not shown in UI).
    #[serde(default)]
    pub keywords: Vec<String>,
    /// Alternate names for search (e.g. English aliases).
    #[serde(default)]
    pub aliases: Vec<String>,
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
    /// Port/http check target, or legacy field.
    #[serde(default)]
    pub check: String,
    /// Script status entry (relative to YAML dir), used when `type: script`.
    #[serde(default)]
    pub entry: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tool {
    pub id: String,
    pub name: String,
    /// Optional panel group label (empty / missing → UI shows「其他」).
    #[serde(default)]
    pub group: Option<String>,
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
    #[serde(default)]
    pub served_aliases: HashMap<String, String>,
    #[serde(default)]
    pub actions: Vec<ToolAction>,
    #[serde(default)]
    pub status: Option<StatusSpec>,
    /// Script runtime: bash | node | deno (required for `type: script`).
    #[serde(default)]
    pub runtime: Option<ScriptRuntime>,
    /// Script entry relative to the YAML directory (e.g. `./run.sh`).
    #[serde(default)]
    pub entry: Option<String>,
    /// Deno permission grants (ignored by bash/node).
    #[serde(default)]
    pub permissions: Option<ScriptPermissions>,
    /// Default script timeout seconds (default 30).
    #[serde(default)]
    pub timeout: Option<u64>,
    /// Optional tool blurb for SearchIndex / docs.
    #[serde(default)]
    pub description: Option<String>,
    /// Extra search tokens (not shown in UI).
    #[serde(default)]
    pub keywords: Vec<String>,
    /// Alternate names for search.
    #[serde(default)]
    pub aliases: Vec<String>,
    /// Source YAML path (filled after load).
    #[serde(skip)]
    pub source_path: Option<PathBuf>,
    /// Merge-layer origin (filled after load).
    #[serde(skip)]
    pub source: ToolSource,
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
    /// Invalid YAML / skipped tools collected during the last load.
    pub load_errors: Vec<ToolLoadError>,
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

fn is_yaml_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("yaml") || ext.eq_ignore_ascii_case("yml"))
        .unwrap_or(false)
}

fn collect_yaml_paths(tools_dir: &Path, nested: bool) -> Result<Vec<PathBuf>, RegistryError> {
    let entries =
        fs::read_dir(tools_dir).map_err(|e| RegistryError::Io(tools_dir.to_path_buf(), e))?;

    let mut paths: Vec<PathBuf> = Vec::new();
    let mut subdirs: Vec<PathBuf> = Vec::new();

    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if path.is_file() && is_yaml_file(&path) {
            // Skip *.example.yaml so example templates are never auto-loaded.
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.contains(".example."))
                .unwrap_or(false)
            {
                continue;
            }
            paths.push(path);
        } else if nested && path.is_dir() {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            // Skip templates / hidden dirs so tools/examples never auto-loads.
            if name.starts_with('.') || name.eq_ignore_ascii_case("examples") {
                continue;
            }
            subdirs.push(path);
        }
    }

    if nested {
        for dir in subdirs {
            let Ok(sub) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in sub.filter_map(|e| e.ok()) {
                let path = entry.path();
                if path.is_file() && is_yaml_file(&path) {
                    if path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.contains(".example."))
                        .unwrap_or(false)
                    {
                        continue;
                    }
                    paths.push(path);
                }
            }
        }
    }

    paths.sort();
    Ok(paths)
}

fn parse_tool_file(path: &Path) -> Result<Tool, ToolLoadError> {
    let path_s = path.display().to_string();
    let raw = fs::read_to_string(path).map_err(|e| ToolLoadError {
        path: path_s.clone(),
        message: format!("read failed: {e}"),
    })?;
    let mut tool: Tool = serde_yaml::from_str(&raw).map_err(|e| ToolLoadError {
        path: path_s.clone(),
        message: format!("parse failed: {e}"),
    })?;
    if tool.id.trim().is_empty() {
        return Err(ToolLoadError {
            path: path_s,
            message: "empty id".into(),
        });
    }
    // Infer script type when runtime is set.
    if tool.runtime.is_some() && tool.tool_type == ToolType::Unknown {
        tool.tool_type = ToolType::Script;
    }
    if tool.tool_type == ToolType::Script || tool.runtime.is_some() {
        if tool.runtime.is_none() {
            return Err(ToolLoadError {
                path: path_s,
                message: "script requires runtime".into(),
            });
        }
        if tool.entry.as_deref().unwrap_or("").trim().is_empty() {
            return Err(ToolLoadError {
                path: path_s,
                message: "script requires entry".into(),
            });
        }
        tool.tool_type = ToolType::Script;
    }
    tool.source_path = Some(path.to_path_buf());
    Ok(tool)
}

/// Load YAML tools from a directory.
/// - `nested=false`: only top-level `*.yaml`
/// - `nested=true`: also one-level subdirs (`tools/<name>/tool.yaml`), skipping `examples/`
pub fn load_tools_from_dir_ex(
    tools_dir: &Path,
    nested: bool,
) -> Result<(Vec<Tool>, Vec<ToolLoadError>), RegistryError> {
    if !tools_dir.is_dir() {
        return Err(RegistryError::MissingDir(tools_dir.to_path_buf()));
    }
    let paths = collect_yaml_paths(tools_dir, nested)?;
    let mut tools = Vec::new();
    let mut errors = Vec::new();
    for path in paths {
        match parse_tool_file(&path) {
            Ok(tool) => tools.push(tool),
            Err(err) => {
                eprintln!("quickbar: skip tool {}: {}", err.path, err.message);
                errors.push(err);
            }
        }
    }
    Ok((tools, errors))
}

/// Load YAML tools from a single directory (flat only). Invalid files are skipped.
pub fn load_tools_from_dir(tools_dir: &Path) -> Result<Vec<Tool>, RegistryError> {
    Ok(load_tools_from_dir_ex(tools_dir, false)?.0)
}

/// Legacy: load only one directory into a registry.
pub fn load_tools(tools_dir: &Path) -> Result<ToolRegistry, RegistryError> {
    let (mut tools, load_errors) = load_tools_from_dir_ex(tools_dir, true)?;
    for t in &mut tools {
        t.source = ToolSource::Override;
    }
    Ok(ToolRegistry {
        tools,
        tools_dir: tools_dir.to_path_buf(),
        data_tools_dir: None,
        user_tools_dir: None,
        override_only: true,
        load_errors,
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

fn load_dir_soft(
    dir: &Path,
    label: &str,
    nested: bool,
    source: ToolSource,
) -> (Vec<Tool>, Vec<ToolLoadError>) {
    if !dir.is_dir() {
        return (Vec::new(), Vec::new());
    }
    match load_tools_from_dir_ex(dir, nested) {
        Ok((mut tools, errors)) => {
            for t in &mut tools {
                t.source = source;
            }
            (tools, errors)
        }
        Err(e) => {
            eprintln!("quickbar: {label} tools load failed: {e}");
            (
                Vec::new(),
                vec![ToolLoadError {
                    path: dir.display().to_string(),
                    message: e.to_string(),
                }],
            )
        }
    }
}

/// Load builtin < data-dir tools < home tools (home wins), or `QUICKBAR_TOOLS` alone.
/// Builtin/user/data all scan one nested level (`examples/` skipped).
pub fn load_tools_merged(paths: &ToolsPaths) -> Result<ToolRegistry, RegistryError> {
    if let Some(override_dir) = &paths.override_dir {
        let (mut tools, load_errors) = load_tools_from_dir_ex(override_dir, true)?;
        for t in &mut tools {
            t.source = ToolSource::Override;
        }
        return Ok(ToolRegistry {
            tools,
            tools_dir: override_dir.clone(),
            data_tools_dir: None,
            user_tools_dir: None,
            override_only: true,
            load_errors,
        });
    }

    let (mut builtin, mut load_errors) = if paths.builtin_dir.is_dir() {
        // Nested so tools/<id>/tool.yaml works; tools/examples/ is skipped by name.
        load_tools_from_dir_ex(&paths.builtin_dir, true)?
    } else {
        eprintln!(
            "quickbar: builtin tools dir missing: {}",
            paths.builtin_dir.display()
        );
        (Vec::new(), Vec::new())
    };
    for t in &mut builtin {
        t.source = ToolSource::Builtin;
    }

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

    let (data, data_errs) = load_dir_soft(&data_dir, "data-dir", true, ToolSource::Data);
    let (home, home_errs) = load_dir_soft(&home_dir, "home", true, ToolSource::Home);
    load_errors.extend(data_errs);
    load_errors.extend(home_errs);

    Ok(ToolRegistry {
        tools: merge_layers(vec![builtin, data, home]),
        tools_dir: paths.builtin_dir.clone(),
        data_tools_dir: Some(data_dir),
        user_tools_dir: Some(home_dir),
        override_only: false,
        load_errors,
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
    use crate::core::paths::{ENV_TOOLS, ENV_USER_TOOLS, TEST_ENV_LOCK};
    use std::env;

    fn write_yaml(dir: &Path, name: &str, body: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(name), body).unwrap();
    }

    #[test]
    fn merge_user_overrides_builtin_same_id() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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
        assert_eq!(test.name, "User Test");
        assert!(reg.get("extra").is_some());
        env::remove_var(ENV_USER_TOOLS);
        env::remove_var("QUICKBAR_DATA");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn merge_priority_home_over_data_over_builtin() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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
        write_yaml(
            &dir,
            "good.yaml",
            "id: good\nname: Good\ntype: command\nactions: []\n",
        );
        write_yaml(&dir, "bad.yaml", ":::: not yaml\n");
        let tools = load_tools_from_dir(&dir).unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].id, "good");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn override_env_skips_user_merge() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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

    #[test]
    fn nested_tool_yaml_loaded_for_user_dirs() {
        let root = std::env::temp_dir().join(format!("qb-nested-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let nested = root.join("hello");
        write_yaml(
            &nested,
            "tool.yaml",
            "id: hello-script\nname: Hello Script\ntype: script\nruntime: bash\nentry: ./run.sh\nactions:\n  - id: run\n    label: Run\n",
        );
        write_yaml(
            &root,
            "flat.yaml",
            "id: flat\nname: Flat\ntype: command\nactions: []\n",
        );
        let (tools, errs) = load_tools_from_dir_ex(&root, true).unwrap();
        assert!(errs.is_empty());
        assert!(tools.iter().any(|t| t.id == "hello-script"));
        assert!(tools.iter().any(|t| t.id == "flat"));
        let script = tools.iter().find(|t| t.id == "hello-script").unwrap();
        assert_eq!(script.tool_type, ToolType::Script);
        assert_eq!(script.runtime, Some(ScriptRuntime::Bash));
        assert!(script
            .source_path
            .as_ref()
            .unwrap()
            .ends_with("hello/tool.yaml"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn nested_skips_examples_subdir() {
        let root = std::env::temp_dir().join(format!("qb-flat-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        write_yaml(
            &root,
            "top.yaml",
            "id: top\nname: Top\ntype: command\nactions: []\n",
        );
        write_yaml(
            &root.join("examples"),
            "nested.yaml",
            "id: nested\nname: Nested\ntype: command\nactions: []\n",
        );
        // Temp fixture (not repo tools/test): nested tool.yaml under a sample id dir.
        write_yaml(
            &root.join("sample"),
            "tool.yaml",
            "id: sample\nname: Sample\ntype: script\nruntime: bash\nentry: ./run.sh\nactions: []\n",
        );
        let (tools, _) = load_tools_from_dir_ex(&root, true).unwrap();
        assert!(tools.iter().any(|t| t.id == "top"));
        assert!(tools.iter().any(|t| t.id == "sample"));
        assert!(!tools.iter().any(|t| t.id == "nested"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn example_yaml_suffix_skipped() {
        let dir = std::env::temp_dir().join(format!("qb-ex-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        write_yaml(
            &dir,
            "ok.yaml",
            "id: ok\nname: Ok\ntype: command\nactions: []\n",
        );
        write_yaml(
            &dir,
            "custom.example.yaml",
            "id: example\nname: Ex\ntype: command\nactions: []\n",
        );
        let (tools, _) = load_tools_from_dir_ex(&dir, true).unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].id, "ok");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_yaml_collected_as_load_error() {
        let dir = std::env::temp_dir().join(format!("qb-bad-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        write_yaml(&dir, "ok.yaml", "id: ok\nname: Ok\ntype: command\nactions: []\n");
        write_yaml(&dir, "bad.yaml", "id: [broken\n");
        let (tools, errs) = load_tools_from_dir_ex(&dir, false).unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(errs.len(), 1);
        assert!(errs[0].path.contains("bad.yaml"));
        assert!(errs[0].message.contains("parse failed"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn merge_tags_tool_source() {
        let root = std::env::temp_dir().join(format!("qb-src-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let builtin = root.join("builtin");
        let data = root.join("data");
        let home = root.join("home");
        write_yaml(
            &builtin,
            "a.yaml",
            "id: a\nname: A\ntype: command\nactions: []\n",
        );
        write_yaml(
            &data,
            "b.yaml",
            "id: b\nname: B\ntype: command\nactions: []\n",
        );
        write_yaml(
            &home,
            "c.yaml",
            "id: c\nname: C\ntype: command\nactions: []\n",
        );
        let paths = ToolsPaths {
            override_dir: None,
            builtin_dir: builtin,
            data_dir: data,
            home_dir: home,
            home_dir_source: "env",
        };
        let reg = load_tools_merged(&paths).unwrap();
        assert_eq!(reg.tools.len(), 3);
        assert_eq!(
            reg.tools.iter().find(|t| t.id == "a").unwrap().source,
            ToolSource::Builtin
        );
        assert_eq!(
            reg.tools.iter().find(|t| t.id == "b").unwrap().source,
            ToolSource::Data
        );
        assert_eq!(
            reg.tools.iter().find(|t| t.id == "c").unwrap().source,
            ToolSource::Home
        );
        let _ = fs::remove_dir_all(&root);
    }
}
