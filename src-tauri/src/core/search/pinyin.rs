//! Chinese → pinyin helpers for SearchIndex / semantic lexical features.
//!
//! Uses the [`pinyin`](https://crates.io/crates/pinyin) crate (mozillazg/rust-pinyin)
//! with only the `plain` feature for a compact dependency. Initials are computed
//! once when indexing fields (not on every query).

use pinyin::ToPinyin;

/// Build a compact initials string for mixed CJK/ASCII input.
///
/// - ASCII alphanumerics are kept (lowercased).
/// - Each Hanzi contributes its default-reading pinyin first letter (tone stripped).
/// - Characters without pinyin data are skipped.
///
/// Examples: 「常用网址」→ `cywz`，「清理缓存」→ `qlhc`，「AI 工具」→ `aigj`.
pub fn initials(normalized: &str) -> Option<String> {
    let mut out = String::new();
    for c in normalized.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            continue;
        }
        if let Some(py) = c.to_pinyin() {
            let letter = py.first_letter();
            if let Some(ch) = letter.chars().next() {
                out.push(ch.to_ascii_lowercase());
            }
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Full plain pinyin (no tones, no spaces) for mixed CJK/ASCII — e.g. 「静音」→ `jingyin`.
/// Useful so typed romanization can hit indexed fields without relying only on initials.
pub fn plain(normalized: &str) -> Option<String> {
    let mut out = String::new();
    for c in normalized.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            continue;
        }
        if let Some(py) = c.to_pinyin() {
            out.push_str(py.plain());
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mute_initials() {
        assert_eq!(initials("静音").as_deref(), Some("jy"));
    }

    #[test]
    fn common_tool_labels() {
        assert_eq!(initials("常用网址").as_deref(), Some("cywz"));
        assert_eq!(initials("清理缓存").as_deref(), Some("qlhc"));
        assert_eq!(initials("打开哔哩哔哩").as_deref(), Some("dkblbl"));
        assert_eq!(initials("AI 工具").as_deref(), Some("aigj"));
        assert_eq!(initials("系统工具").as_deref(), Some("xtgj"));
    }

    #[test]
    fn mixed_ascii_digits_and_skip_unknown() {
        assert_eq!(initials("GitHub链接").as_deref(), Some("githublj"));
        assert_eq!(initials("v2工具").as_deref(), Some("v2gj"));
        // Punctuation / emoji have no pinyin → skipped; alnum kept.
        assert_eq!(initials("你好🎉world").as_deref(), Some("nhworld"));
        assert_eq!(initials("!!!").as_deref(), None);
        assert_eq!(initials("").as_deref(), None);
        assert_eq!(initials("   ").as_deref(), None);
    }

    #[test]
    fn plain_full_syllables() {
        assert_eq!(plain("静音").as_deref(), Some("jingyin"));
        assert_eq!(plain("清理缓存").as_deref(), Some("qinglihuancun"));
        assert!(plain("AI工具").as_deref().unwrap().starts_with("ai"));
    }
}
