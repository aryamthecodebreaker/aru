//! Turn one email (sender, subject, plain-text body) into a money transaction.
//! Every parser is a pure function so it can be tested against real formats.
//! Unknown emails return `None`; nothing here may panic on odd input.

use std::sync::OnceLock;

use regex::Regex;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    In,
    Out,
}

impl Direction {
    pub fn as_str(self) -> &'static str {
        match self {
            Direction::In => "in",
            Direction::Out => "out",
        }
    }
}

/// What kind of email produced the transaction. Payment-app debits
/// (`Wallet`) are often the same money as a merchant `Receipt`, so the store
/// hides a wallet debit when a matching receipt exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Wallet,
    Receipt,
    Payout,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub amount_minor: i64,
    pub currency: String,
    pub direction: Direction,
    pub counterparty: String,
    pub category: String,
    pub source: &'static str,
    pub kind: Kind,
    /// "month" / "year" when the email says the charge recurs.
    pub period: Option<String>,
}

pub struct Email<'a> {
    pub from: &'a str,
    pub subject: &'a str,
    pub body: &'a str,
}

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).expect("static regex"))
}

/// Currency marker followed by a number: "₹1,250.00", "₹ 180.00", "*₹ 180.00*", "$20", "Rs. 50".
/// Euros have their own rules, see `first_euro`.
fn money_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(
        &R,
        r"(\b(?:Rs\.?|INR|US\$|CA?\$|AU?\$|NZ\$|HK\$|S\$|CAD|AUD|NZD|HKD|SGD|CHF|USD|GBP)|[₹$£])\s*\*?\s*([0-9][0-9,]*(?:\.[0-9]{1,2})?)",
    )
}

pub fn currency_code(marker: &str) -> &'static str {
    match marker {
        "₹" | "Rs" | "Rs." | "INR" => "INR",
        "$" | "US$" | "USD" => "USD",
        "€" | "EUR" => "EUR",
        "£" | "GBP" => "GBP",
        "C$" | "CA$" | "CAD" => "CAD",
        "A$" | "AU$" | "AUD" => "AUD",
        "NZ$" | "NZD" => "NZD",
        "HK$" | "HKD" => "HKD",
        "S$" | "SGD" => "SGD",
        "CHF" => "CHF",
        _ => "XXX",
    }
}

/// "1,250.0" -> 125000 (minor units). Returns None for garbage.
pub fn to_minor(num: &str) -> Option<i64> {
    let clean: String = num.chars().filter(|c| *c != ',').collect();
    let (whole, frac) = match clean.split_once('.') {
        Some((w, f)) => (w, f),
        None => (clean.as_str(), ""),
    };
    let whole: i64 = whole.parse().ok()?;
    let frac = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().ok()? * 10,
        2 => frac.parse::<i64>().ok()?,
        _ => return None,
    };
    whole.checked_mul(100)?.checked_add(frac)
}

/// Euro amounts use either mark for cents: "1.234,56" and "1,234.56" are the
/// same. One or two digits after the last mark are cents; every other mark
/// must separate thousands, so dates and version numbers return None.
fn euro_minor(num: &str) -> Option<i64> {
    let (whole, cents) = match num.rfind([',', '.']) {
        Some(at) if num.len() - at <= 3 => (&num[..at], &num[at + 1..]),
        _ => (num, ""),
    };
    if let Some((first, rest)) = whole.split_once([',', '.']) {
        if first.len() > 3 || first.starts_with('0') || rest.split([',', '.']).any(|g| g.len() != 3) {
            return None;
        }
    }
    to_minor(&format!("{}.{cents}", whole.replace([',', '.'], "")))
}

/// First euro amount and where it starts. The sign can come before the number
/// ("€12,50") or after it ("12,50 €").
fn first_euro(text: &str) -> Option<(usize, i64)> {
    static BEFORE: OnceLock<Regex> = OnceLock::new();
    static AFTER: OnceLock<Regex> = OnceLock::new();
    let before = re(&BEFORE, r"(?:€|\bEUR)\s*\*?\s*([0-9]+(?:[.,][0-9]+)*)");
    let after = re(&AFTER, r"([0-9]+(?:[.,][0-9]+)*)[^\S\r\n]*(?:€|EUR\b)");
    let sign_first = before.captures_iter(text).find_map(|c| Some((c.get(0)?.start(), euro_minor(&c[1])?)));
    let sign_last = after.captures_iter(text).find_map(|c| {
        // In "Item 1 €12.50" the sign belongs to the price, not the 1.
        let has_cents = c[1].len() > 3 && matches!(c[1].as_bytes()[c[1].len() - 3], b',' | b'.');
        let next = text[c.get(0)?.end()..].trim_start_matches([' ', '\u{a0}', '*']);
        if !has_cents && next.starts_with(|ch: char| ch.is_ascii_digit()) {
            return None;
        }
        Some((c.get(0)?.start(), euro_minor(&c[1])?))
    });
    sign_first.into_iter().chain(sign_last).min_by_key(|(at, _)| *at)
}

/// First amount in `text`.
pub fn first_amount(text: &str) -> Option<(i64, String)> {
    first_amount_at(text).map(|(_, minor, cur)| (minor, cur))
}

/// First amount in `text` and where it starts.
fn first_amount_at(text: &str) -> Option<(usize, i64, String)> {
    let other = money_re().captures(text);
    let other_at = other.as_ref().and_then(|c| c.get(0)).map_or(usize::MAX, |m| m.start());
    if let Some((at, minor)) = first_euro(text).filter(|(at, _)| *at < other_at) {
        return Some((at, minor, "EUR".into()));
    }
    let c = other?;
    Some((other_at, to_minor(&c[2])?, currency_code(&c[1]).to_string()))
}

