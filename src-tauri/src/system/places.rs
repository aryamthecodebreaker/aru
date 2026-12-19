//! City search for weather. Two free, keyless services are asked at once:
//! Open-Meteo's geocoder (GeoNames data, has populations, but only knows
//! current official names and sometimes takes 10+ seconds) and Photon
//! (OpenStreetMap data, knows old and local names like "Bangalore",
//! "Bombay", "Köln", and copes with "Paris France"). A small table of renamed
//! cities sends old names straight to the current one, and anything after a
//! comma ("Springfield, IL", "London, UK") narrows the results.

use super::weather::Place;
use serde::Deserialize;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(7);
const MAX: usize = 6;

/// Old or everyday names that the geocoders send somewhere else.
const RENAMED: &[(&str, &str)] = &[
    ("bangalore", "Bengaluru"),
    ("bangaluru", "Bengaluru"),
    ("bengalore", "Bengaluru"),
    ("blr", "Bengaluru"),
    ("bombay", "Mumbai"),
    ("bom", "Mumbai"),
    ("calcutta", "Kolkata"),
    ("madras", "Chennai"),
    ("gurgaon", "Gurugram"),
    ("poona", "Pune"),
    ("cochin", "Kochi"),
    ("ernakulam", "Kochi"),
    ("mysore", "Mysuru"),
    ("mangalore", "Mangaluru"),
    ("belgaum", "Belagavi"),
    ("hubli", "Hubballi"),
    ("gulbarga", "Kalaburagi"),
    ("trivandrum", "Thiruvananthapuram"),
    ("calicut", "Kozhikode"),
    ("trichur", "Thrissur"),
    ("trichy", "Tiruchirappalli"),
    ("tanjore", "Thanjavur"),
    ("baroda", "Vadodara"),
    ("benares", "Varanasi"),
    ("banaras", "Varanasi"),
    ("allahabad", "Prayagraj"),
    ("pondicherry", "Puducherry"),
    ("pondy", "Puducherry"),
    ("simla", "Shimla"),
    ("vizag", "Visakhapatnam"),
    ("waltair", "Visakhapatnam"),
    ("cawnpore", "Kanpur"),
    ("jubbulpore", "Jabalpur"),
    ("orissa", "Bhubaneswar"),
    ("delhi ncr", "New Delhi"),
    ("ncr", "New Delhi"),
    ("hyd", "Hyderabad"),
    ("peking", "Beijing"),
    ("canton", "Guangzhou"),
    ("saigon", "Ho Chi Minh City"),
    ("hcmc", "Ho Chi Minh City"),
    ("kiev", "Kyiv"),
    ("rangoon", "Yangon"),
    ("dacca", "Dhaka"),
    ("bombay city", "Mumbai"),
    ("constantinople", "Istanbul"),
    ("nyc", "New York"),
    ("new york city", "New York"),
    ("sf", "San Francisco"),
    ("san fran", "San Francisco"),
    ("la", "Los Angeles"),
    ("dc", "Washington|dc"),
    ("washington dc", "Washington|dc"),
    ("washington d.c.", "Washington|dc"),
    ("philly", "Philadelphia"),
    ("vegas", "Las Vegas"),
    ("köln", "Cologne"),
    ("koln", "Cologne"),
    ("münchen", "Munich"),
    ("munchen", "Munich"),
    ("wien", "Vienna"),
    ("praha", "Prague"),
    ("roma", "Rome"),
    ("milano", "Milan"),
    ("firenze", "Florence"),
    ("napoli", "Naples"),
    ("venezia", "Venice"),
    ("lisboa", "Lisbon"),
    ("moskva", "Moscow"),
    ("warszawa", "Warsaw"),
    ("bruxelles", "Brussels"),
    ("brussel", "Brussels"),
    ("den haag", "The Hague"),
    ("genève", "Geneva"),
    ("geneve", "Geneva"),
    ("københavn", "Copenhagen"),
    ("kobenhavn", "Copenhagen"),
    ("athina", "Athens"),
];

