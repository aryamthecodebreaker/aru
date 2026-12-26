//! Reading a mailbox bit by bit, when Google limits how much may be read a
//! minute or the line drops: how many emails to take, and when to go on.

use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use super::BATCH;
use crate::google::gmail;

/// Fewest emails taken a minute once Google has refused some. A new Google
/// project may read about 100 a minute; the rest is room for the Inbox.
const SLICE: usize = 75;
const MINUTE: Duration = Duration::from_secs(60);

/// A mailbox that wasn't read to the end: when to go on, and how many emails
/// to take. Lives until the end is reached or Aru quits.
#[derive(Clone, Copy)]
pub struct Pace {
    next: Instant,
    wait: Duration,
    pub slice: usize,
}

static PACE: LazyLock<Mutex<HashMap<String, Pace>>> = LazyLock::new(Mutex::default);

pub fn of(account: &str) -> Option<Pace> {
    PACE.lock().ok()?.get(account).copied()
}

pub fn set(account: &str, to: Option<Pace>) {
    if let Ok(mut p) = PACE.lock() {
        match to {
            Some(to) => p.insert(account.to_string(), to),
            None => p.remove(account),
        };
    }
}

/// Go on a minute after `started`, or later and later (up to the usual 20
/// minutes) while nothing gets through. Refused after `read` emails: take a
/// bit less than that from now on.
pub fn go_on(was: Option<Pace>, started: Instant, read: usize, refused: bool) -> Pace {
    let wait = match was {
        Some(p) if read == 0 => (p.wait * 2).min(20 * MINUTE),
        _ => MINUTE,
    };
    let slice = if refused { (read * 3 / 4).max(SLICE) } else { was.map_or(BATCH, |p| p.slice) };
    Pace { next: started + wait, wait, slice }
}

/// Should the background read this account's money mail now? `usual`: its 20
/// minutes are up.
pub fn due(account: &str, usual: bool) -> bool {
    let now = Instant::now();
    // The background looks every 20 s, not to the millisecond.
    let ready = of(account).map_or(usual, |p| p.next <= now + Duration::from_secs(2));
    ready && !crate::google::on_hold(account, now)
}

/// Google's limit, not a missing network.
pub fn refused(e: &str) -> bool {
    gmail::no_more_now(e) && !e.starts_with("offline:")
}

pub struct Read<T> {
    pub mails: Vec<T>,
    /// Some didn't load. Not marked seen: the next sync tries them again.
    pub failed: bool,
    /// Why the rest wasn't asked for: Google's limit, or no network.
    pub stopped: Option<String>,
}

/// Reads these emails, eight at a time, and stops asking at the first answer
/// that says there is no point in going on.
pub async fn read_mails<T, F: Future<Output = Result<T, String>>>(ids: Vec<String>, get: impl Fn(String) -> F) -> Read<T> {
    use futures_util::stream::{self, StreamExt};
    let (get, stop) = (&get, &AtomicBool::new(false));
    let mut answers = stream::iter(ids.into_iter().take_while(|_| !stop.load(Ordering::Relaxed)))
        .map(|id| async move {
            let r = get(id).await;
            if r.as_ref().is_err_and(|e| gmail::no_more_now(e)) {
                stop.store(true, Ordering::Relaxed);
            }
            r
        })
        .buffer_unordered(8);
    let mut out = Read { mails: vec![], failed: false, stopped: None };
    while let Some(r) = answers.next().await {
        match r {
            Ok(m) => out.mails.push(m),
            Err(e) => {
                out.failed = true;
                if gmail::no_more_now(&e) {
                    out.stopped.get_or_insert(e);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The background's 20 s looks at a mailbox of `total` emails, with a
    /// Google that allows `allowed` reads a minute (counted by the clock).
    /// Returns the seconds until all is read, and how many were asked for.
    async fn first_read(total: usize, allowed: usize) -> (u64, usize) {
        let (t0, asked) = (Instant::now(), std::cell::Cell::new(0));
        let (mut was, mut read): (Option<Pace>, usize) = (None, 0);
        for secs in (0..86_400).step_by(20) {
            let now = t0 + Duration::from_secs(secs);
            if !was.map_or(secs % 1200 == 0, |p| p.next <= now) {
                continue;
            }
            let most = was.map_or(BATCH, |p| p.slice).min(total - read);
            let before = asked.get();
            let got = read_mails(vec![String::new(); most], |_| {
                asked.set(asked.get() + 1);
                let ok = asked.get() - before <= allowed;
                async move { if ok { Ok(()) } else { Err("Google is rate-limiting requests; try again in a minute.".to_string()) } }
            })
            .await;
            read += got.mails.len();
            if read == total {
                return (secs, asked.get());
            }
            was = Some(go_on(was, now, got.mails.len(), got.stopped.is_some()));
        }
        panic!("{read} of {total} read in a day");
    }

    #[tokio::test]
    async fn a_year_of_mail_goes_on_every_minute_within_googles_limit() {
        // No limit: all in one go, as ever.
        assert_eq!(first_read(1500, usize::MAX).await, (0, 1500));
        // 100 a minute: 100, then 75 a minute; was 15 syncs 20 minutes apart.
        let (secs, asked) = first_read(1500, 100).await;
        assert!(secs <= 19 * 60 && asked <= 1510, "{secs} s, {asked} asked");
        // An older project's higher limit is used.
        let (secs, asked) = first_read(1500, 250).await;
        assert!(secs <= 7 * 60 && asked <= 1510, "{secs} s, {asked} asked");
    }

    #[tokio::test]
    async fn no_network_stops_a_sync_and_waits_grow() {
        let asked = std::cell::Cell::new(0);
        let got = read_mails(vec![String::new(); 1500], |_| {
            asked.set(asked.get() + 1);
            let r = if asked.get() > 300 { Err("offline: gone".to_string()) } else { Ok(()) };
            async move { r }
        })
        .await;
        assert!(got.failed && got.mails.len() == 300 && asked.get() <= 308, "{} asked", asked.get());
        // Not Google's limit, so no smaller helpings.
        let now = Instant::now();
        let mut p = go_on(None, now, 300, false);
        assert_eq!((p.slice, p.wait), (BATCH, MINUTE));
        // Nothing gets through any more: ever later, at last the usual 20 minutes.
        let waits: Vec<u64> = (0..6).map(|_| { p = go_on(Some(p), now, 0, true); p.wait.as_secs() / 60 }).collect();
        assert_eq!(waits, [2, 4, 8, 16, 20, 20]);
        assert_eq!(go_on(Some(p), now, 1, false).wait, MINUTE);
        // Only what is left to read goes on by itself; the rest keeps to its 20 minutes.
        assert!(!due("nobody@example.com", false) && due("nobody@example.com", true));
        set("late@example.com", Some(Pace { next: now + MINUTE, ..p }));
        assert!(!due("late@example.com", true));
        set("late@example.com", Some(Pace { next: now, ..p }));
        assert!(due("late@example.com", false));
        set("late@example.com", None);
    }
}
