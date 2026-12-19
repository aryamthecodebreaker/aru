//! Exchange rates for the command bar ("100 usd to inr"). Free, no key: the
//! European Central Bank's daily reference rates via Frankfurter. Fetched at
//! most every 6 hours and kept in settings, so conversions still work
//! offline with the last rates (and say how old they are).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Rates {
    /// Rates are per 1 unit of this currency (EUR from the ECB).
    pub base: String,
    /// The ECB publication day, "2026-12-09".
    pub date: String,
    pub rates: HashMap<String, f64>,
    /// Epoch seconds when Aru fetched them.
    pub fetched_at: i64,
}

#[derive(Deserialize)]
struct Resp {
    base: String,
    date: String,
    rates: HashMap<String, f64>,
}

const URLS: [&str; 2] = [
    "https://api.frankfurter.dev/v1/latest",
    "https://api.frankfurter.app/latest",
];

pub fn parse(body: &str, now: i64) -> Result<Rates, String> {
    let r: Resp = serde_json::from_str(body).map_err(|e| format!("bad rates: {e}"))?;
    let mut rates = r.rates;
    // The base itself is 1, so lookups never need a special case.
    rates.insert(r.base.clone(), 1.0);
    rates.retain(|_, v| v.is_finite() && *v > 0.0);
    if rates.len() < 2 {
        return Err("no rates".into());
    }
    Ok(Rates {
        base: r.base,
        date: r.date,
        rates,
        fetched_at: now,
    })
}

pub async fn fetch(http: &reqwest::Client) -> Result<Rates, String> {
    let mut last = String::from("offline");
    for url in URLS {
        match http
            .get(url)
            .timeout(std::time::Duration::from_secs(8))
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => match r.text().await {
                Ok(body) => match parse(&body, chrono::Utc::now().timestamp()) {
                    Ok(rates) => return Ok(rates),
                    Err(e) => last = e,
                },
                Err(e) => last = e.to_string(),
            },
            Ok(r) => last = format!("rates server said {}", r.status()),
            Err(e) => last = format!("offline: {e}"),
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_frankfurter() {
        let body = r#"{"amount":1.0,"base":"EUR","date":"2026-12-09","rates":{"INR":98.12,"USD":1.16,"GBP":0.87}}"#;
        let r = parse(body, 42).unwrap();
        assert_eq!(r.base, "EUR");
        assert_eq!(r.date, "2026-12-09");
        assert_eq!(r.rates["EUR"], 1.0);
        assert_eq!(r.rates["INR"], 98.12);
        assert_eq!(r.fetched_at, 42);
    }

    #[test]
    fn rejects_junk() {
        assert!(parse("<html>", 0).is_err());
        assert!(parse(r#"{"base":"EUR","date":"x","rates":{}}"#, 0).is_err());
    }
}
