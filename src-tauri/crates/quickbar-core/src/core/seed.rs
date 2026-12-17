//! Seed default script tools from the app bundle into the writable data-dir tools folder.
//!
//! Uses `.quickbar-seed.json` (sha256 per file) so pristine seeded copies can be upgraded
//! when the bundle changes, while user-edited files are never overwritten.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Tool folder names that seed will copy when present under the builtin dir.
/// Shipped bundle no longer includes `system` / `links` / `test` (moved to
/// `~/.quickbar/tools`; examples stay in `tools/examples/`). Missing dirs are
/// skipped — empty or absent builtin never errors.
pub const DEFAULT_SEED_TOOLS: &[&str] = &["test", "system", "links"];

const MANIFEST_NAME: &str = ".quickbar-seed.json";
const BACKUP_DIR_NAME: &str = ".quickbar-backup";

#[derive(Debug, Clone, Default)]
pub struct SeedReport {
    /// Tool dirs newly created under data tools.
    pub created_dirs: Vec<String>,
    /// Individual files copied / upgraded into data tools.
    pub copied_files: Vec<String>,
    /// Tools whose dirs were backed up then replaced (legacy migration).
    pub migrated_dirs: Vec<String>,
    pub skipped_existing: usize,
    pub skipped_user: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct SeedManifest {
    /// App / seed schema version that last wrote this manifest.
    version: String,
    tools: BTreeMap<String, ToolSeedEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct ToolSeedEntry {
    /// When true, never overwrite existing files (only fill missing).
    #[serde(default)]
    user_managed: bool,
    /// Relative path → sha256 hex of the last seed-written (or acknowledged) content.
    #[serde(default)]
    files: BTreeMap<String, String>,
}

/// Copy / upgrade default tools from `builtin_dir` → `data_tools_dir`.
pub fn seed_default_tools(builtin_dir: &Path, data_tools_dir: &Path) -> Result<SeedReport, String> {
    if !builtin_dir.is_dir() {
        return Ok(SeedReport::default());
    }
    fs::create_dir_all(data_tools_dir)
        .map_err(|e| format!("create data tools {}: {e}", data_tools_dir.display()))?;

    let manifest_path = data_tools_dir.join(MANIFEST_NAME);
    let mut manifest = load_manifest(&manifest_path);
    let mut report = SeedReport::default();
    let mut dirty = false;

    for name in DEFAULT_SEED_TOOLS {
        let src = builtin_dir.join(name);
        if !src.is_dir() {
            continue;
        }
        let dst = data_tools_dir.join(name);
        let changed = seed_one_tool(name, &src, &dst, data_tools_dir, &mut manifest, &mut report)?;
        dirty |= changed;
    }

    if dirty || !manifest_path.exists() {
        manifest.version = env!("CARGO_PKG_VERSION").to_string();
        save_manifest(&manifest_path, &manifest)?;
    }

    // One-time hint file (never overwrite).
    let hint = data_tools_dir.join("README-defaults.txt");
    if !hint.exists() {
        let body = "\
Quickbar 数据目录 tools/
=======================
system / links / test 已移出内置包：示例保留在应用内 tools/examples/，
本地用户工具请放 ~/.quickbar/tools（最高优先级）。
本目录可放可写副本；若内置 bundle 仍含可 seed 的工具目录，未改动的
seed 文件会在升级时自动更新，你改过的文件不会被覆盖。
优先级：内置 bundle < 本数据目录 < ~/.quickbar/tools
";
        let _ = fs::write(&hint, body);
    }

    Ok(report)
}

fn seed_one_tool(
    name: &str,
    src: &Path,
    dst: &Path,
    data_tools_dir: &Path,
    manifest: &mut SeedManifest,
    report: &mut SeedReport,
) -> Result<bool, String> {
    let builtin_files = list_rel_files(src)?;
    if builtin_files.is_empty() {
        return Ok(false);
    }

    if !dst.exists() {
        copy_tree_overwrite(src, dst)?;
        let entry = entry_from_dir(dst, &builtin_files)?;
        manifest.tools.insert(name.to_string(), entry);
        report.created_dirs.push(name.to_string());
        for rel in &builtin_files {
            report
                .copied_files
                .push(dst.join(rel).to_string_lossy().into_owned());
        }
        eprintln!(
            "quickbar: seeded default tool `{name}` → {}",
            dst.display()
        );
        return Ok(true);
    }

    if !dst.is_dir() {
        report.skipped_existing += 1;
        return Ok(false);
    }

    let mut dirty = false;
    let has_entry = manifest.tools.contains_key(name);

    if !has_entry {
        if looks_like_current_builtin(dst, src, &builtin_files)? {
            manifest
                .tools
                .insert(name.to_string(), entry_from_dir(dst, &builtin_files)?);
            return Ok(true);
        }
        if looks_like_legacy_seed(dst, &builtin_files)? {
            let backup = backup_tool_dir(data_tools_dir, name, dst)?;
            // Replace known seed files from builtin; keep unexpected extras if any slipped through.
            for rel in &builtin_files {
                let from = src.join(rel);
                let to = dst.join(rel);
                if let Some(parent) = to.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
                }
                copy_file_preserve_mode(&from, &to)?;
                report
                    .copied_files
                    .push(to.to_string_lossy().into_owned());
            }
            manifest
                .tools
                .insert(name.to_string(), entry_from_dir(dst, &builtin_files)?);
            report.migrated_dirs.push(name.to_string());
            eprintln!(
                "quickbar: migrated legacy seed `{name}` (backup {})",
                backup.display()
            );
            return Ok(true);
        }
        // User-customized or unrecognized: fill missing only, mark user_managed.
        let mut entry = ToolSeedEntry {
            user_managed: true,
            files: BTreeMap::new(),
        };
        for rel in &builtin_files {
            let to = dst.join(rel);
            if to.exists() {
                if let Ok(h) = sha256_file(&to) {
                    entry.files.insert(rel.clone(), h);
                }
                report.skipped_user += 1;
                continue;
            }
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
            }
            copy_file_preserve_mode(&src.join(rel), &to)?;
            entry.files.insert(rel.clone(), sha256_file(&to)?);
            report
                .copied_files
                .push(to.to_string_lossy().into_owned());
        }
        manifest.tools.insert(name.to_string(), entry);
        eprintln!("quickbar: keeping user-managed seed tool `{name}` (no overwrite)");
        return Ok(true);
    }

