//! Every command the UI can call. Thin wrappers over the feature modules.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::google::{calendar, gmail, oauth};
use crate::notch::{self, NotchState, Rect};
use crate::system::{audio, clipboard, color, controls, convert, devices, font, fx, media, procs, restart, running, screentime, startup_apps, stats, weather};
use crate::tools::mouse_helpers::kit::hotkeys;
use crate::{claude_stats, db, mail, money, mycal, timers::Timer, usage, vault, AppState};

type R<T> = Result<T, String>;

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn setting(state: &AppState, key: &str) -> Option<String> {
    state.db.lock().ok().and_then(|db| db::get_setting(&db, key))
}

fn sql<T>(r: rusqlite::Result<T>) -> R<T> {
    r.map_err(|e| e.to_string())
}

// ----------------------------------------------------------------- settings

#[tauri::command]
pub fn settings_all(state: State<AppState>) -> R<HashMap<String, String>> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    sql(db::all_settings(&db))
}

#[tauri::command]
pub fn settings_set(app: AppHandle, state: State<AppState>, key: String, value: String) -> R<()> {
    if key.is_empty() || key.len() > 100 || value.len() > 20_000 {
        return Err("invalid setting".into());
    }
    crate::picked::check_setting(&key, &value)?;
    {
        let db = state.db.lock().map_err(|_| "database busy")?;
        sql(db::set_setting(&db, &key, &value))?;
    }
    if key == crate::features::KEY {
        // Show or hide that app's sessions now, not at its next event.
        crate::agents::changed(&app);
    }
    if key == "notch.position" {
        // Picking a spot in Settings replaces a dragged one.
        {
            let db = state.db.lock().map_err(|_| "database busy")?;
            sql(db::set_setting(&db, "notch.x", ""))?;
        }
        let _ = app.emit("settings:changed", ("notch.x", ""));
        notch::place(&app)?;
    }
    if key == "notch.scale" || key == crate::screens::KEY {
        notch::place(&app)?;
    }
    if key == crate::share::KEY {
        crate::share::apply(&app);
    }
    if key.starts_with("snippets.") {
        apply_snippets(&state);
    }
    if key == "command.hotkey" {
        crate::launcher::reload_hotkey();
    }
    let _ = app.emit("settings:changed", (&key, &value));
    Ok(())
}

#[tauri::command]
pub fn waiting_alerts(state: State<NotchState>, clear: bool) -> Vec<notch::Alert> {
    let mut waiting = state.waiting.lock().unwrap_or_else(|e| e.into_inner());
    if clear {
        waiting.clear();
    }
    waiting.clone()
}

#[tauri::command(async)]
pub fn notch_shortcut(app: AppHandle, state: State<AppState>, value: String) -> R<()> {
    let key = hotkeys::Key::Hide.setting();
    hotkeys::change_hide_key(&value, || {
        let db = state.db.lock().map_err(|_| "database busy")?;
        sql(db::set_setting(&db, key, &value))
    })?;
    if value == "off" {
        notch::restore(&app);
    }
    let _ = app.emit("settings:changed", (key, &value));
    Ok(())
}

/// What Settings offers for the notch's screen and for screen sharing.
#[derive(Serialize)]
pub struct ScreensInfo {
    screens: Vec<crate::screens::Choice>,
    /// The id of the one the notch is on.
    current: Option<String>,
    /// The notch can move to whichever screen the pointer is on.
    follow_mouse: bool,
    /// Aru can keep itself out of a shared screen on this system.
    can_hide: bool,
    can_hide_key: bool,
    hide_key_active: bool,
    can_stay_over: bool,
}

#[tauri::command(async)]
pub fn screens_info(app: AppHandle) -> R<ScreensInfo> {
    let w = app.get_webview_window(notch::LABEL).ok_or("notch window missing")?;
    Ok(ScreensInfo {
        screens: crate::screens::choices(&crate::screens::list(&w)),
        current: notch::current_screen(&app),
        follow_mouse: crate::screens::can_follow_mouse(),
        can_hide: crate::share::supported(),
        can_stay_over: notch::can_stay_over(),
        can_hide_key: hotkeys::Key::Hide.available(),
        hide_key_active: hotkeys::active(hotkeys::Key::Hide),
    })
}

/// Hand the saved snippets to the keyboard hook (starts or stops it).
pub fn apply_snippets(state: &AppState) {
    crate::snippets::configure(setting(state, "snippets.items").as_deref(), setting(state, "snippets.on").as_deref());
}

/// Whether the system lets snippets work. `ask` brings up macOS's question.
#[tauri::command(async)]
pub fn snippets_access(ask: bool) -> bool {
    crate::snippets::access(ask)
}

