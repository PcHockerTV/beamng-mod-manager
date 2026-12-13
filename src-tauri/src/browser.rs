//! Das "Mods finden"-Fenster: echte Webseiten (beamng.com, Modland, Hoster) mit
//! einer kleinen Navigationsleiste. Mod-Downloads werden abgefangen und installiert.
//!
//! Drei Wege, wie ein Download bei uns ankommt:
//! 1. Navigation auf einen Download-Link (beamng.com, direkte .zip/.rar/.7z) -> wir laden selbst.
//! 2. Alles andere, was der Browser als Download behandelt -> Download-Ereignis der WebView.
//! 3. Links, die einen neuen Tab öffnen wollen -> im selben Fenster öffnen (sonst passiert nichts).

use crate::{record_meta, store, tmp_dir, AppState, StoreEvent};
use std::path::PathBuf;
use tauri::webview::{DownloadEvent, NewWindowResponse};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use url::Url;

pub const LABEL: &str = "store";
const CLOSE_URL: &str = "https://bmm.invalid/close";
pub const BEAMNG_START: &str = "https://www.beamng.com/resources/";
pub const MODLAND_START: &str = "https://www.modland.net/beamng.drive-mods";

/// Laufender Download über das Download-Ereignis der WebView
pub struct Pending {
    pub url: Url,
    pub page: Option<Url>,
    pub name: String,
    pub mods_folders: Vec<PathBuf>,
}

/// Wird in jede Seite des Fensters eingefügt: Leiste unten rechts + Meldungsfeld.
fn toolbar_js() -> String {
    format!(
        r#"(function () {{
  if (window.top !== window.self) return;
  function mount() {{
    if (document.getElementById('__bmm_bar') || !document.body) return;
    var css = document.createElement('style');
    css.textContent = `
      #__bmm_bar{{position:fixed;right:16px;bottom:16px;z-index:2147483647;display:flex;gap:4px;padding:6px;
        border-radius:999px;background:rgba(20,24,45,.72);backdrop-filter:blur(18px) saturate(170%);
        -webkit-backdrop-filter:blur(18px) saturate(170%);border:1px solid rgba(255,255,255,.25);
        box-shadow:0 10px 30px rgba(0,0,0,.35);font:500 13px system-ui,sans-serif}}
      #__bmm_bar button{{all:unset;cursor:pointer;color:#f4f6fb;padding:7px 12px;border-radius:999px}}
      #__bmm_bar button:hover{{background:rgba(255,255,255,.16)}}
      #__bmm_bar .done{{background:rgba(78,230,165,.45)}}
      #__bmm_toast{{position:fixed;left:50%;bottom:76px;transform:translateX(-50%);z-index:2147483647;
        padding:11px 18px;border-radius:14px;background:rgba(20,24,45,.85);color:#f4f6fb;
        backdrop-filter:blur(18px);border:1px solid rgba(255,255,255,.25);font:500 14px system-ui,sans-serif;
        box-shadow:0 10px 30px rgba(0,0,0,.35);max-width:80vw;display:none}}`;
    document.head.appendChild(css);
    var bar = document.createElement('div');
    bar.id = '__bmm_bar';
    var items = [
      ['←', 'Zurück', function () {{ history.back(); }}],
      ['→', 'Vor', function () {{ history.forward(); }}],
      ['⟳', 'Neu laden', function () {{ location.reload(); }}],
      ['BeamNG', 'BeamNG-Repo', function () {{ location.href = '{beamng}'; }}],
      ['Modland', 'Modland', function () {{ location.href = '{modland}'; }}],
      ['Fertig', 'Fenster schließen und zurück zur App', function () {{ location.href = '{close}'; }}, 'done']
    ];
    items.forEach(function (it) {{
      var b = document.createElement('button');
      b.textContent = it[0]; b.title = it[1]; if (it[3]) b.className = it[3];
      b.addEventListener('click', function (e) {{ e.preventDefault(); e.stopPropagation(); it[2](); }});
      bar.appendChild(b);
    }});
    var t = document.createElement('div');
    t.id = '__bmm_toast';
    document.body.appendChild(bar);
    document.body.appendChild(t);
  }}
  window.__bmmToast = function (msg, ok) {{
    mount();
    var t = document.getElementById('__bmm_toast');
    if (!t) return;
    t.textContent = msg;
    t.style.borderColor = ok === false ? 'rgba(255,138,122,.7)' : ok === true ? 'rgba(78,230,165,.7)' : 'rgba(255,255,255,.25)';
    t.style.display = 'block';
    clearTimeout(window.__bmmT);
    window.__bmmT = setTimeout(function () {{ t.style.display = 'none'; }}, ok === undefined ? 60000 : 6000);
  }};
  // Neue Tabs/Popups gibt es in diesem Fenster nicht: alles im selben Fenster öffnen.
  // (Modland & Hoster öffnen Downloads und externe Seiten gern mit target="_blank" oder window.open.)
  document.addEventListener('click', function (e) {{
    var a = e.target && e.target.closest ? e.target.closest('a[target]') : null;
    if (a && a.target !== '_self' && a.target !== '_top' && a.href) a.target = '_self';
  }}, true);
  document.addEventListener('submit', function (e) {{
    if (e.target && e.target.target && e.target.target !== '_self') e.target.target = '_self';
  }}, true);
  var _open = window.open;
  window.open = function (u) {{
    if (u && u !== 'about:blank') {{ location.href = u; return window; }}
    // window.open('') und später location setzen: Platzhalter liefern, der ins eigene Fenster umleitet
    var fake = {{ closed: false, close: function () {{}}, focus: function () {{}}, document: {{ write: function () {{}}, close: function () {{}} }} }};
    Object.defineProperty(fake, 'location', {{ get: function () {{ return {{ set href(v) {{ location.href = v; }}, assign: function (v) {{ location.href = v; }}, replace: function (v) {{ location.href = v; }} }}; }}, set: function (v) {{ location.href = v; }} }});
    return fake;
  }};
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', mount); else mount();
}})();"#,
        beamng = BEAMNG_START,
        modland = MODLAND_START,
        close = CLOSE_URL
    )
}

