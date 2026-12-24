//! Platform-free pieces: screen rectangles, edge wrapping, shortcut
//! parsing and the double-tap detector. Units are "global units": physical
//! pixels on Windows, points on macOS.

use serde::Serialize;
use std::time::{Duration, Instant};

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Mon {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// Global units per CSS pixel in the overlay (the scale factor on
    /// Windows, 1 on macOS where units are already points).
    pub unit: f64,
}

impl Mon {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// Index of the screen holding a point, or the nearest one.
pub fn mon_at(mons: &[Mon], x: i32, y: i32) -> Option<usize> {
    if let Some(i) = mons.iter().position(|m| m.contains(x, y)) {
        return Some(i);
    }
    let dist = |m: &Mon| {
        let dx = (m.x - x).max(0).max(x - (m.x + m.w - 1));
        let dy = (m.y - y).max(0).max(y - (m.y + m.h - 1));
        dx as i64 * dx as i64 + dy as i64 * dy as i64
    };
    (0..mons.len()).min_by_key(|&i| dist(&mons[i]))
}

/// One side of a window being resized by `by`: its new start and size. The
/// other side stays where it is, also once the window can't get any smaller.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn drag_edge(from: i32, to: i32, first: bool, by: i32, min: i32) -> (i32, i32) {
    if first {
        let size = (to - from - by).max(min);
        (to - size, size)
    } else {
        (from, (to - from + by).max(min))
    }
}

