//! Automatische Erkennung von BeamNG.drive-Installationen und User-Ordnern.
//!
//! Unterstützt:
//! - Linux nativ (`~/.local/share/BeamNG/BeamNG.drive/current`)
//! - Linux über Steam/Proton (`compatdata/284160/pfx/.../AppData/Local/BeamNG/...`)
//! - Windows (`%LOCALAPPDATA%\BeamNG\BeamNG.drive\current`)
//! - Alte Layouts mit Versionsordnern (`BeamNG.drive/0.30` usw.)

use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

pub const STEAM_APP_ID: &str = "284160";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum InstallKind {
    Native,
    Proton,
    Windows,
    /// Von Hand ausgewählter Ordner
    Custom,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInstall {
    pub kind: InstallKind,
    /// Ordner mit Spieldateien (falls über Steam gefunden)
    pub game_dir: Option<PathBuf>,
    /// Aktiver User-Ordner (enthält `mods/`)
    pub user_folder: PathBuf,
    pub mods_folder: PathBuf,
    pub mods_folder_exists: bool,
}

impl GameInstall {
    pub fn new(kind: InstallKind, game_dir: Option<PathBuf>, user_folder: PathBuf) -> Self {
        let mods_folder = user_folder.join("mods");
        let mods_folder_exists = mods_folder.is_dir();
        Self { kind, game_dir, user_folder, mods_folder, mods_folder_exists }
    }
}

/// Liest alle Bibliothekspfade aus einer `libraryfolders.vdf`.
pub fn parse_library_folders(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.split('"').collect();
            // Zeile: \t\t"path"\t\t"/home/x/SteamLibrary"
            if parts.len() >= 5 && parts[1].eq_ignore_ascii_case("path") {
                Some(PathBuf::from(parts[3].replace("\\\\", "\\")))
            } else {
                None
            }
        })
        .collect()
}

/// Im BeamNG-Basisordner (`.../BeamNG.drive`) den aktiven User-Ordner finden:
/// bevorzugt `current/`, sonst der höchste Versionsordner (altes Layout).
pub fn resolve_user_folder(base: &Path) -> Option<PathBuf> {
    if !base.is_dir() {
        return None;
    }
    let current = base.join("current");
    if current.is_dir() {
        return Some(current);
    }
    let mut versions: Vec<(Vec<u32>, PathBuf)> = fs::read_dir(base)
        .ok()?
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let nums: Option<Vec<u32>> = name.split('.').map(|p| p.parse().ok()).collect();
            nums.filter(|n| n.len() >= 2).map(|n| (n, e.path()))
        })
        .collect();
    versions.sort();
    versions.pop().map(|(_, p)| p)
}

/// Kandidaten für Steam-Wurzelordner auf diesem System.
fn steam_roots(home: &Path) -> Vec<PathBuf> {
    let mut roots = vec![];
    if cfg!(windows) {
        #[cfg(windows)]
        if let Some(p) = windows_steam_path() {
            roots.push(p);
        }
        roots.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
    } else {
        roots.push(home.join(".local/share/Steam"));
        roots.push(home.join(".steam/steam"));
        roots.push(home.join(".steam/root"));
        // Flatpak-Steam
        roots.push(home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"));
        // Snap-Steam
        roots.push(home.join("snap/steam/common/.local/share/Steam"));
    }
    roots
}

#[cfg(windows)]
fn windows_steam_path() -> Option<PathBuf> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Valve\Steam").ok()?;
    let path: String = key.get_value("SteamPath").ok()?;
    Some(PathBuf::from(path))
}

/// Alle Steam-Bibliotheken (dedupliziert, kanonisch).
pub fn steam_libraries(home: &Path) -> Vec<PathBuf> {
    let mut libs: Vec<PathBuf> = vec![];
    for root in steam_roots(home) {
        let vdf = root.join("steamapps/libraryfolders.vdf");
        let mut found = fs::read_to_string(&vdf).map(|s| parse_library_folders(&s)).unwrap_or_default();
        if root.join("steamapps").is_dir() {
            found.push(root.clone());
        }
        for lib in found {
            let canon = fs::canonicalize(&lib).unwrap_or(lib);
            if canon.join("steamapps").is_dir() && !libs.contains(&canon) {
                libs.push(canon);
            }
        }
    }
    libs
}