/// Words after a city that mean a country (lower case -> ISO code).
const COUNTRY_WORDS: &[(&str, &str)] = &[
    ("uk", "GB"),
    ("u.k.", "GB"),
    ("britain", "GB"),
    ("great britain", "GB"),
    ("england", "GB"),
    ("scotland", "GB"),
    ("wales", "GB"),
    ("united kingdom", "GB"),
    ("us", "US"),
    ("u.s.", "US"),
    ("usa", "US"),
    ("u.s.a.", "US"),
    ("america", "US"),
    ("united states", "US"),
    ("uae", "AE"),
    ("emirates", "AE"),
    ("india", "IN"),
    ("bharat", "IN"),
    ("holland", "NL"),
    ("korea", "KR"),
    ("south korea", "KR"),
    ("russia", "RU"),
    ("czechia", "CZ"),
    ("czech republic", "CZ"),
    ("türkiye", "TR"),
    ("turkey", "TR"),
];

const US_STATES: &[(&str, &str)] = &[
    ("al", "alabama"),
    ("ak", "alaska"),
    ("az", "arizona"),
    ("ar", "arkansas"),
    ("ca", "california"),
    ("co", "colorado"),
    ("ct", "connecticut"),
    ("de", "delaware"),
    ("fl", "florida"),
    ("ga", "georgia"),
    ("hi", "hawaii"),
    ("id", "idaho"),
    ("il", "illinois"),
    ("in", "indiana"),
    ("ia", "iowa"),
    ("ks", "kansas"),
    ("ky", "kentucky"),
    ("la", "louisiana"),
    ("me", "maine"),
    ("md", "maryland"),
    ("ma", "massachusetts"),
    ("mi", "michigan"),
    ("mn", "minnesota"),
    ("ms", "mississippi"),
    ("mo", "missouri"),
    ("mt", "montana"),
    ("ne", "nebraska"),
    ("nv", "nevada"),
    ("nh", "new hampshire"),
    ("nj", "new jersey"),
    ("nm", "new mexico"),
    ("ny", "new york"),
    ("nc", "north carolina"),
    ("nd", "north dakota"),
    ("oh", "ohio"),
    ("ok", "oklahoma"),
    ("or", "oregon"),
    ("pa", "pennsylvania"),
    ("ri", "rhode island"),
    ("sc", "south carolina"),
    ("sd", "south dakota"),
    ("tn", "tennessee"),
    ("tx", "texas"),
    ("ut", "utah"),
    ("vt", "vermont"),
    ("va", "virginia"),
    ("wa", "washington"),
    ("wv", "west virginia"),
    ("wi", "wisconsin"),
    ("wy", "wyoming"),
    ("dc", "district of columbia"),
];

/// Lower case, accents dropped, punctuation to spaces, spaces collapsed.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
            'ç' | 'ć' | 'č' => 'c',
            'ď' | 'đ' => 'd',
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => 'e',
            'ì' | 'í' | 'î' | 'ï' | 'ī' | 'ı' => 'i',
            'ł' => 'l',
            'ñ' | 'ń' | 'ň' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => 'o',
            'ř' => 'r',
            'ś' | 'š' | 'ş' | 'ș' => 's',
            'ť' | 'ţ' | 'ț' => 't',
            'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => 'u',
            'ý' | 'ÿ' => 'y',
            'ź' | 'ż' | 'ž' => 'z',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        };
        out.push(c);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What the person typed, split into the city and an optional hint
/// ("Springfield, IL" -> "Springfield" + "il").
#[derive(Debug, PartialEq)]
pub struct Query {
    pub city: String,
    pub hint: Option<String>,
    /// The current name when the city was typed by an old one.
    pub renamed: Option<&'static str>,
    /// "Sydney Australia": also try "Sydney" and keep only places in a
    /// region or country starting with "australia".
    pub alt: Option<(String, String)>,
}

/// Old name -> (current name, hint that comes with it).
fn renamed(folded: &str) -> Option<(&'static str, Option<&'static str>)> {
    RENAMED
        .iter()
        .find(|(k, _)| fold(k) == folded)
        .map(|(_, v)| match v.split_once('|') {
            Some((n, h)) => (n, Some(h)),
            None => (*v, None),
        })
}

/// A hint word that names a country or US state, e.g. "india", "uk", "ca".
fn is_known_hint(h: &str) -> bool {
    let tight = h.replace(' ', "");
    COUNTRY_WORDS
        .iter()
        .any(|(k, _)| fold(k) == h || fold(k).replace(' ', "") == tight)
        || US_STATES.iter().any(|(a, n)| *a == tight || *n == h)
}

