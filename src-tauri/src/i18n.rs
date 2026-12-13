//! Mini-Übersetzung für Meldungen aus dem Backend (Deutsch/Englisch).
//! Die Oberfläche meldet ihre Sprache per `set_language`, bis dahin gilt die Systemsprache.

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Startwert aus LANG & Co. (Linux). Ohne Angabe Deutsch, die Oberfläche korrigiert das gleich beim Start.
pub fn init_from_env() {
    let env = ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default();
    set(if env.is_empty() || env.to_lowercase().starts_with("de") { "de" } else { "en" });
}

pub fn set(lang: &str) {
    ENGLISH.store(!lang.to_lowercase().starts_with("de"), Ordering::Relaxed);
}

pub fn is_en() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// Deutsch oder Englisch, je nach eingestellter Sprache.
pub fn t(de: &'static str, en: &'static str) -> &'static str {
    if is_en() { en } else { de }
}
