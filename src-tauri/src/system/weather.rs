//! Weather from Open-Meteo (free, no key).

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Serialize, Clone, Debug)]
pub struct Day {
    pub date: String,
    pub max_c: f64,
    pub min_c: f64,
    pub code: i64,
}

#[derive(Serialize, Clone, Debug)]
pub struct Hour {
    /// Local "YYYY-MM-DDTHH:MM".
    pub time: String,
    pub temp_c: f64,
    pub code: i64,
    pub rain_pct: i64,
}

#[derive(Serialize, Clone, Debug)]
pub struct Weather {
    pub place: String,
    pub temp_c: f64,
    pub feels_c: f64,
    pub code: i64,
    pub label: String,
    pub is_day: bool,
    pub humidity: i64,
    pub wind_kmh: f64,
    pub rain_pct: i64,
    pub hours: Vec<Hour>,
    pub days: Vec<Day>,
    pub fetched_at: i64,
}

/// WMO weather code to words.
pub fn label(code: i64) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mostly clear",
        2 => "Partly cloudy",
        3 => "Cloudy",
        45 | 48 => "Fog",
        51..=57 => "Drizzle",
        61..=67 => "Rain",
        71..=77 => "Snow",
        80..=82 => "Showers",
        85 | 86 => "Snow showers",
        95..=99 => "Thunderstorm",
        _ => "Unknown",
    }
}

#[derive(Deserialize)]
struct Resp {
    current: Current,
    hourly: Hourly,
    daily: Daily,
}

#[derive(Deserialize)]
struct Current {
    time: String,
    temperature_2m: f64,
    apparent_temperature: f64,
    weather_code: i64,
    is_day: i64,
    #[serde(default)]
    relative_humidity_2m: i64,
    #[serde(default)]
    wind_speed_10m: f64,
}

#[derive(Deserialize)]
struct Hourly {
    time: Vec<String>,
    temperature_2m: Vec<f64>,
    weather_code: Vec<i64>,
    #[serde(default)]
    precipitation_probability: Vec<Option<i64>>,
}

#[derive(Deserialize)]
struct Daily {
    time: Vec<String>,
    temperature_2m_max: Vec<f64>,
    temperature_2m_min: Vec<f64>,
    weather_code: Vec<i64>,
}

pub async fn fetch(http: &reqwest::Client, place: &Place) -> Result<Weather, String> {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current=temperature_2m,apparent_temperature,weather_code,is_day,relative_humidity_2m,wind_speed_10m&hourly=temperature_2m,weather_code,precipitation_probability&daily=temperature_2m_max,temperature_2m_min,weather_code&forecast_days=7&timezone=auto",
        place.lat, place.lon
    );
    let r: Resp = http
        .get(url)
        .send()
        .await
        .map_err(|e| format!("offline: {e}"))?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    Ok(build(r, &place.name, chrono::Utc::now().timestamp()))
}

fn build(r: Resp, place: &str, now: i64) -> Weather {
    let days = r
        .daily
        .time
        .iter()
        .enumerate()
        .map(|(i, d)| Day {
            date: d.clone(),
            max_c: r.daily.temperature_2m_max.get(i).copied().unwrap_or_default(),
            min_c: r.daily.temperature_2m_min.get(i).copied().unwrap_or_default(),
            code: r.daily.weather_code.get(i).copied().unwrap_or_default(),
        })
        .collect();
    // Hourly times are on the hour; current.time can be "…T14:45". Start at
    // the hour that contains now.
    let hour_now = format!("{}:00", &r.current.time[..r.current.time.len().min(13)]);
    let first = r.hourly.time.iter().position(|t| *t >= hour_now).unwrap_or(0);
    let rain = |i: usize| r.hourly.precipitation_probability.get(i).copied().flatten().unwrap_or(0);
    let hours = (first..(first + 12).min(r.hourly.time.len()))
        .map(|i| Hour {
            time: r.hourly.time[i].clone(),
            temp_c: r.hourly.temperature_2m.get(i).copied().unwrap_or_default(),
            code: r.hourly.weather_code.get(i).copied().unwrap_or_default(),
            rain_pct: rain(i),
        })
        .collect();
    Weather {
        place: place.to_string(),
        temp_c: r.current.temperature_2m,
        feels_c: r.current.apparent_temperature,
        code: r.current.weather_code,
        label: label(r.current.weather_code).into(),
        is_day: r.current.is_day == 1,
        humidity: r.current.relative_humidity_2m,
        wind_kmh: r.current.wind_speed_10m,
        rain_pct: rain(first),
        hours,
        days,
        fetched_at: now,
    }
}

#[derive(Deserialize)]
struct GeoResp {
    results: Option<Vec<GeoItem>>,
}

#[derive(Deserialize)]
struct GeoItem {
    name: String,
    latitude: f64,
    longitude: f64,
    admin1: Option<String>,
    country: Option<String>,
}

pub async fn search(http: &reqwest::Client, q: &str) -> Result<Vec<Place>, String> {
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?count=6&language=en&name={}",
        url::form_urlencoded::byte_serialize(q.as_bytes()).collect::<String>()
    );
    let r: GeoResp = http.get(url).send().await.map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
    Ok(r.results
        .unwrap_or_default()
        .into_iter()
        .map(|g| {
            let extra: Vec<String> = [g.admin1, g.country].into_iter().flatten().collect();
            Place {
                name: if extra.is_empty() { g.name } else { format!("{}, {}", g.name, extra.join(", ")) },
                lat: g.latitude,
                lon: g.longitude,
            }
        })
        .collect())
}

/// Numa stores the user's city in %APPDATA%\Numa\data\weather.json. If it is
/// there, reuse it so weather works on first launch.
pub fn place_from_numa() -> Option<Place> {
    let path = std::path::PathBuf::from(std::env::var_os("APPDATA")?).join("Numa").join("data").join("weather.json");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    if !v.get("HasLocation")?.as_bool()? {
        return None;
    }
    Some(Place {
        name: v.get("City")?.as_str()?.to_string(),
        lat: v.get("Lat")?.as_f64()?,
        lon: v.get("Lon")?.as_f64()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        assert_eq!(label(0), "Clear");
        assert_eq!(label(63), "Rain");
        assert_eq!(label(96), "Thunderstorm");
        assert_eq!(label(1234), "Unknown");
    }

    #[test]
    fn hourly_starts_at_current_hour() {
        let json = r#"{"current":{"time":"2026-12-03T14:45","temperature_2m":24.1,"apparent_temperature":25.0,"weather_code":2,"is_day":1,"relative_humidity_2m":61,"wind_speed_10m":9.4},
          "hourly":{"time":["2026-12-03T13:00","2026-12-03T14:00","2026-12-03T15:00"],"temperature_2m":[23.0,24.0,23.5],"weather_code":[1,2,3],"precipitation_probability":[0,10,null]},
          "daily":{"time":["2026-12-03"],"temperature_2m_max":[27.0],"temperature_2m_min":[16.0],"weather_code":[2]}}"#;
        let w = build(serde_json::from_str(json).unwrap(), "London", 1);
        assert_eq!(w.hours.len(), 2);
        assert_eq!(w.hours[0].time, "2026-12-03T14:00");
        assert_eq!(w.rain_pct, 10);
        assert_eq!(w.hours[1].rain_pct, 0);
        assert_eq!(w.humidity, 61);
        assert_eq!(w.days[0].max_c, 27.0);
    }
}