/// First amount that appears after `label` (case-insensitive). Match the label
/// in the original text: lowercasing can change byte lengths (for example İ).
fn amount_after(text: &str, label: &str) -> Option<(i64, String)> {
    let rx = Regex::new(&format!("(?i){}", regex::escape(label))).ok()?;
    let at = rx.find(text)?.start();
    first_amount(&text[at..])
}

/// Last amount after `label` — receipts list line items first and the total last.
fn last_amount_after(text: &str, label: &str) -> Option<(i64, String)> {
    last_amount_after_at(text, label).map(|(_, minor, cur)| (minor, cur))
}

fn last_amount_after_at(text: &str, label: &str) -> Option<(usize, i64, String)> {
    let rx = Regex::new(&format!("(?i){}", regex::escape(label))).ok()?;
    let from = rx.find_iter(text).last()?.start();
    first_amount_at(&text[from..]).map(|(at, minor, cur)| (from + at, minor, cur))
}

fn refund_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"(?i)\b(?:refund(?:ed)?|credit note|reversal)\b")
}

/// Whether the amount at `at` is money back: "Total refunded $25.00",
/// "$25.00 was refunded", "Total: -$5.00". A refund policy near a price is
/// not, nor is the dash in "Total - $5.00".
fn is_refund_at(text: &str, at: usize) -> bool {
    static BEFORE: OnceLock<Regex> = OnceLock::new();
    static AFTER: OnceLock<Regex> = OnceLock::new();
    static MINUS: OnceLock<Regex> = OnceLock::new();
    let before = re(&BEFORE, r"(?i)\b(?:refund(?:ed)?|credit note|reversal)\b[^0-9.;\r\n]{0,40}(?:[\r\n]\s*)?$");
    let after = re(&AFTER, r"(?i)^[A-Z]{0,3}\.?[₹$£€]?\s*\*?\s*[0-9][0-9.,]*\*?[ \u{a0}]*(?:€|[A-Z]{3}\b)?[ \u{a0}]*(?:(?:was|is|has been|will be) )?refunded\b");
    let minus = re(&MINUS, r"(?i)\btotal\b(?:\s+(?:amount|paid|due|charged))?\s*:?\s*\*?\s*[-−]$");
    before.is_match(&text[..at]) || after.is_match(&text[at..]) || minus.is_match(&text[..at])
}

/// The amount a refund mail says went back, which can be less than the order's total.
fn refunded_amount(text: &str) -> Option<(i64, String)> {
    refund_re().find_iter(text).find_map(|m| {
        let (at, minor, cur) = first_amount_at(&text[m.start()..])?;
        is_refund_at(text, m.start() + at).then_some((minor, cur))
    })
}

const AI_WORDS: &[&str] = &[
    "anthropic", "claude", "openai", "chatgpt", "cursor", "command code", "perplexity",
    "gemini", "google ai", "midjourney", "numa", "copilot", "github", "elevenlabs",
    "sarvam", "replit", "lovable", "v0", "kling", "runway", "x premium", "grok",
];

/// Whether a (lowercase) name mentions a brand. Short brands must be whole
/// words: "numa" is also inside "Hanuman", "kling" inside "Sparkling". Long
/// ones may be glued to others, as banks print "OPENAICHATGPT".
fn mentions(name: &str, brand: &str) -> bool {
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    name.match_indices(brand).any(|(i, _)| brand.len() > 5 || (edge(name[..i].chars().next_back()) && edge(name[i + brand.len()..].chars().next())))
}

pub fn categorize(counterparty: &str, direction: Direction, fallback: &str) -> String {
    let c = counterparty.to_lowercase();
    if direction == Direction::Out && AI_WORDS.iter().any(|w| mentions(&c, w)) {
        return "AI & software".into();
    }
    fallback.into()
}

fn tidy(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches(['.', ',', ' ']).to_string()
}

fn period_of(text: &str) -> Option<String> {
    let t = text.to_lowercase();
    // "monthly" / "annual" on their own also describe newsletters and reports,
    // so the word needs billing context. Receipts also put the period alone on
    // its own line (name, then "Monthly", then the amount); that counts too.
    const BILLING: &[&str] = &[
        "subscription", "subscribed", "billed", "billing", "renews", "renewal", "recurring",
        "plan", "invoice", "payment", "charged",
    ];
    let in_context = |word: &str| {
        t.lines().any(|line| {
            line.contains(word)
                && (line.trim() == word || BILLING.iter().any(|billing| line.contains(billing)))
        })
    };
    if t.contains("/month") || t.contains("per month") || in_context("monthly") {
        Some("month".into())
    } else if t.contains("/year")
        || t.contains("per year")
        || in_context("annual")
        || in_context("yearly")
    {
        Some("year".into())
    } else {
        None
    }
}

// ---------------------------------------------------------------- parsers

