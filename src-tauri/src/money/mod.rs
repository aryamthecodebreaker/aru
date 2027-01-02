//! Money tracking from email: sync, store, summaries, subscriptions.

pub mod parsers;

use std::collections::HashSet;
use std::sync::Mutex;

use rusqlite::{params, Connection};
use serde::Serialize;

use crate::google::gmail;
use crate::mail::imap::MoneyMail;
use crate::AppState;
use parsers::{Email, Kind, Parsed};

#[derive(Serialize, Debug, Clone)]
pub struct Txn {
    pub id: i64,
    pub account: String,
    pub msg_id: String,
    pub date: i64,
    pub amount_minor: i64,
    pub currency: String,
    pub direction: String,
    pub counterparty: String,
    pub category: String,
    pub source: String,
    pub subject: String,
    pub period: Option<String>,
    pub hidden: bool,
}

fn kind_str(k: Kind) -> &'static str {
    match k {
        Kind::Wallet => "wallet",
        Kind::Receipt => "receipt",
        Kind::Payout => "payout",
    }
}

pub fn insert(conn: &Connection, account: &str, msg_id: &str, date: i64, subject: &str, p: &Parsed) -> rusqlite::Result<bool> {
    let n = conn.execute(
        "INSERT OR IGNORE INTO transactions
         (account, msg_id, date, amount_minor, currency, direction, counterparty, category, source, subject, kind, period)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            account,
            msg_id,
            date,
            p.amount_minor,
            p.currency,
            p.direction.as_str(),
            p.counterparty,
            p.category,
            p.source,
            subject,
            kind_str(p.kind),
            p.period
        ],
    )?;
    Ok(n > 0)
}

/// A wallet debit (e.g. FamApp "paid ₹1950 to Google Play") is the same money
/// as a merchant receipt for the same amount within 36 hours. Keep the
/// receipt (it names what was bought) and hide the wallet line. One receipt
/// stands for one payment, so it hides at most one line of each app or bank:
/// the nearest in time. Worked out afresh each time, as mail arrives in any
/// order. Returns how many lines changed.
pub fn link_duplicates(conn: &Connection) -> rusqlite::Result<usize> {
    const NEAR: i64 = 36 * 3600;
    let pairs: Vec<(i64, i64, String)> = conn
        .prepare(
            "SELECT w.id, r.id, w.source FROM transactions w JOIN transactions r
               ON r.kind = 'receipt' AND r.direction = 'out' AND r.amount_minor = w.amount_minor
              AND r.currency = w.currency AND r.date BETWEEN w.date - ?1 AND w.date + ?1
             WHERE w.kind = 'wallet' AND w.direction = 'out' AND w.overridden = 0
             ORDER BY ABS(r.date - w.date), w.id, r.id",
        )?
        .query_map([NEAR], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let (mut lines, mut used) = (HashSet::new(), HashSet::new());
    for (line, receipt, source) in pairs {
        if !lines.contains(&line) && used.insert((receipt, source)) {
            lines.insert(line);
        }
    }
    let were: Vec<(i64, bool)> = conn
        .prepare("SELECT id, hidden FROM transactions WHERE kind = 'wallet' AND direction = 'out' AND overridden = 0")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (id, hidden) in were {
        if hidden != lines.contains(&id) {
            changed += conn.execute("UPDATE transactions SET hidden = ?2 WHERE id = ?1", params![id, !hidden])?;
        }
    }
    Ok(changed)
}

/// Rows filed under "AI & software" by a name that only looked like one
/// ("Hanuman" has "numa" in it, before 0.3.22). The user's own choices stay.
fn refile_ai(conn: &Connection) -> rusqlite::Result<()> {
    let rows: Vec<(i64, String, String, String)> = conn
        .prepare("SELECT id, counterparty, kind, source FROM transactions WHERE category = 'AI & software' AND direction = 'out' AND overridden = 0")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, who, kind, source) in rows {
        let otherwise = match (kind.as_str(), source.as_str()) {
            ("wallet", _) => "Payments",
            (_, "Google Play") => "Apps & subscriptions",
            _ => "Shopping",
        };
        let category = parsers::categorize(&who, parsers::Direction::Out, otherwise);
        if category == otherwise {
            conn.execute("UPDATE transactions SET category = ?2 WHERE id = ?1", params![id, category])?;
        }
    }
    Ok(())
}

fn row_to_txn(r: &rusqlite::Row) -> rusqlite::Result<Txn> {
    Ok(Txn {
        id: r.get(0)?,
        account: r.get(1)?,
        msg_id: r.get(2)?,
        date: r.get(3)?,
        amount_minor: r.get(4)?,
        currency: r.get(5)?,
        direction: r.get(6)?,
        counterparty: r.get(7)?,
        category: r.get(8)?,
        source: r.get(9)?,
        subject: r.get(10)?,
        period: r.get(11)?,
        hidden: r.get::<_, i64>(12)? != 0,
    })
}

