//! Das "Mods finden"-Fenster: echte Webseiten (beamng.com oder eine eigene Adresse) mit
//! einer kleinen Navigationsleiste samt Lesezeichen und Adressfeld. Mod-Downloads werden abgefangen und installiert.
//!
//! Drei Wege, wie ein Download bei uns ankommt:
//! 1. Navigation auf einen Download-Link (beamng.com, direkte .zip/.rar/.7z) -> wir laden selbst.
//! 2. Alles andere, was der Browser als Download behandelt -> Download-Ereignis der WebView.
//! 3. Links, die einen neuen Tab öffnen wollen -> im selben Fenster öffnen (sonst passiert nichts).

use crate::i18n::t;
use crate::{bookmarks, record_meta, settings, store, tmp_dir, AppState, StoreEvent};
use serde::Serialize;
use std::path::PathBuf;
use tauri::webview::{DownloadEvent, NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use url::Url;

pub const LABEL: &str = "store";
/// Gleichzeitige Downloads aus dem Browserfenster. Mehr startet niemand von Hand, eine Webseite per Skript schon.
const MAX_RUNNING: usize = 8;
pub const BEAMNG_START: &str = "https://www.beamng.com/resources/";

/// Knöpfe der Leiste melden sich über eine Navigation auf `https://bmm.invalid/<Zufallswert>/<Aktion>`.
/// Der Zufallswert gilt bis zum Beenden der App und verhindert, dass Webseiten die Knöpfe selbst auslösen.
fn action_base() -> &'static str {
    use std::hash::{BuildHasher, RandomState};
    static BASE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    BASE.get_or_init(|| {
        let r = || RandomState::new().hash_one(store::unique_prefix());
        format!("https://bmm.invalid/{:016x}{:016x}/", r(), r())
    })
}

/// Aktion der Leiste aus einer Navigation. `Some(None)`: unsere Adresse, aber ohne gültigen Zufallswert.
fn action_of(url: &Url) -> Option<Option<&str>> {
    (url.host_str() == Some("bmm.invalid")).then(|| url.as_str().strip_prefix(action_base()).map(|r| r.split(['?', '#']).next().unwrap_or(r)))
}

/// Webseiten bleiben im Web: keine App-eigenen Adressen (tauri://, asset://, http://tauri.localhost …), keine lokalen Dateien.
fn may_visit(url: &Url) -> bool {
    match url.scheme() {
        "http" | "https" => !url.host_str().is_some_and(|h| h.trim_end_matches('.').ends_with(".localhost")),
        "about" | "blob" | "data" => true,
        _ => false,
    }
}

/// Laufender Download über das Download-Ereignis der WebView
pub struct Pending {
    pub id: u64,
    pub url: Url,
    pub page: Option<Url>,
    pub name: String,
    pub mods_folders: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum DlStatus {
    Running,
    Ok,
    Error,
    /// Wartet auf Entscheidung: kommt von einer anderen Webseite oder enthält Programme fürs Betriebssystem
    Blocked,
}

/// Was der Nutzer für einen Download schon bestätigt hat.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub enum Approved {
    Nothing,
    /// Die Herkunft. Enthaltene Programme werden trotzdem noch gemeldet.
    Source,
    /// Auch die enthaltenen Programme
    Programs,
}

/// Zurückgehaltener Download, der auf "Installieren" oder "Verwerfen" wartet.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Quarantined {
    pub id: u64,
    pub name: String,
    /// Gesetzt, wenn nur nach der Herkunft gefragt wird: der Server, von dem die Datei kommt
    pub source: Option<String>,
    pub executables: Vec<String>,
    pub sha256: String,
    #[serde(skip)]
    pub file: PathBuf,
    #[serde(skip)]
    pub req_url: Option<Url>,
    #[serde(skip)]
    pub page: Option<Url>,
    #[serde(skip)]
    pub mods_folders: Vec<PathBuf>,
}

/// Ein Eintrag im Download-Verlauf dieser Sitzung.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadEntry {
    pub id: u64,
    pub name: String,
    pub status: DlStatus,
    /// Fehlermeldung bzw. installierte Dateien
    pub message: String,
    pub started_at: u64,
    /// Aus der Mod-Übersicht der App: Resource-ID auf beamng.com
    pub resource_id: Option<u64>,
}

fn name_from_url(url: &Url) -> String {
    url.path_segments()
        .and_then(|mut s| s.rfind(|p| !p.is_empty()).map(|p| store::safe_file_name(&store::urlencoding_decode(p))))
        .filter(|n| n != "download")
        .unwrap_or_else(|| url.host_str().unwrap_or("Download").to_string())
}

/// Download-Liste für die Leiste. Die steckt in fremden Webseiten, deshalb nur das Nötigste und ohne Benutzerordner.
fn downloads_json(app: &AppHandle) -> String {
    let list: Vec<_> = app
        .state::<AppState>()
        .downloads
        .lock()
        .unwrap()
        .iter()
        .map(|d| serde_json::json!({ "name": d.name, "status": d.status, "message": crate::anon::anonymize(&d.message) }))
        .collect();
    serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())
}

