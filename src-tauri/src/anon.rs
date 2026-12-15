//! Anonymisiert alles, was ins Log geht: Benutzerordner und Benutzername fliegen raus,
//! bevor eine Zeile die Datei erreicht. So kann man das Log ohne Nachdenken anhängen.
//!
//! - Eigener Home-Ordner (HOME / USERPROFILE) -> `~`
//! - `/home/<name>`, `/var/home/<name>`, `/run/media/<name>`, `/media/<name>`, `/Users/<name>` -> `<user>`
//! - `C:\Users\<name>` (auch mit `/`, auch „Documents and Settings“) -> `<user>`
//! - Benutzername als ganzes Wort -> `<user>`
//!
//! Proton-Pfade behalten `steamuser`, das ist kein echter Name und hilft beim Lesen.

use regex::{Captures, Regex};
use std::path::Path;
use std::sync::OnceLock;

const USER: &str = "<user>";
/// Ordnernamen unter Users/ bzw. home/, die keine Person verraten.
const NEUTRAL: &[&str] = &["steamuser", "public", "default", "default user", "all users", "<user>"];

struct Rules {
    /// (Text, Ersatz), längster zuerst
    literals: Vec<(Regex, String)>,
    /// Profilordner mit nachfolgendem Trenner (Name darf Leerzeichen haben)
    profile_sep: Regex,
    /// Profilordner am Ende des Pfads (Name ohne Leerzeichen)
    profile_end: Regex,
    user_word: Option<Regex>,
}

fn rules() -> &'static Rules {
    static R: OnceLock<Rules> = OnceLock::new();
    R.get_or_init(|| {
        let home = std::env::var("HOME").ok().or_else(|| std::env::var("USERPROFILE").ok());
        let user = ["USER", "USERNAME", "LOGNAME"].iter().find_map(|k| std::env::var(k).ok());
        Rules::new(home.as_deref(), user.as_deref())
    })
}

