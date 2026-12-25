//! Background work: clipboard, media, screen time, timers, hydration,
//! agent alerts (fast local polls on threads) and Google sync (async).

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Listener, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::notch::alert;
use crate::system::{clipboard, media, screentime};
use crate::{commands, db, features, money, usage, AppState};

fn setting(app: &AppHandle, key: &str) -> Option<String> {
    let st = app.state::<AppState>();
    let db = st.db.lock().ok()?;
    db::get_setting(&db, key)
}

fn flag(app: &AppHandle, key: &str, default: bool) -> bool {
    match setting(app, key).as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => default,
    }
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Clipboard history / screen time may collect now (Off and Pause honoured).
fn collecting(app: &AppHandle, mode_key: &str, pause_key: &str) -> bool {
    clipboard::collecting(setting(app, mode_key).as_deref(), setting(app, pause_key).as_deref(), now_ms())
}

fn spawn_loop(name: &'static str, every: Duration, mut f: impl FnMut() + Send + 'static) {
    spawn_paced(name, every, move || {
        f();
        every
    });
}

/// A loop whose ticks say how long to wait for the next one, so it can look
/// less often while there's nothing to see. `every` is the wait after a panic.
fn spawn_paced(name: &'static str, every: Duration, mut f: impl FnMut() -> Duration + Send + 'static) {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || loop {
            let mut wait = every;
            // A panic in one tick is logged and the loop carries on.
            crate::life::guarded(|| wait = f());
            std::thread::sleep(wait);
        })
        .expect("spawn background thread");
}

/// How long until the next look at what's playing. Asking costs the most on
/// Linux and macOS, where it can mean starting a small program.
fn media_wait(playing: bool, idle_secs: u64) -> Duration {
    match (playing, idle_secs) {
        (true, _) => Duration::from_secs(1),
        // Nobody at the computer to press Play.
        (_, 60..) => Duration::from_secs(5),
        _ => Duration::from_secs(2),
    }
}

fn rupees(minor: i64, currency: &str) -> String {
    let sym = match currency {
        "INR" => "₹",
        "USD" => "$",
        "EUR" => "€",
        "GBP" => "£",
        code => &format!("{code} "),
    };
    if minor % 100 == 0 {
        format!("{sym}{}", minor / 100)
    } else {
        format!("{sym}{}.{:02}", minor / 100, (minor % 100).abs())
    }
}