#[tauri::command]
pub fn autostart_set(app: AppHandle, state: State<'_, AppState>, on: bool) -> R<()> {
    crate::startup::set(&app, on)?;
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db::set_setting(&db, "autostart.off", if on { "0" } else { "1" }).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn autostart_get(app: AppHandle) -> bool {
    crate::startup::enabled(&app)
}

#[tauri::command]
pub fn update_status(app: AppHandle) -> crate::updater::Status {
    crate::updater::status(&app)
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<crate::updater::Status, String> {
    crate::updater::check_now(app).await
}

/// Async on purpose, like every command here that can end up waiting for a
/// person: a password window for the update, or for a locked keyring. On the
/// main thread that wait froze Aru, and hang.rs ended it after a minute.
#[tauri::command(async)]
pub fn update_install(app: AppHandle) -> R<()> {
    crate::updater::install(&app)
}

// ----------------------------------------------------------------- accounts

#[derive(Serialize)]
pub struct Account {
    pub email: String,
    pub color: String,
    pub needs_auth: bool,
    pub calendar_default: bool,
    /// "google" (signed in through your own Google Cloud app) or "imap"
    /// (email + app password).
    pub kind: String,
    /// A calendar link is saved (app-password accounts).
    pub has_calendar: bool,
}

/// Can Google's sign-in page open straight away, or does this account (none
/// given: a new one) need its key made first?
#[tauri::command(async)]
pub fn google_client_ready(state: State<AppState>, email: Option<String>) -> bool {
    oauth::client_ready(&state, email.as_deref())
}

/// `shared`: the key from the seven-step guide, which any account may use.
#[tauri::command(async)]
pub fn google_client_save(id_or_json: String, secret: String, shared: bool) -> R<()> {
    oauth::save_client(&oauth::parse_client_input(&id_or_json, &secret)?, shared)
}

#[derive(Serialize)]
pub struct FoundKey {
    pub id: String,
    /// Its name in Downloads. None: it was copied.
    pub file: Option<String>,
}

/// The setup's last step: find the Google key file the user just downloaded
/// (client_secret_….json in Downloads) or the JSON they copied. Only says what
/// it found: it may be someone else's. `not`: keys they said no to.
#[tauri::command(async)]
pub fn google_client_find(state: State<AppState>, not: Vec<String>) -> Option<FoundKey> {
    let (c, file) = found_google_client(&state, &not)?;
    Some(FoundKey { id: c.id, file })
}

/// Save the key `google_client_find` told of, once the person said it's theirs.
#[tauri::command(async)]
pub fn google_client_use(state: State<AppState>, id: String, not: Vec<String>, shared: bool) -> R<()> {
    let (c, _) = found_google_client(&state, &not).filter(|(c, _)| c.id == id).ok_or("That key isn't there any more. Download it again.")?;
    oauth::save_client(&c, shared)
}

fn found_google_client(state: &AppState, not: &[String]) -> Option<(oauth::Client, Option<String>)> {
    let mut known = oauth::known_clients(state);
    known.extend_from_slice(not);
    match oauth::find_downloaded_client(&known) {
        Some((c, file)) => Some((c, Some(file))),
        None => copied_google_client().filter(|c| !known.contains(&c.id)).map(|c| (c, None)),
    }
}

/// Google's page to turn on Gmail and Calendar, when they're off for this
/// account's key. None when both work.
#[tauri::command]
pub async fn google_apis_off(state: State<'_, AppState>, email: String) -> R<Option<String>> {
    Ok(if crate::google::apis_off(&state, &email).await { oauth::enable_apis_url(&state, &email) } else { None })
}

/// A Google key JSON copied to the clipboard instead of downloaded.
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn copied_google_client() -> Option<oauth::Client> {
    let t = crate::system::clipboard::native::read_text()?;
    if !t.contains(".apps.googleusercontent.com") {
        return None;
    }
    oauth::parse_client_input(&t, "").ok()
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn copied_google_client() -> Option<oauth::Client> {
    None
}

pub fn list_accounts(state: &AppState) -> R<Vec<Account>> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    let mut default = db::get_setting(&db, "calendar.default").unwrap_or_default();
    // Repair a blank default left behind by older builds (remove the last
    // account, then add one back): the first account becomes the default.
    if default.is_empty() {
        if let Ok(first) = db.query_row("SELECT email FROM accounts ORDER BY added_at LIMIT 1", [], |r| r.get::<_, String>(0)) {
            let _ = db::set_setting(&db, "calendar.default", &first);
            default = first;
        }
    }
    let mut s = sql(db.prepare("SELECT email, color, needs_auth, kind FROM accounts ORDER BY added_at"))?;
    let rows = sql(s.query_map([], |r| {
        let email: String = r.get(0)?;
        Ok(Account {
            calendar_default: email == default,
            color: r.get(1)?,
            needs_auth: r.get::<_, i64>(2)? != 0,
            kind: r.get(3)?,
            has_calendar: false,
            email,
        })
    }))?;
    let mut out: Vec<Account> = sql(rows.collect())?;
    drop(s);
    drop(db);
    for a in &mut out {
        if a.kind == "imap" {
            a.has_calendar = mail::ical_url(&a.email).ok().flatten().is_some();
        }
    }
    Ok(out)
}

#[tauri::command(async)]
pub fn accounts_list(state: State<AppState>) -> R<Vec<Account>> {
    list_accounts(&state)
}

/// Open a web page or a file with the app the user has for it.
fn open_outside(app: &AppHandle, target: &str) -> R<()> {
    #[cfg(target_os = "linux")]
    {
        let _ = app;
        crate::system::linux::xdg_open(target)
    }
    #[cfg(not(target_os = "linux"))]
    {
        use tauri_plugin_opener::OpenerExt;
        let web = target.starts_with("https://") || target.starts_with("http://");
        let done = if web { app.opener().open_url(target, None::<&str>) } else { app.opener().open_path(target, None::<&str>) };
        done.map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub async fn account_add(app: AppHandle, state: State<'_, AppState>, hint: Option<String>, fresh: Option<bool>) -> R<String> {
    let opener = app.clone();
    let asker = app.clone();
    let mine = move |email: &str| crate::picked::is_mine(&asker, "account", email);
    let email = oauth::add_account(&state, |url| open_outside(&opener, url), mine, hint, fresh.unwrap_or(false)).await?;
    let _ = app.emit("accounts:changed", &email);
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_focus();
    }
    Ok(email)
}

/// Stop waiting for Google's page.
#[tauri::command]
pub fn account_add_cancel() {
    oauth::cancel_sign_ins();
}

/// Server and app-password page for a typed email (setup screen).
#[tauri::command]
pub async fn mail_guess(state: State<'_, AppState>, email: String) -> R<mail::Guess> {
    Ok(mail::guess_online(&state, &email).await)
}

/// Add an email + app-password account (no Google Cloud needed). The
/// password is checked against the server before anything is saved.
#[tauri::command]
pub async fn imap_account_add(
    app: AppHandle,
    state: State<'_, AppState>,
    email: String,
    password: String,
    host: Option<String>,
    port: Option<u16>,
    calendar: Option<String>,
) -> R<String> {
    if let Some(c) = &calendar {
        may_add_calendar(&app, &email, c).await?;
    }
    let asker = app.clone();
    let mine = move |email: &str| crate::picked::is_mine(&asker, "account", email);
    let email = mail::add_account(&state, &email, &password, host, port, calendar, mine).await?;
    let _ = app.emit("accounts:changed", &email);
    Ok(email)
}

/// A calendar link can say whose calendar it is, and that may not be the account's.
async fn may_add_calendar(app: &AppHandle, email: &str, url: &str) -> R<()> {
    let Some(whose) = mail::ical::owner(url).filter(|w| !w.eq_ignore_ascii_case(email.trim())) else { return Ok(()) };
    let app = app.clone();
    let yes = tokio::task::spawn_blocking(move || crate::picked::is_mine(&app, "calendar", &whose)).await.map_err(|e| e.to_string())?;
    if yes { Ok(()) } else { Err("That calendar wasn't added.".into()) }
}

/// Save (or clear with "") an account's private calendar link.
#[tauri::command]
pub async fn account_set_calendar(app: AppHandle, state: State<'_, AppState>, email: String, url: String) -> R<()> {
    may_add_calendar(&app, &email, &url).await?;
    mail::set_calendar(&state, &email, &url).await?;
    let _ = app.emit("accounts:changed", &email);
    let _ = app.emit("calendar:changed", ());
    Ok(())
}

/// The clipboard's text when it looks like an app password, so the setup
/// screen can fill it in as soon as it's copied. Nothing else is returned.
#[tauri::command]
pub fn clipboard_app_password() -> Option<String> {
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    {
        let t = crate::system::clipboard::native::read_text()?;
        mail::imap::looks_like_app_password(&t).then(|| t.trim().to_string())
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        None
    }
}

/// The clipboard's text when it's a calendar feed link (see
/// `ical::looks_like_calendar_link`), for the same fill-in-on-copy trick.
#[tauri::command]
pub fn clipboard_calendar_link() -> Option<String> {
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    {
        let t = crate::system::clipboard::native::read_text()?;
        mail::ical::looks_like_calendar_link(&t).then(|| t.trim().to_string())
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        None
    }
}

#[tauri::command(async)]
pub fn account_remove(app: AppHandle, state: State<AppState>, email: String) -> R<()> {
    // Whatever kind it is now: it may have had an app password before.
    mail::forget(&email);
    oauth::remove_account(&state, &email)?;
    if let Ok(mut c) = state.cache.lock() {
        c.mail.forget(&email);
    }
    let _ = app.emit("accounts:changed", &email);
    let _ = app.emit("money:changed", ());
    Ok(())
}

// --------------------------------------------------------------------- mail

#[derive(Serialize)]
pub struct MailPage {
    pub messages: Vec<gmail::MessageSummary>,
    pub pages: HashMap<String, String>,
    pub errors: HashMap<String, String>,
}

/// One page across one or more accounts, merged newest first. `pages` holds
/// each account's next-page token from the previous call ("load more").
/// Messages per account on one page of the Inbox.
const MAIL_PAGE: usize = 25;
/// A mail list slower than this goes in the log, so a report of slow mail can be traced.
const SLOW_MAIL: std::time::Duration = std::time::Duration::from_secs(3);

/// `limit`: messages per account when a few are enough (the notch shows six).
#[tauri::command]
pub async fn mail_list(state: State<'_, AppState>, accounts: Vec<String>, q: String, pages: HashMap<String, String>, limit: Option<usize>) -> R<MailPage> {
    use futures_util::future::join_all;
    let st: &AppState = &state;
    let max = limit.unwrap_or(MAIL_PAGE).clamp(1, MAIL_PAGE);
    let started = std::time::Instant::now();
    let asked = st.cache.lock().map(|mut c| c.mail.asked()).unwrap_or_default();
    let results = join_all(accounts.iter().map(|a| {
        let page = pages.get(a).cloned();
        let q = q.clone();
        async move {
            let r = match mail::imap_config_for(st, a) {
                Ok(Some(cfg)) => mail::imap::list(&cfg, a, &q, page.as_deref(), max).await,
                Ok(None) => gmail::list(st, a, &q, page.as_deref(), max).await,
                Err(e) => Err(e),
            };
            (a.clone(), r)
        }
    }))
    .await;
    let mut out = MailPage { messages: vec![], pages: HashMap::new(), errors: HashMap::new() };
    for (acct, r) in results {
        match r {
            Ok(p) => {
                out.messages.extend(p.messages);
                if let Some(t) = p.next_page_token {
                    out.pages.insert(acct, t);
                }
            }
            Err(e) => {
                out.errors.insert(acct, e);
            }
        }
    }
    out.messages.sort_by_key(|m| std::cmp::Reverse(m.date));
    // Counts and seconds only: never an address or a subject.
    let took = started.elapsed();
    if took >= SLOW_MAIL {
        crate::life::log(&format!("mail list was slow: {:.1} s for {} messages from {} accounts, {} failed", took.as_secs_f32(), out.messages.len(), accounts.len(), out.errors.len()));
    }
    if let Ok(mut c) = st.cache.lock() {
        c.mail.settle(asked, &q, &mut out.messages, &mut out.pages);
        if limit.is_none() && pages.is_empty() {
            c.mail.keep(asked, &accounts, &q, &out.messages, &out.pages, &out.errors.keys().collect());
        }
    }
    Ok(out)
}

/// What the Inbox last showed of this view, for a new window to show while
/// `mail_list` asks the server. Nothing is asked for here.
#[tauri::command]
pub fn mail_last(state: State<AppState>, accounts: Vec<String>, q: String) -> Option<MailPage> {
    let (messages, pages) = state.cache.lock().ok()?.mail.last(&accounts, &q)?;
    Some(MailPage { messages, pages, errors: HashMap::new() })
}

/// Mail dealt with must not come back with a new window, or a list asked for before.
fn note_change(state: &AppState, account: &str, id: &str, add: &[String], remove: &[String]) -> u64 {
    state.cache.lock().map(|mut c| c.mail.changed(account, id, add, remove)).unwrap_or_default()
}

#[tauri::command]
pub async fn mail_get(state: State<'_, AppState>, account: String, id: String) -> R<gmail::FullMessage> {
    let read = ["UNREAD".to_string()];
    let m = if let Some(cfg) = mail::imap_config_for(&state, &account)? {
        mail::imap::get(&cfg, &account, &id).await?
    } else {
        let m = gmail::get(&state, &account, &id).await?;
        if m.summary.unread {
            let _ = gmail::modify(&state, &account, &id, &[], &read).await;
        }
        m
    };
    note_change(&state, &account, &id, &[], &read);
    Ok(m)
}

#[tauri::command]
pub async fn mail_modify(state: State<'_, AppState>, account: String, id: String, add: Vec<String>, remove: Vec<String>) -> R<()> {
    const OK: &[&str] = &["UNREAD", "STARRED", "INBOX", "IMPORTANT", "TRASH"];
    if add.iter().chain(remove.iter()).any(|l| !OK.contains(&l.as_str())) {
        return Err("unsupported label".into());
    }
    // Before, for a list that answers meanwhile; and after, for one asked for meanwhile.
    let change = note_change(&state, &account, &id, &add, &remove);
    let done = match mail::imap_config_for(&state, &account) {
        Ok(Some(cfg)) => mail::imap::modify(&cfg, &id, &add, &remove).await,
        Ok(None) => gmail::modify(&state, &account, &id, &add, &remove).await,
        Err(e) => Err(e),
    };
    if done.is_ok() {
        note_change(&state, &account, &id, &add, &remove);
    } else if let Ok(mut c) = state.cache.lock() {
        c.mail.refused(change);
    }
    done
}

pub async fn unread_all(state: &AppState) -> Vec<gmail::Unread> {
    let accounts = list_accounts(state).unwrap_or_default();
    // Together, so one slow mail server doesn't hold up the other accounts.
    futures_util::future::join_all(accounts.iter().map(|a| async move {
        match mail::imap_config_for(state, &a.email) {
            Ok(Some(cfg)) => mail::imap::unread(&cfg, &a.email).await,
            Ok(None) => gmail::unread(state, &a.email).await,
            Err(e) => gmail::Unread { account: a.email.clone(), primary: 0, inbox: 0, error: Some(e) },
        }
    }))
    .await
}

#[tauri::command]
pub async fn mail_unread(state: State<'_, AppState>) -> R<Vec<gmail::Unread>> {
    Ok(unread_all(&state).await)
}

#[derive(Serialize)]
pub struct OpenedMail {
    #[serde(flatten)]
    pub mail: gmail::FullMessage,
    /// Still unread at Google: the Inbox marks it read (`mail_modify`) with
    /// the text already showing. Always false for app-password accounts.
    pub mark_read: bool,
}

/// One mail for the Inbox to show. Google's answer to "mark it read" takes as
/// long as the mail itself, so that isn't waited for here as in `mail_get`.
#[tauri::command]
pub async fn mail_open(state: State<'_, AppState>, account: String, id: String) -> R<OpenedMail> {
    if mail::kind_of(&state, &account) == "imap" {
        return Ok(OpenedMail { mail: mail_get(state, account, id).await?, mark_read: false });
    }
    let mail = gmail::get(&state, &account, &id).await?;
    Ok(OpenedMail { mark_read: mail.summary.unread, mail })
}

/// The mail after the open one, so moving on shows it at once. Only a guess,
/// so it never gets in the way: one at a time, not while Google refuses or
/// can't be reached, not for app-password accounts. It isn't marked read.
#[tauri::command]
pub async fn mail_ahead(state: State<'_, AppState>, account: String, id: String) -> R<Option<OpenedMail>> {
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let Ok(_one) = ONE.try_lock() else { return Ok(None) };
    if mail::kind_of(&state, &account) == "imap" || !crate::google::calm() {
        return Ok(None);
    }
    mail_open(state, account, id).await.map(Some)
}

// ----------------------------------------------------------------- calendar

#[derive(Serialize)]
pub struct EventsPage {
    pub events: Vec<calendar::Event>,
    pub errors: HashMap<String, String>,
    /// Names of the calendars other people share with these accounts.
    pub shared: Vec<String>,
}

/// Calendars other people share (a family's, a colleague's) stay out until
/// asked for: their events would look like the user's own.
pub const SHARED_CALENDARS: &str = "calendar.shared";

pub async fn events_for(state: &AppState, accounts: &[String], from: i64, to: i64) -> EventsPage {
    let colors: HashMap<String, String> = list_accounts(state)
        .unwrap_or_default()
        .into_iter()
        .map(|a| (a.email, a.color))
        .collect();
    // Off unless switched on in Calendar: they crowd out the user's own events.
    let show = calendar::Extras {
        holidays: setting(state, "calendar.holidays").as_deref() == Some("true"),
        shared: setting(state, SHARED_CALENDARS).as_deref() == Some("true"),
    };
    let turns = tokio::sync::Semaphore::new(calendar::AT_ONCE);
    // Together, so one slow account doesn't hold up the others.
    let answers = futures_util::future::join_all(accounts.iter().filter(|a| *a != mycal::ACCOUNT).map(|a| {
        let (color, turns) = (colors.get(a).map_or("#7c9cff", String::as_str), &turns);
        async move {
            if mail::kind_of(state, a) == "imap" {
                let _turn = turns.acquire().await;
                mail::events(state, a, color, from, to).await.map(|ev| (ev, vec![]))
            } else {
                calendar::events(state, a, color, show, from, to, turns).await
            }
        }
    }))
    .await;
    let mut answers = answers.into_iter();
    let mut out = EventsPage { events: vec![], errors: HashMap::new(), shared: vec![] };
    for a in accounts {
        // Read last: one may have been added while Google was answering.
        if a == mycal::ACCOUNT {
            match state.db.lock().map_err(|_| "database busy".to_string()).and_then(|db| sql(mycal::events(&db, from, to))) {
                Ok(ev) => out.events.extend(ev),
                Err(e) => {
                    out.errors.insert(mycal::CALENDAR.into(), e);
                }
            }
            continue;
        }
        let Some(r) = answers.next() else { continue };
        match r {
            Ok((ev, others)) => {
                out.events.extend(ev);
                out.shared.extend(others);
            }
            Err(e) => {
                out.errors.insert(a.clone(), e);
            }
        }
    }
    out.shared.sort();
    out.shared.dedup();
    calendar::one_of_each_holiday(&mut out.events);
    out.events.sort_by_key(|e| e.start);
    out
}

#[tauri::command]
pub async fn calendar_events(state: State<'_, AppState>, accounts: Vec<String>, from: i64, to: i64) -> R<EventsPage> {
    if to <= from || to - from > 120 * 86_400 {
        return Err("date range too large".into());
    }
    Ok(events_for(&state, &accounts, from, to).await)
}

/// Which calendars made it into the notch's last refresh, so "Nothing in
/// the next 7 days" is only said when every visible calendar answered.
#[derive(Serialize, Clone, Default, Debug, PartialEq)]
pub struct CalStatus {
    /// Calendars that answered this time.
    pub checked: usize,
    /// Calendars the user hid (absent by choice, never a problem).
    pub hidden: usize,
    /// Visible calendars that couldn't be read.
    pub attention: Vec<CalProblem>,
    /// Unix secs of the refresh this describes (0 = none yet).
    pub refreshed_at: i64,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct CalProblem {
    pub account: String,
    /// "sign_in" (signed out) or "error" (offline, bad link...).
    pub reason: String,
    pub detail: String,
    /// The calendar's last known events are still shown (marked as such).
    pub last_known: bool,
}

/// Merge a refresh into the cache. A calendar that failed this time keeps
/// its last known events (so a blip offline doesn't empty the board), but
/// only while it is still a visible account: a removed or hidden calendar,
/// or a slow answer from one, can never put events back.
pub fn merge_refresh(prev: &[calendar::Event], page: EventsPage, still_visible: &[String], signed_out: &[String], hidden: usize, now: i64) -> (Vec<calendar::Event>, CalStatus) {
    let mut status = CalStatus { hidden, refreshed_at: now, ..Default::default() };
    let mut events: Vec<calendar::Event> = page.events.into_iter().filter(|e| still_visible.contains(&e.account)).collect();
    let failed: Vec<(String, String)> = page.errors.into_iter().map(|(a, e)| (if a == mycal::CALENDAR { mycal::ACCOUNT.to_string() } else { a }, e)).collect();
    status.checked = still_visible.iter().filter(|a| !failed.iter().any(|(f, _)| f == *a)).count();
    for (a, e) in failed {
        if !still_visible.contains(&a) {
            continue;
        }
        let old: Vec<_> = prev.iter().filter(|x| x.account == a && x.end > now).cloned().collect();
        let last_known = !old.is_empty();
        events.extend(old);
        status.attention.push(CalProblem { account: a, reason: "error".into(), detail: e, last_known });
    }
    for a in signed_out {
        status.attention.push(CalProblem { account: a.clone(), reason: "sign_in".into(), detail: String::new(), last_known: false });
    }
    status.attention.sort_by(|x, y| x.account.cmp(&y.account));
    calendar::one_of_each_holiday(&mut events);
    events.sort_by_key(|e| e.start);
    (events, status)
}

#[tauri::command]
pub fn calendar_status(state: State<AppState>) -> CalStatus {
    state.cache.lock().map(|c| c.cal_status.clone()).unwrap_or_default()
}

/// Upcoming events from the notch's cache (refreshed in the background).
#[tauri::command]
pub fn calendar_upcoming(state: State<AppState>) -> Vec<calendar::Event> {
    let now = chrono::Utc::now().timestamp();
    state
        .cache
        .lock()
        .map(|c| c.events.iter().filter(|e| e.end > now).cloned().collect())
        .unwrap_or_default()
}

/// Put the user's own events straight into the notch's cache, so a new or
/// changed event shows on the notch (and alerts) without waiting for the
/// next background refresh, and is there from the start without a network.
pub fn refresh_my_events_cache(state: &AppState) {
    if setting(state, "calendar.hidden").is_some_and(|h| serde_json::from_str::<Vec<String>>(&h).is_ok_and(|v| v.iter().any(|x| x == mycal::ACCOUNT))) {
        return;
    }
    let now = chrono::Utc::now().timestamp();
    let mine = state.db.lock().ok().and_then(|db| mycal::events(&db, now - 3600, now + 7 * 86_400).ok()).unwrap_or_default();
    if let Ok(mut c) = state.cache.lock() {
        c.events.retain(|e| e.account != mycal::ACCOUNT);
        c.events.extend(mine);
        c.events.sort_by_key(|e| e.start);
    }
}

#[tauri::command]
pub fn my_event_get(state: State<AppState>, id: i64) -> R<Option<mycal::MyEvent>> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    sql(mycal::get(&db, id))
}

#[tauri::command]
pub fn my_event_save(app: AppHandle, state: State<AppState>, event: mycal::MyEvent) -> R<i64> {
    let id = {
        let db = state.db.lock().map_err(|_| "database busy")?;
        mycal::save(&db, event)?
    };
    refresh_my_events_cache(&state);
    let _ = app.emit("calendar:changed", ());
    Ok(id)
}

/// Saves every one of My events as an iCalendar file in Downloads; returns where.
#[tauri::command]
pub async fn my_events_export(state: State<'_, AppState>) -> R<String> {
    let mine = {
        let db = state.db.lock().map_err(|_| "database busy")?;
        sql(mycal::all(&db))?
    };
    if mine.is_empty() {
        return Err("You haven't added any events of your own yet.".into());
    }
    let dir = controls::downloads_dir().ok_or("Can't find your Downloads folder.")?;
    blocking(move || {
        let now = chrono::Local::now();
        let ics = mycal::to_ics(&chrono::Local, &mine, now.timestamp());
        controls::save_new(&dir, &format!("Aru events {}", now.format("%Y-%m-%d")), "ics", ics.as_bytes())
    })
    .await?
}

/// Save a new event to a Google account's main calendar (instead of only on
/// this computer). Needs the calendar.events permission: accounts signed in
/// before 0.2.11 get "Sign in again" first.
#[tauri::command]
pub async fn gcal_event_create(app: AppHandle, state: State<'_, AppState>, account: String, event: calendar::NewEvent) -> R<()> {
    calendar::create(&state, &account, &event).await?;
    let _ = app.emit("calendar:changed", ());
    Ok(())
}

#[tauri::command]
pub fn my_event_delete(app: AppHandle, state: State<AppState>, id: i64) -> R<()> {
    {
        let db = state.db.lock().map_err(|_| "database busy")?;
        sql(mycal::delete(&db, id))?;
    }
    refresh_my_events_cache(&state);
    let _ = app.emit("calendar:changed", ());
    Ok(())
}

// -------------------------------------------------------------------- money

pub fn money_accounts(state: &AppState) -> Vec<String> {
    // list_accounts also repairs a blank calendar default.
    let accounts = list_accounts(state).unwrap_or_default();
    let exists = |e: &String| accounts.iter().any(|a| &a.email == e);
    // A Money account that was since removed falls back to the default.
    let configured = setting(state, "money.account").filter(|s| !s.is_empty()).filter(exists);
    let default = accounts.iter().find(|a| a.calendar_default).map(|a| a.email.clone());
    configured.or(default).into_iter().collect()
}

#[tauri::command]
pub async fn money_sync(app: AppHandle, state: State<'_, AppState>) -> R<Vec<money::SyncResult>> {
    if !crate::features::on(&app, crate::features::MONEY) {
        return Err("Money is switched off in Settings, Features.".into());
    }
    let accounts = money_accounts(&state);
    if accounts.is_empty() {
        return Err("Add your email account in Settings first.".into());
    }
    let mut out = vec![];
    for a in accounts {
        out.push(money::sync(&state, &a).await?);
    }
    let _ = app.emit("money:changed", ());
    Ok(out)
}

#[tauri::command]
pub fn money_summary(state: State<AppState>, from: i64, to: i64) -> R<money::Summary> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    sql(money::summary(&db, from, to))
}

#[tauri::command]
pub fn money_list(state: State<AppState>, from: i64, to: i64) -> R<Vec<money::Txn>> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    sql(money::list(&db, from, to))
}

#[tauri::command]
pub fn money_recent(state: State<AppState>, limit: i64) -> R<Vec<money::Txn>> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    sql(money::recent(&db, limit.clamp(1, 200)))
}

