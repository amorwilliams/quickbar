//! Splash log listing (no daemon).
pub fn list_splash_logs() -> Vec<String> {
    let mut logs: Vec<_> = std::fs::read_dir("/tmp")
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("splash-") && n.ends_with(".log"))
                .unwrap_or(false)
        })
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    logs.sort();
    logs
}

