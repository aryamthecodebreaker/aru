//! Accent keys: hold a letter, tap Space, pick an accented version.
//! The table is keyed by the key's plain character.

/// Accented choices for a key, in the order the picker shows them.
pub fn for_key(key: char, upper: bool) -> Vec<String> {
    let list: &[&str] = match key {
        'a' => &["à", "á", "â", "ä", "ã", "å", "æ", "ā", "ă", "ą", "ª"],
        'c' => &["ç", "ć", "č", "ĉ", "ċ", "©"],
        'd' => &["ď", "đ", "ð"],
        'e' => &["è", "é", "ê", "ë", "ē", "ė", "ę", "ě", "€"],
        'g' => &["ğ", "ĝ", "ġ", "ģ"],
        'h' => &["ĥ", "ħ"],
        'i' => &["ì", "í", "î", "ï", "ī", "į", "ı"],
        'j' => &["ĵ"],
        'k' => &["ķ"],
        'l' => &["ł", "ľ", "ĺ", "ļ"],
        'n' => &["ñ", "ń", "ň", "ņ"],
        'o' => &["ò", "ó", "ô", "ö", "õ", "ø", "ō", "ő", "œ", "º"],
        'r' => &["ř", "ŕ", "®"],
        's' => &["ß", "ś", "š", "ş", "ŝ", "§"],
        't' => &["ť", "ţ", "þ", "™"],
        'u' => &["ù", "ú", "û", "ü", "ū", "ů", "ű", "ų"],
        'w' => &["ŵ"],
        'y' => &["ý", "ÿ", "ŷ"],
        'z' => &["ź", "ż", "ž"],
        '1' => &["¡", "¹", "½", "¼"],
        '2' => &["²", "½"],
        '3' => &["³", "¾"],
        '4' => &["₹", "€", "£", "¥", "¢", "$"],
        '-' => &["–", "—", "−", "±"],
        '=' => &["≠", "≈", "≤", "≥", "±"],
        '.' => &["…", "·", "•"],
        '/' => &["¿", "÷"],
        '\'' => &["‘", "’", "“", "”", "«", "»"],
        '0' => &["°", "∅"],
        '8' => &["×", "∞"],
        _ => &[],
    };
    list.iter()
        .map(|s| {
            if !upper || !key.is_ascii_alphabetic() {
                return s.to_string();
            }
            // "ß".to_uppercase() is "SS"; the capital sharp s is its own letter.
            if *s == "ß" {
                return "ẞ".to_string();
            }
            let u = s.to_uppercase();
            if u.chars().count() == 1 {
                u
            } else {
                s.to_string()
            }
        })
        .collect()
}

/// The plain character for a Windows virtual-key code, if the picker has
/// choices for it.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn key_for_vk(vk: u32) -> Option<char> {
    let c = match vk {
        0x41..=0x5A => char::from_u32(vk + 32)?, // A–Z -> a–z
        0x30..=0x39 => char::from_u32(vk)?,      // 0–9
        0xBD => '-',
        0xBB => '=',
        0xBE => '.',
        0xBF => '/',
        0xDE => '\'',
        _ => return None,
    };
    (!for_key(c, false).is_empty()).then_some(c)
}

/// Move the highlight: forward wraps to the start, back wraps to the end.
pub fn step(idx: usize, len: usize, back: bool) -> usize {
    if len == 0 {
        return 0;
    }
    if back {
        (idx + len - 1) % len
    } else {
        (idx + 1) % len
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_have_choices_and_capitals() {
        assert_eq!(for_key('e', false)[1], "é");
        assert_eq!(for_key('e', true)[1], "É");
        assert_eq!(for_key('s', true)[0], "ẞ");
        // Symbols don't change with Shift.
        assert_eq!(for_key('4', true)[0], "₹");
        assert!(for_key('q', false).is_empty());
    }

    #[test]
    fn virtual_keys_map_to_characters() {
        assert_eq!(key_for_vk(0x41), Some('a'));
        assert_eq!(key_for_vk(0x51), None); // Q has no accents
        assert_eq!(key_for_vk(0xBD), Some('-'));
        assert_eq!(key_for_vk(0x20), None);
    }

    #[test]
    fn stepping_wraps_both_ways() {
        assert_eq!(step(0, 3, false), 1);
        assert_eq!(step(2, 3, false), 0);
        assert_eq!(step(0, 3, true), 2);
        assert_eq!(step(0, 0, true), 0);
    }
}
