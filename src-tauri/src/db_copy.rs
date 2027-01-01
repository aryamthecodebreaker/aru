//! A daily copy of the database, and going back to it when the database is
//! damaged (a power cut can do that). Without it Aru could never start again.

use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use rusqlite::{Connection, ErrorCode};
use tauri::Manager;

const LIVE: &str = "aru.db";
const COPY: &str = "aru-copy.db";
const DAMAGED: &str = "aru-damaged.db";
const DAY: Duration = Duration::from_secs(24 * 3600);

/// What to say when this start found the database damaged.
static NEWS: OnceLock<(&str, &str)> = OnceLock::new();

pub fn open(dir: &Path) -> rusqlite::Result<Connection> {
    let live = dir.join(LIVE);
    match crate::db::open(&live) {
        Err(e) if matches!(e.sqlite_error_code(), Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)) => {
            crate::life::log(&format!("database is damaged ({e})"));
            set_aside(dir);
            if std::fs::copy(dir.join(COPY), &live).is_ok() {
                if let Ok(conn) = crate::db::open(&live) {
                    let _ = NEWS.set(("Aru's data is back", "The file was damaged. This is the last daily copy"));
                    return Ok(conn);
                }
                let _ = std::fs::remove_file(&live);
            }
            let _ = NEWS.set(("Aru started afresh", "Its file was damaged, with no daily copy yet"));
            crate::db::open(&live)
        }
        other => other,
    }
}

/// The database and the two files SQLite keeps beside it.
const PARTS: [&str; 3] = ["", "-wal", "-shm"];

/// Keep the damaged file, in case something in it can still be saved.
fn set_aside(dir: &Path) {
    forget_damaged(dir);
    for part in PARTS {
        let _ = std::fs::rename(dir.join(format!("{LIVE}{part}")), dir.join(format!("{DAMAGED}{part}")));
    }
}

fn forget_damaged(dir: &Path) {
    for part in PARTS {
        let _ = std::fs::remove_file(dir.join(format!("{DAMAGED}{part}")));
    }
}

/// Copy everything but the clipboard's history (its pinned texts stay), which
/// is nobody's business a day later, and what comes back by itself from mail
/// and the news. Money's entries you changed stay: only they know the change,
/// and reading their mail again doesn't add them twice. Money's "read up to here" marks go with its entries, or only
/// the last days would come back.
fn save(dir: &Path) -> rusqlite::Result<()> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock();
    let new = dir.join("aru-copy.new");
    let _ = std::fs::remove_file(&new);
    Connection::open(dir.join(LIVE))?.execute("VACUUM INTO ?1", [new.to_string_lossy()])?;
    let copy = Connection::open(&new)?;
    copy.execute_batch("DELETE FROM clipboard WHERE pinned = 0; DELETE FROM transactions WHERE overridden = 0; DELETE FROM money_seen; DELETE FROM settings WHERE key LIKE 'money.synced%'; DELETE FROM news_stories; VACUUM;")?;
    drop(copy);
    if let Err(e) = std::fs::rename(&new, dir.join(COPY)) {
        crate::life::log(&format!("daily copy: {e}"));
    }
    Ok(())
}

/// Make the daily copy again now, so it doesn't keep what was just removed.
/// A copy that can't be made again goes.
pub fn refresh(dir: &Path) {
    if !dir.join(COPY).exists() {
        return;
    }
    if let Err(e) = save(dir) {
        crate::life::log(&format!("daily copy: {e}"));
        let _ = std::fs::remove_file(dir.join(COPY));
    }
}

/// Say so if this start went back to the copy, then keep the copy fresh.
pub fn start(app: &tauri::AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some((title, body)) = NEWS.get() {
            std::thread::sleep(Duration::from_secs(8));
            crate::notch::alert(&app, "restored", *title, *body, None);
        }
        let dir = app.state::<crate::AppState>().data_dir.clone();
        std::thread::sleep(Duration::from_secs(120));
        let younger = |file: &str, than: Duration| std::fs::metadata(dir.join(file)).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|age| age < than));
        loop {
            if !younger(DAMAGED, 30 * DAY) {
                forget_damaged(&dir);
            }
            if !younger(COPY, DAY) {
                if let Err(e) = save(&dir) {
                    crate::life::log(&format!("daily copy: {e}"));
                }
            }
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{get_setting, set_setting};

    #[test]
    fn a_damaged_database_goes_back_to_the_copy() {
        let dir = std::env::temp_dir().join(format!("aru-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = open(&dir).unwrap();
        set_setting(&conn, "theme", "neon").unwrap();
        conn.execute("INSERT INTO clipboard(text, at) VALUES ('private-word', 1)", []).unwrap();
        set_setting(&conn, "money.synced2.you@example.com", "1766000000").unwrap();
        for (mail, by_hand) in [("as-read", 0), ("changed", 1)] {
            conn.execute(
                "INSERT INTO transactions(account, msg_id, date, amount_minor, currency, direction, counterparty, category, source, overridden) VALUES ('you@example.com', ?1, 1, 100, 'INR', 'out', 'Shop', 'Food', 'test', ?2)",
                rusqlite::params![mail, by_hand],
            )
            .unwrap();
        }
        save(&dir).unwrap();
        save(&dir).unwrap(); // takes the place of the last one
        set_setting(&conn, "removed", "since-the-copy").unwrap();
        refresh(&dir);
        drop(conn);
        let copy = std::fs::read(dir.join(COPY)).unwrap();
        assert!(copy.windows(14).any(|w| w == b"since-the-copy"));
        assert!(!copy.windows(12).any(|w| w == b"private-word"));

        // What a power cut leaves on Windows: the right size, all zeros.
        std::fs::write(dir.join(LIVE), vec![0u8; 40960]).unwrap();
        let conn = open(&dir).unwrap();
        assert_eq!(get_setting(&conn, "theme").as_deref(), Some("neon"));
        assert_eq!(get_setting(&conn, "money.synced2.you@example.com"), None);
        let kept: Vec<String> = conn.prepare("SELECT msg_id FROM transactions").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(kept, ["changed"]);
        drop(conn);
        assert!(dir.join(DAMAGED).exists());

        // No copy that works: start anew rather than not at all.
        std::fs::write(dir.join(LIVE), "not a database, but long enough to look at").unwrap();
        std::fs::write(dir.join(COPY), "nor is this one, so there is nothing to go back to").unwrap();
        assert_eq!(get_setting(&open(&dir).unwrap(), "theme"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