/// Läuft oder wartet schon so viel, dass kein weiterer Download aus dem Browserfenster angenommen wird?
fn too_many(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    let running = state.downloads.lock().unwrap().iter().filter(|d| d.status == DlStatus::Running).count();
    let n = running + state.quarantine.lock().unwrap().len();
    if n >= MAX_RUNNING {
        log::warn!("Download abgelehnt, es laufen oder warten schon {n}");
    }
    n >= MAX_RUNNING
}

/// Browserleiste und Hauptfenster über den neuen Stand informieren.
pub fn downloads_changed(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.eval(format!("window.__bmmDownloads && window.__bmmDownloads({})", downloads_json(app)));
    }
    let _ = app.emit_to("main", "downloads-changed", ());
}

fn dl_start(app: &AppHandle, name: String, resource_id: Option<u64>) -> u64 {
    log::info!("Download gestartet: {name}");
    let state = app.state::<AppState>();
    let id = {
        // Fortlaufend, auch wenn die Liste geleert wird: Wartende Downloads werden über die ID bestätigt
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut list = state.downloads.lock().unwrap();
        list.push(DownloadEntry { id, name, status: DlStatus::Running, message: String::new(), started_at: store::now(), resource_id });
        id
    };
    downloads_changed(app);
    id
}

fn dl_finish(app: &AppHandle, id: u64, status: DlStatus, name: Option<String>, message: String) {
    match status {
        DlStatus::Blocked => log::warn!("Download #{id} gesperrt ({}): {message}", name.as_deref().unwrap_or("?")),
        DlStatus::Error => log::warn!("Download #{id} fehlgeschlagen ({}): {message}", name.as_deref().unwrap_or("?")),
        _ => log::info!("Download #{id} installiert: {message}"),
    }
    if let Some(d) = app.state::<AppState>().downloads.lock().unwrap().iter_mut().find(|d| d.id == id) {
        d.status = status;
        d.message = message;
        if let Some(n) = name {
            d.name = n;
        }
    }
    downloads_changed(app);
}

/// Texte der Leiste in der aktuellen Sprache (als JSON für das Seitenskript).
fn labels_json() -> String {
    use crate::i18n::t;
    serde_json::json!({
        "back": t("Zurück", "Back"),
        "fwd": t("Vor", "Forward"),
        "reload": t("Neu laden", "Reload"),
        "repo": t("BeamNG-Repo", "BeamNG repository"),
        "bookmarks": t("Lesezeichen", "Bookmarks"),
        "add": t("☆ Diese Seite merken", "☆ Bookmark this page"),
        "remove": t("★ Lesezeichen entfernen", "★ Remove bookmark"),
        "none": t("Noch keine Lesezeichen", "No bookmarks yet"),
        "address": t("Adresse eingeben …", "Enter address …"),
        "done": t("Fertig", "Done"),
        "doneTitle": t("Fenster schließen und zurück zur App", "Close window and return to the app"),
        "downloads": t("Downloads dieser Sitzung", "Downloads this session"),
        "noDownloads": t("Noch nichts heruntergeladen", "Nothing downloaded yet"),
        "running": t("lädt …", "downloading …"),
        "clear": t("Liste leeren", "Clear list"),
    })
    .to_string()
}

/// Aktualisiert Texte und Lesezeichen in der offenen Seite.
fn update_js(app: &AppHandle) -> String {
    let marks = serde_json::to_string(&bookmarks::load(app)).unwrap_or_else(|_| "[]".into());
    format!("window.__bmmUpdate && window.__bmmUpdate({}, {marks}, {})", labels_json(), downloads_json(app))
}