    // Existing manifest entry: upgrade pristine files, keep user edits.
    let entry = manifest.tools.get_mut(name).expect("entry checked");
    if entry.user_managed {
        for rel in &builtin_files {
            let to = dst.join(rel);
            if to.exists() {
                report.skipped_user += 1;
                continue;
            }
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
            }
            copy_file_preserve_mode(&src.join(rel), &to)?;
            entry.files.insert(rel.clone(), sha256_file(&to)?);
            report
                .copied_files
                .push(to.to_string_lossy().into_owned());
            dirty = true;
        }
        return Ok(dirty);
    }

    for rel in &builtin_files {
        let from = src.join(rel);
        let to = dst.join(rel);
        let builtin_hash = sha256_file(&from)?;

        if !to.exists() {
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
            }
            copy_file_preserve_mode(&from, &to)?;
            entry.files.insert(rel.clone(), builtin_hash);
            report
                .copied_files
                .push(to.to_string_lossy().into_owned());
            dirty = true;
            continue;
        }

        let current_hash = sha256_file(&to)?;
        match entry.files.get(rel) {
            Some(seeded_hash) if seeded_hash == &current_hash => {
                if current_hash == builtin_hash {
                    report.skipped_existing += 1;
                } else {
                    // Pristine seed file, builtin changed → upgrade.
                    copy_file_preserve_mode(&from, &to)?;
                    entry.files.insert(rel.clone(), builtin_hash);
                    report
                        .copied_files
                        .push(to.to_string_lossy().into_owned());
                    dirty = true;
                    eprintln!("quickbar: upgraded seeded file `{name}/{rel}`");
                }
            }
            Some(_) => {
                // User edited since last seed write.
                report.skipped_user += 1;
            }
            None => {
                // File existed before we tracked it: treat as user-owned.
                entry.files.insert(rel.clone(), current_hash);
                report.skipped_user += 1;
                dirty = true;
            }
        }
    }

    Ok(dirty)
}

