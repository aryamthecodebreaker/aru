//! Timers and Pomodoro, owned by Rust so they keep running when the notch
//! is closed. Times are wall-clock epochs, so sleep or lag can't drift them.
//!
//! They also survive a restart (an update installing while you're away, a
//! crash, or quitting Aru): every change is checkpointed to the settings
//! table and restored before the timer loop starts. Quitting doesn't cancel
//! a timer; the Cancel button does. A timer that ran out while Aru was
//! closed gives one quiet summary on the next start, never a burst of
//! replayed alerts.

use serde::{Deserialize, Serialize};

/// Settings key holding the checkpoint.
pub const CHECKPOINT_KEY: &str = "timers.state";
const CHECKPOINT_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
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

#[derive(Serialize, Deserialize)]
struct Checkpoint {
    v: u32,
    timers: Vec<Timer>,
}

/// What came back after a restart.
#[derive(Debug, Default, PartialEq)]
pub struct Restored {
    pub timers: Timers,
    /// Timers that ran out while Aru wasn't running (labels).
    pub missed: Vec<String>,
}

impl std::fmt::Debug for Timers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Timers")
            .field("list", &self.list)
            .field("next_id", &self.next_id)
            .finish()
    }
}

impl PartialEq for Timers {
    fn eq(&self, o: &Self) -> bool {
        self.list == o.list && self.next_id == o.next_id
    }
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

    /// Any timer counting down (not paused).
    pub fn running(&self) -> bool {
        self.list.iter().any(|t| t.ends_at.is_some())
    }

    /// The checkpoint to save after every change (not every tick: deadlines
    /// are absolute, so nothing changes between transitions).
    pub fn checkpoint(&self) -> String {
        serde_json::to_string(&Checkpoint {
            v: CHECKPOINT_VERSION,
            timers: self.list.clone(),
        })
        .unwrap_or_default()
    }

    /// Bring timers back after a restart. Running timers keep their original
    /// deadline and paused ones their remaining time. One that ran out while
    /// Aru was closed is reported once in `missed`: a plain timer goes away;
    /// a Pomodoro waits, paused at the start of a fresh focus block, instead
    /// of replaying every phase it missed. Err on a checkpoint this version
    /// can't read, so the caller can start clean.
    pub fn restore(json: &str, now: i64) -> Result<Restored, String> {
        let cp: Checkpoint =
            serde_json::from_str(json).map_err(|e| format!("unreadable timer checkpoint: {e}"))?;
        if cp.v != CHECKPOINT_VERSION {
            return Err(format!("timer checkpoint version {} not supported", cp.v));
        }
        let mut out = Restored::default();
        for mut t in cp.timers {
            if t.ends_at.is_none() && t.paused_left.is_none() {
                continue;
            }
            out.timers.next_id = out.timers.next_id.max(t.id);
            match t.ends_at {
                Some(end) if end <= now => {
                    out.missed.push(t.label.clone());
                    if t.kind == "focus" || t.kind == "break" {
                        t.kind = "focus".into();
                        t.duration_ms = FOCUS_MS;
                        t.ends_at = None;
                        t.paused_left = Some(FOCUS_MS);
                        out.timers.list.push(t);
                    }
                }
                _ => out.timers.list.push(t),
            }
        }
        Ok(out)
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
    fn five_minutes_left_resumes_the_original_deadline() {
        let mut ts = Timers::default();
        ts.start("Focus", "focus", FOCUS_MS, 0);
        let cp = ts.checkpoint();
        let r = Timers::restore(&cp, FOCUS_MS - 5 * 60_000).unwrap();
        assert_eq!(r.timers.list[0].ends_at, Some(FOCUS_MS));
        assert!(r.missed.is_empty());
    }

    #[test]
    fn paused_stays_paused() {
        let mut ts = Timers::default();
        let t = ts.start("tea", "timer", 10 * 60_000, 0);
        ts.pause(t.id, 10 * 60_000 - 260_000);
        let r = Timers::restore(&ts.checkpoint(), 99 * 60_000).unwrap();
        assert_eq!(r.timers.list[0].paused_left, Some(260_000));
        assert_eq!(r.timers.list[0].ends_at, None);
    }

    #[test]
    fn several_phases_elapsed_gives_one_summary() {
        let mut ts = Timers::default();
        ts.start("Focus", "focus", FOCUS_MS, 0);
        ts.start("Tea", "timer", 60_000, 0);
        let mut r = Timers::restore(&ts.checkpoint(), 3 * 3_600_000).unwrap();
        assert_eq!(r.missed, vec!["Focus", "Tea"]);
        // The Pomodoro waits for you; the plain timer is gone.
        assert_eq!(r.timers.list.len(), 1);
        assert_eq!(r.timers.list[0].paused_left, Some(FOCUS_MS));
        // Nothing replays: the next tick finishes nothing.
        assert!(r.timers.tick(3 * 3_600_000 + 1).is_empty());
        // A restore of the saved state after that reports nothing again.
        assert!(Timers::restore(&r.timers.checkpoint(), 4 * 3_600_000)
            .unwrap()
            .missed
            .is_empty());
    }

    #[test]
    fn new_ids_go_above_restored_ones() {
        let mut ts = Timers::default();
        for _ in 0..3 {
            ts.start("x", "timer", 60_000, 0);
        }
        let mut r = Timers::restore(&ts.checkpoint(), 1).unwrap().timers;
        assert_eq!(r.start("y", "timer", 1, 1).id, 4);
    }

    #[test]
    fn unreadable_checkpoint_is_an_error() {
        assert!(Timers::restore("{not json", 0).is_err());
        assert!(Timers::restore(r#"{"v":99,"timers":[]}"#, 0).is_err());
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
