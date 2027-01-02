//! Background work: clipboard, media, screen time, timers, hydration,
//! agent alerts (fast local polls on threads) and Google sync (async).

use std::collections::HashSet;
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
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
            let st = app.state::<AppState>();
            let off = !collecting(&app, "screentime", "screentime_pause_until") || !features::on(&app, features::SCREENTIME) || screentime::idle_secs() > 120;
            let Some(exe) = (if off { None } else { screentime::foreground_app() }) else {
                // Away, paused or off: nothing is left waiting.
                return commands::write_screentime(&st);
            };
            let day = chrono::Local::now().format("%Y-%m-%d").to_string();
            let due = screentime::HELD.lock().is_ok_and(|mut held| held.count(&day, &exe, screentime::TICK_SECS));
            if due {
                commands::write_screentime(&st);
            }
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
            let now = chrono::Utc::now().timestamp_millis();
            if st.timers.lock().is_ok_and(|t| t.due(now)) {
                let pomo = commands::pomodoro(&st);
                let done = st.timers.lock().map(|mut t| t.tick(now, pomo)).unwrap_or_default();
                for t in &done {
                    let (title, body) = match t.kind.as_str() {
                        "focus" => ("Focus done".to_string(), format!("Take a {} minute break", pomo.break_ms / 60_000)),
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

    // Google: unread counts + upcoming events (2 min), meeting alerts (20 s),
    // money sync (20 min) with "money received" alerts.
    {
        // The user's own events need no network: there before the notch first asks.
        commands::refresh_my_events_cache(&app.state::<AppState>());
        // The notch says when the computer is back online (data.tsx).
        let news: Arc<News> = Arc::default();
        let heard = news.clone();
        app.listen("net:online", move |_| {
            heard.online.fetch_add(1, Ordering::Relaxed);
        });
        let heard = news.clone();
        app.listen("accounts:changed", move |_| heard.accounts_changed());
        let heard = news.clone();
        app.listen("settings:changed", move |e| {
            if e.payload().contains(commands::SHARED_CALENDARS) {
                heard.accounts_changed();
            }
        });
        let alerted: Arc<Mutex<HashSet<String>>> = Arc::default();
        let (a, al) = (app.clone(), alerted.clone());
        let mail = Job::new("mail and money", move |t| mail_and_money(a.clone(), t, al.clone()));
        let (a, al) = (app.clone(), alerted.clone());
        let calendar = Job::new("calendar", move |t| calendar_turn(a.clone(), t, al.clone()));
        let app = app.clone();
        tauri::async_runtime::spawn(google_loop(mail, calendar, news, move || meeting_alerts(app.clone(), alerted.clone())));
    }
}

const TICK: Duration = Duration::from_secs(20);
/// Pauses before asking again when a round first finds no network. After
/// these it is one round per normal wait (2 min) again.
const QUICK: [u64; 4] = [2, 5, 10, 20];
/// The most rounds a job may add in an hour, on a line that comes and goes.
const EARLY_PER_HOUR: usize = 20;

/// What the loop below hears from the rest of Aru.
#[derive(Default)]
struct News {
    /// How often the computer has come back online.
    online: AtomicU64,
    /// How often an account was added, signed in again or removed.
    accounts: AtomicU64,
    wake: tokio::sync::Notify,
}

impl News {
    /// Someone who just signed in is looking at the calendar: ask it now,
    /// not when its two minutes are up.
    fn accounts_changed(&self) {
        self.accounts.fetch_add(1, Ordering::Relaxed);
        self.wake.notify_one();
    }
}

/// Every 20 s, and when the accounts change: start mail (then money) and the
/// calendars if they aren't still busy, then look for meetings to alert about.
/// A mail server that never answers holds up neither the calendars nor an alert.
async fn google_loop<M, C, A>(mut mail: Job<M>, mut calendar: Job<C>, news: Arc<News>, alerts: impl Fn() -> A)
where
    M: Future<Output = Round> + Send + 'static,
    C: Future<Output = Round> + Send + 'static,
    A: Future<Output = ()> + Send + 'static,
{
    let mut first = true;
    loop {
        let heard = news.online.load(Ordering::Relaxed);
        // The notch asks for the unread mail of a changed account itself.
        mail.tick(heard, 0).await;
        calendar.tick(heard, news.accounts.load(Ordering::Relaxed)).await;
        if std::mem::take(&mut first) {
            // Until the notch has loaded, an alert would go nowhere.
            tokio::time::sleep(Duration::from_secs(8)).await;
        } else {
            // Normally the calendars answer at once, and alerts go by what they say now.
            calendar.settle(Duration::from_secs(5)).await;
        }
        if tokio::spawn(alerts()).await.is_err() {
            crate::life::log("meeting alerts failed; continuing");
        }
        let _ = tokio::time::timeout(TICK, news.wake.notified()).await;
    }
}

/// What a job does this tick. `ask`: its two minutes are up, or the accounts
/// changed. `quick`: how many times it may ask again soon if there is no network.
#[derive(Clone, Copy)]
struct Turn {
    tick: u64,
    ask: bool,
    quick: usize,
}

/// How a turn went: was there no network (None: it didn't ask), and how many
/// extra times it asked.
struct Round {
    offline: Option<bool>,
    early: usize,
}

/// Work started from the tick, one at a time. Each turn is its own task, so a
/// panic in one (a malformed email, an odd calendar) is logged and the loop
/// carries on, like the thread loops above.
struct Job<F> {
    name: &'static str,
    start: Box<dyn Fn(Turn) -> F + Send>,
    running: Option<tokio::task::JoinHandle<Round>>,
    tick: u64,
    offline: bool,
    heard: u64,
    accounts: u64,
    early: Vec<tokio::time::Instant>,
}

impl<F: Future<Output = Round> + Send + 'static> Job<F> {
    fn new(name: &'static str, start: impl Fn(Turn) -> F + Send + 'static) -> Self {
        Job { name, start: Box::new(start), running: None, tick: 0, offline: false, heard: 0, accounts: 0, early: vec![] }
    }

    /// Give a running turn this long to end, and note how it went.
    async fn settle(&mut self, wait: Duration) {
        let Some(running) = &mut self.running else { return };
        let Ok(done) = tokio::time::timeout(wait, running).await else { return };
        self.running = None;
        match done {
            Ok(r) => {
                self.offline = r.offline.unwrap_or(self.offline);
                self.early.extend(std::iter::repeat_n(tokio::time::Instant::now(), r.early));
            }
            Err(_) => {
                self.offline = false;
                crate::life::log(&format!("{} background turn failed; continuing", self.name));
            }
        }
    }

    /// Start the next turn, unless the last one is still going.
    /// `heard`: how often the computer has come back online, `accounts`: how
    /// often the accounts have changed.
    async fn tick(&mut self, heard: u64, accounts: u64) {
        self.settle(Duration::ZERO).await;
        if self.running.is_some() {
            return;
        }
        self.early.retain(|t| t.elapsed() < Duration::from_secs(3600));
        let left = EARLY_PER_HOUR.saturating_sub(self.early.len());
        let due = self.tick.is_multiple_of(6) || accounts != self.accounts;
        let early = !due && self.offline && heard != self.heard && left > 0;
        if early {
            self.early.push(tokio::time::Instant::now());
        }
        let ask = due || early;
        if ask {
            self.heard = heard;
            self.accounts = accounts;
        }
        let quick = if self.offline { 0 } else { left.min(QUICK.len()) };
        self.running = Some(tokio::spawn((self.start)(Turn { tick: self.tick, ask, quick })));
        self.tick += 1;
    }
}

/// Runs `round` if it's time, and a few more times soon after while there is
/// no network (it answers false).
async fn ask<F: Future<Output = bool>>(turn: Turn, round: impl Fn() -> F) -> Round {
    let mut early = 0;
    if !turn.ask {
        return Round { offline: None, early };
    }
    loop {
        let offline = !round().await;
        if !offline || early >= turn.quick {
            return Round { offline: Some(offline), early };
        }
        tokio::time::sleep(Duration::from_secs(QUICK[early])).await;
        early += 1;
    }
}

async fn mail_and_money(app: AppHandle, turn: Turn, alerted: Arc<Mutex<HashSet<String>>>) -> Round {
    let round = ask(turn, || mail_round(app.clone())).await;
    money_round(app, turn.tick, alerted).await;
    round
}

async fn calendar_turn(app: AppHandle, turn: Turn, alerted: Arc<Mutex<HashSet<String>>>) -> Round {
    ask(turn, || calendar_round(app.clone(), alerted.clone())).await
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
        let (mut events, status) = commands::merge_refresh(&c.events, page, &still, &signed_out, hidden_n, now);
        // Switched off while Google was answering, or Google couldn't be asked.
        let shared = setting(&app, commands::SHARED_CALENDARS).as_deref() == Some("true");
        events.retain(|e| shared || !e.shared);
        c.events = events;
        c.cal_status = status;
    }
    let _ = app.emit("calendar:changed", ());
    answered
}