/// Meldung im Browserfenster und im Hauptfenster anzeigen.
fn notify(app: &AppHandle, ok: Option<bool>, msg: &str) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let ok_js = match ok {
            Some(true) => "true",
            Some(false) => "false",
            None => "undefined",
        };
        let _ = w.eval(format!("window.__bmmToast && window.__bmmToast({}, {ok_js})", serde_json::to_string(msg).unwrap()));
    }
    if ok.is_none() {
        let _ = app.emit_to("main", "store-progress", msg);
    }
}

/// Heruntergeladene Datei installieren (ins erste Ziel, dann in die weiteren kopieren),
/// Herkunft merken, alle informieren.
fn finish(app: &AppHandle, result: Result<(PathBuf, String), String>, req_url: &Url, page: Option<Url>, mods_folders: Vec<PathBuf>) {
    let Some(first) = mods_folders.first().cloned() else { return };
    let folder = first.to_string_lossy().into_owned();
    let installed = result.and_then(|(file, name)| {
        let files = store::install_file(&file, &first, &name)?;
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
            let wo = if mods_folders.len() > 1 { format!(" ({} Installationen)", mods_folders.len()) } else { String::new() };
            StoreEvent { ok: true, message: format!("Installiert: {}{wo}", files.join(", ")), mods_folder: folder, files }
        }
        Err(e) => StoreEvent { ok: false, message: e, mods_folder: folder, files: vec![] },
    };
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
    if mods_folders.is_empty() {
        return;
    }
    let page = app.state::<AppState>().page.lock().unwrap().clone();
    std::thread::spawn(move || {
        notify(&app, None, "Lade herunter …");
        let res = tmp_dir(&app).and_then(|dir| store::http().and_then(|c| store::download_url(&c, &url, page.as_ref(), &dir)));
        finish(&app, res, &url, page, mods_folders);
    });
}

