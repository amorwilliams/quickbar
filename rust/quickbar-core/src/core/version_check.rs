//! Daemon self-check: compare running binary version to the host app's
//! `Contents/Info.plist` so an updated app can retire a stale daemon.

use std::fs;
use std::path::{Path, PathBuf};

/// Walk from `exe` upward looking for `Contents/Info.plist` (macOS app bundle).
pub fn find_bundle_info_plist(exe: &Path) -> Option<PathBuf> {
    let mut dir = exe.parent()?.to_path_buf();
    for _ in 0..8 {
        // …/App.app/Contents/MacOS/quickbar-daemon → Contents/Info.plist
        if dir.file_name().and_then(|s| s.to_str()) == Some("MacOS") {
            let plist = dir
                .parent()
                .map(|contents| contents.join("Info.plist"))?;
            if plist.is_file() {
                return Some(plist);
            }
        }
        let candidate = dir.join("Contents").join("Info.plist");
        if candidate.is_file() {
            return Some(candidate);
        }
        if !dir.pop() {
            break;
        }
    }
    None
}

/// Extract `CFBundleShortVersionString` from an XML Info.plist (no binary plist).
pub fn parse_bundle_short_version(plist_xml: &str) -> Option<String> {
    let key = "CFBundleShortVersionString";
    let idx = plist_xml.find(key)?;
    let after = &plist_xml[idx + key.len()..];
    let open = after.find("<string>")?;
    let rest = &after[open + "<string>".len()..];
    let close = rest.find("</string>")?;
    let value = rest[..close].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

pub fn read_bundle_short_version(plist_path: &Path) -> Option<String> {
    let raw = fs::read_to_string(plist_path).ok()?;
    parse_bundle_short_version(&raw)
}

/// When the host app bundle advertises a different short version than this
/// daemon binary, the process should exit so the app / CLI can relaunch a
/// matching binary. Standalone installs (no Info.plist) skip the check.
pub fn should_exit_for_bundle_mismatch(
    daemon_version: &str,
    bundle_version: Option<&str>,
) -> bool {
    match bundle_version.map(str::trim).filter(|s| !s.is_empty()) {
        None => false,
        Some(bv) => bv != daemon_version.trim(),
    }
}

/// Resolve mismatch for the current executable, if any.
pub fn bundle_mismatch_for_current_exe(daemon_version: &str) -> Option<(PathBuf, String)> {
    let exe = std::env::current_exe().ok()?;
    let plist = find_bundle_info_plist(&exe)?;
    let bundle = read_bundle_short_version(&plist)?;
    if should_exit_for_bundle_mismatch(daemon_version, Some(&bundle)) {
        Some((plist, bundle))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parse_short_version_from_xml() {
        let xml = r#"<?xml version="1.0"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleShortVersionString</key>
  <string>0.7.0</string>
  <key>CFBundleName</key>
  <string>Quickbar</string>
</dict></plist>"#;
        assert_eq!(parse_bundle_short_version(xml).as_deref(), Some("0.7.0"));
    }

    #[test]
    fn mismatch_when_versions_differ() {
        assert!(!should_exit_for_bundle_mismatch("0.7.0", None));
        assert!(!should_exit_for_bundle_mismatch("0.7.0", Some("")));
        assert!(!should_exit_for_bundle_mismatch("0.7.0", Some("0.7.0")));
        assert!(should_exit_for_bundle_mismatch("0.7.0", Some("0.8.0")));
    }

    #[test]
    fn find_plist_under_macos_layout() {
        let root = std::env::temp_dir().join(format!(
            "qb-bundle-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let macos = root.join("Quickbar.app/Contents/MacOS");
        fs::create_dir_all(&macos).unwrap();
        let plist = root.join("Quickbar.app/Contents/Info.plist");
        let mut f = fs::File::create(&plist).unwrap();
        write!(
            f,
            r#"<?xml version="1.0"?><plist><dict>
<key>CFBundleShortVersionString</key><string>1.2.3</string>
</dict></plist>"#
        )
        .unwrap();
        let exe = macos.join("quickbar-daemon");
        fs::write(&exe, b"x").unwrap();
        assert_eq!(find_bundle_info_plist(&exe), Some(plist.clone()));
        assert_eq!(read_bundle_short_version(&plist).as_deref(), Some("1.2.3"));
        let _ = fs::remove_dir_all(&root);
    }
}