pub fn start(app: &AppHandle) {
    // Clipboard history + clean links.
    {
        let app = app.clone();
        #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
        let mut last_seq = clipboard::native::sequence();
        spawn_loop("aru-clipboard", Duration::from_millis(600), move || {
            #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
            {
                let seq = clipboard::native::sequence();
                if seq == last_seq {
                    return;
                }
                last_seq = seq;
                // Off or paused: don't read the copy at all (no history, no
                // link cleaning). The baseline above has already moved on,
                // so nothing copied during a pause is picked up later.
                if !collecting(&app, "clipboard_history", "clipboard_pause_until") || !features::on(&app, features::CLIPBOARD) {
                    return;
                }
                let Some(text) = clipboard::native::read_text() else { return };
                if flag(&app, "clean_links", false) {
                    if let Some(clean) = clipboard::clean_url(&text) {
                        if clipboard::native::write_text(&clean).is_ok() {
                            last_seq = clipboard::native::sequence();
                            alert(&app, "links", "Link cleaned", "Tracking removed from the copied link", None);
                        }
                        let st = app.state::<AppState>();
                        if let Ok(db) = st.db.lock() {
                            let _ = clipboard::remember(&db, &clean);
                        }
                        let _ = app.emit("clipboard:changed", ());
                        return;
                    }
                }
                let st = app.state::<AppState>();
                if let Ok(db) = st.db.lock() {
                    let _ = clipboard::remember(&db, &text);
                }
                let _ = app.emit("clipboard:changed", ());
            }
            #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
            let _ = &app;
        });
    }

    // Now playing: emit every change, pop the pill when the track changes.
    {
        let app = app.clone();
        let mut tracker = media::Tracker::default();
        let mut was_on = true;
        spawn_paced("aru-media", Duration::from_secs(1), move || {
            // Switched off in Settings: stop asking the OS what's playing,
            // and clear what the notch shows once.
            if !features::on(&app, features::MEDIA) {
                if std::mem::take(&mut was_on) {
                    tracker = media::Tracker::default();
                    if let Ok(mut m) = app.state::<AppState>().media.lock() {
                        *m = None;
                    }
                    let _ = app.emit("media:changed", Option::<media::NowPlaying>::None);
                }
                return Duration::from_secs(5);
            }
            was_on = true;
            let probe = media::now_playing(false);
            let playing = probe.as_ref().is_some_and(|n| n.playing);
            let read_at = chrono::Utc::now().timestamp_millis();
            let step = tracker.step(probe, || media::now_playing(true).and_then(|n| n.art), Instant::now());
            if let Some(mut np) = step.emit {
                if let Some(n) = np.as_mut() {
                    n.at_ms = Some(read_at);
                }
                let st = app.state::<AppState>();
                if let Ok(mut m) = st.media.lock() {
                    *m = np.clone();
                }
                let _ = app.emit("media:changed", &np);
            }
            if let Some(n) = step.alert {
                let body = if n.artist.is_empty() { n.app.clone() } else { n.artist.clone() };
                alert(&app, "media", n.title.clone(), body, n.art.clone());
            }
            media_wait(playing, if playing || cfg!(target_os = "linux") { 0 } else { screentime::idle_secs() })
        });
    }

    // Screen time.
    {
        let app = app.clone();
        spawn_loop("aru-screentime", Duration::from_secs(screentime::TICK_SECS as u64), move || {
            if !collecting(&app, "screentime", "screentime_pause_until") || !features::on(&app, features::SCREENTIME) || screentime::idle_secs() > 120 {
                return;
            }
            let Some(exe) = screentime::foreground_app() else { return };
            let day = chrono::Local::now().format("%Y-%m-%d").to_string();
            let st = app.state::<AppState>();
            if let Ok(db) = st.db.lock() {
                let _ = screentime::add(&db, &day, &exe, screentime::TICK_SECS);
            };
        });
    }

    // Timers + hydration.
    {
        let app = app.clone();
        let mut last_water = Instant::now();
        // Timers from before a restart (an update, a crash, a quit) first.
        // Ones that ran out meanwhile get one quiet note on the notch: no
        // system notification, no replayed alerts.
        let missed = commands::restore_timers(&app.state::<AppState>());
        if let Some(first) = missed.first() {
            let body = match missed.len() {
                1 => first.clone(),
                n => format!("{first} and {} more", n - 1),
            };
            // After the notch has loaded, or the note would go nowhere.
            let app = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(8));
                alert(&app, "timer", "Ended while Aru was closed", body, None);
            });
        }
        if !missed.is_empty() || app.state::<AppState>().timers.lock().is_ok_and(|t| !t.list.is_empty()) {
            let list = app.state::<AppState>().timers.lock().map(|t| t.list.clone()).unwrap_or_default();
            let _ = app.emit("timers:changed", &list);
        }
        spawn_paced("aru-timers", Duration::from_millis(500), move || {
            let st = app.state::<AppState>();
            let done = st.timers.lock().map(|mut t| t.tick(chrono::Utc::now().timestamp_millis())).unwrap_or_default();
            if !done.is_empty() {
                for t in &done {
                    let (title, body) = match t.kind.as_str() {
                        "focus" => ("Focus done".to_string(), "Take a 5 minute break".to_string()),
                        "break" => ("Break over".to_string(), "Back to focus".to_string()),
                        _ => ("Timer done".to_string(), t.label.clone()),
                    };
                    alert(&app, "timer", title.clone(), body.clone(), None);
                    // The notch rings and flashes (its own sound setting,
                    // apart from the alert switch). Only live finishes: a
                    // timer that ran out while Aru was closed stays quiet.
                    let _ = app.emit_to(crate::notch::LABEL, "timer:done", t);
                    if flag(&app, "alert.timer", true) {
                        let _ = app.notification().builder().title(title).body(body).show();
                    }
                }
                commands::save_timers(&st);
                let list = st.timers.lock().map(|t| t.list.clone()).unwrap_or_default();
                let _ = app.emit("timers:changed", &list);
            }
            if flag(&app, "hydration.on", false) {
                let mins: u64 = setting(&app, "hydration.minutes").and_then(|s| s.parse().ok()).unwrap_or(45).max(5);
                if last_water.elapsed() >= Duration::from_secs(mins * 60) {
                    last_water = Instant::now();
                    alert(&app, "hydration", "Drink some water", "Log it in the notch: Timers, then I drank", None);
                }
            } else {
                last_water = Instant::now();
            }
            // With no timer counting down there's only the water reminder.
            let running = st.timers.lock().map_or(true, |t| t.running());
            Duration::from_millis(if running { 500 } else { 1000 })
        });
    }

    // Codex finished a turn. (Claude Code reports through its hooks: agents.rs.)
    {
        let app = app.clone();
        let mut codex_since = chrono::Utc::now().timestamp();
        spawn_loop("aru-agents", Duration::from_secs(3), move || {
            if !features::on(&app, features::CODEX) {
                return;
            }
            let codex = usage::codex_completions_since(codex_since, chrono::Utc::now().timestamp());
            if let Some(&t) = codex.first() {
                codex_since = codex_since.max(t);
                alert(&app, "agent", "Codex finished", "Your Codex task is done", None);
            }
        });
    }

    // Claude Code activity index (reads only what's new in the logs).
    {
        let app = app.clone();
        spawn_loop("aru-claude-stats", Duration::from_secs(60), move || {
            if !features::on(&app, features::AI_USAGE) {
                return;
            }
            crate::claude_stats::index(&app.state::<AppState>().db);
        });
    }

    crate::system::controls::start_awake_thread();

    // An hourly health line in aru.log (memory, handles, the PC's commit),
    // so a slow leak or a starved PC can be seen after the fact.
    {
        let started = Instant::now();
        let mut first = true;
        spawn_loop("aru-health", Duration::from_secs(3600), move || {
            if std::mem::take(&mut first) {
                return;
            }
            crate::life::log(&crate::soak::health_line(started.elapsed().as_secs() / 60));
        });
    }

    // Google and other accounts: unread counts and upcoming events (2 min),
    // meeting alerts (20 s), money sync (20 min) with "money received" alerts.
    // Each is its own loop, so a mail server that never answers can't hold up
    // the calendar or an alert; a loop never overlaps itself.
    let alerted: Arc<Mutex<HashSet<String>>> = Arc::default();
    // The user's own events need no network: there before the notch first asks.
    commands::refresh_my_events_cache(&app.state::<AppState>());
    // The notch says when the computer is back online (data.tsx).
    let (back, online) = tokio::sync::watch::channel(());
    app.listen("net:online", move |_| {
        let _ = back.send(());
    });
    {
        let app = app.clone();
        tauri::async_runtime::spawn(keep_up("mail", SYNC_EVERY, online.clone(), move || mail_round(app.clone())));
    }
    {
        let (app, alerted) = (app.clone(), alerted.clone());
        tauri::async_runtime::spawn(keep_up("calendar", SYNC_EVERY, online.clone(), move || calendar_round(app.clone(), alerted.clone())));
    }
    {
        let (app, alerted) = (app.clone(), alerted.clone());
        let mut tick: u64 = 0;
        tauri::async_runtime::spawn(keep_up("money", TICK, online.clone(), move || {
            tick += 1;
            money_round(app.clone(), tick - 1, alerted.clone())
        }));
    }
    {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            // After the notch has loaded, or an alert would go nowhere.
            tokio::time::sleep(Duration::from_secs(8)).await;
            keep_up("meeting alerts", TICK, online, move || meeting_alerts(app.clone(), alerted.clone())).await;
        });
    }
}