/// Wird in jede Seite des Fensters eingefügt: Leiste unten rechts + Meldungsfeld.
fn toolbar_js() -> String {
    format!(
        r#"(function () {{
  if (window.top !== window.self) return;
  var L = {labels}, B = [], D = [], open = false;
  function go(u) {{ location.href = u; }}
  function el(tag, cls, text) {{ var e = document.createElement(tag); if (cls) e.className = cls; if (text) e.textContent = text; return e; }}
  function btn(text, title, fn, cls) {{
    var b = el('button', cls, text); b.title = title || '';
    b.addEventListener('click', function (e) {{ e.preventDefault(); e.stopPropagation(); fn(); }});
    return b;
  }}
  function marked() {{ return B.some(function (b) {{ return b.url === location.href; }}); }}
  function render() {{
    var bar = document.getElementById('__bmm_bar');
    if (!bar) return;
    bar.textContent = '';
    bar.appendChild(btn('←', L.back, function () {{ history.back(); }}));
    bar.appendChild(btn('→', L.fwd, function () {{ history.forward(); }}));
    bar.appendChild(btn('⟳', L.reload, function () {{ location.reload(); }}));
    bar.appendChild(btn('BeamNG', L.repo, function () {{ go('{beamng}'); }}));
    bar.appendChild(btn(marked() ? '★' : '☆', L.bookmarks, function () {{ open = open === 'bm' ? false : 'bm'; render(); }}, open === 'bm' ? 'on' : ''));
    var busy = D.filter(function (d) {{ return d.status === 'running'; }}).length;
    var bad = D.filter(function (d) {{ return d.status === 'error' || d.status === 'blocked'; }}).length;
    var dl = btn('⬇' + (D.length ? ' ' + (busy ? busy + '…' : D.length) : ''), L.downloads, function () {{ open = open === 'dl' ? false : 'dl'; render(); }},
      (open === 'dl' ? 'on ' : '') + (bad ? 'bad' : busy ? 'busy' : ''));
    bar.appendChild(dl);
    var input = el('input'); input.placeholder = L.address; input.spellcheck = false;
    input.addEventListener('keydown', function (e) {{
      e.stopPropagation();
      if (e.key !== 'Enter') return;
      var v = input.value.trim(); if (!v) return;
      if (!/^https?:\/\//i.test(v)) v = 'https://' + v;
      go(v);
    }});
    bar.appendChild(input);
    bar.appendChild(btn(L.done, L.doneTitle, function () {{ go('{close}'); }}, 'done'));
    var menu = document.getElementById('__bmm_menu');
    menu.textContent = '';
    menu.style.display = open ? 'flex' : 'none';
    if (!open) return;
    if (open === 'dl') {{
      menu.appendChild(el('span', 'head', L.downloads));
      if (!D.length) menu.appendChild(el('span', 'none', L.noDownloads));
      D.slice().reverse().forEach(function (d) {{
        var row = el('div', 'dl ' + d.status);
        row.appendChild(el('span', 'ic', d.status === 'ok' ? '✓' : d.status === 'error' ? '✕' : d.status === 'blocked' ? '⛔' : '…'));
        var txt = el('div', 'txt');
        txt.appendChild(el('span', 'nm', d.name));
        txt.appendChild(el('span', 'msg', d.status === 'running' ? L.running : d.message));
        row.title = d.message || d.name;
        row.appendChild(txt);
        menu.appendChild(row);
      }});
      if (D.some(function (d) {{ return d.status !== 'running'; }})) menu.appendChild(btn(L.clear, '', function () {{ go('{dl_clear}'); }}, 'act'));
      return;
    }}
    var here = location.href;
    menu.appendChild(marked()
      ? btn(L.remove, '', function () {{ go('{bm_remove}?u=' + encodeURIComponent(here)); }}, 'act')
      : btn(L.add, '', function () {{ go('{bm_add}?u=' + encodeURIComponent(here) + '&t=' + encodeURIComponent(document.title || '')); }}, 'act'));
    if (!B.length) menu.appendChild(el('span', 'none', L.none));
    B.forEach(function (b) {{
      var item = btn(b.title, b.url, function () {{ go(b.url); }});
      if (b.url === here) item.className = 'cur';
      menu.appendChild(item);
    }});
  }}
  function mount() {{
    if (document.getElementById('__bmm_bar') || !document.body) return;
    var css = document.createElement('style');
    css.textContent = `
      #__bmm_bar{{position:fixed;right:16px;bottom:16px;z-index:2147483647;display:flex;align-items:center;gap:4px;padding:6px;
        border-radius:999px;background:rgba(20,24,45,.72);backdrop-filter:blur(18px) saturate(170%);
        -webkit-backdrop-filter:blur(18px) saturate(170%);border:1px solid rgba(255,255,255,.25);
        box-shadow:0 10px 30px rgba(0,0,0,.35);font:500 13px system-ui,sans-serif}}
      #__bmm_bar button,#__bmm_menu button{{all:unset;cursor:pointer;color:#f4f6fb;padding:7px 12px;border-radius:999px}}
      #__bmm_bar button:hover,#__bmm_menu button:hover{{background:rgba(255,255,255,.16)}}
      #__bmm_bar .done{{background:rgba(78,230,165,.45)}}
      #__bmm_bar .on{{background:rgba(255,255,255,.2)}}
      #__bmm_bar input{{all:unset;width:190px;padding:6px 12px;border-radius:999px;color:#f4f6fb;
        background:rgba(255,255,255,.1);border:1px solid rgba(255,255,255,.2);font:500 13px system-ui,sans-serif}}
      #__bmm_bar input::placeholder{{color:rgba(244,246,251,.55)}}
      #__bmm_menu{{position:fixed;right:16px;bottom:70px;z-index:2147483647;display:none;flex-direction:column;gap:2px;padding:6px;
        min-width:240px;max-width:420px;max-height:60vh;overflow:auto;border-radius:16px;background:rgba(20,24,45,.85);
        backdrop-filter:blur(18px);-webkit-backdrop-filter:blur(18px);border:1px solid rgba(255,255,255,.25);
        box-shadow:0 10px 30px rgba(0,0,0,.35);font:500 13px system-ui,sans-serif}}
      #__bmm_menu button{{border-radius:10px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}}
      #__bmm_menu .act{{color:#ffd76a}}
      #__bmm_menu .cur{{background:rgba(255,255,255,.1)}}
      #__bmm_menu .none{{color:rgba(244,246,251,.6);padding:7px 12px}}
      #__bmm_menu .head{{color:rgba(244,246,251,.6);padding:4px 12px;font-size:11px;text-transform:uppercase;letter-spacing:.1em}}
      #__bmm_menu .dl{{display:flex;gap:10px;align-items:flex-start;padding:7px 12px;color:#f4f6fb}}
      #__bmm_menu .dl .ic{{width:14px;flex:none;text-align:center}}
      #__bmm_menu .dl.ok .ic{{color:#4ee6a5}}
      #__bmm_menu .dl.error .ic,#__bmm_menu .dl.blocked .ic{{color:#ff8a7a}}
      #__bmm_menu .dl .txt{{display:flex;flex-direction:column;min-width:0}}
      #__bmm_menu .dl .nm{{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}}
      #__bmm_menu .dl .msg{{font-size:11px;color:rgba(244,246,251,.6);overflow:hidden;text-overflow:ellipsis;display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical}}
      #__bmm_menu .dl.error .msg,#__bmm_menu .dl.blocked .msg{{color:#ffb3a8}}
      #__bmm_bar .busy{{background:rgba(120,160,255,.35)}}
      #__bmm_bar .bad{{background:rgba(255,138,122,.45)}}
      #__bmm_toast{{position:fixed;left:50%;bottom:76px;transform:translateX(-50%);z-index:2147483647;
        padding:11px 18px;border-radius:14px;background:rgba(20,24,45,.85);color:#f4f6fb;
        backdrop-filter:blur(18px);border:1px solid rgba(255,255,255,.25);font:500 14px system-ui,sans-serif;
        box-shadow:0 10px 30px rgba(0,0,0,.35);max-width:80vw;display:none}}`;
    document.head.appendChild(css);
    var bar = el('div'); bar.id = '__bmm_bar';
    var menu = el('div'); menu.id = '__bmm_menu';
    var t = el('div'); t.id = '__bmm_toast';
    document.body.appendChild(menu);
    document.body.appendChild(bar);
    document.body.appendChild(t);
    document.addEventListener('click', function (e) {{
      if (open && !menu.contains(e.target) && !bar.contains(e.target)) {{ open = false; render(); }}
    }});
    render();
  }}
  // Feste Funktionen: Die Seite soll sie nicht gegen eigene austauschen können
  function api(name, fn) {{ Object.defineProperty(window, name, {{ value: fn, writable: false, configurable: false }}); }}
  api('__bmmUpdate', function (labels, marks, downloads) {{ L = labels; B = marks || []; D = downloads || []; mount(); render(); }});
  api('__bmmDownloads', function (downloads) {{
    function errs(list) {{ return list.filter(function (d) {{ return d.status === 'error' || d.status === 'blocked'; }}).length; }}
    var more = errs(downloads || []) > errs(D);
    D = downloads || [];
    if (more) open = 'dl'; // neuer Fehler: Liste aufklappen, damit man ihn nicht verpasst
    mount(); render();
  }});
  var toastTimer;
  api('__bmmToast', function (msg, ok) {{
    mount();
    var t = document.getElementById('__bmm_toast');
    if (!t) return;
    t.textContent = msg;
    t.style.borderColor = ok === false ? 'rgba(255,138,122,.7)' : ok === true ? 'rgba(78,230,165,.7)' : 'rgba(255,255,255,.25)';
    t.style.display = 'block';
    clearTimeout(toastTimer);
    toastTimer = setTimeout(function () {{ t.style.display = 'none'; }}, ok === undefined ? 60000 : 6000);
  }});
  // Neue Tabs/Popups gibt es in diesem Fenster nicht: alles im selben Fenster öffnen.
  // (Datei-Hoster öffnen Downloads und externe Seiten gern mit target="_blank" oder window.open.)
  document.addEventListener('click', function (e) {{
    var a = e.target && e.target.closest ? e.target.closest('a[target]') : null;
    if (a && a.target !== '_self' && a.target !== '_top' && a.href) a.target = '_self';
  }}, true);
  document.addEventListener('submit', function (e) {{
    if (e.target && e.target.target && e.target.target !== '_self') e.target.target = '_self';
  }}, true);
  window.open = function (u) {{
    if (u && u !== 'about:blank') {{ location.href = u; return window; }}
    // window.open('') und später location setzen: Platzhalter liefern, der ins eigene Fenster umleitet
    var fake = {{ closed: false, close: function () {{}}, focus: function () {{}}, document: {{ write: function () {{}}, close: function () {{}} }} }};
    Object.defineProperty(fake, 'location', {{ get: function () {{ return {{ set href(v) {{ location.href = v; }}, assign: function (v) {{ location.href = v; }}, replace: function (v) {{ location.href = v; }} }}; }}, set: function (v) {{ location.href = v; }} }});
    return fake;
  }};
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', mount); else mount();
}})();"#,
        labels = labels_json(),
        beamng = BEAMNG_START,
        close = format_args!("{}close", action_base()),
        bm_add = format_args!("{}bookmark/add", action_base()),
        bm_remove = format_args!("{}bookmark/remove", action_base()),
        dl_clear = format_args!("{}downloads/clear", action_base()),
    )
}

