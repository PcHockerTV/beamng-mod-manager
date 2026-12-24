//! Mod-Übersicht direkt in der App: Daten aus der inoffiziellen "BeamNG Mod Index API"
//! (https://github.com/Neon727/BeamNG-Mod-Index-API). Von dort kommen nur Metadaten;
//! Bilder und Mod-Dateien lädt die App weiter direkt von beamng.com.
//!
//! Regeln der API (TOS.md): höchstens 15 Anfragen pro Minute und IP, 429/Retry-After beachten,
//! nicht seitenweise alles abgrasen. Deshalb: Antworten eine Stunde merken und selbst mitzählen.
//! Mit Schlüssel (Header `X-API-Key`) sind es 120 pro Minute, siehe `Access`.

use crate::i18n::{is_en, t};
use crate::store;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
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
const ANON_LIMIT: u64 = 15;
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

/// Womit eine Anfrage läuft. Jeder Weg hat sein eigenes Limit, probiert wird in dieser Reihenfolge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Access {
    /// Eigener Schlüssel aus den Einstellungen (120/min)
    Own,
    /// Ohne Schlüssel, 15/min pro IP
    Anonymous,
    /// In den Build eingebauter Schlüssel. Alle Nutzer teilen sich 120/min, deshalb nur als Reserve.
    Shared,
}

impl Access {
    /// Eigene Obergrenze pro Minute, immer etwas unter der der API
    fn max_per_window(self) -> usize {
        match self {
            Access::Own => 110,
            Access::Anonymous => MAX_PER_WINDOW,
            Access::Shared => 30, // eine einzelne App soll den anderen nicht alles wegnehmen
        }
    }
}

/// Zählt die Anfragen der letzten Minute für einen Zugang.
#[derive(Default)]
struct Budget {
    sent: VecDeque<Instant>,
    blocked_until: Option<Instant>,
}

impl Budget {
    /// Darf jetzt eine Anfrage raus? Sonst: wie lange noch warten.
    fn take_slot(&mut self, now: Instant, max: usize) -> Result<(), Duration> {
        if let Some(until) = self.blocked_until.filter(|u| *u > now) {
            return Err(until - now);
        }
        while self.sent.front().is_some_and(|s| now.duration_since(*s) >= WINDOW) {
            self.sent.pop_front();
        }
        if self.sent.len() >= max {
            return Err(WINDOW - now.duration_since(self.sent[0]));
        }
        self.sent.push_back(now);
        Ok(())
    }
}

/// Merkt sich Antworten, Anfragezähler und den eigenen Schlüssel.
#[derive(Default)]
struct Inner {
    cache: HashMap<String, (Instant, Arc<String>)>,
    budgets: HashMap<Access, Budget>,
    own_key: Option<String>,
    /// Die API hat den eigenen Schlüssel nicht (mehr) als gültig behandelt
    own_rejected: bool,
    key_file: Option<PathBuf>,
}

#[derive(Default)]
pub struct IndexApi {
    inner: Mutex<Inner>,
}

/// Was die Einstellungen über die Schlüssel wissen dürfen. Der Schlüssel selbst geht nie an die Oberfläche zurück.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KeyStatus {
    /// Die letzten vier Zeichen des eigenen Schlüssels
    pub own: Option<String>,
    pub own_rejected: bool,
    pub shared: bool,
}

impl Inner {
    fn budget(&mut self, a: Access) -> &mut Budget {
        self.budgets.entry(a).or_default()
    }

    fn remember(&mut self, key: String, body: Arc<String>, now: Instant) {
        if self.cache.len() >= MAX_CACHED && !self.cache.contains_key(&key)
            && let Some(oldest) = self.cache.iter().min_by_key(|(_, (at, _))| *at).map(|(k, _)| k.clone()) {
                self.cache.remove(&oldest);
            }
        self.cache.insert(key, (now, body));
    }

    fn status(&self) -> KeyStatus {
        KeyStatus {
            own: self.own_key.as_ref().map(|k| k[k.len().saturating_sub(4)..].to_string()),
            own_rejected: self.own_rejected,
            shared: shared_key().is_some(),
        }
    }
}

