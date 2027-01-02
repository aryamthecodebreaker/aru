//! Sort names the way people read them: runs of digits compare by value
//! ("Lecture 2" before "Lecture 10"), letters ignore case and accents
//! ("Ärger" sits between "Apfel" and "Zoo"). Ties fall back to the plain
//! string order so the result is always stable.

use std::cmp::Ordering;
use std::iter::Peekable;

pub fn cmp(a: &str, b: &str) -> Ordering {
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => break,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let da = digits(&mut ai);
                let db = digits(&mut bi);
                let (ta, tb) = (da.trim_start_matches('0'), db.trim_start_matches('0'));
                match ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb)) {
                    Ordering::Equal => {}
                    other => return other,
                }
            }
            (Some(x), Some(y)) => match fold(x).cmp(&fold(y)) {
                Ordering::Equal => {
                    ai.next();
                    bi.next();
                }
                other => return other,
            },
        }
    }
    a.cmp(b)
}

fn digits<I: Iterator<Item = char>>(it: &mut Peekable<I>) -> String {
    let mut s = String::new();
    while let Some(c) = it.next_if(|c| c.is_ascii_digit()) {
        s.push(c);
    }
    s
}

/// Lower case, with the common accented Latin letters folded to their base.
fn fold(c: char) -> char {
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'ď' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
        'ğ' => 'g',
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'ı' => 'i',
        'ł' => 'l',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => 'o',
        'ř' => 'r',
        'ś' | 'š' | 'ş' => 's',
        'ť' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::cmp;
    use std::cmp::Ordering::*;

    #[test]
    fn numbers_compare_by_value_and_accents_by_letter() {
        assert_eq!(cmp("Lecture 2", "Lecture 10"), Less);
        assert_eq!(cmp("Lecture 010", "Lecture 9"), Greater);
        assert_eq!(cmp("Ärger", "Apfel"), Greater);
        assert_eq!(cmp("Ärger", "zoo"), Less);
        assert_eq!(cmp("Économie", "Ecole"), Greater);
        assert_eq!(cmp("apple", "Banana"), Less);
        assert_eq!(cmp("same", "same"), Equal);
    }
}
