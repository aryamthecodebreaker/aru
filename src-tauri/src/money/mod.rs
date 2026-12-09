//! Money tracking from email: sync, store, summaries, subscriptions.

pub mod parsers;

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
/// receipt (it names what was bought) and hide the wallet line.
pub fn link_duplicates(conn: &Connection) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE transactions SET hidden = 1
         WHERE kind = 'wallet' AND direction = 'out' AND hidden = 0 AND overridden = 0
           AND EXISTS (
             SELECT 1 FROM transactions r
             WHERE r.kind = 'receipt' AND r.direction = 'out'
               AND r.amount_minor = transactions.amount_minor
               AND r.currency = transactions.currency
               AND ABS(r.date - transactions.date) <= 129600
           )",
        [],
    )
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
}

/// Recurring charges: receipts that say they recur, or the same merchant
/// charged 2+ times about a month apart.
pub fn subscriptions(conn: &Connection) -> rusqlite::Result<Vec<Subscription>> {
    let mut s = conn.prepare(
        "SELECT counterparty, amount_minor, currency, date, period, category FROM transactions
         WHERE direction = 'out' AND hidden = 0 ORDER BY counterparty, date",
    )?;
    let rows: Vec<(String, i64, String, i64, Option<String>, String)> = s
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = vec![];
    let mut i = 0;
    while i < rows.len() {
        let name = rows[i].0.clone();
        let group: Vec<_> = rows[i..].iter().take_while(|r| r.0 == name).cloned().collect();
        i += group.len();
        let last = group.last().expect("non-empty group");
        let stated = group.iter().rev().find_map(|r| r.4.clone());
        let gaps: Vec<i64> = group.windows(2).map(|w| w[1].3 - w[0].3).collect();
        let monthly_gaps = gaps.iter().filter(|g| (25 * 86_400..=35 * 86_400).contains(*g)).count();
        let period = match stated {
            Some(p) => p,
            None if monthly_gaps >= 1 => "month".into(),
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

/// Fetch new money emails for `account` and store what parses. First run
/// looks back a year; later runs only look at mail since the last complete
/// sync. Works for Google sign-in and app-password (IMAP) accounts alike.
pub async fn sync(state: &AppState, account: &str) -> Result<SyncResult, String> {
    let key = format!("money.synced.{account}");
    let since = {
        let db = state.db.lock().map_err(|_| "database busy")?;
        crate::db::get_setting(&db, &key).and_then(|s| s.parse::<i64>().ok())
    };
    let started = chrono::Utc::now().timestamp();
    let since = since.map(|t| t - 2 * 86_400);

    let got = match crate::mail::imap_config_for(state, account) {
        Some(cfg) => {
            let seen = seen_ids(state)?;
            crate::mail::imap::money_mail(&cfg, account, since.unwrap_or(started - 365 * 86_400), move |id| seen.contains(id)).await?
        }
        None => gmail_money_mail(state, account, since).await?,
    };

    let mut added = 0;
    let db = state.db.lock().map_err(|_| "database busy")?;
    for m in &got.mails {
        if let Some(parsed) = parsers::parse(&Email { from: &m.from, subject: &m.subject, body: &m.body }) {
            if insert(&db, account, &m.id, m.date, &m.subject, &parsed).unwrap_or(false) {
                added += 1;
            }
        }
        let _ = db.execute("INSERT OR IGNORE INTO money_seen(msg_id) VALUES (?1)", [&m.id]);
    }
    let _ = link_duplicates(&db);
    if got.complete {
        let _ = crate::db::set_setting(&db, &key, &started.to_string());
    }
    Ok(SyncResult { account: account.to_string(), scanned: got.scanned, added, complete: got.complete })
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
        assert!(claude.next_renewal > d0 + 27 * 86_400 && claude.next_renewal < d0 + 32 * 86_400);
    }
}