async fn money_round(app: AppHandle, tick: u64, alerted: Arc<Mutex<HashSet<String>>>) {
    let st = app.state::<AppState>();
    // A newly added account is read right away instead of within 20 minutes
    // (once: a failed first read waits for the next round).
    let first_read = commands::money_accounts(&st)
        .iter()
        .any(|a| setting(&app, &money::synced_key(a)).is_none() && alerted.lock().is_ok_and(|mut s| s.insert(format!("money:{a}"))));
    // A mailbox Google only lets out bit by bit goes on every minute.
    let due: Vec<String> = commands::money_accounts(&st).into_iter().filter(|a| money::pace::due(a, tick % 60 == 3 || first_read)).collect();
    if !due.is_empty() && features::on(&app, features::MONEY) {
        // Alert on what this sync stored for the first time, not on a window
        // of recent rows (a burst of expenses could push a deposit out of it).
        let now = chrono::Utc::now().timestamp();
        for a in due {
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
}

async fn meeting_alerts(app: AppHandle, alerted: Arc<Mutex<HashSet<String>>>) {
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
}

#[cfg(test)]
mod tests {
    use super::*;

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

    const HOUR: u64 = 3600;
    type Log = Arc<Mutex<Vec<u64>>>;

    /// Runs the real loop on a simulated clock. `up(s)`: is there a network
    /// in second `s`; an answer or refusal takes `slow` seconds. Returns when
    /// mail and the calendars were asked, and when alerts were looked for.
    async fn simulate(secs: u64, slow: u64, up: fn(u64) -> bool, online_every: Option<u64>) -> (Vec<u64>, Vec<u64>, Vec<u64>) {
        let t0 = tokio::time::Instant::now();
        let logs: [Log; 3] = Default::default();
        let job = |name, log: &Log| {
            let (log, busy) = (log.clone(), Arc::new(AtomicU64::new(0)));
            Job::new(name, move |t| {
                let (log, busy) = (log.clone(), busy.clone());
                async move {
                    assert_eq!(busy.fetch_add(1, Ordering::SeqCst), 0, "two {name} turns at once");
                    let round = ask(t, || async {
                        log.lock().unwrap().push(t0.elapsed().as_secs());
                        tokio::time::sleep(Duration::from_secs(slow)).await;
                        up(t0.elapsed().as_secs())
                    })
                    .await;
                    busy.fetch_sub(1, Ordering::SeqCst);
                    round
                }
            })
        };
        let news: Arc<News> = Arc::default();
        let looked = logs[2].clone();
        let main = tokio::spawn(google_loop(job("mail", &logs[0]), job("calendar", &logs[1]), news.clone(), move || {
            looked.lock().unwrap().push(t0.elapsed().as_secs());
            std::future::ready(())
        }));
        if let Some(every) = online_every {
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(every)).await;
                    news.online.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
        tokio::time::sleep(Duration::from_secs(secs)).await;
        assert!(!main.is_finished());
        main.abort();
        let [m, c, a] = logs.map(|l| l.lock().unwrap().clone());
        (m, c, a)
    }

    #[tokio::test(start_paused = true)]
    async fn a_network_that_comes_late_is_noticed_in_seconds() {
        let (mail, cal, _) = simulate(100, 0, |s| s >= 5, None).await;
        assert_eq!((mail, cal), (vec![0, 2, 7], vec![0, 2, 7]));
        // Later than the quick tries: the next tick after "online".
        let (mail, ..) = simulate(110, 0, |s| s >= 50, Some(50)).await;
        assert!(mail.len() == 6 && (50..=70).contains(mail.last().unwrap()), "{mail:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn signing_in_asks_the_calendar_at_once() {
        let t0 = tokio::time::Instant::now();
        let asked: Log = Arc::default();
        let log = asked.clone();
        let calendar = Job::new("calendar", move |t| {
            if t.ask {
                log.lock().unwrap().push(t0.elapsed().as_secs());
            }
            std::future::ready(Round { offline: Some(false), early: 0 })
        });
        let mail = Job::new("mail", |_| std::future::ready(Round { offline: None, early: 0 }));
        let news: Arc<News> = Arc::default();
        let main = tokio::spawn(google_loop(mail, calendar, news.clone(), || std::future::ready(())));
        tokio::time::sleep(Duration::from_secs(45)).await;
        news.accounts_changed();
        tokio::time::sleep(Duration::from_secs(60)).await;
        main.abort();
        assert_eq!(*asked.lock().unwrap(), [0, 45]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_bad_line_costs_at_most_twenty_more_rounds_an_hour() {
        let normal = simulate(6 * HOUR, 0, |_| true, Some(30)).await.0.len();
        assert_eq!(normal, 180);
        // Offline for six hours: only the first four extra.
        assert!(simulate(6 * HOUR, 0, |_| false, None).await.0.len() <= normal + 4);
        // Coming and going, with every round failing, or every other minute.
        for up in [|_| false, |s| s / 60 % 2 == 0, |s| s / 150 % 2 == 0] {
            let (mail, cal, _) = simulate(6 * HOUR, 0, up, Some(30)).await;
            for asked in [mail, cal] {
                let busiest = asked.iter().map(|t| asked.iter().filter(|x| (*t..*t + HOUR).contains(*x)).count()).max().unwrap();
                assert!(busiest <= 30 + EARLY_PER_HOUR + 1, "{busiest} in an hour");
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_silent_network_holds_up_no_alert() {
        // Each round waits out 75 s; simulate() fails if two ever overlap.
        let (mail, _, alerts) = simulate(HOUR, 75, |_| false, Some(30)).await;
        assert!(mail.len() < 40, "{}", mail.len());
        assert!(alerts[0] <= 8 && alerts.windows(2).all(|w| w[1] - w[0] <= 28), "{alerts:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_panic_in_one_stops_nobody() {
        let count: [Arc<AtomicU64>; 3] = Default::default();
        let [m, c, a] = count.clone();
        let mail = Job::new("mail", move |t| {
            m.fetch_add(1, Ordering::SeqCst);
            async move {
                assert!(t.tick % 2 == 1, "a malformed email");
                Round { offline: None, early: 0 }
            }
        });
        let calendar = Job::new("calendar", move |_| {
            c.fetch_add(1, Ordering::SeqCst);
            std::future::pending()
        });
        let main = tokio::spawn(google_loop(mail, calendar, Arc::default(), move || {
            let n = a.fetch_add(1, Ordering::SeqCst);
            async move { assert!(n % 2 == 1, "an odd event") }
        }));
        tokio::time::sleep(Duration::from_secs(600)).await;
        main.abort();
        let [m, c, a] = count.map(|n| n.load(Ordering::SeqCst));
        assert!(m > 20 && c == 1 && a > 20, "{m} {c} {a}");
    }

    #[test]
    fn money_format() {
        assert_eq!(super::rupees(75_000, "INR"), "₹750");
        assert_eq!(super::rupees(47_082, "INR"), "₹470.82");
        assert_eq!(super::rupees(2_000, "USD"), "$20");
        assert_eq!(super::rupees(2_050, "CAD"), "CAD 20.50");
    }
}
