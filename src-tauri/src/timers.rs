//! Timers and Pomodoro, owned by Rust so they keep running when the notch
//! is closed. Times are wall-clock epochs, so sleep or lag can't drift them.

use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Timer {
    pub id: u64,
    pub label: String,
    /// "timer" | "focus" | "break"
    pub kind: String,
    pub duration_ms: i64,
    /// Epoch ms when it ends (while running).
    pub ends_at: Option<i64>,
    /// Remaining ms (while paused).
    pub paused_left: Option<i64>,
    /// Pomodoro cycles finished in this run.
    pub cycles: u32,
}

#[derive(Default)]
pub struct Timers {
    pub list: Vec<Timer>,
    next_id: u64,
}

pub const FOCUS_MS: i64 = 25 * 60_000;
pub const BREAK_MS: i64 = 5 * 60_000;

impl Timers {
    pub fn start(&mut self, label: &str, kind: &str, duration_ms: i64, now: i64) -> Timer {
        self.next_id += 1;
        let t = Timer {
            id: self.next_id,
            label: label.to_string(),
            kind: kind.to_string(),
            duration_ms,
            ends_at: Some(now + duration_ms),
            paused_left: None,
            cycles: 0,
        };
        self.list.push(t.clone());
        t
    }

    pub fn pause(&mut self, id: u64, now: i64) {
        if let Some(t) = self.list.iter_mut().find(|t| t.id == id) {
            if let Some(end) = t.ends_at.take() {
                t.paused_left = Some((end - now).max(0));
            }
        }
    }

    pub fn resume(&mut self, id: u64, now: i64) {
        if let Some(t) = self.list.iter_mut().find(|t| t.id == id) {
            if let Some(left) = t.paused_left.take() {
                t.ends_at = Some(now + left);
            }
        }
    }

    pub fn cancel(&mut self, id: u64) {
        self.list.retain(|t| t.id != id);
    }

    /// Advance time. Returns timers that just finished. Finished plain timers
    /// are removed; Pomodoro flips focus <-> break and keeps going.
    pub fn tick(&mut self, now: i64) -> Vec<Timer> {
        let mut done = vec![];
        let mut keep = vec![];
        for mut t in self.list.drain(..) {
            match t.ends_at {
                Some(end) if end <= now => {
                    done.push(t.clone());
                    match t.kind.as_str() {
                        "focus" => {
                            t.cycles += 1;
                            t.kind = "break".into();
                            t.duration_ms = BREAK_MS;
                            t.ends_at = Some(now + BREAK_MS);
                            keep.push(t);
                        }
                        "break" => {
                            t.kind = "focus".into();
                            t.duration_ms = FOCUS_MS;
                            t.ends_at = Some(now + FOCUS_MS);
                            keep.push(t);
                        }
                        _ => {}
                    }
                }
                _ => keep.push(t),
            }
        }
        self.list = keep;
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_timer_finishes_and_goes_away() {
        let mut ts = Timers::default();
        let t = ts.start("tea", "timer", 1_000, 0);
        assert!(ts.tick(999).is_empty());
        let done = ts.tick(1_000);
        assert_eq!(done[0].id, t.id);
        assert!(ts.list.is_empty());
    }

    #[test]
    fn pause_resume_keeps_remaining() {
        let mut ts = Timers::default();
        let t = ts.start("x", "timer", 10_000, 0);
        ts.pause(t.id, 4_000);
        assert!(ts.tick(50_000).is_empty());
        ts.resume(t.id, 50_000);
        assert_eq!(ts.list[0].ends_at, Some(56_000));
    }

    #[test]
    fn pomodoro_cycles() {
        let mut ts = Timers::default();
        ts.start("Focus", "focus", FOCUS_MS, 0);
        ts.tick(FOCUS_MS);
        assert_eq!(ts.list[0].kind, "break");
        assert_eq!(ts.list[0].cycles, 1);
        ts.tick(FOCUS_MS + BREAK_MS);
        assert_eq!(ts.list[0].kind, "focus");
    }
}
