//! Lightweight create-intent heuristics (not a hard grammar).

/// True when the query looks like a natural-language "make me a tool" request.
pub fn looks_like_create_intent(query: &str) -> bool {
    let q = query.trim();
    if q.is_empty() {
        return false;
    }
    let lower = q.to_ascii_lowercase();
    const MARKERS: &[&str] = &[
        "创建",
        "新建",
        "帮我做",
        "帮我写",
        "帮我",
        "写一个",
        "做一个",
        "生成一个",
        "生成",
        "脚本",
        "转换",
        "清理",
        "make a",
        "create a",
        "write a",
        "build a",
        "script",
    ];
    if MARKERS.iter().any(|m| q.contains(m) || lower.contains(m)) {
        // Prefer create when paired with tool-ish nouns or long NL asks.
        if q.contains("工具")
            || lower.contains("tool")
            || q.contains("脚本")
            || lower.contains("script")
            || q.chars().count() >= 8
            || MARKERS.iter().any(|m| {
                ["创建", "新建", "帮我做", "写一个", "做一个", "生成一个", "make a", "create a"]
                    .contains(m)
                    && (q.contains(m) || lower.contains(m))
            })
        {
            return true;
        }
    }
    // Longer spaced / CJK NL without a short exact action token.
    if q.contains(char::is_whitespace) && q.chars().count() >= 6 {
        return true;
    }
    if q.chars().filter(|c| ('\u{4e00}'..='\u{9fff}').contains(c)).count() >= 6 {
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_create_phrases() {
        assert!(looks_like_create_intent("帮我做一个清理缓存的工具"));
        assert!(looks_like_create_intent("写一个转换脚本"));
        assert!(!looks_like_create_intent("静音"));
        assert!(!looks_like_create_intent("github"));
    }
}