pub fn open(app: &AppHandle, start: Url, mods_folders: Vec<PathBuf>) -> Result<(), String> {
    set_targets(app, mods_folders);

    if let Some(w) = app.get_webview_window(LABEL) {
        w.navigate(start).map_err(|e| e.to_string())?;
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }

    let nav_app = app.clone();
    let new_app = app.clone();
    let dl_app = app.clone();
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(start))
        .title("Mods finden – Downloads landen automatisch im Mod-Ordner")
        .inner_size(1200.0, 820.0)
        .initialization_script(toolbar_js())
        .on_navigation(move |url| {
            if url.as_str().starts_with(CLOSE_URL) {
                let app = nav_app.clone();
                std::thread::spawn(move || {
                    if let Some(w) = app.get_webview_window(LABEL) {
                        let _ = w.close();
                    }
                    if let Some(m) = app.get_webview_window("main") {
                        let _ = m.set_focus();
                    }
                });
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
            } else if matches!(url.scheme(), "http" | "https") {
                let app = new_app.clone();
                std::thread::spawn(move || {
                    if let Some(w) = app.get_webview_window(LABEL) {
                        let _ = w.navigate(url);
                    }
                });
            }
            NewWindowResponse::Deny
        })
        .on_download(move |_webview, event| {
            let state = dl_app.state::<AppState>();
            match event {
                DownloadEvent::Requested { url, destination } => {
                    let mods_folders = target(&dl_app);
                    if mods_folders.is_empty() {
                        return false;
                    }
                    let Ok(dir) = tmp_dir(&dl_app) else { return false };
                    let _ = std::fs::create_dir_all(&dir);
                    let name = destination
                        .file_name()
                        .map(|f| f.to_string_lossy().into_owned())
                        .filter(|n| !n.is_empty())
                        .or_else(|| url.path_segments().and_then(|mut s| s.next_back().map(store::urlencoding_decode)))
                        .unwrap_or_else(|| "download.zip".into());
                    let real = dir.join(format!("{}-{name}", store::now()));
                    // WebKitGTK (Linux) will eine file://-URI als Ziel, die anderen einen Pfad.
                    *destination = if cfg!(target_os = "linux") {
                        Url::from_file_path(&real).map(|u| PathBuf::from(u.to_string())).unwrap_or(real.clone())
                    } else {
                        real.clone()
                    };
                    let page = state.page.lock().unwrap().clone();
                    state.pending.lock().unwrap().insert(real, Pending { url: url.clone(), page, name, mods_folders });
                    notify(&dl_app, None, "Lade herunter …");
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
                    let app = dl_app.clone();
                    std::thread::spawn(move || {
                        let res = if success && file.exists() {
                            Ok((file, p.name.clone()))
                        } else {
                            // Rückfall: Die Seite wurde im Browser schon angezeigt, nur das Speichern
                            // hat nicht geklappt (z.B. WebKit-Eigenheiten) -> einmal selbst laden.
                            tmp_dir(&app)
                                .and_then(|dir| store::http().and_then(|c| store::download_url(&c, &p.url, p.page.as_ref(), &dir)))
                                .map_err(|e| format!("Download von „{}“ fehlgeschlagen: {e}", p.name))
                        };
                        finish(&app, res, &p.url, p.page, p.mods_folders);
                    });
                    true
                }
                _ => true,
            }
        })
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn toolbar_script_is_generated() {
        let js = super::toolbar_js();
        assert!(js.contains("__bmmToast") && js.contains(super::CLOSE_URL));
        if let Ok(p) = std::env::var("BMM_DUMP_TOOLBAR") {
            std::fs::write(p, js).unwrap();
        }
    }
}