pub fn parse(q: &str) -> Query {
    let q = q.trim().trim_end_matches(['.', ',', ' ']);
    let whole = fold(q);
    if let Some((r, h)) = renamed(&whole) {
        return Query {
            city: q.to_string(),
            hint: h.map(str::to_string),
            renamed: Some(r),
            alt: None,
        };
    }
    let (city, hint) = match q.split_once(',') {
        Some((c, h)) => (
            c.trim().to_string(),
            Some(fold(h)).filter(|h| !h.is_empty()),
        ),
        None => {
            // "Bangalore India", "Paris France", "Austin TX": a known country or
            // state word at the end is a hint.
            let words: Vec<&str> = q.split_whitespace().collect();
            let mut split = None;
            for n in (1..=3.min(words.len().saturating_sub(1))).rev() {
                let tail = fold(&words[words.len() - n..].join(" "));
                if is_known_hint(&tail) {
                    split = Some((words[..words.len() - n].join(" "), Some(tail)));
                    break;
                }
            }
            split.unwrap_or((q.to_string(), None))
        }
    };
    let r = renamed(&fold(&city));
    let hint = hint.or_else(|| r.and_then(|(_, h)| h).map(str::to_string));
    let words: Vec<&str> = city.split_whitespace().collect();
    let alt = (hint.is_none()
        && r.is_none()
        && words.len() >= 2
        && fold(words[words.len() - 1]).len() >= 3)
        .then(|| {
            (
                words[..words.len() - 1].join(" "),
                fold(words[words.len() - 1]),
            )
        });
    Query {
        city,
        hint,
        renamed: r.map(|(n, _)| n),
        alt,
    }
}

/// One result before it becomes a Place.
#[derive(Debug, Clone)]
pub struct Hit {
    pub name: String,
    pub region: Option<String>,
    pub country: Option<String>,
    pub cc: Option<String>,
    pub lat: f64,
    pub lon: f64,
    pub population: Option<u64>,
    /// Photon's kind: city, district, locality...
    pub kind: Option<String>,
}

impl Hit {
    fn place(&self) -> Place {
        let mut parts = vec![self.name.clone()];
        for p in [&self.region, &self.country].into_iter().flatten() {
            if !p.is_empty() && !parts.iter().any(|x| x == p) {
                parts.push(p.clone());
            }
        }
        Place {
            name: parts.join(", "),
            lat: self.lat,
            lon: self.lon,
        }
    }

    fn matches_hint(&self, hint: &str) -> bool {
        let tight = hint.replace(' ', "");
        let hint = if tight.len() <= 3 {
            tight.as_str()
        } else {
            hint
        };
        let cc = self.cc.as_deref().unwrap_or("").to_ascii_uppercase();
        let region = fold(self.region.as_deref().unwrap_or(""));
        let country = fold(self.country.as_deref().unwrap_or(""));
        if let Some((_, code)) = COUNTRY_WORDS
            .iter()
            .find(|(k, _)| fold(k) == hint || fold(k).replace(' ', "") == hint)
        {
            return cc == *code;
        }
        if cc == "US" {
            if let Some((_, state)) = US_STATES.iter().find(|(a, _)| *a == hint) {
                return region == *state;
            }
        }
        if hint.len() == 2 && cc.eq_ignore_ascii_case(hint) {
            return true;
        }
        hint.len() >= 3
            && (region.starts_with(hint)
                || country.starts_with(hint)
                || region.contains(hint)
                || country.contains(hint))
    }

    fn score(&self, typed: &str, wanted: &str) -> f64 {
        let n = fold(&self.name);
        let mut s = 0.0;
        if n == wanted || n == typed {
            s += 3.0;
        } else if n.starts_with(wanted) || n.starts_with(typed) {
            s += 1.5;
        }
        // Big places first: Bengaluru over a hamlet that shares the name.
        if let Some(p) = self.population.filter(|p| *p > 0) {
            s += ((p as f64).log10() - 3.0).clamp(0.0, 4.5);
        }
        match self.kind.as_deref() {
            Some("city") => s += 2.5,
            Some("district") | Some("town") => s += 0.5,
            Some("locality") | Some("other") => s -= 1.0,
            _ => {}
        }
        // Airports, stations, campuses: not where anyone lives.
        if [
            "airport",
            "station",
            "university",
            "college",
            "hospital",
            "port trust",
            "hostel",
        ]
        .iter()
        .any(|w| n.contains(w))
        {
            s -= 4.0;
        }
        s
    }
}