/// Lesezeichen-Klick in der Leiste: speichern/entfernen, Leiste und Hauptfenster aktualisieren.
fn handle_bookmark(app: &AppHandle, url: &Url, adding: bool) {
    let q = |k: &str| url.query_pairs().find(|(n, _)| n == k).map(|(_, v)| v.into_owned());
    let Some(target) = q("u") else { return };
    let res = if adding {
        match bookmarks::normalize_url(&target) {
            Some(u) => bookmarks::add(app, &u, q("t").as_deref()),
            None => Err(crate::i18n::t("Das ist keine gültige Adresse.", "That is not a valid address.").into()),
        }
    } else {
        bookmarks::remove(app, &target)
    };
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.eval(update_js(app));
    }
    match res {
        Ok(_) => {
            let msg = if adding { crate::i18n::t("Lesezeichen gespeichert.", "Bookmark saved.") } else { crate::i18n::t("Lesezeichen entfernt.", "Bookmark removed.") };
            notify(app, Some(true), msg);
            let _ = app.emit_to("main", "bookmarks-changed", ());
        }
        Err(e) => notify(app, Some(false), &e),
    }
}

/// Meldung im Browserfenster und im Hauptfenster anzeigen.
fn notify(app: &AppHandle, ok: Option<bool>, msg: &str) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let ok_js = match ok {
            Some(true) => "true",
            Some(false) => "false",
            None => "undefined",
        };
        let _ = w.eval(format!("window.__bmmToast && window.__bmmToast({}, {ok_js})", serde_json::to_string(&crate::anon::anonymize(msg)).unwrap()));
    }
    if ok.is_none() {
        let _ = app.emit_to("main", "store-progress", msg);
    }
}

