//! SQLite storage: one connection behind a mutex, idempotent migrations,
//! and a tiny key/value settings table.

use std::collections::HashMap;
use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS settings (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS accounts (
  email      TEXT PRIMARY KEY,
  added_at   INTEGER NOT NULL,
  color      TEXT NOT NULL,
  needs_auth INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS transactions (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  account      TEXT NOT NULL,
  msg_id       TEXT NOT NULL UNIQUE,
  date         INTEGER NOT NULL,
  amount_minor INTEGER NOT NULL,
  currency     TEXT NOT NULL,
  direction    TEXT NOT NULL,
  counterparty TEXT NOT NULL,
  category     TEXT NOT NULL,
  source       TEXT NOT NULL,
  subject      TEXT NOT NULL DEFAULT '',
  kind         TEXT NOT NULL DEFAULT 'receipt',
  period       TEXT,
  hidden       INTEGER NOT NULL DEFAULT 0,
  overridden   INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_txn_date ON transactions(date);
CREATE INDEX IF NOT EXISTS idx_txn_receipt ON transactions(amount_minor, currency, date) WHERE kind = 'receipt' AND direction = 'out';
CREATE TABLE IF NOT EXISTS money_seen (
  msg_id TEXT PRIMARY KEY
);
CREATE TABLE IF NOT EXISTS notes (
  id      INTEGER PRIMARY KEY AUTOINCREMENT,
  body    TEXT NOT NULL,
  pinned  INTEGER NOT NULL DEFAULT 0,
  updated INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS clipboard (
  id     INTEGER PRIMARY KEY AUTOINCREMENT,
  text   TEXT NOT NULL,
  at     INTEGER NOT NULL,
  pinned INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS screentime (
  day     TEXT NOT NULL,
  app     TEXT NOT NULL,
  seconds INTEGER NOT NULL,
  PRIMARY KEY (day, app)
);
CREATE TABLE IF NOT EXISTS claude_files (
  path    TEXT PRIMARY KEY,
  offset  INTEGER NOT NULL,
  last_id TEXT
);
CREATE TABLE IF NOT EXISTS claude_usage (
  day        TEXT NOT NULL,
  project    TEXT NOT NULL,
  messages   INTEGER NOT NULL DEFAULT 0,
  input      INTEGER NOT NULL DEFAULT 0,
  output     INTEGER NOT NULL DEFAULT 0,
  cache_read INTEGER NOT NULL DEFAULT 0,
  tool_calls INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (day, project)
);
CREATE TABLE IF NOT EXISTS claude_sessions (
  day     TEXT NOT NULL,
  session TEXT NOT NULL,
  PRIMARY KEY (day, session)
);
"#;

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    // What is deleted is wiped, not just let go of.
    conn.pragma_update(None, "secure_delete", "ON")?;
    migrate(&conn)?;
    Ok(conn)
}

pub fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(SCHEMA)?;
    conn.execute_batch(crate::mycal::SCHEMA)?;
    conn.execute_batch(crate::news::SCHEMA)?;
    add_column(conn, "accounts", "kind", "TEXT NOT NULL DEFAULT 'google'")?;
    add_column(conn, "my_events", "first_day", "TEXT NOT NULL DEFAULT ''")?;
    add_column(conn, "my_events", "after_day", "TEXT NOT NULL DEFAULT ''")?;
    crate::mycal::migrate(conn)?;
    // Free ($0) receipts were once stored as transactions; they aren't money.
    conn.execute("DELETE FROM transactions WHERE amount_minor <= 0", [])?;
    Ok(())
}

/// `ALTER TABLE .. ADD COLUMN` once; SQLite has no IF NOT EXISTS for it.
fn add_column(conn: &Connection, table: &str, column: &str, decl: &str) -> rusqlite::Result<()> {
    let mut s = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let has = s.query_map([], |r| r.get::<_, String>(1))?.filter_map(Result::ok).any(|c| c == column);
    if !has {
        conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {decl}"))?;
    }
    Ok(())
}

pub fn get_setting(conn: &Connection, key: &str) -> Option<String> {
    // Background loops ask several times a second, all day: keep it prepared.
    conn.prepare_cached("SELECT value FROM settings WHERE key = ?1").ok()?.query_row([key], |r| r.get(0)).optional().ok().flatten()
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn all_settings(conn: &Connection) -> rusqlite::Result<HashMap<String, String>> {
    let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_idempotent_and_settings_round_trip() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap();
        assert_eq!(get_setting(&conn, "theme"), None);
        set_setting(&conn, "theme", "neon").unwrap();
        set_setting(&conn, "theme", "mono").unwrap();
        assert_eq!(get_setting(&conn, "theme").as_deref(), Some("mono"));
        assert_eq!(all_settings(&conn).unwrap().len(), 1);
    }

    #[test]
    fn accounts_get_a_kind_column_defaulting_to_google() {
        let conn = Connection::open_in_memory().unwrap();
        // An older database: accounts without `kind`.
        conn.execute_batch("CREATE TABLE accounts (email TEXT PRIMARY KEY, added_at INTEGER NOT NULL, color TEXT NOT NULL, needs_auth INTEGER NOT NULL DEFAULT 0); INSERT INTO accounts VALUES ('a@b.c', 1, '#fff', 0);").unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap();
        let k: String = conn.query_row("SELECT kind FROM accounts", [], |r| r.get(0)).unwrap();
        assert_eq!(k, "google");
    }
}