fn looks_like_current_builtin(
    dst: &Path,
    src: &Path,
    builtin_files: &BTreeSet<String>,
) -> Result<bool, String> {
    for rel in builtin_files {
        let a = dst.join(rel);
        let b = src.join(rel);
        if !a.is_file() || !b.is_file() {
            return Ok(false);
        }
        if sha256_file(&a)? != sha256_file(&b)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn looks_like_legacy_seed(dst: &Path, builtin_files: &BTreeSet<String>) -> Result<bool, String> {
    let yaml_path = dst.join("tool.yaml");
    if !yaml_path.is_file() {
        return Ok(false);
    }
    let yaml = fs::read_to_string(&yaml_path).unwrap_or_default();

    let extras = list_rel_files(dst)?
        .into_iter()
        .filter(|p| {
            let name = Path::new(p)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            name != ".DS_Store" && !builtin_files.contains(p)
        })
        .collect::<Vec<_>>();
    if !extras.is_empty() {
        return Ok(false);
    }

    let old_emoji = yaml.contains('🧪')
        || yaml.contains('🔗')
        || yaml.contains('🖥')
        || yaml.contains("🖥️");
    let lacks_group = !yaml.lines().any(|l| l.trim_start().starts_with("group:"));
    let uses_svg_icon = yaml.contains("icon.svg") || dst.join("icon.svg").is_file();

    if old_emoji {
        return Ok(true);
    }
    // Pre-group / pre-svg seed copies with only the known default filenames.
    if lacks_group && !uses_svg_icon {
        return Ok(true);
    }
    Ok(false)
}

fn backup_tool_dir(data_tools_dir: &Path, name: &str, dst: &Path) -> Result<PathBuf, String> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let backup_root = data_tools_dir.join(BACKUP_DIR_NAME);
    fs::create_dir_all(&backup_root)
        .map_err(|e| format!("mkdir {}: {e}", backup_root.display()))?;
    let dest = backup_root.join(format!("{name}-{ts}"));
    // If collision, add pid.
    let dest = if dest.exists() {
        backup_root.join(format!("{name}-{ts}-{}", std::process::id()))
    } else {
        dest
    };
    copy_tree_overwrite(dst, &dest)?;
    Ok(dest)
}

fn entry_from_dir(dir: &Path, files: &BTreeSet<String>) -> Result<ToolSeedEntry, String> {
    let mut entry = ToolSeedEntry::default();
    for rel in files {
        let p = dir.join(rel);
        if p.is_file() {
            entry.files.insert(rel.clone(), sha256_file(&p)?);
        }
    }
    Ok(entry)
}

fn list_rel_files(dir: &Path) -> Result<BTreeSet<String>, String> {
    let mut out = BTreeSet::new();
    list_rel_files_inner(dir, dir, &mut out)?;
    out.remove(MANIFEST_NAME);
    Ok(out)
}

fn list_rel_files_inner(
    root: &Path,
    dir: &Path,
    out: &mut BTreeSet<String>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("read {}: {e}", dir.display()))?;
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == BACKUP_DIR_NAME || name_str == MANIFEST_NAME {
            continue;
        }
        if path.is_dir() {
            list_rel_files_inner(root, &path, out)?;
        } else if path.is_file() {
            let rel = path
                .strip_prefix(root)
                .map_err(|e| format!("strip {}: {e}", path.display()))?
                .to_string_lossy()
                .replace('\\', "/");
            out.insert(rel);
        }
    }
    Ok(())
}

fn copy_tree_overwrite(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("mkdir {}: {e}", dst.display()))?;
    let entries = fs::read_dir(src).map_err(|e| format!("read {}: {e}", src.display()))?;
    for entry in entries.filter_map(|e| e.ok()) {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_tree_overwrite(&from, &to)?;
        } else if from.is_file() {
            copy_file_preserve_mode(&from, &to)?;
        }
    }
    Ok(())
}