#[tauri::command]
pub fn money_override(app: AppHandle, state: State<AppState>, id: i64, category: String, direction: String, hidden: bool) -> R<()> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    money::set_override(&db, id, &category, &direction, hidden)?;
    let _ = app.emit("money:changed", ());
    Ok(())
}

#[tauri::command]
pub fn subs_list(state: State<AppState>) -> R<Vec<money::Subscription>> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    sql(money::subscriptions(&db))
}

// -------------------------------------------------------------------- usage

#[tauri::command]
pub async fn usage_snapshot(app: AppHandle, state: State<'_, AppState>) -> R<usage::UsageSnapshot> {
    let dir = state.data_dir.clone();
    let t3code = crate::features::on(&app, crate::features::T3CODE);
    tokio::task::spawn_blocking(move || usage::snapshot(&dir, t3code)).await.map_err(|e| e.to_string())
}

pub fn exe_path() -> R<String> {
    // An AppImage runs from a temporary mount that changes every launch;
    // hooks must call the AppImage file itself.
    #[cfg(target_os = "linux")]
    if let Some(p) = std::env::var_os("APPIMAGE").filter(|p| !p.is_empty()) {
        return Ok(p.to_string_lossy().into_owned());
    }
    if let Some(alias) = crate::startup::alias() {
        return Ok(alias);
    }
    Ok(std::env::current_exe().map_err(|e| e.to_string())?.to_string_lossy().into_owned())
}