/// Erkennt alle Installationen. Die Basisordner sind injizierbar für Tests.
/// `data_home`: `$XDG_DATA_HOME` bzw. `~/.local/share` (Linux),
/// `local_app_data`: `%LOCALAPPDATA%` (Windows).
pub fn detect_with(home: &Path, data_home: &Path, local_app_data: Option<&Path>) -> Vec<GameInstall> {
    let mut out: Vec<GameInstall> = vec![];
    let mut push = |gi: GameInstall| {
        if !out.iter().any(|o| o.user_folder == gi.user_folder) {
            out.push(gi);
        }
    };

    // Spielordner über Steam suchen
    let mut game_dirs: Vec<(PathBuf, PathBuf)> = vec![]; // (library, game_dir)
    for lib in steam_libraries(home) {
        let manifest = lib.join(format!("steamapps/appmanifest_{STEAM_APP_ID}.acf"));
        let game_dir = lib.join("steamapps/common/BeamNG.drive");
        if manifest.is_file() || game_dir.is_dir() {
            game_dirs.push((lib, game_dir));
        }
    }
    let first_game_dir = game_dirs.first().map(|(_, g)| g.clone());

    if cfg!(windows) {
        if let Some(lad) = local_app_data {
            for base in [lad.join("BeamNG/BeamNG.drive"), lad.join("BeamNG.drive")] {
                if let Some(uf) = resolve_user_folder(&base) {
                    push(GameInstall::new(InstallKind::Windows, first_game_dir.clone(), uf));
                }
            }
        }
        return out;
    }

    // Linux nativ
    for base in [data_home.join("BeamNG/BeamNG.drive"), data_home.join("BeamNG.drive")] {
        if let Some(uf) = resolve_user_folder(&base) {
            push(GameInstall::new(InstallKind::Native, first_game_dir.clone(), uf));
        }
    }

    // Proton: User-Ordner im Wine-Prefix der jeweiligen Bibliothek
    for (lib, game_dir) in &game_dirs {
        let local = lib.join(format!(
            "steamapps/compatdata/{STEAM_APP_ID}/pfx/drive_c/users/steamuser/AppData/Local"
        ));
        for base in [local.join("BeamNG/BeamNG.drive"), local.join("BeamNG.drive")] {
            if let Some(uf) = resolve_user_folder(&base) {
                push(GameInstall::new(InstallKind::Proton, Some(game_dir.clone()), uf));
            }
        }
    }
    out
}

fn dirs_home() -> Option<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from)
}

/// Erkennung mit den echten Pfaden des Systems.
pub fn detect() -> Vec<GameInstall> {
    let Some(home) = dirs_home() else { return vec![] };
    let lad = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"));
    detect_with(&home, &data_home, lad.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{create_dir_all, write};

    #[test]
    fn parses_libraryfolders_vdf() {
        let vdf = r#""libraryfolders"
{
	"0"
	{
		"path"		"/home/u/.local/share/Steam"
		"label"		""
	}
	"1"
	{
		"path"		"/mnt/games/SteamLibrary"
	}
}"#;
        assert_eq!(
            parse_library_folders(vdf),
            vec![PathBuf::from("/home/u/.local/share/Steam"), PathBuf::from("/mnt/games/SteamLibrary")]
        );
    }

    #[test]
    fn windows_paths_in_vdf_are_unescaped() {
        let vdf = "\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"";
        assert_eq!(parse_library_folders(vdf), vec![PathBuf::from("D:\\SteamLibrary")]);
    }

    #[test]
    fn resolves_current_then_highest_version() {
        let t = tempfile::tempdir().unwrap();
        let base = t.path().join("BeamNG.drive");
        create_dir_all(base.join("0.9")).unwrap();
        create_dir_all(base.join("0.30")).unwrap();
        create_dir_all(base.join("backup")).unwrap();
        assert_eq!(resolve_user_folder(&base), Some(base.join("0.30")));
        create_dir_all(base.join("current")).unwrap();
        assert_eq!(resolve_user_folder(&base), Some(base.join("current")));
    }

    #[cfg(not(windows))]
    #[test]
    fn detects_native_and_proton() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        // natives Spiel
        create_dir_all(home.join(".local/share/BeamNG/BeamNG.drive/current/mods")).unwrap();
        // Steam mit zweiter Bibliothek + Proton-Prefix
        let steam = home.join(".local/share/Steam");
        let lib2 = home.join("games/SteamLibrary");
        create_dir_all(steam.join("steamapps")).unwrap();
        create_dir_all(lib2.join("steamapps/common/BeamNG.drive")).unwrap();
        write(
            steam.join("steamapps/libraryfolders.vdf"),
            format!("\"libraryfolders\"\n{{\n\"1\"\n{{\n\t\"path\"\t\t\"{}\"\n}}\n}}", lib2.display()),
        )
        .unwrap();
        write(lib2.join("steamapps/appmanifest_284160.acf"), "").unwrap();
        create_dir_all(lib2.join(
            "steamapps/compatdata/284160/pfx/drive_c/users/steamuser/AppData/Local/BeamNG/BeamNG.drive/current",
        ))
        .unwrap();

        let found = detect_with(home, &home.join(".local/share"), None);
        let kinds: Vec<_> = found.iter().map(|g| g.kind.clone()).collect();
        assert_eq!(kinds, vec![InstallKind::Native, InstallKind::Proton]);
        assert!(found[0].mods_folder_exists);
        assert!(!found[1].mods_folder_exists);
        let lib2c = fs::canonicalize(&lib2).unwrap();
        assert_eq!(found[1].game_dir.as_deref(), Some(lib2c.join("steamapps/common/BeamNG.drive").as_path()));
    }
}
