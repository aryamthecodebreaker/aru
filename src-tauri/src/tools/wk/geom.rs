//! Pure geometry shared by zones, app sets and mouse sharing, so the maths is
//! tested on every platform.

use serde::{Deserialize, Serialize};

/// A rectangle in physical screen pixels.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

/// A zone as fractions (0..1) of a screen's work area.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Zone {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The saved layout: zones are dropped when empty, out of range or tiny.
pub fn parse_zones(json: Option<&str>) -> Vec<Zone> {
    let raw: Vec<Zone> = json
        .and_then(|j| serde_json::from_str(j).ok())
        .unwrap_or_default();
    raw.into_iter()
        .filter(|z| [z.x, z.y, z.w, z.h].iter().all(|v| v.is_finite()))
        .filter(|z| {
            z.x >= -0.001
                && z.y >= -0.001
                && z.w >= 0.02
                && z.h >= 0.02
                && z.x + z.w <= 1.001
                && z.y + z.h <= 1.001
        })
        .take(16)
        .collect()
}

/// Where a zone lands on a work area, with `gap` pixels between zones and
/// half that at the screen edges.
pub fn zone_rect(z: &Zone, work: &Rect, gap: i32) -> Rect {
    let gap = gap.clamp(0, 64);
    let l = work.x + (z.x * work.w as f64).round() as i32;
    let t = work.y + (z.y * work.h as f64).round() as i32;
    let r = work.x + ((z.x + z.w) * work.w as f64).round() as i32;
    let b = work.y + ((z.y + z.h) * work.h as f64).round() as i32;
    let half = gap / 2;
    let (l, t, r, b) = (l + half, t + half, r - (gap - half), b - (gap - half));
    Rect {
        x: l,
        y: t,
        w: (r - l).max(50),
        h: (b - t).max(50),
    }
}