fn famapp(e: &Email) -> Option<Parsed> {
    static RX_IN: OnceLock<Regex> = OnceLock::new();
    static RX_OUT: OnceLock<Regex> = OnceLock::new();
    let rx_in = re(&RX_IN, r"received\s+₹\s*([0-9][0-9,]*(?:\.[0-9]+)?)\s+from\s+(.+?)\s+at\s");
    let rx_out = re(&RX_OUT, r"paid\s+₹\s*([0-9][0-9,]*(?:\.[0-9]+)?)\s+to\s+(.+?)\s+at\s");
    if let Some(c) = rx_in.captures(e.body) {
        let who = tidy(&c[2]);
        return Some(Parsed {
            amount_minor: to_minor(&c[1])?,
            currency: "INR".into(),
            direction: Direction::In,
            category: "Money received".into(),
            counterparty: who,
            source: "FamApp",
            kind: Kind::Wallet,
            period: None,
        });
    }
    if let Some(c) = rx_out.captures(e.body) {
        let who = tidy(&c[2]);
        return Some(Parsed {
            amount_minor: to_minor(&c[1])?,
            currency: "INR".into(),
            direction: Direction::Out,
            category: categorize(&who, Direction::Out, "Payments"),
            counterparty: who,
            source: "FamApp",
            kind: Kind::Wallet,
            period: None,
        });
    }
    None
}

fn razorpay_settlement(e: &Email) -> Option<Parsed> {
    if !e.subject.to_lowercase().contains("settlement has been processed") {
        return None;
    }
    let (amount, cur) = amount_after(e.body, "settlement of amount")
        .or_else(|| amount_after(e.body, "total settled amount"))?;
    Some(Parsed {
        amount_minor: amount,
        currency: cur,
        direction: Direction::In,
        counterparty: "Razorpay settlement".into(),
        category: "Business income".into(),
        source: "Razorpay",
        kind: Kind::Payout,
        period: None,
    })
}

fn stripe_receipt(e: &Email) -> Option<Parsed> {
    static RX: OnceLock<Regex> = OnceLock::new();
    let rx = re(&RX, r"(?i)your receipt from (.+?)\s*#");
    let who = tidy(&rx.captures(e.subject)?[1]);
    let (amount, cur) = amount_after(e.body, "amount paid")
        .or_else(|| last_amount_after(e.body, "total"))
        .or_else(|| first_amount(e.body))?;
    // Stripe subscription receipts show a service range like "Nov 23–Dec 23, 2026".
    static RANGE: OnceLock<Regex> = OnceLock::new();
    let range = re(&RANGE, r"[A-Z][a-z]{2} \d{1,2}\s*[–-]\s*[A-Z][a-z]{2} \d{1,2}, \d{4}");
    let period = period_of(e.body).or_else(|| range.is_match(e.body).then(|| "month".to_string()));
    Some(Parsed {
        amount_minor: amount,
        currency: cur,
        direction: Direction::Out,
        category: categorize(&who, Direction::Out, "Shopping"),
        counterparty: who,
        source: "Stripe",
        kind: Kind::Receipt,
        period,
    })
}

fn polar_order(e: &Email) -> Option<Parsed> {
    static RX: OnceLock<Regex> = OnceLock::new();
    let rx = re(&RX, r"(?i)your (.+?) (?:order confirmation|purchase)");
    let who = rx
        .captures(e.subject)
        .map(|c| tidy(&c[1]))
        .unwrap_or_else(|| "Polar order".into());
    let (amount, cur) = last_amount_after(e.body, "total").or_else(|| first_amount(e.body))?;
    Some(Parsed {
        amount_minor: amount,
        currency: cur,
        direction: Direction::Out,
        category: categorize(&who, Direction::Out, "Shopping"),
        counterparty: who,
        source: "Polar",
        kind: Kind::Receipt,
        period: period_of(e.body),
    })
}

fn google_play(e: &Email) -> Option<Parsed> {
    if !e.subject.contains("Google Play Order Receipt") {
        return None;
    }
    static ITEM: OnceLock<Regex> = OnceLock::new();
    let item_rx = re(&ITEM, r"(?m)^\s*(.+?)\s+(?:₹|Rs\.?|\$|€|£)\s*[0-9][0-9,.]*(?:/(?:month|year|week))?\s*$");
    static SELLER: OnceLock<Regex> = OnceLock::new();
    let seller_rx = re(&SELLER, r"(?i)subscription from (.+?) on Google Play");
    let item = item_rx
        .captures_iter(e.body)
        .map(|c| tidy(&c[1]))
        .find(|s| !s.eq_ignore_ascii_case("total:") && !s.to_lowercase().starts_with("total"));
    let seller = seller_rx.captures(e.body).map(|c| tidy(&c[1]));
    let who = item.or(seller).unwrap_or_else(|| "Google Play".into());
    let (amount, cur) = amount_after(e.body, "total:").or_else(|| first_amount(e.body))?;
    Some(Parsed {
        amount_minor: amount,
        currency: cur,
        direction: Direction::Out,
        category: categorize(&who, Direction::Out, "Apps & subscriptions"),
        counterparty: who,
        source: "Google Play",
        kind: Kind::Receipt,
        period: period_of(e.body),
    })
}

fn google_payments(e: &Email) -> Option<Parsed> {
    static RX: OnceLock<Regex> = OnceLock::new();
    let rx = re(&RX, r"(?s)payment of\s+((?:₹|\$|€|£)\s*[0-9][0-9.,]*)\s+was applied to\s+(.+?)\s+on\s");
    let c = rx.captures(e.body)?;
    let (amount, cur) = first_amount(&c[1])?;
    let who = tidy(&c[2]);
    Some(Parsed {
        amount_minor: amount,
        currency: cur,
        direction: Direction::Out,
        category: "Cloud & APIs".into(),
        counterparty: who,
        source: "Google Payments",
        kind: Kind::Receipt,
        period: None,
    })
}

