//! Seed default script tools from the app bundle into the writable data-dir tools folder.
//! Never overwrites existing user files; only creates missing paths (idempotent).

use std::fs;
use std::path::Path;

/// Default tool folder names shipped in the bundle (script tools).
pub const DEFAULT_SEED_TOOLS: &[&str] = &["test", "system", "links"];

#[derive(Debug, Clone, Default)]
pub struct SeedReport {
    /// Tool dirs newly created under data tools.
    pub created_dirs: Vec<String>,
    /// Individual files copied into existing dirs.
    pub copied_files: Vec<String>,
    pub skipped_existing: usize,
}

/// Copy missing default tools from `builtin_dir` → `data_tools_dir`.
/// Existing files/dirs are left untouched.
pub fn seed_default_tools(builtin_dir: &Path, data_tools_dir: &Path) -> Result<SeedReport, String> {
    if !builtin_dir.is_dir() {
        return Ok(SeedReport::default());
    }
    fs::create_dir_all(data_tools_dir)
        .map_err(|e| format!("create data tools {}: {e}", data_tools_dir.display()))?;

    let mut report = SeedReport::default();
    for name in DEFAULT_SEED_TOOLS {
        let src = builtin_dir.join(name);
        if !src.is_dir() {
            continue;
        }
        let dst = data_tools_dir.join(name);
        if !dst.exists() {
            copy_dir_no_overwrite(&src, &dst, &mut report)?;
            report.created_dirs.push(name.to_string());
            eprintln!(
                "quickbar: seeded default tool `{name}` → {}",
                dst.display()
            );
        } else if dst.is_dir() {
            // Fill any missing files inside an existing dir (still no overwrite).
            let before = report.copied_files.len();
            copy_dir_no_overwrite(&src, &dst, &mut report)?;
            if report.copied_files.len() > before {
                eprintln!(
                    "quickbar: filled missing files for `{name}` under {}",
                    dst.display()
                );
            }
        } else {
            report.skipped_existing += 1;
        }
    }

    // One-time hint file (never overwrite).
    let hint = data_tools_dir.join("README-defaults.txt");
    if !hint.exists() {
        let body = "\
Quickbar 默认脚本工具（test / system / links）
============================================
这些目录从应用内置 resources 首次复制到此处，便于直接修改。
已存在的文件不会被再次覆盖；删除某个目录后重启会从内置版本重新 seed。
优先级：内置 bundle < 本数据目录 < ~/.quickbar/tools

更多示例（不会自动 seed）：应用内 tools/examples/hello-{bash,node,deno}/
";
        let _ = fs::write(&hint, body);
    }

    Ok(report)
}

fn copy_dir_no_overwrite(
    src: &Path,
    dst: &Path,
    report: &mut SeedReport,
) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("mkdir {}: {e}", dst.display()))?;
    let entries = fs::read_dir(src).map_err(|e| format!("read {}: {e}", src.display()))?;
    for entry in entries.filter_map(|e| e.ok()) {
        let from = entry.path();
        let name = entry.file_name();
        let to = dst.join(&name);
        if from.is_dir() {
            copy_dir_no_overwrite(&from, &to, report)?;
            continue;
        }
        if to.exists() {
            report.skipped_existing += 1;
            continue;
        }
        copy_file_preserve_mode(&from, &to)?;
        report
            .copied_files
            .push(to.to_string_lossy().into_owned());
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

    fn write_tool(dir: &Path, name: &str) {
        let t = dir.join(name);
        fs::create_dir_all(&t).unwrap();
        fs::write(t.join("tool.yaml"), format!("id: {name}\nname: {name}\n")).unwrap();
        let sh = t.join("run.sh");
        fs::write(&sh, "#!/bin/bash\necho hi\n").unwrap();
        let mut perms = fs::metadata(&sh).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&sh, perms).unwrap();
    }

    #[test]
    fn seeds_missing_and_preserves_existing() {
        let root = std::env::temp_dir().join(format!("qb-seed-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let builtin = root.join("builtin");
        let data = root.join("data");
        for name in DEFAULT_SEED_TOOLS {
            write_tool(&builtin, name);
        }
        // Pre-create system with a user-edited file.
        let user_system = data.join("system");
        fs::create_dir_all(&user_system).unwrap();
        fs::write(user_system.join("tool.yaml"), "id: system\nname: USER\n").unwrap();

        let r1 = seed_default_tools(&builtin, &data).unwrap();
        assert!(r1.created_dirs.iter().any(|d| d == "test"));
        assert!(r1.created_dirs.iter().any(|d| d == "links"));
        assert!(!r1.created_dirs.iter().any(|d| d == "system"));
        assert!(data.join("test/run.sh").is_file());
        assert_eq!(
            fs::read_to_string(data.join("system/tool.yaml")).unwrap(),
            "id: system\nname: USER\n"
        );
        // Missing run.sh under system should be filled.
        assert!(data.join("system/run.sh").is_file());

        let mode = fs::metadata(data.join("test/run.sh"))
            .unwrap()
            .permissions()
            .mode()
            & 0o111;
        assert_ne!(mode, 0, "seeded script should be executable");

        let r2 = seed_default_tools(&builtin, &data).unwrap();
        assert!(r2.created_dirs.is_empty());
        assert_eq!(
            fs::read_to_string(data.join("system/tool.yaml")).unwrap(),
            "id: system\nname: USER\n"
        );

        let _ = fs::remove_dir_all(&root);
    }
}