/// Seconds a permission request may wait for the notch, if that's on.
fn approve_plan(app: &AppHandle) -> Option<u64> {
    crate::agents::approve_on(app).then(|| crate::agents::hold_secs(app))
}

#[tauri::command]
pub fn claude_connect(app: AppHandle, state: State<AppState>) -> R<()> {
    // Its button says you can answer from the notch, so that comes on with it,
    // as for every other agent. Whoever switched it off keeps it off.
    let chosen = {
        let db = state.db.lock().map_err(|_| "database busy")?;
        db::get_setting(&db, "agents.approve").is_some()
    };
    let approve = if chosen { approve_plan(&app) } else { Some(crate::agents::hold_secs(&app)) };
    usage::connect_claude(&state.data_dir, &exe_path()?, approve)?;
    if !chosen {
        set_agent_setting(&app, &state, "agents.approve", "1")?;
    }
    // The other window shows whether it's connected too.
    let _ = app.emit("usage:changed", ());
    Ok(())
}

/// At start: bring Claude Code's hooks up to this version of Aru.
pub fn refresh_claude_hooks(app: &AppHandle) {
    // A dev build's exe needs the dev server; never point Claude Code at it.
    if cfg!(debug_assertions) {
        return;
    }
    let Ok(exe) = exe_path() else { return };
    let data = app.state::<AppState>().data_dir.clone();
    if crate::goodbye::was_connected(&data) {
        if let Err(e) = usage::connect_claude(&data, &exe, approve_plan(app)) {
            crate::life::log(&format!("Claude Code not connected again: {e}"));
        }
    }
    match usage::refresh_hooks(&data, &exe, approve_plan(app)) {
        Ok(true) => crate::life::log("Claude Code hooks updated"),
        Ok(false) => {}
        Err(e) => crate::life::log(&format!("Claude Code hooks not updated: {e}")),
    }
}

/// At start: the same for Codex, only when Aru moved or its hooks changed
/// (Codex asks the user to trust them again after that).
pub fn refresh_codex_hooks(app: &AppHandle) {
    if cfg!(debug_assertions) || !crate::agents::codex_approve_on(app) {
        return;
    }
    let Ok(exe) = exe_path() else { return };
    match usage::connect_codex(&exe) {
        Ok(true) => {
            crate::life::log("Codex hooks updated");
            let _ = set_agent_setting(app, &app.state::<AppState>(), crate::agents::CODEX_HEARD, "0");
        }
        Ok(false) => {}
        Err(e) => crate::life::log(&format!("Codex hooks not updated: {e}")),
    }
}

#[tauri::command]
pub fn judge_status() -> crate::agents::JudgeStatus {
    crate::agents::judge_status()
}

#[tauri::command]
pub fn judge_configure(app: AppHandle, mode: crate::judge::Mode, session: Option<String>, cwd: Option<String>) -> R<()> {
    crate::agents::judge_configure(&app, mode, session, cwd)
}

#[tauri::command]
pub fn judge_clear(app: AppHandle) {
    crate::agents::judge_clear(&app);
}

#[tauri::command]
pub fn agents_list(app: AppHandle) -> Vec<crate::agents::Agent> {
    crate::agents::visible(&app)
}

/// The agents that have been run on this computer and can be answered from
/// the notch, so that each is offered before a session of it is open.
#[tauri::command(async)]
pub fn agents_here(app: AppHandle) -> Vec<&'static str> {
    use crate::{agent_apps::ANTIGRAVITY, copilot, opencode};
    let dir = |d: Option<std::path::PathBuf>| d.is_some_and(|d| d.is_dir());
    [
        ("claude", dir(usage::claude_dir())),
        ("codex", dir(usage::codex_dir())),
        (copilot::ID, copilot::here()),
        (ANTIGRAVITY, crate::antigravity_ask::here()),
        (opencode::ID, opencode::here(opencode::ID)),
        (opencode::KILO, opencode::here(opencode::KILO)),
    ]
    .into_iter()
    .filter(|(tool, here)| *here && crate::features::on(&app, &crate::features::agent(tool)))
    .map(|(tool, _)| tool)
    .collect()
}

#[tauri::command]
pub fn agents_decide(app: AppHandle, id: u64, allow: bool) -> bool {
    crate::agents::decide(&app, id, allow)
}

/// Allow this request and keep the rule shown with it.
#[tauri::command(async)]
pub fn agents_always(app: AppHandle, id: u64) -> R<bool> {
    crate::agents::decide_always(&app, id)
}

