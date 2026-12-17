//! Size-based log rotation: keep current + (keep-1) numbered backups.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const DEFAULT_MAX_BYTES: u64 = 5 * 1024 * 1024;
pub const DEFAULT_KEEP: usize = 3;

/// Append a line (adds trailing newline if missing). Rotates when over max_bytes.
/// Failures are returned; callers may choose not to block the main path.
pub fn append_line(path: &Path, line: &str, max_bytes: u64, keep: usize) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    maybe_rotate(path, max_bytes, keep)?;
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut body = line.to_string();
    if !body.ends_with('\n') {
        body.push('\n');
    }
    f.write_all(body.as_bytes())
        .map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(())
}

pub fn maybe_rotate(path: &Path, max_bytes: u64, keep: usize) -> Result<(), String> {
    let keep = keep.max(1);
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("stat {}: {e}", path.display())),
    };
    if meta.len() < max_bytes {
        return Ok(());
    }
    // Delete oldest slot, then shift .1 → .2, current → .1
    let oldest = numbered(path, keep - 1);
    let _ = fs::remove_file(&oldest);
    for i in (1..keep - 1).rev() {
        let from = numbered(path, i);
        let to = numbered(path, i + 1);
        if from.exists() {
            let _ = fs::rename(&from, &to);
        }
    }
    if keep > 1 {
        let _ = fs::rename(path, numbered(path, 1));
    } else {
        let _ = fs::remove_file(path);
    }
    Ok(())
}

fn numbered(path: &Path, n: usize) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(format!(".{n}"));
    PathBuf::from(s)
}

pub fn file_size(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn rotates_when_over_limit() {
        let root = std::env::temp_dir().join(format!(
            "qb-rot-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let path = root.join("t.log");
        for _ in 0..20 {
            append_line(&path, &"x".repeat(100), 500, 3).unwrap();
        }
        assert!(path.exists() || numbered(&path, 1).exists());
        assert!(file_size(&path) < 500 || numbered(&path, 1).exists());
        let _ = fs::remove_dir_all(&root);
    }
}
