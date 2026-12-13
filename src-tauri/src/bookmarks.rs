//! Lesezeichen für das Browserfenster ("Andere Website"). Liegen in bookmarks.json im App-Datenordner.

use crate::i18n::t;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::Manager;
use url::Url;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Bookmark {
    pub title: String,
    pub url: String,
}

fn file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("bookmarks.json"))
}

/// Nutzereingabe in eine http(s)-Adresse verwandeln ("example.com" -> "https://example.com/").
pub fn normalize_url(input: &str) -> Option<Url> {
    let s = input.trim();
    if s.is_empty() || s.contains(char::is_whitespace) {
        return None;
    }
    let u = Url::parse(s).ok().filter(|u| u.has_host()).or_else(|| Url::parse(&format!("https://{s}")).ok())?;
    let host = u.host_str()?;
    (matches!(u.scheme(), "http" | "https") && (host.contains('.') || host == "localhost")).then_some(u)
}

pub fn load(app: &tauri::AppHandle) -> Vec<Bookmark> {
    file(app)
        .ok()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save(app: &tauri::AppHandle, list: &[Bookmark]) -> Result<(), String> {
    let f = file(app)?;
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&f, serde_json::to_string_pretty(list).unwrap()).map_err(|e| format!("{}: {e}", t("Speichern fehlgeschlagen", "Saving failed")))
}

fn upsert(list: &mut Vec<Bookmark>, url: &Url, title: Option<&str>) {
    let title = title.map(str::trim).filter(|t| !t.is_empty()).map(str::to_string).unwrap_or_else(|| url.host_str().unwrap_or("").trim_start_matches("www.").to_string());
    let title: String = title.chars().take(80).collect();
    match list.iter_mut().find(|b| b.url == url.as_str()) {
        Some(b) => b.title = title,
        None => list.push(Bookmark { title, url: url.to_string() }),
    }
}

pub fn add(app: &tauri::AppHandle, url: &Url, title: Option<&str>) -> Result<Vec<Bookmark>, String> {
    let mut list = load(app);
    upsert(&mut list, url, title);
    save(app, &list)?;
    Ok(list)
}

pub fn remove(app: &tauri::AppHandle, url: &str) -> Result<Vec<Bookmark>, String> {
    let mut list = load(app);
    list.retain(|b| b.url != url);
    save(app, &list)?;
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_user_input() {
        assert_eq!(normalize_url("example.com").unwrap().as_str(), "https://example.com/");
        assert_eq!(normalize_url(" http://mods.example.org/x ").unwrap().as_str(), "http://mods.example.org/x");
        assert!(normalize_url("").is_none());
        assert!(normalize_url("hallo welt").is_none());
        assert!(normalize_url("file:///etc/passwd").is_none());
        assert!(normalize_url("javascript:alert(1)").is_none());
        assert!(normalize_url("nurwort").is_none());
    }

    #[test]
    fn upsert_updates_title_instead_of_duplicating() {
        let mut l = vec![];
        let u = Url::parse("https://www.example.com/mods").unwrap();
        upsert(&mut l, &u, None);
        assert_eq!(l[0].title, "example.com");
        upsert(&mut l, &u, Some("Meine Seite"));
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].title, "Meine Seite");
    }
}