include!(concat!(env!("OUT_DIR"), "/shared_index_key.rs"));

/// Gemeinsamer Schlüssel, falls einer in diesen Build eingebaut wurde (siehe build.rs).
fn shared_key() -> Option<String> {
    // black_box: sonst könnte der Compiler das Ergebnis im Klartext ablegen
    let (mixed, pad) = (std::hint::black_box(SHARED_MIXED), std::hint::black_box(SHARED_PAD));
    let key: String = mixed.iter().zip(pad).map(|(m, p)| (m ^ p) as char).collect();
    (!key.is_empty()).then_some(key)
}

/// Nur sichtbare ASCII-Zeichen, sonst taugt es nicht als Header.
fn clean_key(s: &str) -> Option<String> {
    let s = s.trim();
    ((8..=200).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_graphic())).then(|| s.to_string())
}

/// Schlüssel ablegen, unter Linux nur für den eigenen Benutzer lesbar. `None` löscht ihn.
fn write_key(file: &Path, key: Option<&str>) -> std::io::Result<()> {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let Some(key) = key else { return Ok(()) };
    if let Some(d) = file.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(file)?.write_all(key.as_bytes())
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
    Limited { wait: Duration, limit: Option<u64> },
    Other(String),
}

/// Antwort samt dem Limit, das die API für uns angesetzt hat.
struct Answer {
    body: String,
    limit: Option<u64>,
}

/// Unbekannte oder gesperrte Schlüssel lehnt die API nicht ab, sie zählt die Anfrage dann als anonym.
/// Erkennbar ist das nur am kleinen Limit in der Antwort.
fn key_ignored(limit: Option<u64>) -> bool {
    limit.is_some_and(|l| l <= ANON_LIMIT)
}

/// Weiterleitungen nur innerhalb desselben Servers folgen, sonst bekäme ein fremder den Schlüssel zu sehen.
fn client() -> Result<reqwest::blocking::Client, String> {
    let same_host = reqwest::redirect::Policy::custom(|a| {
        let same = a.previous().first().is_some_and(|p| p.origin() == a.url().origin());
        if same && a.previous().len() < 5 { a.follow() } else { a.stop() }
    });
    reqwest::blocking::Client::builder()
        .user_agent(store::USER_AGENT)
        .timeout(Duration::from_secs(30))
        .redirect(same_host)
        .build()
        .map_err(|e| e.to_string())
}

fn request(url: &Url, key: Option<&str>) -> Result<Answer, Failure> {
    let unreachable = |e: String| Failure::Other(format!("{}: {e}", t("Mod-Index nicht erreichbar", "Mod index not reachable")));
    let mut req = client().map_err(Failure::Other)?.get(url.as_str());
    if let Some(mut v) = key.and_then(|k| reqwest::header::HeaderValue::from_str(k).ok()) {
        v.set_sensitive(true);
        req = req.header("X-API-Key", v);
    }
    let resp = req.send().map_err(|e| unreachable(e.without_url().to_string()))?;
    let h = |n: &str| resp.headers().get(n).and_then(|v| v.to_str().ok());
    let limit = h("x-ratelimit-limit").and_then(|v| v.trim().parse().ok());
    if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err(Failure::Limited { wait: retry_after(h("retry-after"), h("x-ratelimit-reset"), store::now()), limit });
    }
    if !resp.status().is_success() {
        return Err(unreachable(format!("HTTP {}", resp.status().as_u16())));
    }
    let mut body = String::new();
    resp.take(MAX_BYTES + 1).read_to_string(&mut body).map_err(|e| unreachable(e.to_string()))?;
    if body.len() as u64 > MAX_BYTES {
        return Err(Failure::Other(t("Zu viele Treffer, bitte genauer suchen.", "Too many results, please be more specific.").into()));
    }
    Ok(Answer { body, limit })
}