/// Server, nach dem gefragt werden muss. `None`: Die Datei kommt verschlüsselt direkt von beamng.com.
/// Es zählt nur die Adresse der Datei, nicht die Seite, auf der der Link stand.
fn foreign_source(url: &Url) -> Option<String> {
    let trusted = url.scheme() == "https" && store::origin_of(url) == store::Origin::Beamng;
    (!trusted).then(|| url.host_str().unwrap_or("?").to_string())
}

/// Download zurückhalten und im Hauptfenster fragen. Nicht im Browserfenster: Dort könnte die Seite selbst zustimmen.
fn hold(app: &AppHandle, q: Quarantined, msg: &str) {
    let (id, name) = (q.id, q.name.clone());
    app.state::<AppState>().quarantine.lock().unwrap().push(q);
    dl_finish(app, id, DlStatus::Blocked, Some(name), msg.into());
    notify(app, Some(false), msg);
    let _ = app.emit_to("main", "quarantine-changed", ());
    if let Some(m) = app.get_webview_window("main") {
        let _ = m.unminimize();
        let _ = m.set_focus();
    }
}

/// Heruntergeladene Datei installieren (ins erste Ziel, dann in die weiteren kopieren),
/// Herkunft merken, alle informieren.
pub(crate) fn finish(app: &AppHandle, id: u64, result: Result<(PathBuf, String), String>, req_url: &Url, page: Option<Url>, mods_folders: Vec<PathBuf>, approved: Approved) {
    let Some(first) = mods_folders.first().cloned() else { return };
    let dl_name = result.as_ref().ok().map(|(_, n)| n.clone());
    let folder = first.to_string_lossy().into_owned();
    if let Ok((file, name)) = &result {
        match crate::security::sha256_file(file) {
            Ok(h) => log::info!("Download #{id} {name}: SHA-256 {h}"),
            Err(e) => log::warn!("Download #{id} {name}: SHA-256 nicht berechenbar: {e}"),
        }
    }
    let installed = result.and_then(|(file, name)| {
        let held = |file, source, executables, sha256| Quarantined { id, name: name.clone(), source, executables, sha256, file, req_url: Some(req_url.clone()), page: page.clone(), mods_folders: mods_folders.clone() };
        // Was gar keine Zip ist, wird unten ohnehin abgelehnt, da lohnt keine Frage
        if approved < Approved::Source
            && let Some(host) = foreign_source(req_url)
            && store::is_zip(&file)
            && settings::load(app).ask_other_sites
        {
            let msg = format!("{} {host}. {}", t("Noch nicht installiert, kommt von", "Not installed yet, comes from"), t("Bitte im Hauptfenster bestätigen.", "Please confirm in the main window."));
            hold(app, held(file, Some(host), vec![], String::new()), &msg);
            return Err(String::new());
        }
        let files = match store::install_file_checked(&file, &first, &name, approved == Approved::Programs)? {
            store::Install::Done(f) => f,
            store::Install::Blocked(executables) => {
                let sha256 = crate::security::sha256_file(&file).unwrap_or_default();
                let msg = format!("{} {}", store::blocked_message(&executables), t("Entscheide im Hauptfenster, ob er trotzdem installiert wird.", "Decide in the main window whether to install it anyway."));
                hold(app, held(file, None, executables, sha256), &msg);
                return Err(String::new());
            }
        };
        for other in &mods_folders[1..] {
            for f in &files {
                store::copy_mod(&first.join(f), other)?;
            }
        }
        Ok(files)
    });
    let ev = match installed {
        Ok(files) => {
            let origin = page
                .as_ref()
                .map(store::origin_of)
                .filter(|o| *o != store::Origin::Other)
                .unwrap_or_else(|| store::origin_of(req_url));
            let beamng = origin == store::Origin::Beamng;
            let meta = store::ModMeta {
                origin,
                page_url: page.as_ref().map(|u| u.to_string()),
                resource_id: if beamng { store::beamng_resource_id(req_url).or_else(|| page.as_ref().and_then(store::beamng_resource_id)) } else { None },
                version_id: if beamng { store::beamng_version_any(req_url) } else { None },
                installed_at: store::now(),
            };
            for mf in &mods_folders {
                let _ = record_meta(app, mf, &files, meta.clone());
            }
            let wo = if mods_folders.len() > 1 { format!(" ({} {})", mods_folders.len(), t("Installationen", "installations")) } else { String::new() };
            StoreEvent { ok: true, message: format!("{}: {}{wo}", t("Installiert", "Installed"), files.join(", ")), mods_folder: folder, files }
        }
        Err(e) if e.is_empty() => return, // gesperrt, oben schon gemeldet
        Err(e) => StoreEvent { ok: false, message: e, mods_folder: folder, files: vec![] },
    };
    let detail = if ev.ok { ev.files.join(", ") } else { ev.message.clone() };
    dl_finish(app, id, if ev.ok { DlStatus::Ok } else { DlStatus::Error }, dl_name, detail);
    notify(app, Some(ev.ok), &ev.message);
    let _ = app.emit_to("main", "store-installed", ev);
}