#[tauri::command]
pub fn agents_hand_off(app: AppHandle, id: u64) {
    crate::agents::hand_off(&app, id)
}

/// Send the user's answers to Claude's questions: question text to the chosen
/// labels, or their own words.
#[tauri::command(async)]
pub fn agents_answer(app: AppHandle, id: u64, answers: std::collections::HashMap<String, Vec<String>>) -> R<bool> {
    crate::agents::answer(&app, id, &answers)
}

/// Start Claude's plan, or send it back with a note.
#[tauri::command(async)]
pub fn agents_answer_plan(app: AppHandle, id: u64, choice: crate::agents::PlanChoice, note: String) -> bool {
    crate::agents::answer_plan(&app, id, choice, &note)
}

/// Bring forward the terminal, editor or app an agent runs in.
#[tauri::command(async)]
pub fn agents_show(app: AppHandle, id: String) -> R<()> {
    crate::agents::show(&app, &id)?;
    crate::notch::fold(&app);
    Ok(())
}

fn set_agent_setting(app: &AppHandle, state: &State<AppState>, key: &str, value: &str) -> R<()> {
    {
        let db = state.db.lock().map_err(|_| "database busy")?;
        db::set_setting(&db, key, value).map_err(|e| e.to_string())?;
    }
    let _ = app.emit("settings:changed", (key, value));
    Ok(())
}

/// Turn "approve Codex from the notch" on: add Aru's hooks to Codex.
#[tauri::command]
pub fn codex_connect(app: AppHandle, state: State<AppState>) -> R<()> {
    if usage::connect_codex(&exe_path()?)? {
        // New hooks: Codex runs them once the user has trusted them there.
        set_agent_setting(&app, &state, crate::agents::CODEX_HEARD, "0")?;
    }
    set_agent_setting(&app, &state, "agents.codex", "1")
}

#[tauri::command]
pub fn codex_disconnect(app: AppHandle, state: State<AppState>) -> R<()> {
    set_agent_setting(&app, &state, "agents.codex", "0")?;
    usage::disconnect_codex()
}

/// The agents whose link is one small file or group of Aru's own.
fn agent_link(app: &AppHandle, tool: &str) -> R<()> {
    match tool {
        crate::copilot::ID => crate::copilot::connect(&exe_path()?),
        crate::agent_apps::ANTIGRAVITY => crate::antigravity_ask::connect(&exe_path()?),
        crate::opencode::ID | crate::opencode::KILO => crate::opencode::connect(tool, &app.state::<AppState>().data_dir),
        _ => Err("Aru can't answer that agent.".into()),
    }
}

/// Turn "approve from the notch" on for Copilot, Antigravity, OpenCode or Kilo.
#[tauri::command]
pub fn agent_connect(app: AppHandle, state: State<AppState>, tool: String) -> R<()> {
    agent_link(&app, &tool)?;
    set_agent_setting(&app, &state, &crate::agents::fresh_key(&tool), "1")?;
    set_agent_setting(&app, &state, &crate::agents::approve_key(&tool), "1")
}

#[tauri::command]
pub fn agent_disconnect(app: AppHandle, state: State<AppState>, tool: String) -> R<()> {
    set_agent_setting(&app, &state, &crate::agents::approve_key(&tool), "0")?;
    match tool.as_str() {
        crate::copilot::ID => crate::copilot::disconnect(),
        crate::agent_apps::ANTIGRAVITY => crate::antigravity_ask::disconnect(),
        crate::opencode::ID | crate::opencode::KILO => crate::opencode::disconnect(&tool),
        _ => Ok(()),
    }
}

/// Whether Dot sits in Claude Code's terminal (terminal_cat.rs).
#[tauri::command(async)]
pub fn terminal_cat() -> bool {
    crate::terminal_cat::on()
}

/// Put Dot there as drawn, or take it away.
#[tauri::command(async)]
pub fn terminal_cat_set(drawing: Option<crate::terminal_cat::Drawing>) -> R<()> {
    match drawing {
        Some(d) => crate::terminal_cat::draw(&d),
        None => crate::terminal_cat::off(),
    }
}

/// At start: bring those files up to this version of Aru, and to where it is.
pub fn refresh_agent_links(app: &AppHandle) {
    crate::terminal_cat::refresh();
    if cfg!(debug_assertions) {
        return;
    }
    for tool in [crate::copilot::ID, crate::agent_apps::ANTIGRAVITY, crate::opencode::ID, crate::opencode::KILO] {
        if crate::agents::approve_on_for(app, tool) {
            if let Err(e) = agent_link(app, tool) {
                crate::life::log(&format!("{tool} link not updated: {e}"));
            }
            // Said long enough: not every session asks for something.
            let _ = set_agent_setting(app, &app.state::<AppState>(), &crate::agents::fresh_key(tool), "0");
        }
    }
}

/// Turn "approve from the notch" on or off (and set how long to wait), then
/// rewrite Claude Code's hooks to match.
#[tauri::command]
pub fn agents_set_approve(app: AppHandle, state: State<AppState>, on: bool, hold: Option<u64>) -> R<()> {
    {
        let db = state.db.lock().map_err(|_| "database busy")?;
        db::set_setting(&db, "agents.approve", if on { "1" } else { "0" }).map_err(|e| e.to_string())?;
        if let Some(h) = hold {
            db::set_setting(&db, "agents.hold", &h.clamp(10, 300).to_string()).map_err(|e| e.to_string())?;
        }
    }
    if !on {
        crate::agents::judge_reset(&app);
    }
    let _ = app.emit("settings:changed", ("agents.approve", if on { "1" } else { "0" }));
    usage::refresh_hooks(&state.data_dir, &exe_path()?, approve_plan(&app)).map(|_| ())
}

#[tauri::command]
pub fn claude_disconnect(app: AppHandle, state: State<AppState>) -> R<()> {
    crate::agents::judge_reset(&app);
    usage::disconnect_claude(&state.data_dir)?;
    crate::agents::forget_hooked(&app);
    let _ = app.emit("usage:changed", ());
    Ok(())
}

// ---------------------------------------------------------------- clipboard

#[tauri::command]
pub fn clip_history(state: State<AppState>) -> R<Vec<clipboard::Clip>> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    sql(clipboard::history(&db))
}

#[tauri::command]
pub fn clip_copy(text: String) -> R<()> {
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    return clipboard::native::write_text(&text);
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = text;
        Err("clipboard needs Windows".into())
    }
}

/// The link without tracking parameters, or None if nothing to remove.
#[tauri::command]
pub fn clip_clean(text: String) -> Option<String> {
    clipboard::clean_url(&text)
}

#[tauri::command]
pub fn clip_delete(state: State<AppState>, id: i64) -> R<()> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    sql(db.execute("DELETE FROM clipboard WHERE id = ?1", [id])).map(|_| ())
}

#[tauri::command]
pub fn clip_pin(state: State<AppState>, id: i64, pinned: bool) -> R<()> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    sql(clipboard::set_pinned(&db, id, pinned))
}

#[tauri::command]
pub fn clip_clear(state: State<AppState>) -> R<()> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    sql(db.execute("DELETE FROM clipboard WHERE pinned = 0", [])).map(|_| ())
}

// -------------------------------------------------------------------- media

#[tauri::command]
pub fn media_now(state: State<AppState>) -> Option<media::NowPlaying> {
    state.media.lock().ok().and_then(|m| m.clone())
}

#[tauri::command]
pub async fn media_control(action: String) -> R<()> {
    tokio::task::spawn_blocking(move || media::control(&action)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn media_seek(track: String, seconds: f64) -> R<()> {
    tokio::task::spawn_blocking(move || media::seek(&track, seconds)).await.map_err(|e| e.to_string())?
}

// --------------------------------------------------------------- screentime

/// Write what the screen-time loop has counted since its last write.
/// (Always the database's lock first, then this one.)
fn write_held(db: &rusqlite::Connection) {
    if let Ok(mut held) = screentime::HELD.lock() {
        let _ = held.write(db);
    }
}

pub fn write_screentime(state: &AppState) {
    if let Ok(db) = state.db.lock() {
        write_held(&db);
    }
}

#[tauri::command]
pub fn screentime_week(state: State<AppState>, day: String) -> R<Vec<screentime::DayTotal>> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    write_held(&db);
    sql(screentime::days(&db, &day, 7))
}

#[tauri::command]
pub fn screentime_clear(state: State<AppState>) -> R<()> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    // What is still waiting goes too, or it would come back.
    write_held(&db);
    sql(screentime::clear(&db))
}

#[derive(Serialize)]
pub struct AppTimePretty {
    pub app: String,
    pub name: String,
    pub seconds: i64,
}

#[tauri::command]
pub fn screentime_day(state: State<AppState>, day: String) -> R<Vec<AppTimePretty>> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    write_held(&db);
    Ok(sql(screentime::day(&db, &day))?
        .into_iter()
        .map(|a| AppTimePretty { name: screentime::pretty(&a.app), app: a.app, seconds: a.seconds })
        .collect())
}

// ------------------------------------------------------------------ weather

pub fn weather_place(state: &AppState) -> Option<weather::Place> {
    setting(state, "weather.place").and_then(|s| serde_json::from_str(&s).ok())
}

#[tauri::command]
pub async fn weather_get(state: State<'_, AppState>, force: bool) -> R<Option<weather::Weather>> {
    if !force {
        if let Some(w) = state.cache.lock().ok().and_then(|c| c.weather.clone()) {
            if chrono::Utc::now().timestamp() - w.fetched_at < 1800 {
                return Ok(Some(w));
            }
        }
    }
    let Some(place) = weather_place(&state) else { return Ok(None) };
    let w = weather::fetch(&state.http, &place).await?;
    if let Ok(mut c) = state.cache.lock() {
        c.weather = Some(w.clone());
    }
    Ok(Some(w))
}

