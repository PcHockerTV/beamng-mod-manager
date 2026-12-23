//! Mod-Übersicht direkt in der App: Daten aus der inoffiziellen "BeamNG Mod Index API"
//! (https://github.com/Neon727/BeamNG-Mod-Index-API). Von dort kommen nur Metadaten;
//! Bilder und Mod-Dateien lädt die App weiter direkt von beamng.com.
//!
//! Regeln der API (TOS.md): höchstens 15 Anfragen pro Minute und IP, 429/Retry-After beachten,
//! nicht seitenweise alles abgrasen. Deshalb: Antworten eine Stunde merken und selbst mitzählen.

use crate::i18n::{is_en, t};
use crate::store;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use url::Url;

const BASE: &str = "https://beamng-api.neondoesstuff.com";
/// Mods pro Seite (Maximum der API)
pub const PAGE_SIZE: usize = 50;
/// Die API selbst holt ihre Daten nur stündlich neu
const TTL: Duration = Duration::from_secs(3600);
const WINDOW: Duration = Duration::from_secs(60);
/// Knapp unter dem Limit der API (15), damit eine Ungenauigkeit beim Zählen nicht gleich zur Sperre führt
const MAX_PER_WINDOW: usize = 14;
const MAX_CACHED: usize = 40;
/// Die Suche liefert alle Treffer auf einmal, bei sehr allgemeinen Begriffen sind das mehrere MB
const MAX_BYTES: u64 = 24 * 1024 * 1024;
/// 21.000 der 32.000 Einträge sind Exporte aus dem Spiel Automation. In "Alle" würden sie alles andere zuschütten.
const AUTOMATION: &str = "automation";