const COLS: &str = "id, account, msg_id, date, amount_minor, currency, direction, counterparty, category, source, subject, period, hidden";

pub fn list(conn: &Connection, from: i64, to: i64) -> rusqlite::Result<Vec<Txn>> {
    let mut s = conn.prepare(&format!(
        "SELECT {COLS} FROM transactions WHERE date >= ?1 AND date < ?2 ORDER BY date DESC"
    ))?;
    let rows = s.query_map(params![from, to], row_to_txn)?;
    rows.collect()
}

/// These rows, still visible (a hidden duplicate is not news).
pub fn by_ids(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<Txn>> {
    let mut s = conn.prepare(&format!("SELECT {COLS} FROM transactions WHERE id = ?1 AND hidden = 0"))?;
    let mut out = vec![];
    for id in ids {
        if let Some(t) = s.query_map([id], row_to_txn)?.next() {
            out.push(t?);
        }
    }
    Ok(out)
}

/// Which newly stored incoming rows deserve a "money received" alert: none
/// from an account's first (year-long) sync, and none dated more than three
/// days back. A receipt that arrives late is added quietly, not announced.
pub fn alert_worthy(new_in: &[Txn], backfill: bool, now: i64) -> Vec<&Txn> {
    if backfill {
        return vec![];
    }
    new_in.iter().filter(|t| t.direction == "in" && !t.hidden && t.date > now - 3 * 86_400).collect()
}

pub fn recent(conn: &Connection, limit: i64) -> rusqlite::Result<Vec<Txn>> {
    let mut s = conn.prepare(&format!("SELECT {COLS} FROM transactions WHERE hidden = 0 ORDER BY date DESC LIMIT ?1"))?;
    let rows = s.query_map([limit], row_to_txn)?;
    rows.collect()
}

#[derive(Serialize, Debug, Default, PartialEq)]
pub struct Totals {
    pub currency: String,
    pub income_minor: i64,
    pub spent_minor: i64,
}

#[derive(Serialize, Debug)]
pub struct CategoryTotal {
    pub category: String,
    pub direction: String,
    pub currency: String,
    pub amount_minor: i64,
    pub count: i64,
}

#[derive(Serialize, Debug)]
pub struct Summary {
    pub totals: Vec<Totals>,
    pub categories: Vec<CategoryTotal>,
}

pub fn summary(conn: &Connection, from: i64, to: i64) -> rusqlite::Result<Summary> {
    let mut s = conn.prepare(
        "SELECT currency,
                SUM(CASE WHEN direction='in' THEN amount_minor ELSE 0 END),
                SUM(CASE WHEN direction='out' THEN amount_minor ELSE 0 END)
         FROM transactions WHERE hidden = 0 AND date >= ?1 AND date < ?2
         GROUP BY currency ORDER BY currency = 'INR' DESC, currency",
    )?;
    let totals = s
        .query_map(params![from, to], |r| Ok(Totals { currency: r.get(0)?, income_minor: r.get(1)?, spent_minor: r.get(2)? }))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut s = conn.prepare(
        "SELECT category, direction, currency, SUM(amount_minor), COUNT(*)
         FROM transactions WHERE hidden = 0 AND date >= ?1 AND date < ?2
         GROUP BY category, direction, currency ORDER BY SUM(amount_minor) DESC",
    )?;
    let categories = s
        .query_map(params![from, to], |r| {
            Ok(CategoryTotal { category: r.get(0)?, direction: r.get(1)?, currency: r.get(2)?, amount_minor: r.get(3)?, count: r.get(4)? })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Summary { totals, categories })
}

pub fn set_override(conn: &Connection, id: i64, category: &str, direction: &str, hidden: bool) -> Result<(), String> {
    if direction != "in" && direction != "out" {
        return Err("direction must be in or out".into());
    }
    conn.execute(
        "UPDATE transactions SET category = ?2, direction = ?3, hidden = ?4, overridden = 1 WHERE id = ?1",
        params![id, category.trim(), direction, hidden as i64],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// --------------------------------------------------------- subscriptions

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Subscription {
    pub name: String,
    pub amount_minor: i64,
    pub currency: String,
    pub period: String,
    pub last_charged: i64,
    pub next_renewal: i64,
    pub charges: i64,
    pub ai: bool,
    /// How sure Aru is: "stated" (a receipt says it recurs), "repeated"
    /// (2+ month-apart charges) or "possible" (one month-apart pair only,
    /// which two unrelated purchases can also make).
    pub basis: &'static str,
    /// Dates (secs) of the charges behind it, oldest first.
    pub dates: Vec<i64>,
}

/// Recurring charges: receipts that say they recur, or the same merchant
/// charged about a month apart. Grouped per merchant, currency and account,
/// so an INR and a USD purchase at one store never look like one plan.
pub fn subscriptions(conn: &Connection) -> rusqlite::Result<Vec<Subscription>> {
    let mut s = conn.prepare(
        "SELECT counterparty, amount_minor, currency, date, period, category, account FROM transactions
         WHERE direction = 'out' AND hidden = 0 ORDER BY counterparty, currency, account, date",
    )?;
    type Row = (String, i64, String, i64, Option<String>, String, String);
    let rows: Vec<Row> = s
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = vec![];
    let mut i = 0;
    while i < rows.len() {
        let key = (&rows[i].0, &rows[i].2, &rows[i].6);
        let group: Vec<_> = rows[i..].iter().take_while(|r| (&r.0, &r.2, &r.6) == key).cloned().collect();
        i += group.len();
        let name = group[0].0.clone();
        let last = group.last().expect("non-empty group");
        let stated = group.iter().rev().find_map(|r| r.4.clone());
        let gaps: Vec<i64> = group.windows(2).map(|w| w[1].3 - w[0].3).collect();
        let monthly_gaps = gaps.iter().filter(|g| (25 * 86_400..=35 * 86_400).contains(*g)).count();
        let (period, basis) = match stated {
            Some(p) => (p, "stated"),
            None if monthly_gaps >= 2 => ("month".into(), "repeated"),
            None if monthly_gaps == 1 => ("month".into(), "possible"),
            None => continue,
        };
        let step = if period == "year" { 365 * 86_400 } else { 30 * 86_400 };
        let mut next = last.3 + step;
        if period == "month" {
            if let Some(dt) = chrono::DateTime::from_timestamp(last.3, 0) {
                if let Some(n) = dt.checked_add_months(chrono::Months::new(1)) {
                    next = n.timestamp();
                }
            }
        }
        out.push(Subscription {
            name,
            amount_minor: last.1,
            currency: last.2.clone(),
            period,
            last_charged: last.3,
            next_renewal: next,
            charges: group.len() as i64,
            ai: last.5 == "AI & software",
            basis,
            dates: group.iter().map(|r| r.3).collect(),
        });
    }
    out.sort_by_key(|s| s.next_renewal);
    Ok(out)
}

// ------------------------------------------------------------------ sync

#[derive(Serialize)]
pub struct SyncResult {
    pub account: String,
    pub scanned: usize,
    pub added: usize,
    /// False when more mail is left for the next sync.
    pub complete: bool,
    /// Money received that this sync stored for the first time.
    #[serde(skip)]
    pub new_in: Vec<Txn>,
    /// The account's first sync (a year of history): nothing in it is news.
    #[serde(skip)]
    pub backfill: bool,
}

fn seen_ids(state: &AppState) -> Result<std::collections::HashSet<String>, String> {
    let db = state.db.lock().map_err(|_| "database busy")?;
    let mut s = db.prepare("SELECT msg_id FROM money_seen").map_err(|e| e.to_string())?;
    let rows = s.query_map([], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

/// Most money emails fetched in one sync. A bigger backlog is finished by
/// the next syncs, which skip what is already seen.
pub const BATCH: usize = 1500;

/// Money mail for one sync, and whether it covered everything: false when
/// the batch cap was hit or some messages failed to load. An incomplete
/// sync must not move the sync time forward, or the rest is never fetched.
pub struct Fetched {
    pub scanned: usize,
    pub mails: Vec<MoneyMail>,
    pub complete: bool,
}

/// Money mail through the Gmail API (Google sign-in accounts).
async fn gmail_money_mail(state: &AppState, account: &str, since: Option<i64>) -> Result<Fetched, String> {
    let window = match since {
        Some(t) => format!(" after:{t}"),
        None => " newer_than:365d".to_string(),
    };
    let q = format!("({}){window}", parsers::money_query());
    let seen = seen_ids(state)?;
    // Skip seen ids while listing, so the cap counts only new mail and a
    // backlog bigger than one batch still moves forward run after run.
    let mut fresh: Vec<String> = vec![];
    let mut page: Option<String> = None;
    let mut capped = false;
    loop {
        let (batch, next) = gmail::list_ids(state, account, &q, page.as_deref(), 500).await?;
        fresh.extend(batch.into_iter().filter(|id| !seen.contains(id)));
        if fresh.len() >= BATCH {
            capped = next.is_some() || fresh.len() > BATCH;
            fresh.truncate(BATCH);
            break;
        }
        match next {
            Some(n) => page = Some(n),
            None => break,
        }
    }

    use futures_util::stream::{self, StreamExt};
    let scanned = fresh.len();
    let fetched: Vec<_> = stream::iter(fresh)
        .map(|id| async move { (id.clone(), gmail::get_raw(state, account, &id, "full").await) })
        .buffer_unordered(8)
        .collect()
        .await;
    let mut out = vec![];
    let mut failed = false;
    for (id, res) in fetched {
        let m = match res {
            Ok(m) => m,
            Err(_) => {
                // Not marked seen: the next sync tries it again.
                failed = true;
                continue;
            }
        };
        let p = m.payload.as_ref();
        out.push(MoneyMail {
            from: p.map(|p| gmail::header(p, "From").to_string()).unwrap_or_default(),
            subject: p.map(|p| gmail::header(p, "Subject").to_string()).unwrap_or_default(),
            body: p.map(gmail::plain_text).unwrap_or_default(),
            date: m.internal_date.as_deref().and_then(|d| d.parse::<i64>().ok()).unwrap_or(0) / 1000,
            id,
        });
    }
    Ok(Fetched { scanned, mails: out, complete: !capped && !failed })
}

/// The setting that says when an account's money mail was last read in full.
/// "2": every inbox is read once more, for the bank alerts Aru used to skip.
/// Money.tsx reads it too.
pub fn synced_key(account: &str) -> String {
    format!("money.synced2.{account}")
}

/// Erase what Money read from accounts that are no longer in Aru, and wipe it
/// from the file. Runs when one is removed, and at each start for those an
/// older version left. Says whether there was any.
pub fn forget_removed(conn: &Connection) -> rusqlite::Result<bool> {
    let tx = conn.unchecked_transaction()?;
    let gone = tx.execute("DELETE FROM transactions WHERE account NOT IN (SELECT email FROM accounts)", [])?
        + tx.execute("DELETE FROM settings WHERE key LIKE 'money.synced%' AND key NOT IN (SELECT 'money.synced2.' || email FROM accounts)", [])?;
    if gone == 0 {
        return Ok(false);
    }
    // These marks don't say whose they are. Without them the next sync reads
    // the last days again, and an account added again is read from the start.
    tx.execute("DELETE FROM money_seen", [])?;
    link_duplicates(&tx)?;
    tx.commit()?;
    // The old pages are still in the file beside the database until now.
    conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    Ok(true)
}

/// Fetch new money emails for `account` and store what parses. First run
/// looks back a year; later runs only look at mail since the last complete
/// sync. Works for Google sign-in and app-password (IMAP) accounts alike.
pub async fn sync(state: &AppState, account: &str) -> Result<SyncResult, String> {
    let key = synced_key(account);
    let since = {
        let db = state.db.lock().map_err(|_| "database busy")?;
        crate::db::get_setting(&db, &key).and_then(|s| s.parse::<i64>().ok())
    };
    let started = chrono::Utc::now().timestamp();
    let since = since.map(|t| t - 2 * 86_400);

    let got = match crate::mail::imap_config_for(state, account)? {
        Some(cfg) => {
            let seen = seen_ids(state)?;
            crate::mail::imap::money_mail(&cfg, account, since.unwrap_or(started - 365 * 86_400), move |id| seen.contains(id)).await?
        }
        None => gmail_money_mail(state, account, since).await?,
    };

    let stored = store(&state.db, account, &got, started)?;
    // It may have been removed while its mail was being read.
    forget_removed(&*state.db.lock().map_err(|_| "database busy")?).map_err(|e| e.to_string())?;
    Ok(SyncResult {
        account: account.to_string(),
        scanned: got.scanned,
        added: stored.added,
        complete: stored.complete,
        new_in: stored.new_in,
        backfill: since.is_none(),
    })
}

/// Mails stored in one go. The whole app waits for the database while a go
/// is written, so a year of mail is split up.
const STORE_CHUNK: usize = 250;

struct Stored {
    added: usize,
    complete: bool,
    new_in: Vec<Txn>,
}

/// Store what parses. Mails are read before the database is taken, and each
/// chunk is saved whole or not at all: mail that was not saved is not marked
/// seen and the sync time stays put, so the next sync does it again.
fn store(db: &Mutex<Connection>, account: &str, got: &Fetched, started: i64) -> Result<Stored, String> {
    let (mut added, mut new_ids, mut complete) = (0, vec![], got.complete);
    let mut rest = got.mails.as_slice();
    loop {
        let (chunk, later) = rest.split_at(rest.len().min(STORE_CHUNK));
        let parsed: Vec<_> = chunk
            .iter()
            .map(|m| (m, parsers::parse(&Email { from: &m.from, subject: &m.subject, body: &m.body })))
            .collect();
        let synced = (got.complete && later.is_empty()).then_some(started);
        let saved = db
            .lock()
            .map_err(|_| "database busy".to_string())
            .and_then(|mut db| store_chunk(&mut db, account, &parsed, synced).map_err(|e| e.to_string()));
        match saved {
            Ok((n, ids)) => {
                added += n;
                new_ids.extend(ids);
            }
            // Earlier chunks are saved and may hold news: tell of those.
            Err(_) if rest.len() < got.mails.len() => {
                complete = false;
                break;
            }
            Err(e) => return Err(e),
        }
        if later.is_empty() {
            break;
        }
        rest = later;
    }
    let new_in = db.lock().ok().and_then(|db| by_ids(&db, &new_ids).ok()).unwrap_or_default();
    Ok(Stored { added, complete, new_in })
}

/// One chunk in one transaction, with the sync time when it is the last one.
/// Returns how many rows are new, and the ids of those that are money in.
fn store_chunk(db: &mut Connection, account: &str, mails: &[(&MoneyMail, Option<Parsed>)], synced: Option<i64>) -> rusqlite::Result<(usize, Vec<i64>)> {
    let tx = db.transaction()?;
    let (mut added, mut new_ids) = (0, vec![]);
    for (m, parsed) in mails {
        if let Some(parsed) = parsed {
            if insert(&tx, account, &m.id, m.date, &m.subject, parsed)? {
                added += 1;
                if parsed.direction == parsers::Direction::In {
                    new_ids.push(tx.last_insert_rowid());
                }
            }
        }
        tx.execute("INSERT OR IGNORE INTO money_seen(msg_id) VALUES (?1)", [&m.id])?;
    }
    // Also when nothing is new: the user may have changed a row since.
    link_duplicates(&tx)?;
    refile_ai(&tx)?;
    if let Some(at) = synced {
        crate::db::set_setting(&tx, &synced_key(account), &at.to_string())?;
    }
    tx.commit()?;
    Ok((added, new_ids))
}

#[cfg(test)]
mod tests {
    use super::*;
    use parsers::Direction;

    fn conn() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        crate::db::migrate(&c).unwrap();
        c
    }

    fn txn(amount: i64, dir: Direction, who: &str, kind: Kind, period: Option<&str>) -> Parsed {
        Parsed {
            amount_minor: amount,
            currency: "INR".into(),
            direction: dir,
            counterparty: who.into(),
            category: parsers::categorize(who, dir, "Payments"),
            source: "test",
            kind,
            period: period.map(str::to_string),
        }
    }

    #[test]
    fn wallet_debit_hidden_when_receipt_matches() {
        let c = conn();
        let day = 1_795_452_648;
        insert(&c, "a", "m1", day, "", &txn(195_000, Direction::Out, "Google Play", Kind::Wallet, None)).unwrap();
        insert(&c, "a", "m2", day + 120, "", &txn(195_000, Direction::Out, "ChatGPT Plus", Kind::Receipt, Some("month"))).unwrap();
        insert(&c, "a", "m3", day, "", &txn(75_000, Direction::In, "RAVI", Kind::Wallet, None)).unwrap();
        assert!(!insert(&c, "a", "m3", day, "", &txn(75_000, Direction::In, "RAVI", Kind::Wallet, None)).unwrap());
        assert_eq!(link_duplicates(&c).unwrap(), 1);
        let s = summary(&c, 0, i64::MAX).unwrap();
        assert_eq!(s.totals, vec![Totals { currency: "INR".into(), income_minor: 75_000, spent_minor: 195_000 }]);
    }

    fn mails(n: usize) -> Vec<MoneyMail> {
        (0..n)
            .map(|i| {
                let amt = 100 + i % 7;
                let (from, subject, body) = match i % 4 {
                    0 => ("FamApp <no-reply@famapp.in>", "Payment", format!("You paid ₹{amt} to Shop {i} at 10:00 PM.")),
                    1 => ("Stripe <receipts@stripe.com>", "Your receipt from Vendor #1", format!("Amount paid ₹{amt}.00")),
                    2 => ("FamApp <no-reply@famapp.in>", "Payment", format!("You received ₹{amt} from RAVI at 10:00 PM.")),
                    _ => ("News <hi@news.example>", "How to invoice", "Hello".into()),
                };
                MoneyMail { id: format!("m{i}"), from: from.into(), subject: subject.into(), body, date: 1_790_000_000 - i as i64 * 3600 }
            })
            .collect()
    }

    fn count(db: &Mutex<Connection>, sql: &str) -> i64 {
        db.lock().unwrap().query_row(sql, [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn a_sync_writes_in_a_few_goes_not_one_per_mail() {
        // Each commit waits for the disk with the whole app locked out, and
        // adds at least one page to the WAL file.
        let dir = std::env::temp_dir().join(format!("aru-money-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let c = crate::db::open(&dir.join("t.db")).unwrap();
        c.query_row("PRAGMA wal_autocheckpoint = 0", [], |_| Ok(())).unwrap();
        c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(())).unwrap();
        let db = Mutex::new(c);
        let got = Fetched { scanned: 400, mails: mails(400), complete: true };
        let r = store(&db, "a", &got, 7).unwrap();
        let used = std::fs::metadata(dir.join("t.db-wal")).unwrap().len() / 4096;
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(r.added > 100 && r.complete, "{} added", r.added);
        assert!(used < 200, "{used} pages for 400 mails");
    }

    #[test]
    fn a_sync_that_fails_half_way_is_done_again() {
        let synced = |db: &Mutex<Connection>| crate::db::get_setting(&db.lock().unwrap(), &synced_key("a"));
        let rows = |db: &Mutex<Connection>| -> Vec<String> {
            let db = db.lock().unwrap();
            let mut s = db.prepare("SELECT msg_id || '|' || amount_minor || '|' || direction || '|' || hidden FROM transactions ORDER BY id").unwrap();
            let v = s.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
            v
        };
        let got = Fetched { scanned: 600, mails: mails(600), complete: true };
        let good = Mutex::new(conn());
        store(&good, "a", &got, 7).unwrap();
        assert_eq!(synced(&good).as_deref(), Some("7"));
        assert!(rows(&good).iter().any(|r| r.ends_with("|1")), "some lines are hidden");
        // Mail 10 (first chunk), then 300 (second), can't be written.
        for (bad, saved) in [(10, 0), (300, STORE_CHUNK as i64)] {
            let db = Mutex::new(conn());
            db.lock().unwrap().execute_batch(&format!("CREATE TRIGGER full BEFORE INSERT ON money_seen WHEN NEW.msg_id = 'm{bad}' BEGIN SELECT RAISE(ABORT, 'disk full'); END")).unwrap();
            match store(&db, "a", &got, 7) {
                Ok(r) => assert!(saved > 0 && !r.complete && !r.new_in.is_empty()),
                Err(e) => assert!(saved == 0 && e.contains("disk full"), "{e}"),
            }
            assert_eq!(count(&db, "SELECT COUNT(*) FROM money_seen"), saved);
            assert_eq!(synced(&db), None);
            db.lock().unwrap().execute_batch("DROP TRIGGER full").unwrap();
            // The next sync skips what is seen, as sync() does.
            let left = Fetched { scanned: 0, mails: mails(600).split_off(saved as usize), complete: true };
            assert!(store(&db, "a", &left, 8).unwrap().complete);
            assert_eq!(synced(&db).as_deref(), Some("8"));
            assert_eq!(rows(&db), rows(&good));
        }
    }

    #[test]
    fn a_changed_row_is_paired_again_without_new_mail() {
        let c = conn();
        let day = 1_795_452_648;
        insert(&c, "a", "w", day, "", &txn(50_000, Direction::Out, "Shop", Kind::Wallet, None)).unwrap();
        insert(&c, "a", "r", day + 36 * 3600, "", &txn(50_000, Direction::Out, "Shop", Kind::Receipt, None)).unwrap();
        let receipt = c.last_insert_rowid();
        let db = Mutex::new(c);
        let none = Fetched { scanned: 0, mails: vec![], complete: true };
        store(&db, "a", &none, 1).unwrap();
        assert_eq!(count(&db, "SELECT hidden FROM transactions WHERE msg_id = 'w'"), 1);
        // The user says that receipt was a refund: the payment shows again.
        set_override(&db.lock().unwrap(), receipt, "Shopping", "in", false).unwrap();
        store(&db, "a", &none, 2).unwrap();
        assert_eq!(count(&db, "SELECT hidden FROM transactions WHERE msg_id = 'w'"), 0);
    }

    #[test]
    fn a_refund_mail_is_not_spending() {
        let c = conn();
        let day = 1_795_452_648;
        let mail = |id: &str, at: i64, subject: &str, body: &str| {
            let m = Email { from: "Acme <billing@example.invalid>", subject, body };
            insert(&c, "a", id, at, subject, &parsers::parse(&m).unwrap()).unwrap();
        };
        mail("bought", day, "Your receipt", "Total $25.00");
        mail("back", day + 30 * 86_400, "Your refund receipt", "Total refunded $25.00");
        // Paid by the bank on the day of the refund, for something else.
        insert(&c, "a", "bank", day + 30 * 86_400, "", &Parsed { currency: "USD".into(), ..txn(2_500, Direction::Out, "Other shop", Kind::Wallet, None) }).unwrap();
        link_duplicates(&c).unwrap();
        let totals = &summary(&c, 0, i64::MAX).unwrap().totals[0];
        assert_eq!((totals.spent_minor, totals.income_minor), (5_000, 2_500));
        assert!(subscriptions(&c).unwrap().iter().all(|s| s.name != "Acme"));
    }

    #[test]
    fn one_receipt_hides_one_payment() {
        let c = conn();
        let day = 1_795_452_648;
        let pay = |id: &str, at: i64, source: &'static str| insert(&c, "a", id, at, "", &Parsed { source, ..txn(50_000, Direction::Out, "Shop", Kind::Wallet, None) }).unwrap();
        // Two equal payments a few hours apart; the bank tells of the second too.
        pay("m1", day, "FamApp");
        pay("m2", day + 7200, "FamApp");
        pay("m3", day + 7210, "HDFC Bank");
        insert(&c, "a", "r1", day + 7300, "", &txn(50_000, Direction::Out, "Shop", Kind::Receipt, None)).unwrap();
        // As older versions left it: the first one hidden too.
        c.execute("UPDATE transactions SET hidden = 1 WHERE msg_id = 'm1'", []).unwrap();
        assert_eq!(link_duplicates(&c).unwrap(), 3);
        assert_eq!(link_duplicates(&c).unwrap(), 0);
        assert_eq!(summary(&c, 0, i64::MAX).unwrap().totals[0].spent_minor, 100_000);
        // The other receipt arrives: both are paired.
        insert(&c, "a", "r2", day + 60, "", &txn(50_000, Direction::Out, "Shop", Kind::Receipt, None)).unwrap();
        assert_eq!(link_duplicates(&c).unwrap(), 1);
        assert_eq!(summary(&c, 0, i64::MAX).unwrap().totals[0].spent_minor, 100_000);
    }

    #[test]
    fn a_removed_account_leaves_no_money_in_the_file() {
        let dir = std::env::temp_dir().join(format!("aru-money-gone-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let c = crate::db::open(&dir.join("t.db")).unwrap();
        for who in ["sam@example.com", "kim@example.com"] {
            c.execute("INSERT INTO accounts(email, added_at, color) VALUES (?1, 1, '')", [who]).unwrap();
            crate::db::set_setting(&c, &synced_key(who), "1").unwrap();
        }
        let day = 1_795_452_648;
        // Sam's receipt hides Kim's line for the same payment.
        insert(&c, "sam@example.com", "r", day, "SamSubject", &txn(50_000, Direction::Out, "SamShop", Kind::Receipt, None)).unwrap();
        insert(&c, "kim@example.com", "w", day, "KimSubject", &txn(50_000, Direction::Out, "KimShop", Kind::Wallet, None)).unwrap();
        c.execute("UPDATE transactions SET overridden = 1 WHERE msg_id = 'r'", []).unwrap();
        c.execute("INSERT INTO money_seen VALUES ('r'), ('w')", []).unwrap();
        link_duplicates(&c).unwrap();
        assert!(!forget_removed(&c).unwrap(), "both are still here");
        assert_eq!(recent(&c, 9).unwrap().len(), 1);

        c.execute("DELETE FROM accounts WHERE email = 'sam@example.com'", []).unwrap();
        assert!(forget_removed(&c).unwrap());
        let left = recent(&c, 9).unwrap();
        assert_eq!(left.iter().map(|t| t.counterparty.as_str()).collect::<Vec<_>>(), ["KimShop"]);
        assert_eq!(crate::db::get_setting(&c, &synced_key("sam@example.com")), None);
        assert!(crate::db::get_setting(&c, &synced_key("kim@example.com")).is_some());
        assert_eq!(c.query_row("SELECT COUNT(*) FROM money_seen", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        // Aru is still open: nothing waits for it to close.
        for f in ["t.db", "t.db-wal"] {
            let text = String::from_utf8_lossy(&std::fs::read(dir.join(f)).unwrap()).into_owned();
            for word in ["SamSubject", "SamShop", "sam@example.com"] {
                assert!(!text.contains(word), "{word} is still in {f}");
            }
        }
        drop(c);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wrong_ai_rows_are_filed_again() {
        let c = conn();
        for (id, who) in [("m1", "Hanuman Stores"), ("m2", "Numa"), ("m3", "Hanuman Sweets")] {
            insert(&c, "a", id, 1, "", &Parsed { category: "AI & software".into(), ..txn(100, Direction::Out, who, Kind::Wallet, None) }).unwrap();
        }
        c.execute("UPDATE transactions SET overridden = 1 WHERE msg_id = 'm3'", []).unwrap();
        refile_ai(&c).unwrap();
        let got: Vec<String> = c.prepare("SELECT category FROM transactions ORDER BY msg_id").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(got, ["Payments", "AI & software", "AI & software"]);
    }

    #[test]
    fn subscriptions_from_stated_period_and_monthly_gaps() {
        let c = conn();
        let d0 = 1_790_000_000;
        insert(&c, "a", "p1", d0, "", &txn(195_000, Direction::Out, "ChatGPT Plus", Kind::Receipt, Some("month"))).unwrap();
        insert(&c, "a", "x1", d0, "", &txn(50_000, Direction::Out, "X", Kind::Receipt, None)).unwrap();
        insert(&c, "a", "x2", d0 + 30 * 86_400, "", &txn(50_000, Direction::Out, "X", Kind::Receipt, None)).unwrap();
        insert(&c, "a", "o1", d0, "", &txn(47_082, Direction::Out, "Cursor Rules Pack", Kind::Receipt, None)).unwrap();
        let subs = subscriptions(&c).unwrap();
        let names: Vec<_> = subs.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&"ChatGPT Plus"));
        assert!(names.contains(&"X"));
        assert!(!names.contains(&"Cursor Rules Pack"));
        let claude = subs.iter().find(|s| s.name.starts_with("ChatGPT")).unwrap();
        assert!(claude.ai);
        assert_eq!(claude.basis, "stated");
        assert!(claude.next_renewal > d0 + 27 * 86_400 && claude.next_renewal < d0 + 32 * 86_400);
        // One month-apart pair is only a possible repeat, not a confirmed plan.
        assert_eq!(subs.iter().find(|s| s.name == "X").unwrap().basis, "possible");
    }

    fn priced(amount: i64, currency: &str, who: &str) -> Parsed {
        Parsed { currency: currency.into(), ..txn(amount, Direction::Out, who, Kind::Receipt, None) }
    }

    #[test]
    fn alerts_skip_backfill_and_late_imports() {
        let c = conn();
        let now = 1_790_000_000;
        insert(&c, "a", "fresh", now - 60, "", &txn(75_000, Direction::In, "RAVI", Kind::Wallet, None)).unwrap();
        let fresh = c.last_insert_rowid();
        // Two deposits in the same second are both news.
        insert(&c, "a", "twin", now - 60, "", &txn(75_000, Direction::In, "RAVI", Kind::Wallet, None)).unwrap();
        let twin = c.last_insert_rowid();
        insert(&c, "a", "late", now - 20 * 86_400, "", &txn(10_000, Direction::In, "OLD", Kind::Wallet, None)).unwrap();
        let late = c.last_insert_rowid();
        // The same receipt twice is stored once, so it can only alert once.
        assert!(!insert(&c, "a", "fresh", now - 60, "", &txn(75_000, Direction::In, "RAVI", Kind::Wallet, None)).unwrap());
        let rows = by_ids(&c, &[fresh, twin, late]).unwrap();
        assert_eq!(alert_worthy(&rows, false, now).len(), 2);
        assert!(alert_worthy(&rows, true, now).is_empty());
    }

    #[test]
    fn two_currencies_at_one_store_are_not_a_subscription() {
        // Review p.12 counterexample: USD then INR, 29 days apart, no stated period.
        let c = conn();
        let d0 = 1_790_000_000;
        insert(&c, "a", "u1", d0, "", &priced(2_000, "USD", "Store")).unwrap();
        insert(&c, "a", "i1", d0 + 29 * 86_400, "", &priced(150_000, "INR", "Store")).unwrap();
        assert!(subscriptions(&c).unwrap().is_empty());
    }

    #[test]
    fn repeated_monthly_charges_are_an_estimate_with_their_dates() {
        let c = conn();
        let d0 = 1_790_000_000;
        for (k, id) in ["r1", "r2", "r3"].iter().enumerate() {
            insert(&c, "a", id, d0 + k as i64 * 30 * 86_400, "", &priced(50_000, "INR", "Gym")).unwrap();
        }
        let subs = subscriptions(&c).unwrap();
        assert_eq!(subs.len(), 1);
        assert_eq!(subs[0].basis, "repeated");
        assert_eq!(subs[0].dates.len(), 3);
    }

    #[test]
    fn day_summary_counts_every_row_not_only_the_recent_ones() {
        // Review p.11 / matrix D01: Home summed moneyRecent(20) and stopped at 20 rows.
        for n in [20_i64, 21, 25, 101] {
            let c = conn();
            let d0 = 1_790_000_000;
            for k in 0..n {
                insert(&c, "a", &format!("e{k}"), d0 + k, "", &priced(10_000, "INR", "Shop")).unwrap();
            }
            let recent: i64 = recent(&c, 20).unwrap().iter().map(|t| t.amount_minor).sum();
            assert_eq!(recent, 10_000 * n.min(20), "{n} rows");
            let s = summary(&c, d0, d0 + 86_400).unwrap();
            assert_eq!(s.totals[0].spent_minor, 10_000 * n, "{n} rows");
        }
    }

    #[test]
    fn day_summary_skips_hidden_rows_and_keeps_currencies_apart() {
        // Matrix D02: a hidden INR purchase and a USD deposit.
        let c = conn();
        let d0 = 1_790_000_000;
        insert(&c, "a", "inr", d0, "", &priced(50_000, "INR", "Shop")).unwrap();
        let hidden = c.last_insert_rowid();
        set_override(&c, hidden, "Shopping", "out", true).unwrap();
        insert(&c, "a", "inr2", d0 + 1, "", &priced(20_000, "INR", "Cafe")).unwrap();
        insert(&c, "a", "usd", d0 + 2, "", &Parsed { currency: "USD".into(), ..txn(3_000, Direction::In, "Client", Kind::Payout, None) }).unwrap();
        let s = summary(&c, d0, d0 + 86_400).unwrap();
        assert_eq!(
            s.totals,
            vec![
                Totals { currency: "INR".into(), income_minor: 0, spent_minor: 20_000 },
                Totals { currency: "USD".into(), income_minor: 3_000, spent_minor: 0 },
            ]
        );
    }
}