#[tauri::command]
pub async fn weather_search(state: State<'_, AppState>, q: String) -> R<Vec<weather::Place>> {
    weather::search(&state.http, &q).await
}

#[tauri::command]
pub fn weather_set_place(app: AppHandle, state: State<AppState>, place: weather::Place) -> R<()> {
    let place = serde_json::to_string(&place).map_err(|e| e.to_string())?;
    {
        let db = state.db.lock().map_err(|_| "database busy")?;
        sql(db::set_setting(&db, "weather.place", &place))?;
    }
    if let Ok(mut c) = state.cache.lock() {
        c.weather = None;
    }
    // The notch and Settings both show it, whichever of them changed it.
    let _ = app.emit("settings:changed", ("weather.place", place));
    Ok(())
}

// -------------------------------------------------------------------- notes

#[derive(Serialize)]
pub struct Note {
    pub id: i64,
    pub body: String,
    pub pinned: bool,
    pub updated: i64,
}

#[tauri::command]
pub fn notes_list(state: State<AppState>) -> R<Vec<Note>> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    let mut s = sql(db.prepare("SELECT id, body, pinned, updated FROM notes ORDER BY pinned DESC, updated DESC"))?;
    let rows = sql(s.query_map([], |r| Ok(Note { id: r.get(0)?, body: r.get(1)?, pinned: r.get::<_, i64>(2)? != 0, updated: r.get(3)? })))?;
    sql(rows.collect())
}

#[tauri::command]
pub fn note_save(state: State<AppState>, id: Option<i64>, body: String, pinned: bool) -> R<i64> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    let now = chrono::Utc::now().timestamp();
    match id {
        Some(id) => {
            sql(db.execute("UPDATE notes SET body = ?2, pinned = ?3, updated = ?4 WHERE id = ?1", rusqlite::params![id, body, pinned as i64, now]))?;
            Ok(id)
        }
        None => {
            sql(db.execute("INSERT INTO notes(body, pinned, updated) VALUES (?1, ?2, ?3)", rusqlite::params![body, pinned as i64, now]))?;
            Ok(db.last_insert_rowid())
        }
    }
}

#[tauri::command]
pub fn note_delete(state: State<AppState>, id: i64) -> R<()> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    sql(db.execute("DELETE FROM notes WHERE id = ?1", [id])).map(|_| ())
}

// ------------------------------------------------------------------- timers

/// Checkpoint the timers so they survive a restart (see timers.rs).
pub fn save_timers(state: &AppState) {
    let Some(cp) = state.timers.lock().ok().map(|t| t.checkpoint()) else { return };
    if let Ok(db) = state.db.lock() {
        let _ = db::set_setting(&db, crate::timers::CHECKPOINT_KEY, &cp);
    }
}

/// How long the Pomodoro's blocks last now.
pub fn pomodoro(state: &AppState) -> crate::timers::Pomodoro {
    use crate::timers::{Pomodoro, BREAK_KEY, FOCUS_KEY};
    Pomodoro::from_settings(setting(state, FOCUS_KEY).as_deref(), setting(state, BREAK_KEY).as_deref())
}

/// Restore checkpointed timers on start, before the timer loop runs.
/// Returns the labels of timers that ran out while Aru was closed. A
/// checkpoint that can't be read is dropped: Aru starts with no timers
/// rather than failing to start.
pub fn restore_timers(state: &AppState) -> Vec<String> {
    let saved = state.db.lock().ok().and_then(|db| db::get_setting(&db, crate::timers::CHECKPOINT_KEY));
    let Some(json) = saved else { return vec![] };
    match crate::timers::Timers::restore(&json, now_ms(), pomodoro(state)) {
        Ok(r) => {
            if let Ok(mut t) = state.timers.lock() {
                *t = r.timers;
            }
            save_timers(state);
            r.missed
        }
        Err(e) => {
            crate::life::log(&format!("{e}; starting with no timers"));
            save_timers(state);
            vec![]
        }
    }
}

fn timers_changed(app: &AppHandle, state: &AppState) -> Vec<Timer> {
    save_timers(state);
    let list = state.timers.lock().map(|t| t.list.clone()).unwrap_or_default();
    let _ = app.emit("timers:changed", &list);
    list
}

#[tauri::command]
pub fn timers_list(state: State<AppState>) -> Vec<Timer> {
    state.timers.lock().map(|t| t.list.clone()).unwrap_or_default()
}

const MAX_TIMER_SECS: i64 = 49 * 3600;

fn timer_secs_valid(secs: i64) -> bool {
    (1..=MAX_TIMER_SECS).contains(&secs)
}

#[tauri::command]
pub fn timer_start(app: AppHandle, state: State<AppState>, label: String, kind: String, secs: i64) -> R<Vec<Timer>> {
    if !timer_secs_valid(secs) || !["timer", "focus", "break"].contains(&kind.as_str()) {
        return Err("invalid timer".into());
    }
    state.timers.lock().map_err(|_| "busy")?.start(&label, &kind, secs * 1000, now_ms());
    Ok(timers_changed(&app, &state))
}

#[cfg(test)]
mod timer_start_tests {
    use super::timer_secs_valid;

    #[test]
    fn allows_reminders_up_to_49_hours() {
        assert!(timer_secs_valid(24 * 3600 + 1));
        assert!(timer_secs_valid(48 * 3600 + 59 * 60));
        assert!(timer_secs_valid(49 * 3600));
        assert!(!timer_secs_valid(49 * 3600 + 1));
    }
}

#[tauri::command]
pub fn timer_action(app: AppHandle, state: State<AppState>, id: u64, action: String) -> R<Vec<Timer>> {
    {
        let mut t = state.timers.lock().map_err(|_| "busy")?;
        match action.as_str() {
            "pause" => t.pause(id, now_ms()),
            "resume" => t.resume(id, now_ms()),
            "cancel" => t.cancel(id),
            _ => return Err("unknown timer action".into()),
        }
    }
    Ok(timers_changed(&app, &state))
}

// -------------------------------------------------------------------- water

#[derive(Serialize)]
pub struct Water {
    pub today: i64,
    pub goal: i64,
}

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

#[tauri::command]
pub fn water_get(state: State<AppState>) -> Water {
    Water {
        today: setting(&state, &format!("water.{}", today())).and_then(|s| s.parse().ok()).unwrap_or(0),
        goal: setting(&state, "water.goal").and_then(|s| s.parse().ok()).unwrap_or(8),
    }
}

#[tauri::command]
pub fn water_add(state: State<AppState>, delta: i64) -> R<Water> {
    {
        let db = state.db.lock().map_err(|_| "database busy")?;
        let key = format!("water.{}", today());
        let cur: i64 = db::get_setting(&db, &key).and_then(|s| s.parse().ok()).unwrap_or(0);
        sql(db::set_setting(&db, &key, &clamp_water(cur, delta).to_string()))?;
    }
    Ok(water_get(state))
}

fn clamp_water(cur: i64, delta: i64) -> i64 {
    cur.saturating_add(delta).clamp(0, 40)
}

// -------------------------------------------------------------------- notch

#[tauri::command]
pub fn notch_set_hit(state: State<NotchState>, rect: Rect) {
    if let Ok(mut r) = state.hit.lock() {
        *r = rect;
    }
}

/// The notch page got an open/close (see notch::emit_hover).
#[tauri::command]
pub fn notch_hover_ack(app: AppHandle) {
    crate::notch::hover_ack(&app);
}

/// The notch page has drawn its first picture (see start.rs).
#[tauri::command]
pub fn notch_drawn() {
    crate::start::finish("page drawn");
}

#[tauri::command]
pub fn notch_panel(app: AppHandle, id: String) {
    crate::notch::set_panel(&app, id);
}

/// Async on purpose. Making a window inside a synchronous command jams
/// WebView2 on Windows: the command runs inside the notch page's own event,
/// and no page gets another answer until it returns, which it never does. The
/// notch then hung until Aru was restarted (22 Dec 2026).
#[tauri::command(async)]
pub fn open_main(app: AppHandle, view: Option<String>) -> R<()> {
    crate::show_main_at(&app, view.as_deref());
    Ok(())
}

#[tauri::command]
pub fn notch_arranging(st: State<notch::NotchState>, on: bool) {
    st.arranging.store(on, std::sync::atomic::Ordering::SeqCst);
}

#[tauri::command]
pub fn notch_drag_start(app: AppHandle, x: f64) -> R<()> {
    notch::drag_start(&app, x)
}

#[tauri::command]
pub fn notch_open(app: AppHandle) {
    notch::open_now(&app);
}

/// A text box in the board was clicked.
#[tauri::command]
pub fn notch_typing(app: AppHandle) {
    notch::start_typing(&app);
}

// -------------------------------------------------------------- command bar

#[tauri::command]
pub fn command_open(app: AppHandle) {
    notch::command_open(&app);
}

#[tauri::command]
pub fn command_close(app: AppHandle, refocus: bool) {
    notch::command_close(&app, refocus);
}

#[derive(Serialize)]
pub struct CommandStatus {
    /// The shortcut setting: "auto", "off" or a chord like "ctrl+space".
    pub hotkey: String,
    /// The chord registered now; None when off, or another app owns it.
    pub active: Option<String>,
    /// Set where the desktop lets only the user set a shortcut: what the key
    /// has to run.
    pub bind: Option<String>,
}