impl IndexApi {
    /// Beim Start: gespeicherten eigenen Schlüssel laden.
    pub fn load_key(&self, file: PathBuf) {
        let mut g = self.inner.lock().unwrap();
        g.own_key = std::fs::read_to_string(&file).ok().and_then(|s| clean_key(&s));
        g.key_file = Some(file);
    }

    pub fn key_status(&self) -> KeyStatus {
        self.inner.lock().unwrap().status()
    }

    /// Eigenen Schlüssel prüfen und speichern, `None` entfernt ihn.
    pub fn set_key(&self, key: Option<&str>) -> Result<KeyStatus, String> {
        let key = match key {
            None => None,
            Some(k) => {
                let k = clean_key(k).ok_or(t("Das sieht nicht nach einem Schlüssel aus.", "That does not look like a key."))?;
                let mut url = base();
                url.set_path("/categories");
                let limit = match request(&url, Some(&k)) {
                    Ok(a) => a.limit,
                    Err(Failure::Limited { limit, .. }) => limit,
                    Err(Failure::Other(e)) => return Err(e),
                };
                if key_ignored(limit) {
                    return Err(t("Die API kennt diesen Schlüssel nicht.", "The API does not know this key.").into());
                }
                Some(k)
            }
        };
        let mut g = self.inner.lock().unwrap();
        let file = g.key_file.clone().ok_or("key_file")?;
        write_key(&file, key.as_deref()).map_err(|e| format!("{}: {e}", t("Schlüssel ließ sich nicht speichern", "Could not save the key")))?;
        g.own_key = key;
        g.own_rejected = false;
        g.budgets.remove(&Access::Own);
        Ok(g.status())
    }

    /// Antwort aus dem Zwischenspeicher oder von der API. Klappt die Anfrage nicht, tut es auch eine alte Antwort.
    fn get(&self, url: Url) -> Result<Arc<String>, String> {
        self.get_with(url, shared_key())
    }

    fn get_with(&self, url: Url, shared: Option<String>) -> Result<Arc<String>, String> {
        let cache_key = url.to_string();
        let (stale, own) = {
            let g = self.inner.lock().unwrap();
            let hit = g.cache.get(&cache_key).cloned();
            if let Some((at, body)) = &hit
                && at.elapsed() < TTL {
                    return Ok(body.clone());
                }
            (hit.map(|(_, b)| b), g.own_key.clone().filter(|_| !g.own_rejected))
        };
        let has_own = own.is_some();
        let mut ways = vec![];
        ways.extend(own.map(|k| (Access::Own, Some(k))));
        ways.push((Access::Anonymous, None));
        ways.extend(shared.map(|k| (Access::Shared, Some(k))));

        let mut shortest: Option<Duration> = None;
        for (access, key) in ways {
            let slot = self.inner.lock().unwrap().budget(access).take_slot(Instant::now(), access.max_per_window());
            let wait = match slot {
                Err(wait) => wait,
                Ok(()) => {
                    let res = request(&url, key.as_deref());
                    let limit = match &res {
                        Ok(a) => a.limit,
                        Err(Failure::Limited { limit, .. }) => *limit,
                        Err(Failure::Other(_)) => None,
                    };
                    let mut g = self.inner.lock().unwrap();
                    // Nur wenn der Schlüssel nicht inzwischen in den Einstellungen getauscht wurde
                    if access == Access::Own && key_ignored(limit) && g.own_key == key {
                        log::warn!("Mod-Index: eigener API-Schlüssel wird nicht mehr akzeptiert, weiter ohne");
                        g.own_rejected = true;
                    }
                    match res {
                        Ok(a) => {
                            let body = Arc::new(a.body);
                            g.remember(cache_key, body.clone(), Instant::now());
                            return Ok(body);
                        }
                        Err(Failure::Limited { wait, .. }) => {
                            g.budget(access).blocked_until = Some(Instant::now() + wait);
                            wait
                        }
                        Err(Failure::Other(e)) => return stale.ok_or(e),
                    }
                }
            };
            shortest = Some(shortest.map_or(wait, |s| s.min(wait)));
        }
        stale.ok_or_else(|| {
            let mut msg = wait_message(shortest.unwrap_or(WINDOW));
            if !has_own {
                msg.push(' ');
                msg.push_str(t("Mit einem eigenen API-Schlüssel (Einstellungen) geht mehr.", "With your own API key (Settings) you get more."));
            }
            msg
        })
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

/// Seiten rund um die API, die die Oberfläche im Browser öffnen darf.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Link {
    /// Hier gibt es kostenlose Schlüssel
    Keys,
    /// GitHub-Profil des Betreibers
    Author,
    /// Quelltext der API
    Project,
}

impl Link {
    pub fn url(self) -> String {
        match self {
            Link::Keys => format!("{BASE}/keys"),
            Link::Author => "https://github.com/Neon727".into(),
            Link::Project => "https://github.com/Neon727/BeamNG-Mod-Index-API".into(),
        }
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
        let mut b = Budget::default();
        let start = Instant::now();
        for _ in 0..14 {
            assert!(b.take_slot(start, 14).is_ok());
        }
        assert_eq!(b.take_slot(start + Duration::from_secs(20), 14), Err(Duration::from_secs(40)));
        assert!(b.take_slot(start + WINDOW, 14).is_ok());
        b.blocked_until = Some(start + Duration::from_secs(100));
        assert_eq!(b.take_slot(start + Duration::from_secs(90), 14), Err(Duration::from_secs(10)));
    }

