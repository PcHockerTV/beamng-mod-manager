//! Direkter Zugriff auf WebKitGTK (nur Linux), wo Tauri nicht reicht.

use tauri::{AppHandle, RunEvent};

/// WebKit-Prozess eines Fensters beim Schließen hart beenden.
///
/// WebKitGTK zeigt jede Seite in einem eigenen Prozess (WebKitWebProcess). Beim normalen Beenden
/// räumt der seine Grafik-Kontexte ab, während gleichzeitig der Nvidia-Treiber in den
/// Exit-Handlern dasselbe tut. Das endet dort mit SIGSEGV: Für den Nutzer ist alles gut, das System
/// meldet aber bei jedem Schließen einen Absturz (Coredump). SIGKILL überspringt dieses Aufräumen.
/// Cookies, localStorage und laufende Downloads liegen im Netzwerkprozess und überstehen das.
/// Abstürze im laufenden Betrieb werden dadurch nicht versteckt, die meldet das System weiterhin.
///
/// Muss laufen, bevor das Fenster zerstört wird, danach hat WebKit den Prozess schon losgelassen.
/// Deshalb hier und nicht bei `Destroyed`. Falls jemals ein Fenster das Schließen per
/// `prevent_close` verhindert, muss es hier ausgenommen werden, sonst bleibt es leer stehen.
#[cfg(target_os = "linux")]
pub fn on_run_event(app: &AppHandle, event: &RunEvent) {
    use tauri::{Manager, WindowEvent};
    use webkit2gtk::WebViewExt;

    let RunEvent::WindowEvent { label, event: WindowEvent::CloseRequested { .. }, .. } = event else { return };
    let Some(w) = app.get_webview_window(label) else { return };
    if let Err(e) = w.with_webview(|v| v.inner().terminate_web_process()) {
        log::warn!("WebKit-Prozess von „{label}“ ließ sich nicht beenden: {e}");
    }
}

#[cfg(not(target_os = "linux"))]
pub fn on_run_event(_app: &AppHandle, _event: &RunEvent) {}

/// Downloads aller Fenster an `browser::handle_download` geben. Einmal beim Start aufrufen.
///
/// WebKitGTK meldet Downloads nicht pro Fenster, sondern am gemeinsamen WebContext, und der erste
/// Handler gewinnt. wry hängt dort schon für das Hauptfenster einen Standard-Handler ein, der alles
/// in den Downloads-Ordner legt. `on_download` am Browserfenster kam deshalb nie zum Zug. Also:
/// Standard-Handler raus, eigener rein. Der hängt an keinem Fenster, damit ein Download auch dann
/// fertig installiert wird, wenn das Browserfenster inzwischen zu ist.
#[cfg(target_os = "linux")]
pub fn catch_downloads(app: &AppHandle) {
    use crate::browser::handle_download;
    use std::{cell::Cell, path::PathBuf, rc::Rc};
    use tauri::{Manager, webview::DownloadEvent};
    use webkit2gtk::glib::{gobject_ffi, prelude::*, translate::IntoGlib};
    use webkit2gtk::{DownloadExt, URIRequestExt, WebContextExt, WebViewExt};

    let Some(main) = app.get_webview_window("main") else { return };
    let app = app.clone();
    let res = main.with_webview(move |v| {
        let Some(ctx) = v.inner().context() else {
            log::warn!("Kein WebContext, Downloads landen im Downloads-Ordner");
            return;
        };
        // SAFETY: ctx lebt während des Aufrufs, der Signalname ist nullterminiert, und gesucht wird
        // nur nach der Signal-ID, die übrigen Kriterien werden dann nicht gelesen.
        unsafe {
            gobject_ffi::g_signal_handlers_disconnect_matched(
                ctx.as_ptr() as *mut _,
                gobject_ffi::G_SIGNAL_MATCH_ID,
                gobject_ffi::g_signal_lookup(c"download-started".as_ptr(), ctx.type_().into_glib()),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
        }
        ctx.connect_download_started(move |_, download| {
            let url_of = |d: &webkit2gtk::Download| d.request().and_then(|r| r.uri()).and_then(|u| u.parse::<url::Url>().ok());
            let failed = Rc::new(Cell::new(false));

            let a = app.clone();
            download.connect_decide_destination(move |d, suggested| {
                let mut destination = PathBuf::from(suggested);
                let accept = url_of(d).is_some_and(|url| handle_download(&a, DownloadEvent::Requested { url, destination: &mut destination }));
                if accept {
                    d.set_destination(&destination.to_string_lossy());
                } else {
                    d.cancel();
                }
                true
            });
            let f = failed.clone();
            download.connect_failed(move |_, e| {
                log::warn!("Download im Browserfenster: {e}");
                f.set(true);
            });
            // Kommt auch nach einem Fehler
            let a = app.clone();
            download.connect_finished(move |d| {
                let Some(url) = url_of(d) else { return };
                let success = !failed.get();
                let path = d.destination().filter(|_| success).map(|p| PathBuf::from(p.as_str()));
                handle_download(&a, DownloadEvent::Finished { url, path, success });
            });
        });
    });
    if let Err(e) = res {
        log::warn!("Downloads lassen sich nicht abfangen: {e}");
    }
}

#[cfg(not(target_os = "linux"))]
pub fn catch_downloads(_app: &AppHandle) {}
