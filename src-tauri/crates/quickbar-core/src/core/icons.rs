//! Resolve tool icons: local files, remote https URLs, or emoji/glyph text.
use crate::core::registry::Tool;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_ICON_BYTES: usize = 256 * 1024;

/// Panel-facing icon resolution.
#[derive(Debug, Clone, Default)]
pub struct ResolvedIcon {
    /// `data:` URL or remote `https://` URL for `<img src>`.
    pub url: Option<String>,
    /// Single emoji / short character shown when there is no image URL.
    pub glyph: Option<String>,
}

/// Resolve a tool's `icon` field for the panel.
///
/// Supports:
/// - relative local files (svg/png/ico/webp/jpg/gif) next to YAML or under tools_dir
/// - `https://` / `http://` remote URLs (passed through; CSP must allow `https:`)
/// - emoji / short glyph text (no path separators / no file extension)
pub fn resolve_tool_icon(tool: &Tool, tools_dir: &Path) -> ResolvedIcon {
    let Some(raw) = tool.icon.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return ResolvedIcon::default();
    };
    if raw.contains("..") {
        return ResolvedIcon::default();
    }

    if looks_like_remote_url(raw) {
        return ResolvedIcon {
            url: Some(raw.to_string()),
            glyph: None,
        };
    }

    if looks_like_glyph(raw) {
        return ResolvedIcon {
            url: None,
            glyph: Some(raw.to_string()),
        };
    }

    match tool_icon_data_url_from_name(tool, tools_dir, raw) {
        Some(url) => ResolvedIcon {
            url: Some(url),
            glyph: None,
        },
        None => ResolvedIcon::default(),
    }
}

/// Back-compat: data URL only (local files). Prefer [`resolve_tool_icon`].
pub fn tool_icon_data_url(tool: &Tool, tools_dir: &Path) -> Option<String> {
    resolve_tool_icon(tool, tools_dir).url.filter(|u| u.starts_with("data:"))
}

fn tool_icon_data_url_from_name(tool: &Tool, tools_dir: &Path, name: &str) -> Option<String> {
    let path = resolve_icon_path(tool, tools_dir, name)?;
    let bytes = fs::read(&path).ok()?;
    if bytes.is_empty() || bytes.len() > MAX_ICON_BYTES {
        return None;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "svg" => {
            let text = String::from_utf8_lossy(&bytes);
            let encoded = encode_data_url_component(&text);
            Some(format!("data:image/svg+xml;charset=utf-8,{encoded}"))
        }
        "png" => Some(format!("data:image/png;base64,{}", b64(&bytes))),
        "jpg" | "jpeg" => Some(format!("data:image/jpeg;base64,{}", b64(&bytes))),
        "webp" => Some(format!("data:image/webp;base64,{}", b64(&bytes))),
        "gif" => Some(format!("data:image/gif;base64,{}", b64(&bytes))),
        "ico" => Some(format!(
            "data:image/x-icon;base64,{}",
            b64(&bytes)
        )),
        _ => None,
    }
}

fn looks_like_remote_url(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

/// Emoji / short label: no path separators, no dotted filename extension.
fn looks_like_glyph(s: &str) -> bool {
    if s.contains('/') || s.contains('\\') {
        return false;
    }
    // File-like: `foo.svg`, `icon.PNG`
    if let Some((_, ext)) = s.rsplit_once('.') {
        if !ext.is_empty()
            && ext
                .chars()
                .all(|c| c.is_ascii_alphanumeric())
            && ext.len() <= 5
            && s.len() > ext.len() + 1
        {
            return false;
        }
    }
    // Keep glyphs short (emoji sequences / 1–4 chars of text).
    s.chars().count() <= 8
}

fn resolve_icon_path(tool: &Tool, tools_dir: &Path, name: &str) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(src) = &tool.source_path {
        if let Some(dir) = src.parent() {
            candidates.push(dir.join(name));
        }
    }
    candidates.push(tools_dir.join(name));
    candidates.into_iter().find(|p| p.is_file())
}

fn encode_data_url_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn b64(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let mut n = (chunk[0] as u32) << 16;
        if chunk.len() > 1 {
            n |= (chunk[1] as u32) << 8;
        }
        if chunk.len() > 2 {
            n |= chunk[2] as u32;
        }
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::registry::{Tool, ToolType};
    use std::io::Write;

    fn base_tool(icon: Option<&str>, dir: &Path) -> Tool {
        Tool {
            id: "t".into(),
            name: "T".into(),
            group: None,
            icon: icon.map(|s| s.to_string()),
            tool_type: ToolType::Command,
            plugin: None,
            port: None,
            binary: None,
            models_root: None,
            draft_root: None,
            models: vec![],
            served_aliases: Default::default(),
            actions: vec![],
            status: None,
            runtime: None,
            entry: None,
            permissions: None,
            timeout: None,
            description: None,
            keywords: vec![],
            aliases: vec![],
            source_path: Some(dir.join("t.yaml")),
            source: Default::default(),
        }
    }

    #[test]
    fn svg_icon_to_data_url() {
        let dir = std::env::temp_dir().join(format!("qb-icon-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let svg = dir.join("t.svg");
        {
            let mut f = fs::File::create(&svg).unwrap();
            write!(f, r#"<svg xmlns="http://www.w3.org/2000/svg"></svg>"#).unwrap();
        }
        let tool = base_tool(Some("t.svg"), &dir);
        let resolved = resolve_tool_icon(&tool, &dir);
        assert!(resolved
            .url
            .as_deref()
            .unwrap_or("")
            .starts_with("data:image/svg+xml"));
        assert!(resolved.glyph.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn remote_https_passthrough() {
        let dir = std::env::temp_dir().join(format!("qb-icon-remote-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let tool = base_tool(Some("https://example.com/icon.png"), &dir);
        let resolved = resolve_tool_icon(&tool, &dir);
        assert_eq!(
            resolved.url.as_deref(),
            Some("https://example.com/icon.png")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn emoji_glyph() {
        let dir = std::env::temp_dir().join(format!("qb-icon-glyph-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let tool = base_tool(Some("🔧"), &dir);
        let resolved = resolve_tool_icon(&tool, &dir);
        assert_eq!(resolved.glyph.as_deref(), Some("🔧"));
        assert!(resolved.url.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ico_to_data_url() {
        let dir = std::env::temp_dir().join(format!("qb-icon-ico-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        // Minimal placeholder bytes — we only check MIME wrapping.
        fs::write(dir.join("a.ico"), [0u8, 1, 2, 3, 4]).unwrap();
        let tool = base_tool(Some("a.ico"), &dir);
        let url = resolve_tool_icon(&tool, &dir).url.expect("ico url");
        assert!(url.starts_with("data:image/x-icon;base64,"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn nested_yaml_dir_icon_resolves() {
        let root = std::env::temp_dir().join(format!("qb-icon-nest-{}", std::process::id()));
        let tool_dir = root.join("mytool");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&tool_dir).unwrap();
        fs::write(tool_dir.join("icon.png"), b"\x89PNG\r\n\x1a\n").unwrap();
        let mut tool = base_tool(Some("icon.png"), &tool_dir);
        tool.source_path = Some(tool_dir.join("tool.yaml"));
        let resolved = resolve_tool_icon(&tool, &root); // tools root ≠ yaml dir
        assert!(
            resolved
                .url
                .as_deref()
                .unwrap_or("")
                .starts_with("data:image/png"),
            "icon next to nested YAML must resolve"
        );
        let _ = fs::remove_dir_all(&root);
    }
}