fn target(app: &AppHandle) -> Vec<PathBuf> {
    app.state::<AppState>().target.lock().unwrap().clone()
}

pub fn set_targets(app: &AppHandle, mods_folders: Vec<PathBuf>) {
    *app.state::<AppState>().target.lock().unwrap() = mods_folders;
}

/// Fall 1: selbst herunterladen (läuft in eigenem Thread).
fn fetch_ourselves(app: AppHandle, url: Url) {
    let mods_folders = target(&app);
    if mods_folders.is_empty() || too_many(&app) {
        return;
    }
    let page = app.state::<AppState>().page.lock().unwrap().clone();
    std::thread::spawn(move || {
        let id = dl_start(&app, name_from_url(&url), None);
        notify(&app, None, t("Lade herunter …", "Downloading …"));
        let res = tmp_dir(&app).and_then(|dir| store::http().and_then(|c| store::download_url(&c, &url, page.as_ref(), &dir)));
        finish(&app, id, res, &url, page, mods_folders, Approved::Nothing);
    });
}

/// Mod aus der Übersicht in der App installieren. Die Version kommt frisch von der Mod-Seite,
/// weil der Index Stunden hinterherhinken kann.
pub fn install_resource(app: AppHandle, resource_id: u64, title: String, mods_folders: Vec<PathBuf>) {
    let busy = app.state::<AppState>().downloads.lock().unwrap().iter().any(|d| d.resource_id == Some(resource_id) && d.status == DlStatus::Running);
    if busy || mods_folders.is_empty() {
        return;
    }
    let id = dl_start(&app, title, Some(resource_id));
    std::thread::spawn(move || {
        let page: Url = store::resource_page(resource_id).parse().unwrap();
        let mut req_url = page.clone();
        let res = (|| {
            let client = store::http()?;
            let version = store::fetch_latest_version(&client, resource_id)?.ok_or(t(
                "Kein direkter Download auf der Mod-Seite gefunden. Öffne die Mod-Seite und lade ihn dort herunter.",
                "No direct download found on the mod page. Open the mod page and download it there.",
            ))?;
            req_url = page.join(&format!("download?version={version}")).map_err(|e| e.to_string())?;
            store::download_beamng(&client, resource_id, version, &tmp_dir(&app)?)
        })();
        finish(&app, id, res, &req_url, Some(page), mods_folders, Approved::Nothing);
    });
}