#[tauri::command]
pub fn command_status(app: AppHandle) -> CommandStatus {
    CommandStatus { hotkey: crate::launcher::hotkey_setting(&app), active: crate::launcher::active_hotkey(), bind: crate::launcher::command_to_bind() }
}

#[tauri::command]
pub async fn launcher_apps() -> R<Vec<crate::launcher::App>> {
    blocking(crate::launcher::apps).await
}

#[tauri::command]
pub async fn launcher_icon(id: String) -> R<Option<String>> {
    blocking(move || crate::launcher::icon(&id)).await
}

#[tauri::command]
pub async fn launcher_open(id: String) -> R<()> {
    blocking(move || crate::launcher::open(&id)).await?
}

/// Chrome's profiles, or null when Chrome isn't installed.
#[tauri::command]
pub async fn chrome_profiles() -> R<Option<Vec<crate::chrome::Profile>>> {
    blocking(crate::chrome::profiles).await
}

#[tauri::command]
pub async fn chrome_open(profile: Option<String>, incognito: bool, url: Option<String>) -> R<()> {
    blocking(move || crate::chrome::open(profile.as_deref(), incognito, url.as_deref())).await?
}

#[tauri::command]
pub fn notch_test_alert(app: AppHandle) {
    notch::alert(&app, "test", "Aru is ready", "Hover the pill to open it", None);
}

// -------------------------------------------------------------------- vault

fn vault_roots(state: &AppState) -> Vec<String> {
    vault::parse_roots(setting(state, "vault.roots").as_deref(), setting(state, "vault.root").as_deref())
}

fn save_vault_roots(state: &AppState, roots: &[String]) -> R<()> {
    let json = serde_json::to_string(roots).map_err(|e| e.to_string())?;
    let db = state.db.lock().map_err(|_| "database busy")?;
    sql(db::set_setting(&db, "vault.roots", &json))
}

/// One of the saved vaults, by its path. The UI can't open an arbitrary folder.
fn vault_root(state: &AppState, root: &str) -> R<PathBuf> {
    if !vault_roots(state).iter().any(|r| vault::same_root(r, root)) {
        return Err("That vault isn't in Aru's list. Add it first.".into());
    }
    let p = PathBuf::from(root);
    if !p.is_dir() {
        return Err("This vault folder no longer exists. Remove it, or add it again from its new place.".into());
    }
    Ok(p)
}

// Off the main thread: a vault can be on a network drive or in a cloud folder,
// where reading one note may take as long as the network does.
#[tauri::command(async)]
pub fn vault_list(state: State<AppState>) -> Vec<vault::VaultInfo> {
    vault_roots(&state).iter().map(|r| vault::info(r)).collect()
}

/// Pick a folder and add it. Answers with its path, or None if nothing was picked.
#[tauri::command(async)]
pub fn vault_add(window: tauri::WebviewWindow, state: State<AppState>) -> R<Option<String>> {
    let Some(path) = crate::picked::pick_folder(&window, "Add an Obsidian vault folder") else { return Ok(None) };
    if !PathBuf::from(&path).is_dir() {
        return Err("That folder does not exist.".into());
    }
    let mut roots = vault_roots(&state);
    // The way it's already written in the list.
    if let Some(had) = roots.iter().find(|r| vault::same_root(r, &path)) {
        return Ok(Some(had.clone()));
    }
    roots.push(path.clone());
    save_vault_roots(&state, &roots)?;
    Ok(Some(path))
}

/// Forget a vault. Its files are not touched.
#[tauri::command(async)]
pub fn vault_remove(state: State<AppState>, path: String) -> R<()> {
    let roots: Vec<String> = vault_roots(&state).into_iter().filter(|r| !vault::same_root(r, &path)).collect();
    save_vault_roots(&state, &roots)
}

