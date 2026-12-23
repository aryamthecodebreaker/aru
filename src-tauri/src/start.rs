//! How long Aru took to start, step by step, as one line in aru.log:
//!
//! `started in 1180 ms: process 45, notch window 820, setup 60, page drawn 255`
//!
//! Starting mostly happens at sign-in with nobody watching, so a slow start
//! on someone's PC can only be seen after the fact.

use std::sync::Mutex;
use std::time::{Duration, Instant};

struct Steps {
    last: Instant,
    total: Duration,
    done: Vec<(&'static str, Duration)>,
}

/// None before `begin`, and again once the line is written.
static STEPS: Mutex<Option<Steps>> = Mutex::new(None);

/// Called first thing. What went before (Windows loading and checking the
/// program) is read from the time the process was made.
pub fn begin() {
    let before = since_process_start().unwrap_or_default();
    *STEPS.lock().unwrap_or_else(|e| e.into_inner()) = Some(Steps { last: Instant::now(), total: before, done: vec![("process", before)] });
}

/// The step that just ended.
pub fn mark(step: &'static str) {
    if let Some(s) = STEPS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let took = s.last.elapsed();
        s.last = Instant::now();
        s.total += took;
        s.done.push((step, took));
    }
}

/// The last step: writes the line, once. A page loaded again later adds nothing.
pub fn finish(step: &'static str) {
    mark(step);
    if let Some(s) = STEPS.lock().unwrap_or_else(|e| e.into_inner()).take() {
        crate::life::log(&line(s.total, &s.done));
    }
}

fn line(total: Duration, steps: &[(&str, Duration)]) -> String {
    let each: Vec<String> = steps.iter().map(|(name, d)| format!("{name} {}", d.as_millis())).collect();
    format!("started in {} ms: {}", total.as_millis(), each.join(", "))
}

#[cfg(windows)]
fn since_process_start() -> Option<Duration> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    // 100 ns ticks.
    let ticks = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    let (mut made, mut a, mut b, mut c) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    // SAFETY: queries about this process that fill in local structs.
    let now = unsafe {
        GetProcessTimes(GetCurrentProcess(), &mut made, &mut a, &mut b, &mut c).ok()?;
        GetSystemTimeAsFileTime()
    };
    Some(Duration::from_nanos(ticks(now).checked_sub(ticks(made))? * 100))
}

#[cfg(not(windows))]
fn since_process_start() -> Option<Duration> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_with_every_step() {
        let ms = Duration::from_millis;
        assert_eq!(line(ms(1180), &[("process", ms(45)), ("notch window", ms(1135))]), "started in 1180 ms: process 45, notch window 1135");
    }

    #[test]
    fn written_once() {
        begin();
        mark("a");
        finish("b");
        mark("late");
        assert!(STEPS.lock().unwrap().is_none());
    }
}
