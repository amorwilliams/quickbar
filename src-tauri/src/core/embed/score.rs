//! Shared scoring helpers for semantic / history / related-tool indexes.

/// Boost when the query (or its CJK/ASCII core) appears in label/text.
pub fn overlap_boost(q: &str, q_lower: &str, label: &str, text: &str) -> f64 {
    let label_l = label.to_lowercase();
    let text_l = text.to_lowercase();
    if label_l == q_lower || label_l.ends_with(&format!("/{q_lower}")) {
        return 0.92;
    }
    if label_l.contains(q_lower) {
        return 0.78;
    }
    if text_l.contains(q_lower) {
        return 0.62;
    }
    // Token / CJK-window overlap (NL queries like「静音一下」share「静音」).
    let mut best: f64 = 0.0;
    let chars: Vec<char> = q.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if ('\u{4e00}'..='\u{9fff}').contains(&chars[i]) || chars[i].is_ascii_alphanumeric() {
            let start = i;
            while i < chars.len()
                && (('\u{4e00}'..='\u{9fff}').contains(&chars[i])
                    || chars[i].is_ascii_alphanumeric())
            {
                i += 1;
            }
            let token: String = chars[start..i].iter().collect();
            let tchars: Vec<char> = token.chars().collect();
            // Prefer longer windows first (full token, then 2..len slices).
            for len in (2..=tchars.len()).rev() {
                for off in 0..=(tchars.len() - len) {
                    let piece: String = tchars[off..off + len]
                        .iter()
                        .collect::<String>()
                        .to_lowercase();
                    if label_l.contains(&piece) {
                        let boost = if len >= 2 { 0.72 } else { 0.5 };
                        best = best.max(boost);
                    } else if text_l.contains(&piece) {
                        best = best.max(0.55);
                    }
                }
                if best >= 0.72 {
                    break;
                }
            }
        } else {
            i += 1;
        }
    }
    // Prefer shorter / more exact labels when both share the same token.
    if best >= 0.55 {
        let label_core = label_l.rsplit('/').next().unwrap_or(label_l.as_str());
        if label_core == q_lower {
            best = best.max(0.92);
        } else if q_lower.contains(label_core) || label_core.contains(q_lower) {
            best = best.max(0.82);
        } else if label_core.len() <= q_lower.len() + 2 {
            // Slight preference for concise action labels (静音 over 取消静音).
            best = best.max(0.74);
        }
    }
    best
}