fn amazon_cashback(e: &Email) -> Option<Parsed> {
    if !e.subject.to_lowercase().contains("cashback") {
        return None;
    }
    let (amount, cur) = first_amount(e.subject).or_else(|| first_amount(e.body))?;
    Some(Parsed {
        amount_minor: amount,
        currency: cur,
        direction: Direction::In,
        counterparty: "Amazon Pay cashback".into(),
        category: "Cashback".into(),
        source: "Amazon Pay",
        kind: Kind::Payout,
        period: None,
    })
}

/// Banks whose alert emails Aru reads (their old domains and the bank.in ones).
const BANKS: &[(&str, &str)] = &[
    ("hdfcbank.net", "HDFC Bank"),
    ("hdfcbank.bank.in", "HDFC Bank"),
    ("icicibank.com", "ICICI Bank"),
    ("icici.bank.in", "ICICI Bank"),
    ("axisbank.com", "Axis Bank"),
    ("axis.bank.in", "Axis Bank"),
];

/// The bank a sender's domain belongs to: the domain itself or under it.
fn bank_of(domain: &str) -> Option<&'static str> {
    BANKS.iter().find(|(d, _)| domain == *d || domain.strip_suffix(d).is_some_and(|s| s.ends_with('.'))).map(|(_, name)| *name)
}

