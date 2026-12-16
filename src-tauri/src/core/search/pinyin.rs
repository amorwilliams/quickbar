//! Best-effort pinyin initials for common Quickbar Chinese labels (no heavy crate).

/// Map a CJK character to its pinyin initial when known.
fn initial_of(c: char) -> Option<char> {
    const TABLE: &[(char, char)] = &[
        ('静', 'j'),
        ('音', 'y'),
        ('取', 'q'),
        ('消', 'x'),
        ('系', 'x'),
        ('统', 't'),
        ('工', 'g'),
        ('具', 'j'),
        ('链', 'l'),
        ('接', 'j'),
        ('打', 'd'),
        ('开', 'k'),
        ('终', 'z'),
        ('端', 'd'),
        ('活', 'h'),
        ('动', 'd'),
        ('监', 'j'),
        ('视', 's'),
        ('器', 'q'),
        ('创', 'c'),
        ('建', 'j'),
        ('历', 'l'),
        ('史', 's'),
        ('模', 'm'),
        ('型', 'x'),
        ('启', 'q'),
        ('停', 't'),
        ('止', 'z'),
        ('清', 'q'),
        ('理', 'l'),
        ('缓', 'h'),
        ('存', 'c'),
        ('帮', 'b'),
        ('我', 'w'),
        ('做', 'z'),
        ('一', 'y'),
        ('个', 'g'),
    ];
    TABLE.iter().find(|(ch, _)| *ch == c).map(|(_, i)| *i)
}

/// Build a compact initials string for mixed CJK/ASCII input.
pub fn initials(normalized: &str) -> Option<String> {
    let mut out = String::new();
    for c in normalized.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if let Some(i) = initial_of(c) {
            out.push(i);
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
}
