//! Update user-tool metadata in place (preserve actions / permissions / entry).

use super::install::{backup_tool_path, resolve_user_tool_yaml};
use crate::core::paths::resolve_builtin_tools_dir;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct MetadataPatch {
    pub name: String,
    pub group: Option<String>,
    pub icon: Option<String>,
    pub description: Option<String>,
    pub keywords: Vec<String>,
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateMetadataResult {
    pub ok: bool,
    pub id: String,
    pub path: String,
    pub source: String,
    pub backup: Option<String>,
}

/// Patch tool-level metadata on the winning user layer (home > data). Refuses builtin.
pub fn update_tool_metadata(id: &str, patch: MetadataPatch) -> Result<UpdateMetadataResult, String> {
    let id = id.trim();
    if id.is_empty() {
        return Err("id required".into());
    }
    let name = patch.name.trim();
    if name.is_empty() {
        return Err("name must be non-empty".into());
    }

    let (source, yaml_path) = match resolve_user_tool_yaml(id) {
        Some(v) => v,
        None => {
            let builtin = resolve_builtin_tools_dir();
            if yaml_under(&builtin, id).is_some() {
                return Err(format!(
                    "refusing to edit builtin tool `{id}` (only home/data extensions can be edited)"
                ));
            }
            return Err(format!("tool `{id}` not found under home or data tools"));
        }
    };

    let raw = fs::read_to_string(&yaml_path)
        .map_err(|e| format!("read {}: {e}", yaml_path.display()))?;
    let mut doc: serde_yaml::Value = serde_yaml::from_str(&raw)
        .map_err(|e| format!("parse {}: {e}", yaml_path.display()))?;
    let map = doc
        .as_mapping_mut()
        .ok_or_else(|| format!("{} root must be a mapping", yaml_path.display()))?;

    map.insert(
        serde_yaml::Value::String("name".into()),
        serde_yaml::Value::String(name.to_string()),
    );

    set_optional_string(map, "group", patch.group.as_deref());
    set_optional_string(map, "icon", patch.icon.as_deref());
    set_optional_string(map, "description", patch.description.as_deref());
    set_string_seq(map, "keywords", &patch.keywords);
    set_string_seq(map, "aliases", &patch.aliases);

    let backup = backup_tool_path(
        yaml_path
            .parent()
            .and_then(|p| p.parent())
            .unwrap_or_else(|| Path::new(".")),
        id,
        yaml_path.parent().unwrap_or(Path::new(".")),
    )?;

    let out = serde_yaml::to_string(&doc).map_err(|e| format!("serialize yaml: {e}"))?;
    atomic_write(&yaml_path, &out)?;

    Ok(UpdateMetadataResult {
        ok: true,
        id: id.into(),
        path: yaml_path.display().to_string(),
        source: source.into(),
        backup: Some(backup.display().to_string()),
    })
}

fn set_optional_string(
    map: &mut serde_yaml::Mapping,
    key: &str,
    value: Option<&str>,
) {
    let k = serde_yaml::Value::String(key.into());
    match value.map(str::trim).filter(|s| !s.is_empty()) {
        Some(v) => {
            map.insert(k, serde_yaml::Value::String(v.to_string()));
        }
        None => {
            map.remove(&k);
        }
    }
}

fn set_string_seq(map: &mut serde_yaml::Mapping, key: &str, values: &[String]) {
    let k = serde_yaml::Value::String(key.into());
    let cleaned: Vec<String> = values
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if cleaned.is_empty() {
        map.remove(&k);
        return;
    }
    let seq = cleaned
        .into_iter()
        .map(serde_yaml::Value::String)
        .collect::<Vec<_>>();
    map.insert(k, serde_yaml::Value::Sequence(seq));
}

fn atomic_write(path: &Path, contents: &str) -> Result<(), String> {
    let tmp = path.with_extension("yaml.tmp");
    fs::write(&tmp, contents).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("rename {} → {}: {e}", tmp.display(), path.display())
    })?;
    Ok(())
}