/// "SWIGGY LIMITED" -> "Swiggy Limited"; "swiggy@icici" -> "swiggy". Names
/// already in mixed case are kept.
fn payee(vpa: &str, name: &str) -> String {
    let name = tidy(name);
    if name.is_empty() {
        return vpa.split('@').next().unwrap_or(vpa).to_string();
    }
    if name.chars().any(char::is_lowercase) {
        return name;
    }
    name.split(' ')
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or(String::new(), |f| f.to_string() + &c.as_str().to_lowercase())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// "Rs.450.00 has been debited from account **1234 to VPA shop@bank NAME on
/// 02-12-26" and the banks' other wordings for money that has moved. Only
/// whole sentences count: one-time codes, declined payments, statements and
/// offers name amounts too.
fn bank_alert(e: &Email, bank: &'static str) -> Option<Parsed> {
    static OUT_UPI: OnceLock<Regex> = OnceLock::new();
    static OUT_CARD: OnceLock<Regex> = OnceLock::new();
    static OUT_CARD_OLD: OnceLock<Regex> = OnceLock::new();
    static IN_UPI: OnceLock<Regex> = OnceLock::new();
    static ICICI_CARD: OnceLock<Regex> = OnceLock::new();
    static AXIS: OnceLock<Regex> = OnceLock::new();
    const AMT: &str = r"(?:Rs\.?|INR|₹)\s*([0-9][0-9,]*(?:\.[0-9]{1,2})?)";
    let text = e.body.split_whitespace().collect::<Vec<_>>().join(" ").replace('*', "");
    let made = |amount: &str, direction: Direction, who: String| {
        Some(Parsed {
            amount_minor: to_minor(amount)?,
            currency: "INR".into(),
            direction,
            category: if direction == Direction::In { "Money received".into() } else { categorize(&who, direction, "Payments") },
            counterparty: if who.is_empty() { bank.to_string() } else { who },
            source: bank,
            kind: Kind::Wallet,
            period: None,
        })
    };
    let out_upi = re(&OUT_UPI, &format!(r"(?i){AMT} (?:has been|is) debited from (?:your )?(?:account|a/c) ?\w* to VPA (\S+) ?(.{{0,80}}?) ?on \d"));
    if let Some(c) = out_upi.captures(&text) {
        return made(&c[1], Direction::Out, payee(&c[2], &c[3]));
    }
    let out_card = re(&OUT_CARD, &format!(r"(?i){AMT} (?:has been|is) debited from your [\w ]{{0,40}}Card ending \w+ towards (.{{1,80}}?) on \d"));
    if let Some(c) = out_card.captures(&text) {
        return made(&c[1], Direction::Out, payee("", &c[2]));
    }
    let out_card_old = re(&OUT_CARD_OLD, &format!(r"(?i)using your [\w ]{{0,40}}Card ending \w+ for {AMT} at (.{{1,80}}?) on \d"));
    if let Some(c) = out_card_old.captures(&text) {
        return made(&c[1], Direction::Out, payee("", &c[2]));
    }
    let in_upi = re(&IN_UPI, &format!(r"(?i){AMT} (?:is|has been) (?:successfully )?credited to your (?:account|a/c) ?\w* by VPA (\S+) ?(.{{0,80}}?) ?on \d"));
    if let Some(c) = in_upi.captures(&text) {
        return made(&c[1], Direction::In, payee(&c[2], &c[3]));
    }
    let icici_card = re(&ICICI_CARD, &format!(r"(?i)Card \w+ has been used for a transaction of {AMT} on .{{1,40}}?\. ?Info: ?(.{{1,80}}?)(?:\. |\.?$)"));
    if let Some(c) = icici_card.captures(&text) {
        return made(&c[1], Direction::Out, payee("", &c[2]));
    }
    // Axis lists fields: "Amount Debited: INR 560.00 … Transaction Info: UPI/P2M/631812345678/BLINKIT".
    let axis = re(&AXIS, &format!(r"(?i)Amount (Debited|Credited): ?{AMT} .{{0,160}}?Transaction Info: ?UPI/\w+/\d+/([^/]{{1,40}}?)(?:/| If | Always | Not you|$)"));
    let c = axis.captures(&text)?;
    let direction = if c[1].eq_ignore_ascii_case("credited") { Direction::In } else { Direction::Out };
    made(&c[2], direction, payee("", &c[3]))
}

/// Receipts from anyone else ("receipt", "invoice", "order confirmed",
/// "payment successful"), and their refunds. Counterparty = sender display
/// name or domain.
fn generic_receipt(e: &Email, sender_name: &str) -> Option<Parsed> {
    let s = e.subject.to_lowercase();
    let looks = ["receipt", "invoice", "order confirm", "payment successful", "payment received", "your order"]
        .iter()
        .any(|k| s.contains(k));
    if !looks {
        return None;
    }
    let read = |text: &str, found: Option<(usize, i64, String)>| found.map(|(at, minor, cur)| (minor, cur, is_refund_at(text, at)));
    let (mut amount, mut cur, mut refund) = read(e.body, last_amount_after_at(e.body, "total"))
        .or_else(|| read(e.subject, first_amount_at(e.subject)))
        .or_else(|| read(e.body, first_amount_at(e.body)))?;
    if refund_re().is_match(e.subject) {
        refund = true;
        (amount, cur) = refunded_amount(e.body).unwrap_or((amount, cur));
    }
    let who = if sender_name.is_empty() { "Unknown merchant".to_string() } else { tidy(sender_name) };
    Some(Parsed {
        amount_minor: amount,
        currency: cur,
        direction: if refund { Direction::In } else { Direction::Out },
        category: if refund { "Refund".into() } else { categorize(&who, Direction::Out, "Shopping") },
        counterparty: who,
        source: "Email receipt",
        kind: Kind::Receipt,
        period: if refund { None } else { period_of(e.body) },
    })
}

/// The address in a From header, without the display name (which can say anything).
fn address_of(from: &str) -> String {
    from.rsplit_once('<').map_or(from, |(_, a)| a).trim().trim_end_matches('>').trim().to_lowercase()
}

fn display_name(from: &str) -> String {
    match from.split_once('<') {
        Some((name, _)) => name.trim().trim_matches('"').to_string(),
        None => String::new(),
    }
}

/// Senders Aru asks Gmail for when syncing money (keep in step with `parse`).
/// Senders whose mail the parsers understand, and subject words that mark
/// a receipt from anyone else. Gmail and IMAP searches are both built from
/// these lists.
pub const MONEY_SENDERS: &[&str] = &[
    "famapp.in",
    "razorpay.com",
    "stripe.com",
    "polar.sh",
    "googleplay-noreply@google.com",
    "payments-noreply@google.com",
    "amazonpay.in",
    "noreply-purchases@youtube.com",
    "hdfcbank.net",
    "hdfcbank.bank.in",
    "icicibank.com",
    "icici.bank.in",
    "axisbank.com",
    "axis.bank.in",
];
pub const MONEY_SUBJECTS: &[&str] = &["receipt", "invoice", "order confirmation"];

/// The Gmail search for money mail.
pub fn money_query() -> String {
    let subjects: Vec<String> = MONEY_SUBJECTS
        .iter()
        .map(|s| if s.contains(' ') { format!("\"{s}\"") } else { s.to_string() })
        .collect();
    format!("from:({}) OR subject:({})", MONEY_SENDERS.join(" OR "), subjects.join(" OR "))
}

/// The transaction in a money email, if any. A $0 receipt (a free plan, a
/// trial) is not a transaction.
pub fn parse(e: &Email) -> Option<Parsed> {
    parse_any(e).filter(|p| p.amount_minor > 0)
}

fn parse_any(e: &Email) -> Option<Parsed> {
    let address = address_of(e.from);
    let domain = address.rsplit_once('@').map_or(address.as_str(), |(_, d)| d);
    // The domain itself or one under it, so "notstripe.com" isn't Stripe.
    let at = |d: &str| domain.strip_suffix(d).is_some_and(|sub| sub.is_empty() || sub.ends_with('.'));
    if at("famapp.in") {
        return famapp(e);
    }
    if at("razorpay.com") {
        return razorpay_settlement(e);
    }
    if at("stripe.com") {
        return stripe_receipt(e);
    }
    if at("polar.sh") {
        return polar_order(e);
    }
    if address == "googleplay-noreply@google.com" {
        return google_play(e);
    }
    if address == "payments-noreply@google.com" {
        return google_payments(e);
    }
    if at("amazonpay.in") {
        return amazon_cashback(e);
    }
    if let Some(bank) = bank_of(domain) {
        return bank_alert(e, bank);
    }
    // Never treat newsletters/notifications from these as purchases.
    if at("github.com") || at("accounts.google.com") {
        return None;
    }
    let name = display_name(e.from);
    generic_receipt(e, if name.is_empty() { domain } else { &name })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_ai_names_are_whole_words() {
        for who in ["Hanuman Stores", "SPARKLING WATER CO", "Rev0lt"] {
            assert_eq!(categorize(who, Direction::Out, "Payments"), "Payments", "{who}");
        }
        for who in ["Numa", "numa.ai", "Vercel v0", "xAI Grok", "OPENAICHATGPT SUBSCR"] {
            assert_eq!(categorize(who, Direction::Out, "Payments"), "AI & software", "{who}");
        }
    }

    #[test]
    fn dollar_prefix_selects_currency() {
        for (marker, code) in [("C$", "CAD"), ("AU$", "AUD"), ("A$", "AUD"), ("$", "USD"), ("US$", "USD")] {
            let body = format!("Total {marker} 20");
            let receipt = p("Demo <shop@example.invalid>", "Your receipt", &body).unwrap();
            assert_eq!(receipt.amount_minor, 2000);
            assert_eq!(receipt.currency, code);
        }
        assert_eq!(currency_code("unknown"), "XXX");
    }

    fn p(from: &str, subject: &str, body: &str) -> Option<Parsed> {
        parse(&Email { from, subject, body })
    }

    #[test]
    fn euro_amounts() {
        for (text, minor) in [
            ("€12,50", 1_250),
            ("€12.50", 1_250),
            ("Total €12,50, paid", 1_250),
            ("€1.250,50", 125_050),
            ("€ 1,250", 125_000),
            ("1.234,56 €", 123_456),
            ("1,234.56 €", 123_456),
            ("1.234 €", 123_400),
            ("12,50 EUR", 1_250),
            ("12,50 € then $40", 1_250),
            ("12,50 € 3 items", 1_250),
            ("50 €\n2 items", 5_000),
            // Numbers that only happen to sit in front of a price.
            ("Item 1 €12.50", 1_250),
            ("Invoice 1234 EUR 50.00", 5_000),
            ("12 Dec 2026\n€15.00", 1_500),
            ("21.12.2026 €15.00", 1_500),
            ("21.12.26 €15.00", 1_500),
        ] {
            assert_eq!(first_amount(text), Some((minor, "EUR".into())), "{text}");
        }
        assert_eq!(first_amount("0.005 €"), None);
    }

    #[test]
    fn other_currencies_keep_comma_grouping() {
        for (text, minor, code) in [
            ("₹1,25,000.00", 12_500_000, "INR"),
            ("Rs. 50", 5_000, "INR"),
            ("$1,250", 125_000, "USD"),
            ("$10.00 (9,20 €)", 1_000, "USD"),
        ] {
            assert_eq!(first_amount(text), Some((minor, code.into())), "{text}");
        }
    }

    #[test]
    fn minor_units() {
        assert_eq!(to_minor("1,250.00"), Some(125_000));
        assert_eq!(to_minor("750.0"), Some(75_000));
        assert_eq!(to_minor("18"), Some(1_800));
        assert_eq!(to_minor("1.234"), None);
        assert_eq!(to_minor("abc"), None);
    }

    #[test]
    fn currency_codes_need_a_word_boundary() {
        assert_eq!(first_amount("FOOUSD 10"), None);
        assert_eq!(first_amount("USD 10"), Some((1_000, "USD".into())));
        assert_eq!(first_amount("US$10"), Some((1_000, "USD".into())));
    }

    #[test]
    fn period_needs_billing_context() {
        assert_eq!(period_of("Payment for your monthly plan"), Some("month".into()));
        assert_eq!(period_of("Read our monthly newsletter"), None);
        assert_eq!(period_of("Annual report enclosed"), None);
        assert_eq!(period_of("Billed annually"), Some("year".into()));
        assert_eq!(
            period_of("Premium Individual\nMonthly\n₹119.00"),
            Some("month".into())
        );
        assert_eq!(period_of("Team\nAnnual\n$99.00"), Some("year".into()));
    }

    #[test]
    fn amount_after_survives_expanding_lowercase() {
        assert_eq!(amount_after("İTotal ₹10", "total"), Some((1_000, "INR".into())));
    }

    #[test]
    fn zero_receipts_are_not_transactions() {
        assert!(p("Vercel Inc <invoice+statements@vercel.com>", "Your receipt from Vercel Inc #1234-5678", "Receipt\nAmount paid $0.00\nPaid December 1, 2026").is_none());
    }

    #[test]
    fn money_query_matches_the_old_search() {
        assert_eq!(
            money_query(),
            "from:(famapp.in OR razorpay.com OR stripe.com OR polar.sh OR googleplay-noreply@google.com OR payments-noreply@google.com OR amazonpay.in OR noreply-purchases@youtube.com OR hdfcbank.net OR hdfcbank.bank.in OR icicibank.com OR icici.bank.in OR axisbank.com OR axis.bank.in) OR subject:(receipt OR invoice OR \"order confirmation\")"
        );
    }

    #[test]
    fn bank_alerts() {
        let hdfc = "HDFC Bank InstaAlerts <alerts@hdfcbank.net>";
        let t = p(hdfc, "You have done a UPI txn. Check details!", "Dear Customer,\n\nRs.450.00 has been debited from account **1234 to VPA shop@icici CORNER SHOP LIMITED on 02-12-26. Your UPI transaction reference number is 433600000000.").unwrap();
        assert_eq!((t.amount_minor, t.direction, t.counterparty.as_str(), t.source), (45_000, Direction::Out, "Corner Shop Limited", "HDFC Bank"));
        let t = p(hdfc, "UPI", "Rs. 1,499.00 has been debited from account 1234 to VPA shop@icici on 02-12-26.").unwrap();
        assert_eq!((t.amount_minor, t.counterparty.as_str()), (149_900, "shop"));
        let t = p("alerts@hdfcbank.bank.in", "UPI", "Rs.86.00 is successfully credited to your account **1234 by VPA asha@okbank ASHA K on 04-10-26. UPI Ref 1.").unwrap();
        assert_eq!((t.amount_minor, t.direction, t.counterparty.as_str(), t.category.as_str()), (8_600, Direction::In, "Asha K", "Money received"));
        let t = p(hdfc, "debited via Credit Card", "We would like to inform you that Rs. 939.00 has been debited from your HDFC Bank Credit Card ending 1234 towards BOOKSHOP on 29 May, 2026 at 21:04:11.").unwrap();
        assert_eq!((t.amount_minor, t.counterparty.as_str()), (93_900, "Bookshop"));
        let t = p(hdfc, "Alert", "Thank you for using your HDFC Bank Credit Card ending 1234 for Rs 120.50 at CAFE on 12-12-2025 10:00:00.").unwrap();
        assert_eq!((t.amount_minor, t.counterparty.as_str()), (12_050, "Cafe"));
        // The available limit is an amount too: only the transaction counts.
        let t = p("ICICI Bank <credit_cards@icicibank.com>", "Transaction alert", "Your ICICI Bank Credit Card XX1234 has been used for a transaction of INR 2,349.00 on Nov 12, 2026 at 01:02:04. Info: GROCER. The Available Credit Limit on your card is INR 1,50,321.18").unwrap();
        assert_eq!((t.amount_minor, t.counterparty.as_str()), (234_900, "Grocer"));
        let t = p("alerts@axis.bank.in", "INR 560.00 was debited", "Amount Debited: INR 560.00\nAccount Number: XX1234\nDate & Time: 15-11-26, 10:04:11 IST\nTransaction Info: UPI/P2M/631812345678/GROCER\n\nAlways open to help you.").unwrap();
        assert_eq!((t.amount_minor, t.direction, t.counterparty.as_str()), (56_000, Direction::Out, "Grocer"));
    }

    #[test]
    fn bank_mail_that_moved_no_money_is_ignored() {
        let hdfc = "HDFC Bank <alerts@hdfcbank.net>";
        assert_eq!(p(hdfc, "OTP", "123456 is the OTP for your transaction of Rs.450.00 at SHOP on your card ending 1234."), None);
        assert_eq!(p(hdfc, "Declined", "Your transaction of Rs.450.00 at SHOP on 02-12-26 was declined."), None);
        assert_eq!(p(hdfc, "Your invoice offer", "Get Rs.500 off. Total Rs. 9,999"), None);
        assert_eq!(p(hdfc, "Statement", "Your account statement for November. Total due Rs.12,000.00"), None);
        // Look-alike domains aren't the bank.
        assert_eq!(p("alerts@nothdfcbank.net", "UPI", "Rs.450.00 has been debited from account 1234 to VPA a@b SHOP on 02-12-26."), None);
        assert_eq!(bank_of("mail.hdfcbank.net"), Some("HDFC Bank"));
        assert_eq!(bank_of("nothdfcbank.net"), None);
    }

    #[test]
    fn famapp_received() {
        let t = p(
            "FamApp <no-reply@famapp.in>",
            "You received ₹750.0 in your FamX account",
            "Hey Asha Rao, You have successfully received ₹750.0 from RAVI KUMAR at 04:10 PM IST, 01 December 2026 with transaction id FMPIB0000000001. Your updated balance is ₹1500.0.",
        )
        .unwrap();
        assert_eq!(t.amount_minor, 75_000);
        assert_eq!(t.direction, Direction::In);
        assert_eq!(t.counterparty, "RAVI KUMAR");
        assert_eq!(t.kind, Kind::Wallet);
    }

    #[test]
    fn famapp_paid() {
        let t = p(
            "FamApp <no-reply@famapp.in>",
            "Your payment of ₹1950.0 is successful",
            "Hey Asha Rao, You have successfully paid ₹1950.0 to Google Play at 09:15 PM IST, 20 November 2026 with transaction id FMPIB0000000002. Your updated balance is ₹250.0.",
        )
        .unwrap();
        assert_eq!(t.amount_minor, 195_000);
        assert_eq!(t.direction, Direction::Out);
        assert_eq!(t.counterparty, "Google Play");
    }

    #[test]
    fn razorpay_settlement_is_income() {
        let t = p(
            "Razorpay Settlements Alert <settlement.alerts@razorpay.com>",
            "Your settlement has been processed!",
            "#### Settlement Report\n\nSettlement of amount *₹ 180.00* has been processed. It will be credited in your bank account before 9 PM today!\n| Amount Settled | ₹ 180.00 |",
        )
        .unwrap();
        assert_eq!(t.amount_minor, 18_000);
        assert_eq!(t.direction, Direction::In);
        assert_eq!(t.category, "Business income");
    }

    #[test]
    fn razorpay_other_mail_ignored() {
        assert!(p("Razorpay <downtime-alerts@razorpay.com>", "[Alert] Issue affecting subscription payments", "₹ 10").is_none());
    }

    #[test]
    fn only_the_real_sender_counts() {
        assert_eq!(address_of("\"Stripe\" <A@Stripe.com> "), "a@stripe.com");
        assert_eq!(address_of("a@stripe.com"), "a@stripe.com");
        let body = "Your payment of ₹500.00 was applied to Cloud on 3 Dec";
        assert!(p("Google <payments-noreply@google.com>", "Payment received", body).is_some());
        // Still a receipt like any other, but not read as Google's.
        assert_eq!(p("\"payments-noreply@google.com\" <a@example.com>", "Payment received", body).unwrap().source, "Email receipt");
    }

    #[test]
    fn stripe_receipt_monthly() {
        let t = p(
            "Replit <invoice+statements+acct_TEST0000000000@stripe.com>",
            "Your receipt from Replit #1000-0001",
            "Receipt from Replit ₹1,650.00 Paid on November 10, 2026 with UPI\n\nReceipt #1000-0001 Nov 10–Dec 10, 2026 Replit Core Qty 1 ₹1,650.00 Total ₹1,650.00 Amount paid ₹1,650.00 Download receipt",
        )
        .unwrap();
        assert_eq!(t.amount_minor, 165_000);
        assert_eq!(t.counterparty, "Replit");
        assert_eq!(t.category, "AI & software");
        assert_eq!(t.period.as_deref(), Some("month"));
    }

    #[test]
    fn polar_uses_total_with_tax() {
        let t = p(
            "Cursor Rules Pack (via Polar) <rules-pack@notifications.polar.sh>",
            "Your Cursor Rules Pack ( Lifetime Access ) order confirmation",
            "Cursor Rules Pack ( Lifetime Access )1₹399.00₹399.00\n\nSubtotal₹399.00\n\nTax₹71.82\n\nTotal₹470.82\n",
        )
        .unwrap();
        assert_eq!(t.amount_minor, 47_082);
        assert_eq!(t.counterparty, "Cursor Rules Pack ( Lifetime Access )");
        assert_eq!(t.category, "AI & software");
        assert_eq!(t.period, None);
    }

    #[test]
    fn google_play_subscription() {
        let body = "Google Play\n\nThank you\n\nYour subscription from OpenAI OpCo, LLC on Google Play has renewed. Manage\nyour subscriptions\n\nOrder number: GPA.0000-0000-0000-00000\n\nItem Price\n\nChatGPT Plus (ChatGPT by OpenAI) ₹1,950.00/month\n\nAuto-renewing subscription\n\nTotal: ₹1,950.00/month\n\n(Includes GST of ₹297.46)\n";
        let t = p("Google Play <googleplay-noreply@google.com>", "Your Google Play Order Receipt from 20 Nov 2026", body).unwrap();
        assert_eq!(t.amount_minor, 195_000);
        assert_eq!(t.counterparty, "ChatGPT Plus (ChatGPT by OpenAI)");
        assert_eq!(t.category, "AI & software");
        assert_eq!(t.period.as_deref(), Some("month"));
        assert_eq!(t.kind, Kind::Receipt);
    }

    #[test]
    fn google_cloud_payment() {
        let t = p(
            "Google Payments <payments-noreply@google.com>",
            "Google Cloud Platform & APIs: We've received your payment for 000000-AAAAAA-000000",
            "Payment received\n\nYour payment of ₹2,500.00 was applied to Google Cloud Platform & APIs on\nOct 15, 2026.",
        )
        .unwrap();
        assert_eq!(t.amount_minor, 250_000);
        assert_eq!(t.counterparty, "Google Cloud Platform & APIs");
        assert_eq!(t.category, "Cloud & APIs");
    }

    #[test]
    fn amazon_cashback_is_income() {
        let t = p("<no-reply@amazonpay.in>", "Your cashback of ₹10.00 is here!", "").unwrap();
        assert_eq!(t.amount_minor, 1_000);
        assert_eq!(t.direction, Direction::In);
    }

    #[test]
    fn refund_mails_are_money_in() {
        let refund = |subject: &str, body: &str| {
            let t = p("Acme <billing@example.invalid>", subject, body).unwrap();
            assert_eq!((t.direction, t.category.as_str(), t.period), (Direction::In, "Refund", None), "{subject}: {body}");
            (t.amount_minor, t.currency)
        };
        for (subject, body) in [
            ("Your refund receipt", "Refund issued\nTotal refunded $25.00"),
            ("Receipt for your refund", "We refunded $25.00 to your card"),
            ("Your refund receipt", "Monthly plan\nAmount\n$25.00"),
            // Part of the order came back: the order's own total is not the refund.
            ("Receipt for your refund", "Refund issued\nRefund amount\n$25.00\nOrder total $80.00"),
            ("Credit note for invoice 12", "Total $25.00"),
            ("Receipt", "Total refund: $25.00"),
            ("Receipt", "Total: $25.00 was refunded to your card"),
            ("Receipt", "Total: -$25.00 (credit)"),
            ("Receipt", "Total paid \u{2212}$25.00"),
        ] {
            assert_eq!(refund(subject, body), (2_500, "USD".into()), "{subject}: {body}");
        }
        assert_eq!(refund("Receipt", "Total: -12,50 €"), (1_250, "EUR".into()));
    }

    #[test]
    fn a_receipt_that_mentions_refunds_is_still_spending() {
        for body in [
            "Refund policy: 30 days\nTotal $25.00",
            "Total $25.00. Refunds within 30 days",
            "Refundable deposit, total $25.00",
            "See our refund policy. Total $25.00",
            "Discount -$5.00\nTotal $25.00",
            "Total - $25.00",
            "Total $25.00\nLast order: $5.00 was refunded",
            "Total $25.00\nRefunded $0.00",
        ] {
            let t = p("Acme <billing@example.invalid>", "Your receipt", body).unwrap();
            assert_eq!((t.amount_minor, t.direction, t.category.as_str()), (2_500, Direction::Out, "Shopping"), "{body}");
        }
    }

    #[test]
    fn generic_and_ignored() {
        let t = p("YouTube <noreply-purchases@youtube.com>", "Your YouTube Super Chat receipt from Sep 12, 2026", "Super Chat\nTotal: ₹75.00").unwrap();
        assert_eq!(t.amount_minor, 7_500);
        assert_eq!(t.counterparty, "YouTube");
        assert!(p("GitHub <notifications@github.com>", "[repo] receipt PR", "₹1").is_none());
        assert!(p("Someone <a@b.com>", "lunch?", "₹100").is_none());
        let newsletter = p(
            "Shop <shop@example.com>",
            "Your receipt",
            "Payment received\nTotal: ₹100.00\nRead our monthly newsletter.",
        )
        .unwrap();
        assert_eq!(newsletter.period, None);
    }
}