pub fn open(app: &AppHandle, start: Url, mods_folders: Vec<PathBuf>) -> Result<(), String> {
    log::info!("Browserfenster: {} -> {:?}", start.host_str().unwrap_or("?"), mods_folders);
    set_targets(app, mods_folders);

    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.set_title(t("Mods finden – Downloads landen automatisch im Mod-Ordner", "Find mods – downloads go straight into the mods folder"));
        w.navigate(start).map_err(|e| e.to_string())?;
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }

    let nav_app = app.clone();
    let new_app = app.clone();
    #[cfg(not(target_os = "linux"))]
    let dl_app = app.clone();
    let load_app = app.clone();
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(start))
        .title(t("Mods finden – Downloads landen automatisch im Mod-Ordner", "Find mods – downloads go straight into the mods folder"))
        .inner_size(1200.0, 820.0)
        .initialization_script(toolbar_js())
        .on_page_load(move |w, payload| {
            if payload.event() == PageLoadEvent::Finished {
                let _ = w.eval(update_js(&load_app));
            }
        })
        .on_navigation(move |url| {
            if let Some(action) = action_of(url) {
                let (app, url) = (nav_app.clone(), url.clone());
                match action {
                    Some("downloads/clear") => {
                        app.state::<AppState>().downloads.lock().unwrap().retain(|d| d.status == DlStatus::Running);
                        std::thread::spawn(move || downloads_changed(&app));
                    }
                    Some(a @ ("bookmark/add" | "bookmark/remove")) => {
                        let adding = a == "bookmark/add";
                        std::thread::spawn(move || handle_bookmark(&app, &url, adding));
                    }
                    Some("close") => {
                        std::thread::spawn(move || {
                            if let Some(w) = app.get_webview_window(LABEL) {
                                let _ = w.close();
                            }
                            if let Some(m) = app.get_webview_window("main") {
                                let _ = m.set_focus();
                            }
                        });
                    }
                    _ => {}
                }
                return false;
            }
            if !may_visit(url) {
                return false;
            }
            if store::is_download_url(url) {
                fetch_ourselves(nav_app.clone(), url.clone());
                return false;
            }
            if matches!(url.scheme(), "http" | "https") {
                *nav_app.state::<AppState>().page.lock().unwrap() = Some(url.clone());
            }
            true
        })
        .on_new_window(move |url, _features| {
            // Neuer Tab / Popup -> im selben Fenster öffnen bzw. direkt herunterladen
            if store::is_download_url(&url) {
                fetch_ourselves(new_app.clone(), url);
            } else if matches!(url.scheme(), "http" | "https") && may_visit(&url) {
                let app = new_app.clone();
                std::thread::spawn(move || {
                    if let Some(w) = app.get_webview_window(LABEL) {
                        let _ = w.navigate(url);
                    }
                });
            }
            NewWindowResponse::Deny
        });
    // Unter Linux gelten Download-Handler für alle Fenster zusammen, das macht webkit::catch_downloads.
    #[cfg(not(target_os = "linux"))]
    let builder = builder.on_download(move |_webview, event| handle_download(&dl_app, event));
    builder.build().map_err(|e| e.to_string())?;
    Ok(())
}

/// Fall 2: Download, den die Browser-Engine selbst macht. `false` bricht ihn ab.
pub fn handle_download(app: &AppHandle, event: DownloadEvent<'_>) -> bool {
    let state = app.state::<AppState>();
    match event {
        DownloadEvent::Requested { url, destination } => {
            let mods_folders = target(app);
            if mods_folders.is_empty() || too_many(app) {
                return false;
            }
            let Ok(dir) = tmp_dir(app) else { return false };
            let _ = std::fs::create_dir_all(&dir);
            let name = destination
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .filter(|n| !n.is_empty())
                .or_else(|| url.path_segments().and_then(|mut s| s.next_back().map(store::urlencoding_decode)))
                .map(|n| store::safe_file_name(&n))
                .unwrap_or_else(|| "download.zip".into());
            let real = dir.join(format!("{}-{name}", store::unique_prefix()));
            // WebKitGTK (Linux) will eine file://-URI als Ziel, die anderen einen Pfad.
            *destination = if cfg!(target_os = "linux") {
                Url::from_file_path(&real).map(|u| PathBuf::from(u.to_string())).unwrap_or(real.clone())
            } else {
                real.clone()
            };
            let page = state.page.lock().unwrap().clone();
            let id = dl_start(app, name.clone(), None);
            state.pending.lock().unwrap().insert(real, Pending { id, url: url.clone(), page, name, mods_folders });
            notify(app, None, t("Lade herunter …", "Downloading …"));
            true
        }
        DownloadEvent::Finished { url, path, success } => {
            let pending = {
                let mut map = state.pending.lock().unwrap();
                let key = path
                    .as_deref()
                    .map(store::path_from_maybe_uri)
                    .filter(|p| map.contains_key(p))
                    .or_else(|| map.iter().find(|(_, p)| p.url == url).map(|(k, _)| k.clone()));
                key.and_then(|k| map.remove(&k).map(|p| (k, p)))
            };
            let Some((file, p)) = pending else { return true };
            let app = app.clone();
            std::thread::spawn(move || {
                let res = if success && file.exists() {
                    Ok((file, p.name.clone()))
                } else {
                    // Rückfall: Die Seite wurde im Browser schon angezeigt, nur das Speichern
                    // hat nicht geklappt (z.B. WebKit-Eigenheiten) -> einmal selbst laden.
                    tmp_dir(&app)
                        .and_then(|dir| store::http().and_then(|c| store::download_url(&c, &p.url, p.page.as_ref(), &dir)))
                        .map_err(|e| format!("{} „{}“: {e}", t("Download fehlgeschlagen:", "Download failed:"), p.name))
                };
                finish(&app, p.id, res, &p.url, p.page, p.mods_folders, Approved::Nothing);
            });
            true
        }
        _ => true,
    }
}