fn copy_file_preserve_mode(from: &Path, to: &Path) -> Result<(), String> {
    fs::copy(from, to).map_err(|e| format!("copy {} → {}: {e}", from.display(), to.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(from) {
            let mode = meta.permissions().mode();
            let _ = fs::set_permissions(to, fs::Permissions::from_mode(mode));
        }
    }
    Ok(())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let bytes =
        fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let digest = Sha256::digest(&bytes);
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

fn load_manifest(path: &Path) -> SeedManifest {
    let Ok(raw) = fs::read_to_string(path) else {
        return SeedManifest::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_manifest(path: &Path, manifest: &SeedManifest) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(manifest)
        .map_err(|e| format!("serialize seed manifest: {e}"))?;
    fs::write(path, raw + "\n").map_err(|e| format!("write {}: {e}", path.display()))
}

/// Convenience: seed using resolved ToolsPaths-like dirs.
pub fn seed_from_paths(builtin_dir: &Path, data_tools_dir: &Path) -> SeedReport {
    match seed_default_tools(builtin_dir, data_tools_dir) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("quickbar: seed default tools failed: {e}");
            SeedReport::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn write_tool(dir: &Path, name: &str, yaml: &str) {
        let t = dir.join(name);
        fs::create_dir_all(&t).unwrap();
        fs::write(t.join("tool.yaml"), yaml).unwrap();
        let sh = t.join("run.sh");
        fs::write(&sh, "#!/bin/bash\necho hi\n").unwrap();
        let mut perms = fs::metadata(&sh).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&sh, perms).unwrap();
        fs::write(t.join("icon.svg"), "<svg xmlns='http://www.w3.org/2000/svg'/>\n").unwrap();
    }

    fn old_yaml(name: &str, emoji: &str) -> String {
        format!("id: {name}\nname: {name}\nicon: {emoji}\ntype: script\n")
    }

    fn new_yaml(name: &str, group: &str) -> String {
        format!(
            "id: {name}\nname: {name}\ngroup: {group}\nicon: icon.svg\ntype: script\n"
        )
    }

    #[test]
    fn empty_or_missing_builtin_returns_ok() {
        let root = std::env::temp_dir().join(format!("qb-seed-empty-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let data = root.join("data");
        fs::create_dir_all(&data).unwrap();

        let missing = root.join("no-such-builtin");
        let r_missing = seed_default_tools(&missing, &data).unwrap();
        assert!(r_missing.created_dirs.is_empty());
        assert!(r_missing.copied_files.is_empty());

        let empty = root.join("empty-builtin");
        fs::create_dir_all(&empty).unwrap();
        let r_empty = seed_default_tools(&empty, &data).unwrap();
        assert!(r_empty.created_dirs.is_empty());
        assert!(r_empty.copied_files.is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn seeds_missing_writes_manifest_and_is_idempotent() {
        // Temp fixture dirs (not repo tools/); names match DEFAULT_SEED_TOOLS.
        let root = std::env::temp_dir().join(format!("qb-seed-new-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let builtin = root.join("builtin");
        let data = root.join("data");
        for (name, group) in [("test", "测试"), ("system", "系统"), ("links", "链接")] {
            write_tool(&builtin, name, &new_yaml(name, group));
        }

        let r1 = seed_default_tools(&builtin, &data).unwrap();
        assert_eq!(r1.created_dirs.len(), 3);
        assert!(data.join(MANIFEST_NAME).is_file());
        assert!(data.join("test/icon.svg").is_file());

        let r2 = seed_default_tools(&builtin, &data).unwrap();
        assert!(r2.created_dirs.is_empty());
        assert!(r2.copied_files.is_empty());
        assert!(r2.migrated_dirs.is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn preserves_user_edits_tracked_by_manifest() {
        let root = std::env::temp_dir().join(format!("qb-seed-user-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let builtin = root.join("builtin");
        let data = root.join("data");
        write_tool(&builtin, "system", &new_yaml("system", "系统"));
        write_tool(&builtin, "test", &new_yaml("test", "测试"));
        write_tool(&builtin, "links", &new_yaml("links", "链接"));

        seed_default_tools(&builtin, &data).unwrap();
        fs::write(data.join("system/tool.yaml"), "id: system\nname: USER\ngroup: 系统\nicon: icon.svg\n")
            .unwrap();

        // Builtin "upgrade".
        write_tool(
            &builtin,
            "system",
            "id: system\nname: 系统工具\ngroup: 系统\nicon: icon.svg\n",
        );

        let r = seed_default_tools(&builtin, &data).unwrap();
        assert!(
            !r.copied_files
                .iter()
                .any(|p| p.ends_with("system/tool.yaml")),
            "must not overwrite user tool.yaml"
        );
        let yaml = fs::read_to_string(data.join("system/tool.yaml")).unwrap();
        assert!(yaml.contains("name: USER"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn upgrades_pristine_seed_when_builtin_changes() {
        let root = std::env::temp_dir().join(format!("qb-seed-up-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let builtin = root.join("builtin");
        let data = root.join("data");
        for (name, group) in [("test", "测试"), ("system", "系统"), ("links", "链接")] {
            write_tool(&builtin, name, &new_yaml(name, group));
        }
        seed_default_tools(&builtin, &data).unwrap();

        fs::write(
            builtin.join("links/tool.yaml"),
            "id: links\nname: 常用网址\ngroup: 链接\nicon: icon.svg\n# upgraded\n",
        )
        .unwrap();
        fs::write(builtin.join("links/icon.svg"), "<svg id='v2'/>\n").unwrap();

        let r = seed_default_tools(&builtin, &data).unwrap();
        assert!(r.copied_files.iter().any(|p| p.contains("links/")));
        let yaml = fs::read_to_string(data.join("links/tool.yaml")).unwrap();
        assert!(yaml.contains("# upgraded"));
        assert_eq!(
            fs::read_to_string(data.join("links/icon.svg")).unwrap(),
            "<svg id='v2'/>\n"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn migrates_legacy_emoji_seed_with_backup() {
        let root = std::env::temp_dir().join(format!("qb-seed-legacy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let builtin = root.join("builtin");
        let data = root.join("data");
        write_tool(&builtin, "system", &new_yaml("system", "系统"));
        write_tool(&builtin, "test", &new_yaml("test", "测试"));
        write_tool(&builtin, "links", &new_yaml("links", "链接"));

        // Legacy data copy: emoji icon, no group, no icon.svg.
        let legacy = data.join("system");
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join("tool.yaml"), old_yaml("system", "🖥️")).unwrap();
        fs::write(legacy.join("run.sh"), "#!/bin/bash\necho old\n").unwrap();

        let r = seed_default_tools(&builtin, &data).unwrap();
        assert!(r.migrated_dirs.iter().any(|d| d == "system"));
        assert!(data.join(BACKUP_DIR_NAME).is_dir());
        let yaml = fs::read_to_string(data.join("system/tool.yaml")).unwrap();
        assert!(yaml.contains("group: 系统"));
        assert!(yaml.contains("icon: icon.svg"));
        assert!(data.join("system/icon.svg").is_file());
        assert!(!yaml.contains("🖥️"));

        // Idempotent.
        let r2 = seed_default_tools(&builtin, &data).unwrap();
        assert!(r2.migrated_dirs.is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn keeps_customized_legacy_without_clobber() {
        let root = std::env::temp_dir().join(format!("qb-seed-custom-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let builtin = root.join("builtin");
        let data = root.join("data");
        write_tool(&builtin, "system", &new_yaml("system", "系统"));
        write_tool(&builtin, "test", &new_yaml("test", "测试"));
        write_tool(&builtin, "links", &new_yaml("links", "链接"));

        let custom = data.join("system");
        fs::create_dir_all(&custom).unwrap();
        fs::write(
            custom.join("tool.yaml"),
            "id: system\nname: MY SYSTEM\ngroup: 自定义\nicon: icon.svg\n",
        )
        .unwrap();
        fs::write(custom.join("run.sh"), "#!/bin/bash\necho mine\n").unwrap();
        fs::write(custom.join("extra.txt"), "user file\n").unwrap();

        let r = seed_default_tools(&builtin, &data).unwrap();
        assert!(!r.migrated_dirs.iter().any(|d| d == "system"));
        assert_eq!(
            fs::read_to_string(data.join("system/tool.yaml")).unwrap(),
            "id: system\nname: MY SYSTEM\ngroup: 自定义\nicon: icon.svg\n"
        );
        assert!(data.join("system/extra.txt").is_file());
        // Missing icon.svg from builtin may be filled.
        assert!(data.join("system/icon.svg").is_file());

        let manifest: SeedManifest =
            serde_json::from_str(&fs::read_to_string(data.join(MANIFEST_NAME)).unwrap()).unwrap();
        assert!(manifest.tools.get("system").unwrap().user_managed);

        let _ = fs::remove_dir_all(&root);
    }
}