    /// Kleiner Server, der sich wie die API verhält: kennt nur "good-key" und "shared-key",
    /// alles andere zählt als anonym. Anonym gibt es `anon_left` Antworten, danach 429.
    fn fake_api(mut anon_left: usize) -> (Url, Arc<Mutex<Vec<String>>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = Url::parse(&format!("http://{}/", l.local_addr().unwrap())).unwrap();
        let seen = Arc::new(Mutex::new(vec![]));
        let log = seen.clone();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let mut head = vec![];
                let mut b = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && s.read(&mut b).unwrap_or(0) == 1 {
                    head.push(b[0]);
                }
                let head = String::from_utf8(head).unwrap().to_lowercase();
                let key = head.lines().find_map(|l| l.strip_prefix("x-api-key: ")).unwrap_or("-").to_string();
                let known = key == "good-key" || key == "shared-key";
                log.lock().unwrap().push(key);
                let ok = known || anon_left > 0;
                if !known {
                    anon_left = anon_left.saturating_sub(1);
                }
                let (code, limit) = (if ok { "200 OK" } else { "429 Too Many Requests" }, if known { 120 } else { 15 });
                let _ = write!(s, "HTTP/1.1 {code}\r\nx-ratelimit-limit: {limit}\r\nretry-after: 30\r\nconnection: close\r\ncontent-length: 2\r\n\r\n{{}}");
            }
        });
        (url, seen)
    }

    #[test]
    fn uses_own_then_anonymous_then_shared_key() {
        let shared = || Some("shared-key".to_string());
        // ohne eigenen Schlüssel: anonym, der gemeinsame erst nach dem 429
        let (url, seen) = fake_api(1);
        let api = IndexApi::default();
        api.get_with(url.join("a").unwrap(), shared()).unwrap();
        api.get_with(url.join("a").unwrap(), shared()).unwrap(); // Zwischenspeicher
        assert_eq!(*seen.lock().unwrap(), ["-"]);
        api.get_with(url.join("b").unwrap(), shared()).unwrap();
        api.get_with(url.join("c").unwrap(), shared()).unwrap(); // anonym ist jetzt gesperrt
        assert_eq!(*seen.lock().unwrap(), ["-", "-", "shared-key", "shared-key"]);
        // ohne gemeinsamen Schlüssel bleibt nur Warten
        assert!(api.get_with(url.join("d").unwrap(), None).unwrap_err().contains("API"));
        assert_eq!(seen.lock().unwrap().len(), 4);

        // eigener Schlüssel zuerst
        let (url, seen) = fake_api(5);
        let api = IndexApi::default();
        api.inner.lock().unwrap().own_key = Some("good-key".into());
        api.get_with(url.join("a").unwrap(), shared()).unwrap();
        assert_eq!(*seen.lock().unwrap(), ["good-key"]);
        assert!(!api.key_status().own_rejected);

        // gesperrter Schlüssel: fällt auf, danach wird er nicht mehr geschickt
        api.inner.lock().unwrap().own_key = Some("revoked-key".into());
        api.get_with(url.join("b").unwrap(), shared()).unwrap();
        api.get_with(url.join("c").unwrap(), shared()).unwrap();
        assert_eq!(*seen.lock().unwrap(), ["good-key", "revoked-key", "-"]);
        assert!(api.key_status().own_rejected);
    }

    /// Alle Wege melden 429, jeder mit eigenem Retry-After: verständliche Meldung mit der kürzesten
    /// Wartezeit, und bis dahin geht keine weitere Anfrage raus.
    #[test]
    fn explains_when_every_way_is_limited() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = Url::parse(&format!("http://{}/", l.local_addr().unwrap())).unwrap();
        let count = Arc::new(Mutex::new(0));
        let seen = count.clone();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let mut head = vec![];
                let mut b = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && s.read(&mut b).unwrap_or(0) == 1 {
                    head.push(b[0]);
                }
                let head = String::from_utf8(head).unwrap();
                *seen.lock().unwrap() += 1;
                let (limit, retry) = if head.contains("good-key") { (120, 50) } else if head.contains("shared-key") { (120, 20) } else { (15, 40) };
                let _ = write!(s, "HTTP/1.1 429 Too Many Requests\r\nx-ratelimit-limit: {limit}\r\nretry-after: {retry}\r\nconnection: close\r\ncontent-length: 0\r\n\r\n");
            }
        });
        let shared = || Some("shared-key".to_string());
        let get = |api: &IndexApi, path: &str| api.get_with(url.join(path).unwrap(), shared()).unwrap_err();
        // Die Meldung rundet auf
        let waits_20 = |m: &str| m.contains(" 21 ") || m.contains(" 20 ");

        let api = IndexApi::default();
        let msg = get(&api, "a");
        assert!(waits_20(&msg) && msg.contains("API"), "{msg}");
        assert!(waits_20(&get(&api, "b")));
        assert_eq!(*count.lock().unwrap(), 2);

        // Mit eigenem Schlüssel: der Tipp entfällt, und der Schlüssel gilt weiter
        let api = IndexApi::default();
        api.inner.lock().unwrap().own_key = Some("good-key".into());
        let msg = get(&api, "a");
        assert!(waits_20(&msg) && !msg.contains("API"), "{msg}");
        assert!(!api.key_status().own_rejected);
        assert_eq!(*count.lock().unwrap(), 5);

        // Schon Geladenes bleibt auch nach Ablauf der Stunde sichtbar
        let old = Instant::now().checked_sub(TTL);
        if let Some(old) = old {
            api.inner.lock().unwrap().remember(url.join("c").unwrap().to_string(), Arc::new("alt".into()), old);
            assert_eq!(*api.get_with(url.join("c").unwrap(), shared()).unwrap(), "alt");
        }
    }

    #[test]
    fn stores_the_own_key() {
        assert_eq!(clean_key(" bng_abc-123_x\n").as_deref(), Some("bng_abc-123_x"));
        assert_eq!(clean_key("zwei worte hier"), None);
        assert_eq!(clean_key("kurz"), None);
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("sub/index-api-key");
        write_key(&f, Some("bng_secret_1234")).unwrap();
        write_key(&f, Some("bng_secret_5678")).unwrap();
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&f).unwrap().permissions()) & 0o777, 0o600);
        let api = IndexApi::default();
        api.load_key(f.clone());
        assert_eq!(api.key_status().own.as_deref(), Some("5678"));
        assert_eq!(api.set_key(None).unwrap().own, None);
        assert!(!f.exists());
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
