//! Resolve tool icon files from the tools directory into safe data URLs.
use crate::core::registry::Tool;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_ICON_BYTES: usize = 256 * 1024;

/// Read a tool's icon into a `data:` URL for the panel `<img>`.
/// Looks next to the YAML (`source_path`) then under `tools_dir`.
pub fn tool_icon_data_url(tool: &Tool, tools_dir: &Path) -> Option<String> {
    let name = tool.icon.as_deref()?.trim();
    if name.is_empty() || name.contains("..") {
        return None;
    }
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
            // Prefer utf8 data URL so CSP `data:` works without extra deps for SVG.
            let encoded = encode_data_url_component(&text);
            Some(format!("data:image/svg+xml;charset=utf-8,{encoded}"))
        }
        "png" => Some(format!("data:image/png;base64,{}", b64(&bytes))),
        "jpg" | "jpeg" => Some(format!("data:image/jpeg;base64,{}", b64(&bytes))),
        "webp" => Some(format!("data:image/webp;base64,{}", b64(&bytes))),
        "gif" => Some(format!("data:image/gif;base64,{}", b64(&bytes))),
        _ => None,
    }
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

    #[test]
    fn svg_icon_to_data_url() {
        let dir = std::env::temp_dir().join(format!("qb-icon-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let svg = dir.join("t.svg");
        {
            let mut f = fs::File::create(&svg).unwrap();
            write!(f, r#"<svg xmlns="http://www.w3.org/2000/svg"></svg>"#).unwrap();
        }
        let tool = Tool {
            id: "t".into(),
            name: "T".into(),
            icon: Some("t.svg".into()),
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
            source_path: Some(dir.join("t.yaml")),
        };
        let url = tool_icon_data_url(&tool, &dir).expect("data url");
        assert!(url.starts_with("data:image/svg+xml"));
        let _ = fs::remove_dir_all(&dir);
    }
}