#[derive(Debug, Clone, Deserialize)]
struct RawMod {
    id: u64,
    title: String,
    author: String,
    category: String,
    image_url: Option<String>,
    #[serde(default)]
    downloads: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct RawList {
    /// Fehlt bei der Suche, die liefert immer alles
    total: Option<usize>,
    data: Vec<RawMod>,
}

#[derive(Debug, Deserialize)]
struct RawDetail {
    #[serde(flatten)]
    base: RawMod,
    details: Option<RawDetails>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawDetails {
    unique_id: Option<String>,
    first_release_date: Option<String>,
    last_update_date: Option<String>,
    rating_average: Option<f64>,
    rating_count: Option<u64>,
    current_version_name: Option<String>,
    screenshots: Vec<String>,
    tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct IndexMod {
    pub id: u64,
    pub title: String,
    pub author: String,
    pub category: String,
    pub image_url: Option<String>,
    pub downloads: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct IndexPage {
    pub page: usize,
    pub page_size: usize,
    pub total: usize,
    pub mods: Vec<IndexMod>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct IndexDetail {
    pub id: u64,
    /// ID im In-Game-Repo, um vorhandene Abos zu erkennen
    pub repo_id: Option<String>,
    pub version: Option<String>,
    pub first_release: Option<String>,
    pub last_update: Option<String>,
    pub rating: Option<f64>,
    pub rating_count: u64,
    pub screenshots: Vec<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    Newest,
    Downloads,
    Title,
}

impl Sort {
    fn param(self) -> &'static str {
        match self {
            Sort::Newest => "newest",
            Sort::Downloads => "downloads",
            Sort::Title => "title",
        }
    }
}

/// Nur Bilder von beamng.com anzeigen, egal was die API liefert.
fn beamng_image(s: &str) -> Option<String> {
    let u = Url::parse(s).ok()?;
    (u.scheme() == "https" && store::origin_of(&u) == store::Origin::Beamng).then(|| u.to_string())
}

impl From<RawMod> for IndexMod {
    fn from(r: RawMod) -> Self {
        IndexMod { id: r.id, title: r.title, author: r.author, category: r.category, image_url: r.image_url.as_deref().and_then(beamng_image), downloads: r.downloads.unwrap_or(0) }
    }
}

/// Merkt sich Antworten und zählt Anfragen der letzten Minute.
#[derive(Default)]
struct Inner {
    cache: HashMap<String, (Instant, Arc<String>)>,
    sent: VecDeque<Instant>,
    blocked_until: Option<Instant>,
}

#[derive(Default)]
pub struct IndexApi {
    inner: Mutex<Inner>,
}

impl Inner {
    /// Darf jetzt eine Anfrage raus? Sonst: wie lange noch warten.
    fn take_slot(&mut self, now: Instant) -> Result<(), Duration> {
        if let Some(until) = self.blocked_until.filter(|u| *u > now) {
            return Err(until - now);
        }
        while self.sent.front().is_some_and(|s| now.duration_since(*s) >= WINDOW) {
            self.sent.pop_front();
        }
        if self.sent.len() >= MAX_PER_WINDOW {
            return Err(WINDOW - now.duration_since(self.sent[0]));
        }
        self.sent.push_back(now);
        Ok(())
    }

    fn remember(&mut self, key: String, body: Arc<String>, now: Instant) {
        if self.cache.len() >= MAX_CACHED && !self.cache.contains_key(&key)
            && let Some(oldest) = self.cache.iter().min_by_key(|(_, (at, _))| *at).map(|(k, _)| k.clone()) {
                self.cache.remove(&oldest);
            }
        self.cache.insert(key, (now, body));
    }
}

fn wait_message(d: Duration) -> String {
    let s = d.as_secs() + 1;
    if is_en() {
        format!("Too many requests to the mod index. Try again in {s} seconds.")
    } else {
        format!("Zu viele Anfragen an den Mod-Index. In {s} Sekunden geht es weiter.")
    }
}

/// Wartezeit aus den Antwort-Headern: `Retry-After` in Sekunden, sonst `X-RateLimit-Reset` (Unix-Zeit), sonst eine Minute.
fn retry_after(retry: Option<&str>, reset: Option<&str>, now_unix: u64) -> Duration {
    let secs = retry
        .and_then(|v| v.trim().parse::<u64>().ok())
        .or_else(|| reset.and_then(|v| v.trim().parse::<u64>().ok()).map(|r| r.saturating_sub(now_unix)))
        .unwrap_or(60);
    Duration::from_secs(secs.clamp(1, 3600))
}

enum Failure {
    Limited(Duration),
    Other(String),
}

fn request(url: &Url) -> Result<String, Failure> {
    let unreachable = |e: String| Failure::Other(format!("{}: {e}", t("Mod-Index nicht erreichbar", "Mod index not reachable")));
    let client = store::http().map_err(Failure::Other)?;
    let resp = client.get(url.as_str()).timeout(Duration::from_secs(30)).send().map_err(|e| unreachable(e.without_url().to_string()))?;
    if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        let h = |n: &str| resp.headers().get(n).and_then(|v| v.to_str().ok());
        return Err(Failure::Limited(retry_after(h("retry-after"), h("x-ratelimit-reset"), store::now())));
    }
    if !resp.status().is_success() {
        return Err(unreachable(format!("HTTP {}", resp.status().as_u16())));
    }
    let mut body = String::new();
    resp.take(MAX_BYTES + 1).read_to_string(&mut body).map_err(|e| unreachable(e.to_string()))?;
    if body.len() as u64 > MAX_BYTES {
        return Err(Failure::Other(t("Zu viele Treffer, bitte genauer suchen.", "Too many results, please be more specific.").into()));
    }
    Ok(body)
}

impl IndexApi {
    /// Antwort aus dem Zwischenspeicher oder von der API. Klappt die Anfrage nicht, tut es auch eine alte Antwort.
    fn get(&self, url: Url) -> Result<Arc<String>, String> {
        let key = url.to_string();
        let stale = {
            let mut g = self.inner.lock().unwrap();
            let now = Instant::now();
            let hit = g.cache.get(&key).cloned();
            if let Some((at, body)) = &hit
                && now.duration_since(*at) < TTL {
                    return Ok(body.clone());
                }
            let stale = hit.map(|(_, b)| b);
            if let Err(wait) = g.take_slot(now) {
                return stale.ok_or_else(|| wait_message(wait));
            }
            stale
        };
        match request(&url) {
            Ok(body) => {
                let body = Arc::new(body);
                self.inner.lock().unwrap().remember(key, body.clone(), Instant::now());
                Ok(body)
            }
            Err(Failure::Limited(wait)) => {
                self.inner.lock().unwrap().blocked_until = Some(Instant::now() + wait);
                stale.ok_or_else(|| wait_message(wait))
            }
            Err(Failure::Other(e)) => stale.ok_or(e),
        }
    }

    pub fn list(&self, query: &str, category: Option<&str>, sort: Sort, page: usize) -> Result<IndexPage, String> {
        let page = page.max(1);
        let query = query.trim();
        let url = list_url(&base(), query, category, sort, page);
        let raw: RawList = parse(&self.get(url)?)?;
        Ok(if query.is_empty() {
            IndexPage { page, page_size: PAGE_SIZE, total: raw.total.unwrap_or(raw.data.len()), mods: raw.data.into_iter().map(Into::into).collect() }
        } else {
            page_of_search(raw.data, category, sort, page)
        })
    }

    pub fn detail(&self, id: u64) -> Result<IndexDetail, String> {
        let mut url = base();
        url.set_path(&format!("/mods/{id}"));
        let raw: RawDetail = parse(&self.get(url)?)?;
        Ok(to_detail(raw))
    }
}

/// Zum Testen ohne echte API lässt sich in Debug-Builds eine andere Adresse setzen.
fn base() -> Url {
    #[cfg(debug_assertions)]
    if let Some(u) = std::env::var("BMM_INDEX_API").ok().and_then(|s| Url::parse(&s).ok()) {
        return u;
    }
    Url::parse(BASE).unwrap()
}

fn parse<T: serde::de::DeserializeOwned>(body: &str) -> Result<T, String> {
    serde_json::from_str(body).map_err(|e| format!("{}: {e}", t("Unerwartete Antwort vom Mod-Index", "Unexpected answer from the mod index")))
}

fn list_url(base: &Url, query: &str, category: Option<&str>, sort: Sort, page: usize) -> Url {
    let mut url = base.clone();
    if !query.is_empty() {
        // Die Suche kennt weder Kategorie noch Sortierung noch Seiten, das macht `page_of_search`
        url.set_path("/mods/search");
        url.query_pairs_mut().append_pair("q", query);
        return url;
    }
    url.set_path("/mods");
    let mut q = url.query_pairs_mut();
    q.append_pair("page", &page.to_string()).append_pair("limit", &PAGE_SIZE.to_string()).append_pair("sort", sort.param());
    match category {
        Some(c) => q.append_pair("category", c),
        None => q.append_pair("exclude_category", AUTOMATION),
    };
    drop(q);
    url
}

fn page_of_search(mut found: Vec<RawMod>, category: Option<&str>, sort: Sort, page: usize) -> IndexPage {
    found.retain(|m| category.map_or(m.category != AUTOMATION, |c| m.category == c));
    match sort {
        Sort::Newest => found.sort_by_key(|m| std::cmp::Reverse(m.id)),
        Sort::Downloads => found.sort_by_key(|m| std::cmp::Reverse(m.downloads)),
        Sort::Title => found.sort_by_cached_key(|m| m.title.to_lowercase()),
    }
    let total = found.len();
    let mods = found.into_iter().skip((page - 1) * PAGE_SIZE).take(PAGE_SIZE).map(Into::into).collect();
    IndexPage { page, page_size: PAGE_SIZE, total, mods }
}

fn to_detail(raw: RawDetail) -> IndexDetail {
    let d = raw.details.unwrap_or_default();
    let shots: Vec<String> = d.screenshots.iter().filter_map(|s| beamng_image(s)).collect();
    // Dieselben Bilder kommen mehrfach: in voller Größe und als kleine Vorschau unter /data/attachments/.
    // Die kleinen reichen hier und schonen beamng.com.
    let small: Vec<String> = shots.iter().filter(|s| s.contains("/data/attachments/")).cloned().collect();
    let mut screenshots = if small.is_empty() { shots } else { small };
    screenshots.truncate(12);
    IndexDetail {
        id: raw.base.id,
        repo_id: d.unique_id,
        version: d.current_version_name.filter(|v| !v.is_empty()),
        first_release: d.first_release_date,
        last_update: d.last_update_date,
        rating: d.rating_average.filter(|_| d.rating_count.unwrap_or(0) > 0),
        rating_count: d.rating_count.unwrap_or(0),
        screenshots,
        tags: d.tags,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(id: u64, title: &str, category: &str, downloads: u64) -> RawMod {
        RawMod { id, title: title.into(), author: "a".into(), category: category.into(), image_url: None, downloads: Some(downloads) }
    }
    fn ids(p: &IndexPage) -> Vec<u64> {
        p.mods.iter().map(|m| m.id).collect()
    }

    #[test]
    fn builds_urls() {
        let b = Url::parse(BASE).unwrap();
        assert_eq!(
            list_url(&b, "", None, Sort::Newest, 2).as_str(),
            "https://beamng-api.neondoesstuff.com/mods?page=2&limit=50&sort=newest&exclude_category=automation"
        );
        assert_eq!(
            list_url(&b, "", Some("maps"), Sort::Downloads, 1).as_str(),
            "https://beamng-api.neondoesstuff.com/mods?page=1&limit=50&sort=downloads&category=maps"
        );
        assert_eq!(list_url(&b, "a&b c", Some("maps"), Sort::Title, 3).as_str(), "https://beamng-api.neondoesstuff.com/mods/search?q=a%26b+c");
    }

    #[test]
    fn filters_sorts_and_pages_search_results() {
        let all = || vec![raw(1, "beta", "maps", 5), raw(3, "Alpha", "vehicles", 9), raw(2, "gamma", "automation", 99)];
        assert_eq!(ids(&page_of_search(all(), None, Sort::Newest, 1)), [3, 1]);
        assert_eq!(ids(&page_of_search(all(), None, Sort::Title, 1)), [3, 1]);
        assert_eq!(ids(&page_of_search(all(), Some("automation"), Sort::Downloads, 1)), [2]);
        let many: Vec<RawMod> = (1..=120).map(|i| raw(i, "x", "maps", i)).collect();
        let p = page_of_search(many, None, Sort::Downloads, 3);
        assert_eq!((p.total, p.mods.len(), p.mods[0].id), (120, 20, 20));
    }

    #[test]
    fn respects_the_request_limit() {
        let mut i = Inner::default();
        let start = Instant::now();
        for _ in 0..MAX_PER_WINDOW {
            assert!(i.take_slot(start).is_ok());
        }
        assert_eq!(i.take_slot(start + Duration::from_secs(20)), Err(Duration::from_secs(40)));
        assert!(i.take_slot(start + WINDOW).is_ok());
        i.blocked_until = Some(start + Duration::from_secs(100));
        assert_eq!(i.take_slot(start + Duration::from_secs(90)), Err(Duration::from_secs(10)));
    }

    #[test]
    fn reads_retry_headers() {
        assert_eq!(retry_after(Some("7"), Some("999"), 0).as_secs(), 7);
        assert_eq!(retry_after(None, Some("130"), 100).as_secs(), 30);
        assert_eq!(retry_after(None, Some("50"), 100).as_secs(), 1);
        assert_eq!(retry_after(None, None, 100).as_secs(), 60);
    }

    #[test]
    fn cache_forgets_the_oldest() {
        let mut i = Inner::default();
        let start = Instant::now();
        for n in 0..=MAX_CACHED {
            i.remember(n.to_string(), Arc::new(String::new()), start + Duration::from_secs(n as u64));
        }
        assert_eq!(i.cache.len(), MAX_CACHED);
        assert!(!i.cache.contains_key("0") && i.cache.contains_key("1"));
    }

    #[test]
    fn parses_details_and_only_trusts_beamng_images() {
        let body = r#"{"id":40880,"title":"Burnside","author":"x","category":"vehicles","mod_url":"u","image_url":"https://evil.example/x.jpg","downloads":1909,"indexed_at":"2026-12-23",
          "details":{"id":40880,"unique_id":"MF2PQCV6W","rating_average":4.3,"rating_count":3,"current_version_name":"0.5","current_version_downloads":null,
          "screenshots":["https://www.beamng.com/attachments/a-png.1/","https://www.beamng.com/data/attachments/1/1-a.jpg","http://www.beamng.com/data/attachments/x.jpg","https://evil.example/data/attachments/y.jpg"],
          "videos":[],"tags":["race"]}}"#;
        let raw: RawDetail = parse(body).unwrap();
        assert_eq!(IndexMod::from(raw.base.clone()).image_url, None);
        let d = to_detail(raw);
        assert_eq!(d.screenshots, ["https://www.beamng.com/data/attachments/1/1-a.jpg"]);
        assert_eq!((d.repo_id.as_deref(), d.version.as_deref(), d.rating), (Some("MF2PQCV6W"), Some("0.5"), Some(4.3)));

        let raw: RawDetail = parse(r#"{"id":1,"title":"t","author":"a","category":"maps","image_url":null,"downloads":null,"details":null}"#).unwrap();
        assert_eq!(to_detail(raw).rating_count, 0);
    }
}