const SYNC_EVERY: Duration = Duration::from_secs(120);
const TICK: Duration = Duration::from_secs(20);

/// How long to wait after `fails` rounds in a row found no network: 2, 5, 10,
/// 20, 40... seconds, never longer than the normal wait. Offline for hours is
/// then one try per normal wait.
fn retry_wait(fails: u32, every: Duration) -> Duration {
    let secs = match fails {
        0 => return every,
        1 => 2,
        2 => 5,
        n => 10 << (n - 3).min(16),
    };
    Duration::from_secs(secs).min(every)
}

/// Runs `round` for as long as Aru runs, `every` apart, and sooner after one
/// that found no network (it answers false). Each round is its own task, so a
/// panic in one (a malformed email, an odd calendar) is logged and the loop
/// carries on, like the thread loops above.
async fn keep_up<F>(name: &'static str, every: Duration, mut online: tokio::sync::watch::Receiver<()>, mut round: impl FnMut() -> F)
where
    F: std::future::Future<Output = bool> + Send + 'static,
{
    let mut fails = 0;
    loop {
        online.mark_unchanged();
        let ok = tauri::async_runtime::spawn(round()).await.unwrap_or_else(|_| {
            crate::life::log(&format!("{name} background round failed; continuing"));
            true
        });
        fails = if ok { 0 } else { fails + 1 };
        let wait = tokio::time::sleep(retry_wait(fails, every));
        if ok {
            wait.await;
            continue;
        }
        tokio::select! {
            _ = wait => {}
            Ok(()) = online.changed() => fails = 0,
        }
    }
}

/// True when none of the `asked` accounts answered because there is no network
/// (or it is silent). A refused password, a signed-out account or one server
/// out of several being down is no reason to ask everyone again early.
fn no_network(asked: usize, errors: &[&str]) -> bool {
    let unreachable = |e: &&str| e.starts_with("offline:") || e.starts_with("Could not reach ") || e.starts_with("Could not download the calendar") || e.ends_with("took too long to answer.");
    asked > 0 && errors.len() == asked && errors.iter().any(unreachable)
}

/// Unread counts for every account. False: there was no network.
async fn mail_round(app: AppHandle) -> bool {
    let st = app.state::<AppState>();
    if commands::list_accounts(&st).unwrap_or_default().is_empty() {
        return true;
    }
    let unread = commands::unread_all(&st).await;
    let _ = app.emit("mail:unread", &unread);
    let errors: Vec<&str> = unread.iter().filter_map(|u| u.error.as_deref()).collect();
    !no_network(unread.len(), &errors)
}

/// Upcoming events into the notch's cache. With no accounts the user's own
/// events (My events) still feed the notch and meeting alerts.
/// False: there was no network.
async fn calendar_round(app: AppHandle, alerted: Arc<Mutex<HashSet<String>>>) -> bool {
    let st = app.state::<AppState>();
    // Only accounts that have a calendar count: a mail-only account
    // isn't a calendar that failed.
    let with_cal = |a: &&commands::Account| a.kind == "google" || a.has_calendar;
    let visible_now = |app: &AppHandle| {
        let hidden: Vec<String> = setting(app, "calendar.hidden").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let accounts = commands::list_accounts(&app.state::<AppState>()).unwrap_or_default();
        let mut visible: Vec<String> = accounts.iter().filter(with_cal).filter(|a| !hidden.contains(&a.email) && !a.needs_auth).map(|a| a.email.clone()).collect();
        let signed_out: Vec<String> = accounts.iter().filter(with_cal).filter(|a| !hidden.contains(&a.email) && a.needs_auth).map(|a| a.email.clone()).collect();
        let hidden_n = accounts.iter().filter(with_cal).filter(|a| hidden.contains(&a.email)).count() + usize::from(hidden.iter().any(|h| h == crate::mycal::ACCOUNT));
        if !hidden.iter().any(|h| h == crate::mycal::ACCOUNT) {
            visible.push(crate::mycal::ACCOUNT.to_string());
        }
        (visible, signed_out, hidden_n)
    };
    let (visible, _, _) = visible_now(&app);
    let now = chrono::Utc::now().timestamp();
    let page = commands::events_for(&st, &visible, now - 3600, now + 7 * 86_400).await;
    let asked = visible.iter().filter(|a| *a != crate::mycal::ACCOUNT).count();
    let errors: Vec<&str> = page.errors.iter().filter(|(a, _)| *a != crate::mycal::CALENDAR).map(|(_, e)| e.as_str()).collect();
    let answered = !no_network(asked, &errors);
    // Accounts can be removed or hidden while the fetch was out: judge
    // the answer against the accounts as they are now.
    let (still, signed_out, hidden_n) = visible_now(&app);
    // Say once (per run of Aru) when Google signs an account out, so the
    // calendar doesn't just go quiet. The notch Calendar has the
    // one-click Sign in again.
    for a in &signed_out {
        let fresh = alerted.lock().is_ok_and(|mut s| s.insert(format!("signout:{a}")));
        if fresh {
            alert(&app, "meeting", "Google signed you out", format!("{a}: open Calendar on the notch and click Sign in again"), None);
        }
    }
    if let Ok(mut c) = st.cache.lock() {
        let (events, status) = commands::merge_refresh(&c.events, page, &still, &signed_out, hidden_n, now);
        c.events = events;
        c.cal_status = status;
    }
    let _ = app.emit("calendar:changed", ());
    answered
}

async fn money_round(app: AppHandle, tick: u64, alerted: Arc<Mutex<HashSet<String>>>) -> bool {
    let st = app.state::<AppState>();
    let accounts = commands::list_accounts(&st).unwrap_or_default();
    // A newly added account is read right away instead of within 20 minutes
    // (once: a failed first read waits for the next round).
    let first_read = commands::money_accounts(&st)
        .iter()
        .any(|a| setting(&app, &money::synced_key(a)).is_none() && alerted.lock().is_ok_and(|mut s| s.insert(format!("money:{a}"))));
    if (tick % 60 == 3 || first_read) && !accounts.is_empty() && features::on(&app, features::MONEY) {
        // Alert on what this sync stored for the first time, not on a window
        // of recent rows (a burst of expenses could push a deposit out of it).
        let now = chrono::Utc::now().timestamp();
        for a in commands::money_accounts(&st) {
            if let Ok(r) = money::sync(&st, &a).await {
                if r.complete {
                    // The Money page waits for this to say what it found.
                    let _ = app.emit("settings:changed", (money::synced_key(&a), now.to_string()));
                }
                let _ = app.emit("money:changed", ());
                for t in money::alert_worthy(&r.new_in, r.backfill, now) {
                    alert(&app, "money", format!("{} received", rupees(t.amount_minor, &t.currency)), format!("from {}", t.counterparty), None);
                }
            }
        }
    }
    true
}

async fn meeting_alerts(app: AppHandle, alerted: Arc<Mutex<HashSet<String>>>) -> bool {
    let st = app.state::<AppState>();
    let lead: i64 = setting(&app, "meeting.minutes").and_then(|s| s.parse().ok()).unwrap_or(5);
    let now = chrono::Utc::now().timestamp();
    let soon: Vec<_> = st
        .cache
        .lock()
        .map(|c| c.events.iter().filter(|e| !e.all_day && e.start > now && e.start - now <= lead * 60).cloned().collect())
        .unwrap_or_default();
    for e in soon {
        let fresh = alerted.lock().map(|mut a| {
            // Keep the set small: only meetings still ahead need remembering.
            if a.len() > 500 {
                a.clear();
            }
            a.insert(format!("{}:{}", e.id, e.start))
        });
        if fresh.unwrap_or(false) {
            let mins = ((e.start - now) as f64 / 60.0).ceil() as i64;
            alert(&app, "meeting", e.title.clone(), format!("Starts in {mins} min"), None);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn a_start_without_network_is_made_up_for_quickly_and_costs_little() {
        let mut waits = (1..).map(|n| retry_wait(n, SYNC_EVERY).as_secs());
        assert_eq!(waits.by_ref().take(7).collect::<Vec<_>>(), [2, 5, 10, 20, 40, 80, 120]);
        // Six hours offline: the six early tries, then one per normal wait.
        assert!(waits.take(200).all(|w| w == 120));
        assert_eq!(retry_wait(u32::MAX, SYNC_EVERY), SYNC_EVERY);
        assert_eq!(retry_wait(0, SYNC_EVERY), SYNC_EVERY);
    }

    #[test]
    fn only_a_missing_network_is_retried_early() {
        assert!(no_network(2, &["offline: dns", "SIGN_IN_AGAIN"]));
        assert!(no_network(1, &["Could not reach imap.example.com (refused). Check your connection, or the server under Advanced."]));
        assert!(no_network(1, &["imap.example.com took too long to answer."]));
        // One of three answered; a wrong password; nobody to ask.
        assert!(!no_network(3, &["offline: dns", "offline: dns"]));
        assert!(!no_network(1, &["The server refused this password."]));
        assert!(!no_network(1, &["Google is rate-limiting requests; try again in a minute."]));
        assert!(!no_network(0, &[]));
    }

    /// One loop stuck on a silent server leaves the others running, and never
    /// starts a second round of its own; coming back online ends a wait.
    #[tokio::test]
    async fn a_stuck_round_holds_up_nobody_else() {
        let (back, online) = tokio::sync::watch::channel(());
        let count = || Arc::new(AtomicUsize::new(0));
        let (stuck, free, offline) = (count(), count(), count());
        let (s, f, o) = (stuck.clone(), free.clone(), offline.clone());
        let loops = [
            tokio::spawn(keep_up("stuck", Duration::from_millis(5), online.clone(), move || {
                s.fetch_add(1, Ordering::SeqCst);
                std::future::pending()
            })),
            tokio::spawn(keep_up("free", Duration::from_millis(5), online.clone(), move || {
                f.fetch_add(1, Ordering::SeqCst);
                std::future::ready(true)
            })),
            tokio::spawn(keep_up("offline", SYNC_EVERY, online, move || {
                o.fetch_add(1, Ordering::SeqCst);
                std::future::ready(false)
            })),
        ];
        let wait_for = async |n: &AtomicUsize, at_least| {
            let seen = async {
                while n.load(Ordering::SeqCst) < at_least {
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            };
            tokio::time::timeout(Duration::from_secs(30), seen).await.expect("the round never ran");
        };
        wait_for(&free, 5).await;
        wait_for(&offline, 1).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!((stuck.load(Ordering::SeqCst), offline.load(Ordering::SeqCst)), (1, 1));
        back.send(()).unwrap();
        let asked = Instant::now();
        wait_for(&offline, 2).await;
        assert!(asked.elapsed() < Duration::from_millis(1500), "waited out the pause instead");
        loops.iter().for_each(|l| l.abort());
    }

    #[test]
    fn money_format() {
        assert_eq!(super::rupees(75_000, "INR"), "₹750");
        assert_eq!(super::rupees(47_082, "INR"), "₹470.82");
        assert_eq!(super::rupees(2_000, "USD"), "$20");
        assert_eq!(super::rupees(2_050, "CAD"), "CAD 20.50");
    }
}