/// Where the cursor should jump when it is pressed against an outer edge
/// of the desktop: the opposite outer edge, on whichever screen is there.
/// `None` when it is not on an outer edge.
pub fn wrap(mons: &[Mon], x: i32, y: i32) -> Option<(i32, i32)> {
    let i = mon_at(mons, x, y)?;
    let m = mons[i];
    let free = |px: i32, py: i32| !mons.iter().any(|o| o.contains(px, py));
    let (left, right, top, bottom) = (m.x, m.x + m.w - 1, m.y, m.y + m.h - 1);
    if x <= left && free(left - 1, y) {
        // Rightmost screen that spans this height, else this one.
        let t = mons.iter().filter(|o| y >= o.y && y < o.y + o.h).max_by_key(|o| o.x + o.w).copied().unwrap_or(m);
        return Some((t.x + t.w - 2, y));
    }
    if x >= right && free(right + 1, y) {
        let t = mons.iter().filter(|o| y >= o.y && y < o.y + o.h).min_by_key(|o| o.x).copied().unwrap_or(m);
        return Some((t.x + 1, y));
    }
    if y <= top && free(x, top - 1) {
        let t = mons.iter().filter(|o| x >= o.x && x < o.x + o.w).max_by_key(|o| o.y + o.h).copied().unwrap_or(m);
        return Some((x, t.y + t.h - 2));
    }
    if y >= bottom && free(x, bottom + 1) {
        let t = mons.iter().filter(|o| x >= o.x && x < o.x + o.w).min_by_key(|o| o.y).copied().unwrap_or(m);
        return Some((x, t.y + 1));
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Upper-case letter or digit.
    pub key: char,
}

/// "win+alt+m", "Ctrl + Alt + Z". Needs at least one of Ctrl, Alt, Win and
/// exactly one letter or digit.
pub fn parse_shortcut(s: &str) -> Option<Shortcut> {
    let mut k = Shortcut::default();
    let mut key = None;
    for part in s.to_lowercase().split('+').map(str::trim) {
        match part {
            "ctrl" | "control" => k.ctrl = true,
            "alt" | "option" | "opt" => k.alt = true,
            "shift" => k.shift = true,
            "win" | "super" | "meta" | "cmd" | "command" => k.win = true,
            p if p.chars().count() == 1 && p.chars().all(|c| c.is_ascii_alphanumeric()) => {
                if key.is_some() {
                    return None;
                }
                key = p.chars().next().map(|c| c.to_ascii_uppercase());
            }
            _ => return None,
        }
    }
    k.key = key?;
    (k.ctrl || k.alt || k.win).then_some(k)
}

/// Spots one press of a key with nothing else pressed meanwhile.
#[derive(Default)]
pub struct Tap {
    down_at: Option<Instant>,
    spoiled: bool,
}

impl Tap {
    /// Nothing else is pressed with it, so a slow press is meant just as much.
    const LONGEST: Duration = Duration::from_secs(1);

    pub fn idle(&self) -> bool {
        self.down_at.is_none()
    }

    /// Feed the key's state and whether any other key is held; true when a
    /// tap ends.
    pub fn feed(&mut self, down: bool, other: bool, now: Instant) -> bool {
        match (self.down_at, down) {
            (None, true) => {
                self.down_at = Some(now);
                self.spoiled = other;
                false
            }
            (Some(_), true) => {
                self.spoiled |= other;
                false
            }
            (Some(at), false) => {
                self.down_at = None;
                !self.spoiled && !other && now.duration_since(at) <= Self::LONGEST
            }
            (None, false) => false,
        }
    }
}

/// Spots two quick taps of a key with nothing else pressed in between.
#[derive(Default)]
pub struct DoubleTap {
    down_at: Option<Instant>,
    spoiled: bool,
    last_tap: Option<Instant>,
}

impl DoubleTap {
    const TAP: Duration = Duration::from_millis(300);
    const GAP: Duration = Duration::from_millis(450);

    /// Between taps: whether another key is held makes no difference now.
    pub fn idle(&self) -> bool {
        self.down_at.is_none() && self.last_tap.is_none()
    }

    /// Feed the key's state and whether any other key is held; true on the
    /// second tap.
    pub fn feed(&mut self, down: bool, other: bool, now: Instant) -> bool {
        match (self.down_at, down) {
            (None, true) => {
                self.down_at = Some(now);
                self.spoiled = other;
                if self.last_tap.is_some_and(|t| now.duration_since(t) > Self::GAP) {
                    self.last_tap = None;
                }
                false
            }
            (Some(_), true) => {
                self.spoiled |= other;
                false
            }
            (Some(at), false) => {
                self.down_at = None;
                let tap = !self.spoiled && !other && now.duration_since(at) <= Self::TAP;
                if !tap {
                    self.last_tap = None;
                    return false;
                }
                if self.last_tap.take().is_some_and(|t| now.duration_since(t) <= Self::GAP) {
                    return true;
                }
                self.last_tap = Some(now);
                false
            }
            (None, false) => {
                if other || self.last_tap.is_some_and(|t| now.duration_since(t) > Self::GAP) {
                    self.last_tap = None;
                }
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(x: i32, y: i32, w: i32, h: i32) -> Mon {
        Mon { x, y, w, h, unit: 1.0 }
    }

    #[test]
    fn wraps_on_one_screen() {
        let s = [m(0, 0, 1920, 1080)];
        assert_eq!(wrap(&s, 0, 500), Some((1918, 500)));
        assert_eq!(wrap(&s, 1919, 500), Some((1, 500)));
        assert_eq!(wrap(&s, 800, 0), Some((800, 1078)));
        assert_eq!(wrap(&s, 800, 1079), Some((800, 1)));
        assert_eq!(wrap(&s, 800, 500), None);
    }

    #[test]
    fn wraps_across_two_screens_but_not_between_them() {
        let s = [m(0, 0, 1920, 1080), m(1920, 0, 2560, 1440)];
        // The shared edge is not an outer edge.
        assert_eq!(wrap(&s, 1919, 500), None);
        assert_eq!(wrap(&s, 1920, 500), None);
        // Far right wraps to the far left.
        assert_eq!(wrap(&s, 4479, 500), Some((1, 500)));
        assert_eq!(wrap(&s, 0, 500), Some((4478, 500)));
        // Below the short screen's bottom only the tall one spans.
        assert_eq!(wrap(&s, 4479, 1300), Some((1921, 1300)));
        assert_eq!(mon_at(&s, 5000, 10), Some(1));
    }

    #[test]
    fn shortcuts_parse() {
        assert_eq!(parse_shortcut("win+alt+m"), Some(Shortcut { win: true, alt: true, key: 'M', ..Default::default() }));
        assert_eq!(parse_shortcut("Ctrl + Option + 3"), Some(Shortcut { ctrl: true, alt: true, key: '3', ..Default::default() }));
        assert_eq!(parse_shortcut("shift+m"), None);
        assert_eq!(parse_shortcut("alt+m+n"), None);
        assert_eq!(parse_shortcut("alt"), None);
        assert_eq!(parse_shortcut("off"), None);
    }

    #[test]
    fn resizing_keeps_the_other_side_still() {
        assert_eq!(drag_edge(100, 500, true, 50, 120), (150, 350));
        assert_eq!(drag_edge(100, 500, false, 50, 120), (100, 450));
        // Past the smallest size the window stops; it doesn't slide along.
        assert_eq!(drag_edge(100, 500, true, 390, 120), (380, 120));
        assert_eq!(drag_edge(100, 500, false, -390, 120), (100, 120));
    }

    #[test]
    fn one_tap_alone() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut t = Tap::default();
        assert!(!t.feed(true, false, ms(0)));
        assert!(t.feed(false, false, ms(90)));
        assert!(t.idle() && !t.feed(false, false, ms(100)));
        // A capital letter, also when Shift comes up before the letter does.
        t.feed(true, false, ms(200));
        t.feed(true, true, ms(240));
        assert!(!t.feed(false, false, ms(280)));
        t.feed(true, false, ms(400));
        assert!(!t.feed(false, true, ms(440)));
        // A slow press counts; holding it for something else doesn't.
        t.feed(true, false, ms(600));
        assert!(t.feed(false, false, ms(1300)));
        t.feed(true, false, ms(2000));
        assert!(!t.feed(false, false, ms(3200)));
    }

    #[test]
    fn double_tap() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut d = DoubleTap::default();
        assert!(!d.feed(true, false, ms(0)));
        assert!(!d.feed(false, false, ms(80)));
        assert!(!d.feed(true, false, ms(200)));
        assert!(d.feed(false, false, ms(260)));
        // Waiting for a second tap that never comes ends by itself.
        let mut d = DoubleTap::default();
        assert!(d.idle());
        d.feed(true, false, ms(0));
        d.feed(false, false, ms(80));
        d.feed(false, false, ms(300));
        assert!(!d.idle());
        d.feed(false, false, ms(600));
        assert!(d.idle());
        // Ctrl+C then Ctrl+V is not a double tap.
        let mut d = DoubleTap::default();
        d.feed(true, false, ms(0));
        d.feed(true, true, ms(40));
        d.feed(false, false, ms(90));
        d.feed(true, false, ms(200));
        d.feed(true, true, ms(240));
        assert!(!d.feed(false, false, ms(280)));
        // Too slow.
        let mut d = DoubleTap::default();
        d.feed(true, false, ms(0));
        d.feed(false, false, ms(50));
        d.feed(true, false, ms(900));
        assert!(!d.feed(false, false, ms(950)));
    }
}