/// Zurückgehaltenen Download installieren oder verwerfen. `remember`: künftig nicht mehr nach der Herkunft fragen.
pub fn resolve_quarantine(app: &AppHandle, id: u64, install: bool, remember: bool) -> Result<(), String> {
    let (q, more) = {
        let state = app.state::<AppState>();
        let mut list = state.quarantine.lock().unwrap();
        let pos = list.iter().position(|q| q.id == id).ok_or(t("Nicht mehr vorhanden.", "No longer available."))?;
        (list.remove(pos), !list.is_empty())
    };
    let _ = app.emit_to("main", "quarantine-changed", ());
    if install {
        let approved = match &q.source {
            Some(host) => {
                log::info!("Download #{id} {}: Herkunft {host} bestätigt (künftig nicht mehr fragen: {remember})", q.name);
                if remember && let Err(e) = settings::set_ask_other_sites(app, false) {
                    log::warn!("Einstellungen: {e}");
                }
                Approved::Source
            }
            None => {
                log::warn!("Download #{id} {}: trotz Warnung installiert (Nutzer bestätigt)", q.name);
                Approved::Programs
            }
        };
        // Zurück zur Webseite, wenn nichts mehr zu entscheiden ist. Hält `finish` die Datei wegen
        // enthaltener Programme erneut zurück, holt es das Hauptfenster wieder nach vorn.
        if !more && let Some(w) = app.get_webview_window(LABEL) {
            let _ = w.set_focus();
        }
        let url = q.req_url.clone().unwrap_or_else(|| Url::parse("https://invalid/").unwrap());
        finish(app, id, Ok((q.file, q.name)), &url, q.page, q.mods_folders, approved);
    } else {
        log::info!("Download #{id} {}: verworfen", q.name);
        let _ = std::fs::remove_file(&q.file);
        dl_finish(app, id, DlStatus::Error, None, t("Verworfen.", "Discarded.").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_toolbar_triggers_actions() {
        let u = |s: &str| Url::parse(s).unwrap();
        assert_eq!(action_of(&u(&format!("{}bookmark/add?u=x", action_base()))), Some(Some("bookmark/add")));
        assert_eq!(action_of(&u("https://bmm.invalid/close")), Some(None));
        assert_eq!(action_of(&u("https://example.com/close")), None);
    }

    #[test]
    fn asks_for_everything_but_beamng() {
        let s = |u: &str| foreign_source(&Url::parse(u).unwrap());
        assert_eq!(s("https://www.beamng.com/resources/1/download?version=2"), None);
        assert_eq!(s("https://mods.example.net/a.zip").as_deref(), Some("mods.example.net"));
        assert_eq!(s("https://beamng.com.example.net/a.zip").as_deref(), Some("beamng.com.example.net"));
        assert_eq!(s("http://www.beamng.com/resources/1/download").as_deref(), Some("www.beamng.com"));
        assert!(Approved::Nothing < Approved::Source && Approved::Source < Approved::Programs);
    }

    #[test]
    fn web_pages_stay_on_the_web() {
        let ok = |s: &str| may_visit(&Url::parse(s).unwrap());
        assert!(ok("https://www.beamng.com/resources/") && ok("http://localhost:8080/") && ok("about:blank") && ok("blob:https://a.example/1"));
        assert!(!ok("tauri://localhost/") && !ok("asset://localhost/x") && !ok("http://tauri.localhost/") && !ok("http://ipc.localhost./") && !ok("file:///etc/passwd"));
    }

    #[test]
    fn toolbar_script_is_generated() {
        let js = toolbar_js();
        assert!(js.contains("__bmmToast") && js.contains(&format!("{}close", action_base())));
        if let Ok(p) = std::env::var("BMM_DUMP_TOOLBAR") {
            std::fs::write(p, js).unwrap();
        }
    }
}