/// The zone under a point, preferring the smallest one when zones overlap.
pub fn zone_at(px: i32, py: i32, zones: &[Zone], work: &Rect) -> Option<usize> {
    zones
        .iter()
        .enumerate()
        .filter(|(_, z)| zone_rect(z, work, 0).contains(px, py))
        .min_by(|a, b| {
            (a.1.w * a.1.h)
                .partial_cmp(&(b.1.w * b.1.h))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(i, _)| i)
}

/// The next zone for "move right / left", wrapping round.
pub fn step_zone(cur: Option<usize>, n: usize, forward: bool) -> Option<usize> {
    if n == 0 {
        return None;
    }
    Some(match (cur, forward) {
        (None, true) => 0,
        (None, false) => n - 1,
        (Some(c), true) => (c + 1) % n,
        (Some(c), false) => (c + n - 1) % n,
    })
}

/// Grow a window rect so that its visible frame (without the invisible
/// resize borders Windows 10/11 adds) fills `target`.
pub fn with_borders(target: &Rect, outer: &Rect, visible: &Rect) -> Rect {
    let (l, t) = (visible.x - outer.x, visible.y - outer.y);
    let (r, b) = (
        outer.right() - visible.right(),
        outer.bottom() - visible.bottom(),
    );
    let ok = |v: i32| (0..=24).contains(&v);
    if !(ok(l) && ok(t) && ok(r) && ok(b)) {
        return *target;
    }
    Rect {
        x: target.x - l,
        y: target.y - t,
        w: target.w + l + r,
        h: target.h + t + b,
    }
}

/// Which screen holds the most of a rect, by index; first screen when none.
pub fn best_screen(r: &Rect, screens: &[Rect]) -> usize {
    let overlap = |s: &Rect| {
        let w = (r.right().min(s.right()) - r.x.max(s.x)).max(0) as i64;
        let h = (r.bottom().min(s.bottom()) - r.y.max(s.y)).max(0) as i64;
        w * h
    };
    let mut best = 0;
    let mut most = -1i64;
    for (i, s) in screens.iter().enumerate() {
        let o = overlap(s);
        if o > most {
            most = o;
            best = i;
        }
    }
    best
}

/// Put a saved window rect back on screen: when the screen it was on is gone,
/// keep its size and centre it on the nearest one that is left.
pub fn fit_rect(r: &Rect, screens: &[Rect]) -> Rect {
    if screens.is_empty() {
        return *r;
    }
    let s = screens[best_screen(r, screens)];
    let visible = r.right().min(s.right()) - r.x.max(s.x) > 80
        && r.bottom().min(s.bottom()) - r.y.max(s.y) > 40;
    if visible {
        return *r;
    }
    let w = r.w.min(s.w);
    let h = r.h.min(s.h);
    Rect {
        x: s.x + (s.w - w) / 2,
        y: s.y + (s.h - h) / 2,
        w,
        h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Rect = Rect {
        x: 0,
        y: 0,
        w: 1920,
        h: 1040,
    };

    #[test]
    fn halves_with_a_gap() {
        let l = Zone {
            x: 0.0,
            y: 0.0,
            w: 0.5,
            h: 1.0,
        };
        let r = Zone {
            x: 0.5,
            y: 0.0,
            w: 0.5,
            h: 1.0,
        };
        assert_eq!(
            zone_rect(&l, &WORK, 0),
            Rect {
                x: 0,
                y: 0,
                w: 960,
                h: 1040
            }
        );
        assert_eq!(
            zone_rect(&r, &WORK, 0),
            Rect {
                x: 960,
                y: 0,
                w: 960,
                h: 1040
            }
        );
        let lg = zone_rect(&l, &WORK, 8);
        let rg = zone_rect(&r, &WORK, 8);
        assert_eq!(
            lg,
            Rect {
                x: 4,
                y: 4,
                w: 952,
                h: 1032
            }
        );
        assert_eq!(rg.x - lg.right(), 8);
    }

    #[test]
    fn zones_on_a_second_screen() {
        let second = Rect {
            x: -1280,
            y: 200,
            w: 1280,
            h: 1024,
        };
        let z = Zone {
            x: 0.5,
            y: 0.5,
            w: 0.5,
            h: 0.5,
        };
        assert_eq!(
            zone_rect(&z, &second, 0),
            Rect {
                x: -640,
                y: 712,
                w: 640,
                h: 512
            }
        );
    }

    #[test]
    fn picks_the_zone_under_the_pointer() {
        let zones = vec![
            Zone {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            },
            Zone {
                x: 0.0,
                y: 0.0,
                w: 0.5,
                h: 0.5,
            },
            Zone {
                x: 0.5,
                y: 0.0,
                w: 0.5,
                h: 1.0,
            },
        ];
        assert_eq!(zone_at(100, 100, &zones, &WORK), Some(1));
        assert_eq!(zone_at(100, 900, &zones, &WORK), Some(0));
        assert_eq!(zone_at(1500, 900, &zones, &WORK), Some(2));
        assert_eq!(zone_at(5000, 900, &zones, &WORK), None);
    }

    #[test]
    fn cleans_saved_zones() {
        let j = r#"[{"x":0,"y":0,"w":0.5,"h":1},{"x":0.9,"y":0,"w":0.5,"h":1},{"x":0,"y":0,"w":0.001,"h":1}]"#;
        assert_eq!(parse_zones(Some(j)).len(), 1);
        assert!(parse_zones(Some("junk")).is_empty());
        assert!(parse_zones(None).is_empty());
    }

    #[test]
    fn steps_round_the_zones() {
        assert_eq!(step_zone(None, 3, true), Some(0));
        assert_eq!(step_zone(None, 3, false), Some(2));
        assert_eq!(step_zone(Some(2), 3, true), Some(0));
        assert_eq!(step_zone(Some(0), 3, false), Some(2));
        assert_eq!(step_zone(Some(0), 0, false), None);
    }

    #[test]
    fn adds_the_invisible_borders() {
        let target = Rect {
            x: 0,
            y: 0,
            w: 960,
            h: 1040,
        };
        let outer = Rect {
            x: 100,
            y: 100,
            w: 816,
            h: 639,
        };
        let visible = Rect {
            x: 107,
            y: 100,
            w: 802,
            h: 632,
        };
        assert_eq!(
            with_borders(&target, &outer, &visible),
            Rect {
                x: -7,
                y: 0,
                w: 974,
                h: 1047
            }
        );
        // Nonsense frames are ignored.
        let odd = Rect {
            x: 400,
            y: 100,
            w: 10,
            h: 10,
        };
        assert_eq!(with_borders(&target, &outer, &odd), target);
    }

    #[test]
    fn puts_lost_windows_back_on_screen() {
        let screens = [Rect {
            x: 0,
            y: 0,
            w: 1920,
            h: 1040,
        }];
        let ok = Rect {
            x: 100,
            y: 100,
            w: 800,
            h: 600,
        };
        assert_eq!(fit_rect(&ok, &screens), ok);
        let gone = Rect {
            x: 2500,
            y: 100,
            w: 800,
            h: 600,
        };
        assert_eq!(
            fit_rect(&gone, &screens),
            Rect {
                x: 560,
                y: 220,
                w: 800,
                h: 600
            }
        );
        let huge = Rect {
            x: 4000,
            y: 0,
            w: 3000,
            h: 2000,
        };
        assert_eq!(
            fit_rect(&huge, &screens),
            Rect {
                x: 0,
                y: 0,
                w: 1920,
                h: 1040
            }
        );
    }

    #[test]
    fn best_screen_by_overlap() {
        let screens = [
            Rect {
                x: 0,
                y: 0,
                w: 1920,
                h: 1080,
            },
            Rect {
                x: 1920,
                y: 0,
                w: 1920,
                h: 1080,
            },
        ];
        assert_eq!(
            best_screen(
                &Rect {
                    x: 1800,
                    y: 0,
                    w: 400,
                    h: 300
                },
                &screens
            ),
            1
        );
        assert_eq!(
            best_screen(
                &Rect {
                    x: 10,
                    y: 0,
                    w: 400,
                    h: 300
                },
                &screens
            ),
            0
        );
    }
}