impl Rules {
    fn new(home: Option<&str>, user: Option<&str>) -> Self {
        // Start eines Pfads: Zeilenanfang oder ein Zeichen, das vor einem Pfad stehen kann.
        // Verhindert, dass z. B. https://beamng.com/media/... zensiert wird.
        const PRE: &str = r#"(^|[\s"'(\[=:,;])"#;
        const ROOTS: &str = r"(?i:[a-z]:[\\/]+(?:users|documents and settings|dokumente und einstellungen)[\\/]+)|/(?:var/)?home/|/run/media/|/media/|/Users/";
        let profile_sep = Regex::new(&format!(r"{PRE}({ROOTS})([^\\/\r\n]+?)([\\/])")).unwrap();
        let profile_end = Regex::new(&format!(r#"{PRE}({ROOTS})([^\\/\s"'<>|)\],;]+)"#)).unwrap();

        let mut literals = Vec::new();
        if let Some(h) = home.map(|h| h.trim_end_matches(['/', '\\'])).filter(|h| h.len() > 3) {
            let repl = if h.contains('\\') { "%USERPROFILE%" } else { "~" };
            // Windows-Pfade auch mit / und in beliebiger Groß-/Kleinschreibung
            let pat = if h.contains('\\') {
                format!("(?i){}", regex::escape(h).replace(r"\\", r"[\\/]+"))
            } else {
                regex::escape(h)
            };
            // nur ganze Ordnernamen am Pfadanfang: /home/max trifft weder /home/maxi noch /var/home/max
            literals.push((Regex::new(&format!(r#"{PRE}{pat}($|[\\/\s"'),;\]])"#)).unwrap(), format!("${{1}}{repl}${{2}}")));
        }
        let user_word = user
            .map(str::trim)
            .filter(|u| u.chars().count() >= 3 && !NEUTRAL.contains(&u.to_lowercase().as_str()))
            .map(|u| Regex::new(&format!(r"(?i)(^|[^\p{{L}}\p{{N}}_]){}($|[^\p{{L}}\p{{N}}_])", regex::escape(u))).unwrap());
        Rules { literals, profile_sep, profile_end, user_word }
    }

    fn apply(&self, s: &str) -> String {
        let mut out = s.to_string();
        for (re, repl) in &self.literals {
            out = re.replace_all(&out, repl.as_str()).into_owned();
        }
        let keep = |name: &str| NEUTRAL.contains(&name.trim().to_lowercase().as_str());
        out = self
            .profile_sep
            .replace_all(&out, |c: &Captures| {
                let name = if keep(&c[3]) { &c[3] } else { USER };
                format!("{}{}{}{}", &c[1], &c[2], name, &c[4])
            })
            .into_owned();
        out = self
            .profile_end
            .replace_all(&out, |c: &Captures| {
                let name = if keep(&c[3]) { &c[3] } else { USER };
                format!("{}{}{}", &c[1], &c[2], name)
            })
            .into_owned();
        if let Some(re) = &self.user_word {
            // zweimal, weil sich direkt aufeinanderfolgende Treffer das Trennzeichen teilen
            for _ in 0..2 {
                out = re.replace_all(&out, |c: &Captures| format!("{}{USER}{}", &c[1], &c[2])).into_owned();
            }
        }
        out
    }
}

/// Text fürs Log anonymisieren.
pub fn anonymize(s: &str) -> String {
    rules().apply(s)
}

/// Alte Logdateien (von vor dieser Version) nachträglich bereinigen.
/// Läuft vor dem Start des Loggers, Fehler sind egal.
pub fn scrub_log_dir(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) != Some("log") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&p) else { continue };
        let clean = anonymize(&text);
        if clean != text {
            let _ = std::fs::write(&p, clean);
        }
    }
}

/// Wo tauri-plugin-log die Dateien ablegt (gleiche Regel wie app_log_dir).
pub fn log_dir(identifier: &str) -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join("Library/Logs"));
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share")));
    #[cfg(target_os = "macos")]
    return base.map(|b| b.join(identifier));
    #[cfg(not(target_os = "macos"))]
    base.map(|b| b.join(identifier).join("logs"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linux() -> Rules {
        Rules::new(Some("/home/max"), Some("max"))
    }
    fn windows() -> Rules {
        Rules::new(Some(r"C:\Users\Max Mustermann"), Some("Max Mustermann"))
    }

    #[test]
    fn linux_home_and_user() {
        let r = linux();
        assert_eq!(
            r.apply("Gefunden: /home/max/.local/share/BeamNG/BeamNG.drive/current/mods"),
            "Gefunden: ~/.local/share/BeamNG/BeamNG.drive/current/mods"
        );
        assert_eq!(r.apply("Ordner /home/max"), "Ordner ~");
        assert_eq!(r.apply("Benutzer max hat geklickt"), "Benutzer <user> hat geklickt");
        // anderer Benutzer, Wechseldatenträger, Silverblue
        assert_eq!(r.apply("Datei '/home/anna/x.zip'"), "Datei '/home/<user>/x.zip'");
        assert_eq!(r.apply("/run/media/anna/Spiele/steamapps"), "/run/media/<user>/Spiele/steamapps");
        assert_eq!(r.apply("Pfad: /var/home/max/mods"), "Pfad: /var/home/<user>/mods");
        // /home/maxi ist nicht max
        assert_eq!(r.apply("/home/maxi/a"), "/home/<user>/a");
    }

    #[test]
    fn leaves_harmless_text_alone() {
        let r = linux();
        let s = "Download https://www.beamng.com/media/foo.png fertig, maximal 2 MB, Proton: /x/compatdata/284160/pfx/drive_c/users/steamuser/AppData";
        assert_eq!(r.apply(s), s);
    }

    #[test]
    fn windows_profile() {
        let r = windows();
        assert_eq!(
            r.apply(r"Gefunden: C:\Users\Max Mustermann\AppData\Local\BeamNG\BeamNG.drive\current\mods"),
            r"Gefunden: %USERPROFILE%\AppData\Local\BeamNG\BeamNG.drive\current\mods"
        );
        assert_eq!(r.apply(r"c:/users/max mustermann/Downloads/a.zip"), r"%USERPROFILE%/Downloads/a.zip");
        assert_eq!(r.apply(r"D:\Users\Anna Lena\mods"), r"D:\Users\<user>\mods");
        assert_eq!(r.apply(r"Ziel C:\Users\anna"), r"Ziel C:\Users\<user>");
        assert_eq!(r.apply(r"C:\Users\Public\Documents"), r"C:\Users\Public\Documents");
        assert_eq!(r.apply("Hallo Max Mustermann!"), "Hallo <user>!");
    }

    #[test]
    fn short_or_missing_user_is_not_replaced_as_word() {
        let r = Rules::new(None, Some("pc"));
        assert_eq!(r.apply("pc an"), "pc an");
        assert_eq!(r.apply("/home/pc/mods"), "/home/<user>/mods");
    }

    #[test]
    fn scrubs_old_log_files() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("beamng-mod-manager.log"), "Mods: /home/anna/mods\n").unwrap();
        std::fs::write(t.path().join("notiz.txt"), "/home/anna").unwrap();
        scrub_log_dir(t.path());
        assert_eq!(std::fs::read_to_string(t.path().join("beamng-mod-manager.log")).unwrap(), "Mods: /home/<user>/mods\n");
        assert_eq!(std::fs::read_to_string(t.path().join("notiz.txt")).unwrap(), "/home/anna");
    }
}