#[tauri::command]
pub async fn vault_tree(state: State<'_, AppState>, root: String) -> R<Vec<vault::Node>> {
    let root = vault_root(&state, &root)?;
    tokio::task::spawn_blocking(move || vault::tree(&root)).await.map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn vault_read(state: State<AppState>, root: String, rel: String) -> R<String> {
    vault::read(&vault_root(&state, &root)?, &rel)
}

#[tauri::command(async)]
pub fn vault_write(state: State<AppState>, root: String, rel: String, body: String, was: Option<String>) -> R<()> {
    vault::write(&vault_root(&state, &root)?, &rel, &body, was.as_deref())
}

#[tauri::command(async)]
pub fn vault_create(state: State<AppState>, root: String, rel: String, body: String) -> R<()> {
    vault::create(&vault_root(&state, &root)?, &rel, &body)
}

#[tauri::command]
pub async fn vault_search(state: State<'_, AppState>, root: String, q: String) -> R<Vec<vault::Hit>> {
    let root = vault_root(&state, &root)?;
    tokio::task::spawn_blocking(move || vault::search(&root, &q)).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn app_quit(app: AppHandle) {
    app.exit(0);
}

// -------------------------------------------------------------- system stats

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> R<T> {
    tokio::task::spawn_blocking(f).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn stats_now() -> R<stats::Stats> {
    blocking(stats::read).await
}

#[tauri::command]
pub async fn procs_snapshot() -> R<procs::Snapshot> {
    blocking(procs::snapshot).await
}

#[tauri::command]
pub async fn procs_end(pids: Vec<u32>, file: Option<String>) -> R<usize> {
    blocking(move || procs::end(&pids, file.as_deref())).await?
}

/// `key`: a program from `procs_snapshot`. Only the notch may ask.
#[tauri::command]
pub fn procs_restart(window: tauri::WebviewWindow, key: String) -> R<()> {
    if window.label() != "notch" {
        return Err("Restart it from the notch.".into());
    }
    restart::begin(window.app_handle(), key)
}

#[tauri::command]
pub fn procs_restart_answer(window: tauri::WebviewWindow, id: u64, answer: String) -> R<()> {
    if window.label() != "notch" {
        return Err("Answer it on the notch.".into());
    }
    restart::answer(id, &answer)?;
    if answer == "wait" {
        // Out of the way of the app's own question.
        crate::notch::fold(window.app_handle());
    }
    Ok(())
}

#[tauri::command]
pub fn procs_restart_now() -> Option<restart::Restart> {
    restart::now()
}

#[tauri::command]
pub async fn startup_apps_list() -> R<Vec<startup_apps::StartupItem>> {
    blocking(startup_apps::list).await?
}

#[tauri::command]
pub async fn startup_app_set(id: String, enabled: bool) -> R<()> {
    blocking(move || startup_apps::set(&id, enabled)).await?
}

#[tauri::command]
pub fn startup_apps_settings() -> R<()> {
    startup_apps::open_settings()
}

/// "What's running". Looks only when asked, which the panel does while open.
#[tauri::command]
pub async fn running_look() -> R<running::Look> {
    blocking(running::look).await?
}

#[tauri::command]
pub async fn running_starters(fresh: bool) -> R<Vec<running::Starter>> {
    blocking(move || running::starters(fresh)).await?
}

#[tauri::command]
pub async fn running_security() -> R<()> {
    blocking(running::open_security).await?
}

#[tauri::command]
pub async fn claude_stats(state: State<'_, AppState>) -> R<claude_stats::ClaudeStats> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    sql(claude_stats::stats(&db, chrono::Local::now().date_naive()))
}

/// Connected Bluetooth devices that report a battery level.
#[tauri::command]
pub async fn bluetooth_devices() -> R<Vec<devices::Device>> {
    blocking(|| devices::scan().found).await
}

// --------------------------------------------------------------------- audio

#[tauri::command]
pub async fn audio_mixer() -> R<audio::Mixer> {
    blocking(audio::mixer).await?
}

#[tauri::command]
pub async fn audio_set_master(volume: f32) -> R<()> {
    blocking(move || audio::set_master(volume)).await?
}

#[tauri::command]
pub async fn audio_set_master_mute(on: bool) -> R<()> {
    blocking(move || audio::set_master_mute(on)).await?
}

#[tauri::command]
pub async fn audio_set_mic_mute(on: bool) -> R<()> {
    blocking(move || audio::set_mic_mute(on)).await?
}

#[tauri::command]
pub async fn audio_set_app(pid: u32, volume: f32) -> R<()> {
    blocking(move || audio::set_app_volume(pid, volume)).await?
}

#[tauri::command]
pub async fn audio_set_app_mute(pid: u32, on: bool) -> R<()> {
    blocking(move || audio::set_app_mute(pid, on)).await?
}

// ------------------------------------------------------------ quick controls

/// `minutes`: 0 = off, -1 = until turned off. Returns the new state.
#[tauri::command]
pub fn awake_set(minutes: i64) -> i64 {
    controls::keep_awake(minutes);
    controls::awake_state()
}

#[tauri::command]
pub fn awake_get() -> i64 {
    controls::awake_state()
}

#[tauri::command]
pub fn dark_mode_get() -> bool {
    controls::dark_mode()
}

#[tauri::command]
pub async fn dark_mode_set(dark: bool) -> R<()> {
    blocking(move || controls::set_dark_mode(dark)).await?
}

#[tauri::command]
pub async fn lock_pc() -> R<()> {
    blocking(controls::lock_pc).await?
}

// ----------------------------------------------------------------- files

#[tauri::command]
pub async fn downloads_list(days: u64) -> R<Vec<controls::Download>> {
    let dir = controls::downloads_dir().ok_or("Can't find your Downloads folder.")?;
    blocking(move || controls::recent_files(&dir, days.clamp(1, 30))).await
}

/// Saves the day ticket (a PNG in base64) among the user's pictures; returns where.
#[tauri::command]
pub async fn ticket_save(png: String, day: String) -> R<String> {
    blocking(move || {
        let dir = controls::user_folder("Pictures").filter(|d| d.is_dir()).or_else(controls::downloads_dir).ok_or("Can't find your Pictures folder.")?;
        controls::save_ticket(&dir, &png, &day)
    })
    .await?
}

#[tauri::command]
pub async fn show_in_folder(path: String) -> R<()> {
    blocking(move || controls::show_in_folder(&path)).await?
}

#[tauri::command(async)]
pub fn file_open(app: AppHandle, window: tauri::WebviewWindow, path: String) -> R<()> {
    if window.label() != "notch" {
        return Err("Files open from the notch".into());
    }
    if !std::path::Path::new(&path).exists() {
        return Err("That file is no longer there.".into());
    }
    crate::picked::may_open(&app, &path)?;
    open_outside(&app, &path)
}

/// Drag a file from the Shelf into another app. Answers when it's let go.
#[tauri::command]
pub async fn file_drag_out(window: tauri::WebviewWindow, path: String) -> R<()> {
    crate::drag_out::run(window, path).await
}

#[derive(Serialize)]
pub struct Converted {
    pub src: String,
    pub out: Option<String>,
    pub error: Option<String>,
}

#[tauri::command]
pub async fn image_convert(paths: Vec<String>, format: String, quality: u8, max_side: u32) -> R<Vec<Converted>> {
    blocking(move || {
        paths
            .into_iter()
            .map(|src| match convert::convert(&src, &format, quality, max_side) {
                Ok(out) => Converted { src, out: Some(out), error: None },
                Err(e) => Converted { src, out: None, error: Some(e) },
            })
            .collect()
    })
    .await
}

// --------------------------------------------------------------- colour pick

#[tauri::command]
pub fn color_pick(app: AppHandle) -> R<()> {
    let a = app.clone();
    let start = move || {
        color::pick(move |ev| {
            let _ = match ev {
                color::Event::Hover(p) => a.emit("color:hover", p),
                color::Event::Picked(p) => a.emit("color:picked", p),
                color::Event::Cancelled => a.emit("color:cancelled", ()),
            };
        })
    };
    // macOS shows its sampler from the main thread.
    #[cfg(target_os = "macos")]
    return app
        .run_on_main_thread(move || {
            let _ = start();
        })
        .map_err(|e| e.to_string());
    #[cfg(not(target_os = "macos"))]
    {
        let _ = &app;
        start()
    }
}

/// Font finder: hover shows the font under the pointer, click copies it.
/// Its own threads on both platforms (see system/font.rs).
#[tauri::command]
pub fn font_pick(app: AppHandle) -> R<()> {
    let a = app.clone();
    font::pick(move |ev| {
        let _ = match ev {
            font::Event::Hover(f) => a.emit("font:hover", f),
            font::Event::Picked(f) => a.emit("font:picked", f),
            font::Event::NotFound => a.emit("font:notfound", ()),
            font::Event::Cancelled => a.emit("font:cancelled", ()),
        };
    })
}

// -------------------------------------------------------------------- rates

/// Currency rates for the command bar. Fresh ones every 6 hours; if the
/// network is down, the last saved ones (the caller shows their date).
#[tauri::command]
pub async fn fx_rates(state: State<'_, AppState>) -> R<Option<fx::Rates>> {
    let saved: Option<fx::Rates> = setting(&state, "fx.rates").and_then(|s| serde_json::from_str(&s).ok());
    let now = chrono::Utc::now().timestamp();
    if let Some(r) = &saved {
        if now - r.fetched_at < 6 * 3600 {
            return Ok(saved);
        }
    }
    match fx::fetch(&state.http).await {
        Ok(r) => {
            if let Ok(db) = state.db.lock() {
                let _ = db::set_setting(&db, "fx.rates", &serde_json::to_string(&r).unwrap_or_default());
            }
            Ok(Some(r))
        }
        Err(e) if saved.is_none() => Err(e),
        Err(_) => Ok(saved),
    }
}

#[cfg(test)]
mod cal_status_tests {
    use super::*;

    /// What the notch is told at the start, before any calendar has answered.
    #[test]
    fn own_events_show_before_anything_answers() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        let state = AppState {
            db: std::sync::Mutex::new(conn),
            data_dir: std::env::temp_dir(),
            http: reqwest::Client::new(),
            tokens: Default::default(),
            timers: Default::default(),
            media: Default::default(),
            cache: Default::default(),
        };
        let soon = chrono::Utc::now().timestamp() + 3600;
        let event = serde_json::json!({ "id": 0, "title": "Dentist", "start": soon, "end": soon + 1800, "all_day": false });
        mycal::save(&state.db.lock().unwrap(), serde_json::from_value(event).unwrap()).unwrap();
        refresh_my_events_cache(&state);
        let c = state.cache.lock().unwrap();
        assert_eq!(c.events.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["Dentist"]);
        assert_eq!(c.cal_status.refreshed_at, 0, "no calendar has answered yet");
    }

    fn ev(account: &str, id: &str, start: i64) -> calendar::Event {
        calendar::Event {
            account: account.into(),
            calendar: String::new(),
            color: String::new(),
            id: id.into(),
            title: id.into(),
            location: String::new(),
            description: String::new(),
            start,
            end: start + 1800,
            all_day: false,
            link: String::new(),
            meet: String::new(),
            holiday: false,
            shared: false,
        }
    }

    fn page(events: Vec<calendar::Event>, errors: &[(&str, &str)]) -> EventsPage {
        EventsPage { events, errors: errors.iter().map(|(a, e)| (a.to_string(), e.to_string())).collect(), shared: vec![] }
    }

    #[test]
    fn local_event_plus_provider_failure() {
        let vis = vec!["a@x.com".to_string(), mycal::ACCOUNT.to_string()];
        let (events, st) = merge_refresh(&[], page(vec![ev(mycal::ACCOUNT, "mine", 100)], &[("a@x.com", "offline: timed out")]), &vis, &[], 0, 0);
        assert_eq!(events.len(), 1);
        assert_eq!(st.checked, 1);
        assert_eq!(st.attention.len(), 1);
        assert_eq!(st.attention[0].reason, "error");
        assert!(!st.attention[0].last_known);
    }

    #[test]
    fn failed_calendar_keeps_last_known_events() {
        let vis = vec!["a@x.com".to_string()];
        let prev = vec![ev("a@x.com", "standup", 500), ev("a@x.com", "over", -5000)];
        let (events, st) = merge_refresh(&prev, page(vec![], &[("a@x.com", "offline")]), &vis, &[], 0, 0);
        assert_eq!(events.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), vec!["standup"]);
        assert!(st.attention[0].last_known);
    }

    #[test]
    fn all_succeeded_no_events_is_clear() {
        let vis = vec!["a@x.com".to_string(), mycal::ACCOUNT.to_string()];
        let (events, st) = merge_refresh(&[], page(vec![], &[]), &vis, &[], 1, 0);
        assert!(events.is_empty());
        assert!(st.attention.is_empty());
        assert_eq!((st.checked, st.hidden), (2, 1));
    }

    #[test]
    fn removed_account_cannot_repopulate() {
        // The fetch began with b@ visible; b@ was removed before it answered.
        let still = vec!["a@x.com".to_string()];
        let prev = vec![ev("b@x.com", "old", 500)];
        let (events, st) = merge_refresh(&prev, page(vec![ev("b@x.com", "late", 900)], &[("b@x.com", "slow")]), &still, &[], 0, 0);
        assert!(events.is_empty());
        assert!(st.attention.is_empty());
    }

    #[test]
    fn signed_out_calendar_needs_attention() {
        let (_, st) = merge_refresh(&[], page(vec![], &[]), &[mycal::ACCOUNT.to_string()], &["c@x.com".to_string()], 0, 0);
        assert_eq!(st.attention[0].reason, "sign_in");
    }

    #[test]
    fn my_events_error_maps_to_its_account() {
        let vis = vec![mycal::ACCOUNT.to_string()];
        let (_, st) = merge_refresh(&[], page(vec![], &[(mycal::CALENDAR, "database busy")]), &vis, &[], 0, 0);
        assert_eq!(st.attention[0].account, mycal::ACCOUNT);
        assert_eq!(st.checked, 0);
    }
}

#[cfg(test)]
mod waiting_tests {
    /// These can wait for a person (a password window) or for a network drive,
    /// which the main thread must never do: hang.rs ends Aru after a minute.
    #[test]
    fn commands_that_can_wait_long_stay_off_the_main_thread() {
        let code = include_str!("commands.rs").replace("\r\n", "\n");
        for name in ["update_install", "google_client_ready", "google_client_save", "google_client_find", "google_client_use", "accounts_list", "account_remove", "vault_list", "vault_add", "vault_remove", "vault_read", "vault_write", "vault_create", "file_open"] {
            assert!(code.contains(&format!("#[tauri::command(async)]\npub fn {name}(")), "{name}");
        }
    }
}

#[cfg(test)]
mod water_tests {
    use super::clamp_water;

    #[test]
    fn water_delta_cannot_overflow_or_go_negative() {
        assert_eq!(clamp_water(5, i64::MAX), 40);
        assert_eq!(clamp_water(i64::MAX, 1), 40);
        assert_eq!(clamp_water(5, i64::MIN), 0);
        assert_eq!(clamp_water(5, -2), 3);
    }
}
