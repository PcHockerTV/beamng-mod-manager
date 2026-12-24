//! WebKit-Prozess eines Fensters beim Schließen hart beenden (nur Linux).
//!
//! WebKitGTK zeigt jede Seite in einem eigenen Prozess (WebKitWebProcess). Beim normalen Beenden
//! räumt der seine Grafik-Kontexte ab, während gleichzeitig der Nvidia-Treiber in den
//! Exit-Handlern dasselbe tut. Das endet dort mit SIGSEGV: Für den Nutzer ist alles gut, das System
//! meldet aber bei jedem Schließen einen Absturz (Coredump). SIGKILL überspringt dieses Aufräumen.
//! Verloren geht nichts: Cookies, localStorage und laufende Downloads liegen im Netzwerkprozess.
//!
//! Abstürze im laufenden Betrieb werden dadurch nicht versteckt, die meldet das System weiterhin.

use tauri::{AppHandle, RunEvent};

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