/// Merge, filter by hint, rank and dedupe. Pure, so it is tested offline.
pub fn rank(q: &Query, hits: Vec<Hit>) -> Vec<Place> {
    let typed = fold(&q.city);
    let wanted = q.renamed.map(fold).unwrap_or_else(|| typed.clone());
    let mut hits: Vec<Hit> = hits;
    if let Some(h) = &q.hint {
        let narrowed: Vec<Hit> = hits.iter().filter(|x| x.matches_hint(h)).cloned().collect();
        if !narrowed.is_empty() {
            hits = narrowed;
        }
    }
    let mut scored: Vec<(f64, usize, Hit)> = hits
        .into_iter()
        .enumerate()
        .map(|(i, h)| (h.score(&typed, &wanted), i, h))
        .collect();
    scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.cmp(&b.1))
    });
    let mut out: Vec<Hit> = Vec::new();
    for (_, _, h) in scored {
        // The same city from both services lands a few km apart.
        let dup = out.iter().any(|o| {
            (o.lat - h.lat).abs() < 0.25
                && (o.lon - h.lon).abs() < 0.25
                && (fold(&o.name) == fold(&h.name) || o.cc == h.cc)
        });
        if !dup {
            out.push(h);
        }
        if out.len() == MAX {
            break;
        }
    }
    out.iter().map(Hit::place).collect()
}

// ------------------------------------------------------------------ services

#[derive(Deserialize)]
struct OmResp {
    results: Option<Vec<OmItem>>,
}

#[derive(Deserialize)]
struct OmItem {
    name: String,
    latitude: f64,
    longitude: f64,
    admin1: Option<String>,
    country: Option<String>,
    country_code: Option<String>,
    population: Option<u64>,
}

fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

async fn open_meteo(http: &reqwest::Client, name: &str) -> Result<Vec<Hit>, String> {
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?count=10&language=en&name={}",
        enc(name)
    );
    let r: OmResp = http
        .get(url)
        .timeout(TIMEOUT)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    Ok(r.results
        .unwrap_or_default()
        .into_iter()
        .map(|g| Hit {
            name: g.name,
            region: g.admin1,
            country: g.country,
            cc: g.country_code,
            lat: g.latitude,
            lon: g.longitude,
            population: g.population,
            kind: None,
        })
        .collect())
}

#[derive(Deserialize)]
struct PhResp {
    features: Vec<PhFeature>,
}

#[derive(Deserialize)]
struct PhFeature {
    properties: PhProps,
    geometry: PhGeom,
}

#[derive(Deserialize)]
struct PhProps {
    name: Option<String>,
    state: Option<String>,
    country: Option<String>,
    countrycode: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
}

#[derive(Deserialize)]
struct PhGeom {
    coordinates: Vec<f64>,
}

async fn photon(http: &reqwest::Client, q: &str) -> Result<Vec<Hit>, String> {
    let url = format!(
        "https://photon.komoot.io/api/?q={}&limit=10&lang=en&osm_tag=place&layer=city&layer=district&layer=locality",
        enc(q)
    );
    let r: PhResp = http
        .get(url)
        .timeout(TIMEOUT)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    Ok(r.features
        .into_iter()
        .filter_map(|f| {
            let name = f.properties.name?;
            let (lon, lat) = (
                *f.geometry.coordinates.first()?,
                *f.geometry.coordinates.get(1)?,
            );
            Some(Hit {
                name,
                region: f.properties.state,
                country: f.properties.country,
                cc: f.properties.countrycode,
                lat,
                lon,
                population: None,
                kind: f.properties.kind,
            })
        })
        .collect())
}

/// How long to keep waiting for the other service once one has already
/// found the city by name.
const GRACE: Duration = Duration::from_millis(1500);

fn has_city(hits: &Result<Vec<Hit>, String>, wanted: &str) -> bool {
    hits.as_ref().is_ok_and(|v| {
        v.iter().any(|h| {
            fold(&h.name) == wanted
                && (h.population.unwrap_or(0) > 0 || h.kind.as_deref() == Some("city"))
        })
    })
}