fn yaml_under(root: &Path, id: &str) -> Option<PathBuf> {
    let nested = root.join(id).join("tool.yaml");
    if nested.is_file() {
        return Some(nested);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::TEST_ENV_LOCK;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn unique_dir(tag: &str) -> PathBuf {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "qb-meta-{}-{}-{}",
            tag,
            std::process::id(),
            n
        ))
    }

    #[test]
    fn update_preserves_actions_and_rejects_empty_name() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let home = unique_dir("home");
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let tool_dir = home.join("demo");
        fs::create_dir_all(&tool_dir).unwrap();
        let yaml = tool_dir.join("tool.yaml");
        fs::write(
            &yaml,
            r#"id: demo
name: Old
group: Misc
icon: "🔧"
type: script
runtime: bash
entry: ./run.sh
timeout: 30
description: old desc
keywords: [old]
aliases: [o]
actions:
  - id: run
    label: Run
    args: ["x"]
"#,
        )
        .unwrap();

        let prev = std::env::var_os("QUICKBAR_USER_TOOLS");
        std::env::set_var("QUICKBAR_USER_TOOLS", &home);

        let err = update_tool_metadata(
            "demo",
            MetadataPatch {
                name: "  ".into(),
                group: None,
                icon: None,
                description: None,
                keywords: vec![],
                aliases: vec![],
            },
        )
        .unwrap_err();
        assert!(err.contains("name"), "{err}");

        let r = update_tool_metadata(
            "demo",
            MetadataPatch {
                name: "哔哩哔哩".into(),
                group: Some("网络".into()),
                icon: Some("📺".into()),
                description: Some("打开 B 站".into()),
                keywords: vec!["bilibili".into(), "web".into()],
                aliases: vec!["bili".into()],
            },
        )
        .unwrap();
        assert!(r.ok);
        assert_eq!(r.source, "home");
        let again = fs::read_to_string(&yaml).unwrap();
        assert!(again.contains("哔哩哔哩"), "{again}");
        assert!(again.contains("网络") || again.contains("group"), "{again}");
        assert!(again.contains("bilibili"), "{again}");
        assert!(again.contains("entry: ./run.sh") || again.contains("./run.sh"), "{again}");
        assert!(again.contains("label: Run") || again.contains("Run"), "{again}");
        assert!(again.contains("timeout: 30") || again.contains("timeout"), "{again}");

        // Reload path: registry + SearchIndex pick up new name/group/keywords/aliases.
        let tools = crate::core::registry::load_tools_from_dir_ex(&home, true)
            .unwrap()
            .0;
        let demo = tools.iter().find(|t| t.id == "demo").expect("demo loaded");
        assert_eq!(demo.name, "哔哩哔哩");
        assert_eq!(demo.group.as_deref(), Some("网络"));
        assert!(demo.keywords.iter().any(|k| k == "bilibili"));
        assert!(demo.aliases.iter().any(|a| a == "bili"));
        let mut index = crate::core::search::SearchIndex::new();
        index.rebuild(&tools, &std::collections::HashMap::new());
        let prefs = crate::core::prefs::Prefs::default();
        let statuses = std::collections::HashMap::new();
        let hits = index.search("bilibili", 10, &prefs, &statuses);
        assert!(
            hits.iter().any(|h| h.tool_id == "demo"),
            "search should hit updated keyword, got {hits:?}"
        );
        let alias_hits = index.search("bili", 10, &prefs, &statuses);
        assert!(
            alias_hits.iter().any(|h| h.tool_id == "demo"),
            "search should hit updated alias"
        );
        let group_hits = index.search("网络", 10, &prefs, &statuses);
        assert!(
            group_hits.iter().any(|h| h.tool_id == "demo"),
            "search should hit updated group"
        );

        let builtin_err = update_tool_metadata(
            "splash",
            MetadataPatch {
                name: "Nope".into(),
                group: None,
                icon: None,
                description: None,
                keywords: vec![],
                aliases: vec![],
            },
        )
        .unwrap_err();
        assert!(
            builtin_err.contains("builtin") || builtin_err.contains("not found"),
            "{builtin_err}"
        );

        match prev {
            Some(v) => std::env::set_var("QUICKBAR_USER_TOOLS", v),
            None => std::env::remove_var("QUICKBAR_USER_TOOLS"),
        }
        let _ = fs::remove_dir_all(&home);
    }
}