pub async fn search(http: &reqwest::Client, raw: &str) -> Result<Vec<Place>, String> {
    let q = parse(raw);
    if fold(&q.city).chars().count() < 2 {
        return Ok(vec![]);
    }
    let om_name = q
        .renamed
        .map(str::to_string)
        .unwrap_or_else(|| q.city.clone());
    let wanted = fold(&om_name);
    // Photon gets the whole text (it understands "Paris France"), or the
    // current name for an old one.
    let ph_query = match (q.renamed, &q.hint) {
        (Some(r), Some(h)) if h.len() > 2 => format!("{r} {h}"),
        (Some(r), _) => r.to_string(),
        (None, _) => raw.trim().to_string(),
    };
    let om = async {
        // "Sydney Australia": Open-Meteo only takes a name, so also ask for
        // "Sydney" and keep the ones in Australia.
        let alt = async {
            match &q.alt {
                Some((c, h)) => open_meteo(http, c)
                    .await
                    .map(|v| v.into_iter().filter(|x| x.matches_hint(h)).collect()),
                None => Ok(vec![]),
            }
        };
        let (a, b) = tokio::join!(open_meteo(http, &om_name), alt);
        match (a, b) {
            (Ok(mut a), Ok(b)) => {
                a.extend(b);
                Ok(a)
            }
            (Ok(a), Err(_)) | (Err(_), Ok(a)) if !a.is_empty() || q.alt.is_none() => Ok(a),
            (Err(e), _) | (_, Err(e)) => Err(e),
        }
    };
    let ph = photon(http, &ph_query);
    tokio::pin!(om, ph);
    // Whichever answers first: if it already has the city, give the other
    // a short grace instead of the full timeout, so a slow service never
    // makes the list wait.
    let alt_wanted = q.alt.as_ref().map(|(c, _)| fold(c)).unwrap_or_default();
    let found = |r: &Result<Vec<Hit>, String>| {
        has_city(r, &wanted) || (!alt_wanted.is_empty() && has_city(r, &alt_wanted))
    };
    let late = || Err::<Vec<Hit>, String>("too slow".into());
    let (om, ph) = tokio::select! {
        a = &mut om => {
            let wait = if found(&a) { GRACE } else { TIMEOUT };
            let b = tokio::time::timeout(wait, &mut ph).await.unwrap_or_else(|_| late());
            (a, b)
        }
        b = &mut ph => {
            let wait = if found(&b) { GRACE } else { TIMEOUT };
            let a = tokio::time::timeout(wait, &mut om).await.unwrap_or_else(|_| late());
            (a, b)
        }
    };
    if let (Err(a), Err(b)) = (&om, &ph) {
        crate::life::log(&format!(
            "city search failed for {raw:?}: open-meteo {a}; photon {b}"
        ));
        return Err(
            "Can't reach the city search right now. Check your internet and try again.".into(),
        );
    }
    let mut hits = om.unwrap_or_default();
    hits.extend(ph.unwrap_or_default());
    Ok(rank(&q, hits))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn om(name: &str, region: &str, cc: &str, lat: f64, lon: f64, pop: Option<u64>) -> Hit {
        Hit {
            name: name.into(),
            region: Some(region.into()),
            country: None,
            cc: Some(cc.into()),
            lat,
            lon,
            population: pop,
            kind: None,
        }
    }
    fn ph(name: &str, region: &str, cc: &str, lat: f64, lon: f64, kind: &str) -> Hit {
        Hit {
            name: name.into(),
            region: Some(region.into()),
            country: None,
            cc: Some(cc.into()),
            lat,
            lon,
            population: None,
            kind: Some(kind.into()),
        }
    }

    #[test]
    fn parses_old_names_and_hints() {
        assert_eq!(parse("Bangalore").renamed, Some("Bengaluru"));
        assert_eq!(parse("  bangalore. ").renamed, Some("Bengaluru"));
        let q = parse("Bangalore India");
        assert_eq!(
            (q.city.as_str(), q.hint.as_deref(), q.renamed),
            ("Bangalore", Some("india"), Some("Bengaluru"))
        );
        let q = parse("Bengaluru, Karnataka");
        assert_eq!(
            (q.city.as_str(), q.hint.as_deref(), q.renamed),
            ("Bengaluru", Some("karnataka"), None)
        );
        let q = parse("Austin TX");
        assert_eq!((q.city.as_str(), q.hint.as_deref()), ("Austin", Some("tx")));
        let q = parse("Paris France");
        assert_eq!(
            (q.hint, q.alt),
            (None, Some(("Paris".to_string(), "france".to_string())))
        );
        assert_eq!(parse("New York City").renamed, Some("New York"));
        let q = parse("Washington, D.C.");
        assert_eq!(
            (q.renamed, q.hint.as_deref()),
            (Some("Washington"), Some("dc"))
        );
        assert_eq!(parse("Seattle, U.S.").hint.as_deref(), Some("u s"));
        let q = parse("Washington DC");
        assert_eq!(
            (q.renamed, q.hint.as_deref()),
            (Some("Washington"), Some("dc"))
        );
        let q = parse("Sydney Australia");
        assert_eq!(q.alt, Some(("Sydney".to_string(), "australia".to_string())));
        assert_eq!(parse("Bengaluru, Karnataka").alt, None);
        assert_eq!(parse("Köln").renamed, Some("Cologne"));
        assert_eq!(parse("Bengaluru").renamed, None);
        // a real city named like a hint word stays whole
        let q = parse("New York");
        assert_eq!((q.city.as_str(), q.hint), ("New York", None));
    }

    #[test]
    fn folds_accents() {
        assert_eq!(fold("São Paulo"), "sao paulo");
        assert_eq!(fold("Zürich,  CH"), "zurich ch");
        assert_eq!(fold("St. Louis"), "st louis");
    }

    #[test]
    fn bangalore_ranks_bengaluru_over_pakistan_town() {
        // What the services really returned on 11 Dec for "Bangalore".
        let q = parse("Bangalore");
        let hits = vec![
            om(
                "Bengaluru",
                "Karnataka",
                "IN",
                12.97194,
                77.59369,
                Some(8_495_492),
            ),
            om("Bangalore Town", "Sindh", "PK", 24.8717, 67.0839, None),
            ph("Bengaluru", "Karnataka", "IN", 12.9768, 77.5901, "city"),
            ph(
                "Bangalore Floorings",
                "Karnataka",
                "IN",
                13.0,
                77.6,
                "locality",
            ),
        ];
        let r = rank(&q, hits);
        assert_eq!(r[0].name, "Bengaluru, Karnataka");
        assert_eq!(
            r.iter().filter(|p| p.name.starts_with("Bengaluru")).count(),
            1,
            "deduped: {r:?}"
        );
    }

    #[test]
    fn hint_narrows_results() {
        let q = parse("Springfield, IL");
        let hits = vec![
            om("Springfield", "Missouri", "US", 37.2, -93.3, Some(169_000)),
            om("Springfield", "Illinois", "US", 39.8, -89.6, Some(114_394)),
        ];
        assert_eq!(rank(&q, hits)[0].name, "Springfield, Illinois");

        let q = parse("London, UK");
        let hits = vec![
            om("London", "Ontario", "CA", 42.98, -81.23, Some(383_822)),
            om("London", "England", "GB", 51.5, -0.12, Some(7_556_900)),
        ];
        let r = rank(&q, hits);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].name, "London, England");

        // A hint nothing matches is ignored rather than showing nothing.
        let q = parse("Pune, Maharastra");
        let hits = vec![om("Pune", "Maharashtra", "IN", 18.5, 73.8, Some(3_124_458))];
        assert_eq!(rank(&q, hits).len(), 1);
    }

    #[test]
    fn airports_and_campuses_sink() {
        let q = parse("Trivandrum");
        let hits = vec![
            om(
                "Trivandrum International Airport",
                "Kerala",
                "IN",
                8.48,
                76.92,
                None,
            ),
            ph(
                "Thiruvananthapuram",
                "Kerala",
                "IN",
                8.5241,
                76.9366,
                "city",
            ),
        ];
        assert_eq!(rank(&q, hits)[0].name, "Thiruvananthapuram, Kerala");
    }

    #[test]
    fn big_city_beats_namesake() {
        let q = parse("Hyderabad");
        let hits = vec![
            om("Hyderābād", "Sindh", "PK", 25.39, 68.37, Some(1_921_275)),
            om(
                "Hyderabad",
                "Telangana",
                "IN",
                17.38,
                78.46,
                Some(6_993_262),
            ),
        ];
        assert_eq!(rank(&q, hits)[0].name, "Hyderabad, Telangana");
    }

    /// Hits the real services. `cargo test real_cities -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn real_cities() {
        let http = reqwest::Client::builder()
            .user_agent("Aru/0.2 (desktop)")
            .build()
            .unwrap();
        let cases: &[(&str, &str)] = &[
            ("Bengaluru", "Bengaluru, Karnataka"),
            ("bengaluru", "Bengaluru, Karnataka"),
            ("Bangalore", "Bengaluru, Karnataka"),
            ("Bangalore India", "Bengaluru, Karnataka"),
            ("Bengaluru, India", "Bengaluru, Karnataka"),
            ("Bengaluru Karnataka", "Bengaluru, Karnataka"),
            ("Mumbai", "Mumbai, Maharashtra"),
            ("Bombay", "Mumbai, Maharashtra"),
            ("Delhi", "Delhi"),
            ("New Delhi", "New Delhi"),
            ("Gurgaon", "Gurugram, Haryana"),
            ("Kolkata", "Kolkata, West Bengal"),
            ("Calcutta", "Kolkata, West Bengal"),
            ("Chennai", "Chennai, Tamil Nadu"),
            ("Madras", "Chennai, Tamil Nadu"),
            ("Hyderabad", "Hyderabad, Telangana"),
            ("Pune", "Pune, Maharashtra"),
            ("Kochi", "Kochi"),
            ("Cochin", "Kochi, Kerala"),
            ("Mysore", "Mysuru, Karnataka"),
            ("Trivandrum", "Thiruvananthapuram, Kerala"),
            ("Baroda", "Vadodara, Gujarat"),
            ("Allahabad", "Prayagraj, Uttar Pradesh"),
            ("Pondicherry", "Puducherry"),
            ("Jaipur", "Jaipur, Rajasthan"),
            ("Ahmedabad", "Ahmedabad, Gujarat"),
            ("Noida", "Noida, Uttar Pradesh"),
            ("Lucknow", "Lucknow, Uttar Pradesh"),
            ("New York", "New York, United States"),
            ("NYC", "New York, United States"),
            ("San Francisco", "San Francisco, California"),
            ("Sao Paulo", "São Paulo"),
            ("Zürich", "Zurich"),
            ("Köln", "Cologne"),
            ("Kiev", "Kyiv"),
            ("Peking", "Beijing"),
            ("Saigon", "Ho Chi Minh City"),
            ("St. Louis", "St"),
            ("Washington DC", "Washington, District of Columbia"),
            ("Washington, D.C.", "Washington"),
            ("Portland Oregon", "Portland, Oregon"),
            ("Bengaluru Karnataka India", "Bengaluru"),
            ("London", "London, England"),
            ("London, UK", "London, England"),
            ("Paris France", "Paris"),
            ("Springfield, IL", "Springfield, Illinois"),
            ("Austin TX", "Austin, Texas"),
            ("Sydney Australia", "Sydney, New South Wales"),
            ("Tokyo", "Tokyo"),
            ("Dubai", "Dubai"),
            ("Singapore", "Singapore"),
            ("Lagos", "Lagos"),
            ("Nairobi", "Nairobi"),
            ("Mexico City", "Mexico City"),
        ];
        let mut bad = vec![];
        for (q, want) in cases {
            let t = std::time::Instant::now();
            let r = search(&http, q).await;
            let top = r
                .as_ref()
                .ok()
                .and_then(|v| v.first())
                .map(|p| p.name.clone())
                .unwrap_or_default();
            let ok = top.starts_with(want);
            println!(
                "{} {q:?} -> {top:?} ({} results, {} ms)",
                if ok { "ok  " } else { "FAIL" },
                r.as_ref().map(|v| v.len()).unwrap_or(0),
                t.elapsed().as_millis()
            );
            if !ok {
                bad.push(*q);
            }
            // Photon is a shared free service: be gentle.
            tokio::time::sleep(Duration::from_millis(1200)).await;
        }
        assert!(bad.is_empty(), "wrong top result for {bad:?}");
    }
}
