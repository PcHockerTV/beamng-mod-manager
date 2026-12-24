# Changelog

**English** | [Deutsch](CHANGELOG.de.md)

All notable changes to BeamNG Mod Manager. Newest version first.
Format based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

## [0.7.0] – 2026-12-24

### Added
- **Mod info and categories:** the mod list shows each mod's category (vehicle, map, skin …), the author's alpha/beta label, title, author and version. "Details" (click the info line or "⋯") adds dates, rating, included vehicles and maps and the link to the mod page. Filter by category and status, sort by name, category, size or last update. Search now also finds titles and authors. Everything is read from the mod files, without any network request.
- **Browse repository** (prototype): search, filter and install mods from beamng.com right in the app, without the browser window. Tiles with category and download count, details with version, rating and screenshots. The data comes from the unofficial [BeamNG Mod Index API](https://github.com/Neon727/BeamNG-Mod-Index-API) by Neon727, the app says so before the first request. Images and mods still come directly from beamng.com, and downloads pass the same safety check as before. The built-in browser stays.
- **API key for "Browse repository"** (Settings, optional): with your own free key from the API's operator you get 120 instead of 15 requests per minute. Without one the app works as before and falls back to a shared key, if the build contains one, when the limit is reached.
- The main window and the mod browser remember their size, position and maximized state and reopen the way they were closed. On Linux with Wayland only size and maximized state are restored, because Wayland does not let apps place their own windows.

### Fixed
- Linux with Nvidia: closing the mod browser or the app should no longer make the system report a crash of "WebKitWebProcess". The crash happened in the graphics driver while the page process was cleaning up. The app now ends that process directly.
- Linux: downloads in the mod browser whose link does not end in .zip, .rar or .7z now go through the app and into the mods folder. Before, they silently ended up in the normal downloads folder.

### Security
- When a download in the mod browser does not come from beamng.com, the app asks before installing it. "Don't ask again" turns this off, the settings turn it back on. The warning about included programs is not affected.
- The app was reviewed for security issues before this release. Websites in the mod browser are now separated more strictly from the app, and the main window does not load foreign code (Content Security Policy).
- The safety check for mods recognizes more disguised programs and scripts. Files that cannot be checked are reported instead of skipped.
- Backups and file names from the web are checked more strictly, and simultaneous downloads no longer get in each other's way.
- When downloading from another server, only the origin's home page is sent along, no longer the exact address of the page.

## [0.6.1] – 2026-12-18

### Fixed
- WebGL list glass: an expanded entry under "Conflicts & problems" no longer shows a heavily distorted, shifted background. Large entries now get a narrow curved edge like the panels instead of the full glass-rod bend.

## [0.6.0] – 2026-12-18

### Added
- **Clean up** (Settings → "Clean up …"): deletes what the launcher's support tools would on Windows, which you can't reach on Linux because the game starts right away. Lists cache (`temp/`), user folders of old game versions, update backups and other folders next to `current/`, logs and crash dumps, the Steam shader cache (Proton only), parked profile mods and, if you really want, all mods. Each entry with its size and a checkbox. Only cache, old versions and logs are ticked by default. Works for all installations at once or for just one (Linux native or Proton). Deleting needs a second confirmation, is locked while BeamNG runs and can optionally go to the trash instead.

## [0.5.1] – 2026-12-15

### Fixed
- **Safety check: false alarm on `.bin` files.** Maps store raw data such as height or depth maps as `.bin`, which was reported as a program and quarantined. `.bin` is no longer judged by its extension. Real programs with that extension are still caught, because every file's header is checked for Windows (MZ) and Linux (ELF) programs.
- Unpacked mod folders (not zips) in "Conflicts & problems" are now also checked by file header, not just by extension, so a disguised program is found there as well.

## [0.5.0] – 2026-12-15

### Added
- **Settings:** "⚙ Settings" at the bottom left. The language switch moved there.
- **New designs:** "Dark" (new default) and "Clear glass" next to the old "Frosted" look. The glass refraction is pre-computed from the static background, so it looks the same in WebKitGTK (Linux) and WebView2 (Windows). Buttons, search field and tabs get it too. The choice is saved.
- **Glass in the mod list (Settings):** "Almost glass" lets the background show through with a light edge (default, practically free). "Real refraction (WebGL)" recalculates the bent edge of every visible entry while scrolling and falls back to almost glass if WebGL is not available.

### Changed
- **"Dark" with "Almost glass" is the default design.** Frosted and Clear glass can still be picked in Settings.
- The background in Dark and Clear glass has curved lines, so the refraction is actually visible. Buttons and list entries bend like a glass rod, large panels only get a narrow, soft edge.
- Selects no longer fall back to the white system look in WebKitGTK.
- New README screenshots in the dark design.

### Fixed
- **AppImage:** "Open mods folder", "Logs" and the VirusTotal lookup failed with `xdg-open … ExitStatus(1024)`. The AppImage passed its own library and data paths on to the file manager or browser, which then crashed. They are now started with a clean environment. The .rpm/.deb packages and Windows were not affected.

## [0.4.0] – 2026-12-15

### Added
- **Safety check for downloads:** mods containing programs or scripts for the operating system (.exe, .dll, .bat, .ps1 and the like, also when disguised as another file type) are no longer installed automatically. A warning shows what was found, with "Install anyway" or "Discard". Zips with paths that would escape the mods folder, and zip bombs, are always rejected.
- **Hints in "Conflicts & problems":** installed mods with programs, and Lua code using functions mods rarely need (os.execute, io.popen, ffi, obfuscated code, web addresses), are listed. The Lua hints are only hints and can be ignored.
- **VirusTotal lookup:** "⋯" → "Look up on VirusTotal" opens the search for the file's SHA-256 checksum in the browser. Nothing is uploaded. The checksum of every download is written to the log.
- The safety check only looks for obvious warning signs and is not a virus scanner. "Nothing found" does not mean "safe".

### Changed
- **Anonymous logs:** user name and user folders (`/home/<name>`, `/run/media/<name>`, `C:\Users\<name>` and so on) are removed from the log automatically, also from log files of older versions. The file can be attached to bug reports without checking it first.

## [0.3.0] – 2026-12-14

### Added
- **Profiles:** several mod sets per installation, e.g. a test profile next to the main one. Only the active profile's mods are in the mods folder, the others are parked next to it on the same drive (switching is instant). New mods go into the active profile, a mod can belong to several profiles ("⋯" → "Profiles …"). Each profile remembers which mods were enabled. Subscriptions from the in-game repository stay in every profile.
- **Problem detection:** the "Conflicts & problems" tab now also lists typical mistakes: damaged zips, zip inside a zip, one folder level too many, mods without loadable content, new vehicles without info.json or configuration, maps without main file or info.json, .rar/.7z archives and stray folders in the mods folder. Affected mods get a "Problem" tag in the list.
- **Ignore:** conflicts and problems you know are fine can be ignored and shown again later.
- **Log file:** the app logs its start, detected installations, downloads, installs, profile switches and every error. "Logs" at the bottom left opens the folder, so the file can be attached to a bug report.

## [0.2.1] – 2026-12-13

### Fixed
- Windows: "BeamNG repository" and "Other website" opened a white, frozen window that also locked up the app. The browser window is now created without blocking the main thread.

## [0.2.0] – 2026-12-13

### Added
- **English UI:** the app speaks English or German. It follows the system language by default and can be switched at the bottom left under "Language".
- **Other website:** instead of a fixed second store, "Other website" opens any address in the built-in browser. Downloads go straight into the mods folder as usual.
- **Bookmarks:** save pages with ☆ in the browser window or in the "Other website" dialog and open them from there.
- **Address field** in the browser window's bar.
- **Download history:** ⬇ in the browser bar and a box on the left in the app show what was downloaded in this session, what is still loading and what failed (with the reason). On a new error the list in the browser window opens by itself.

### Changed
- The fixed link to a third-party mod site has been removed. Mods already installed from there stay and are now listed as "Web".

### Fixed
- In the ⋯ menu, "Show in folder", "Copy to other installation" and "Delete" did nothing. The menu had forgotten the mod before the action ran.
- "Show in folder" opens the mod's folder and highlights the file (e.g. in Dolphin). If the file manager can't do that, it simply opens the folder.

## [0.1.1] – 2026-12-13

### Fixed
- Downloads from other sites and file hosters work again: the app saves direct file links (.zip, .rar, .7z) itself, because the built-in Linux browser can't do that reliably.
- Links that want to open a new tab or popup (external sites, hosters) now open in the same window.

### Changed
- "Unofficial fan project" notice in the app and README.
- Web requests identify themselves with name, version and repository link.
- Added the MIT license.

## [0.1.0] – 2026-12-13

First version.

### Added
- **Game detection:** finds BeamNG.drive automatically, native on Linux, via Steam/Proton (all Steam libraries, including Flatpak and Snap Steam) and on Windows. Additional folders can be added manually.
- **Manage mods:** enable and disable (via BeamNG's `db.json`, with a backup), delete to the trash, locked while the game is running.
- **Multi-select:** enable, disable or delete several mods at once.
- **Conflict detection:** shows mods that ship the same files. Readmes, licenses, preview images and OS files are ignored.
- **Find mods:** beamng.com and other sites in the built-in browser window with a navigation bar. Downloads go straight into the mods folder, zip-in-zip packages are unpacked.
- **Install target:** Linux native, Proton or both at once. Mods can be copied between installations.
- **Install a zip file** from disk.
- **Updates:** checks mods from beamng.com for new versions and updates them with one click.
- **Backup:** export all mods with their enabled state, source and display names, and restore them.
- **Rename:** custom display name per mod, the file stays unchanged (updates keep working).
- **Views:** list or tiles with preview images taken from the mods.
- **Open the mods folder** and show single mods in the file manager.
- "Liquid glass" UI, custom app icon.
- Installers: AppImage, .rpm, .deb (Linux) and setup/MSI (Windows), built with GitHub Actions.

[Unreleased]: https://github.com/PcHockerTV/beamng-mod-manager/compare/v0.7.0...HEAD
[0.7.0]: https://github.com/PcHockerTV/beamng-mod-manager/compare/v0.6.1...v0.7.0
[0.6.1]: https://github.com/PcHockerTV/beamng-mod-manager/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/PcHockerTV/beamng-mod-manager/compare/v0.5.1...v0.6.0
[0.5.1]: https://github.com/PcHockerTV/beamng-mod-manager/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/PcHockerTV/beamng-mod-manager/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/PcHockerTV/beamng-mod-manager/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/PcHockerTV/beamng-mod-manager/compare/v0.2.1...v0.3.0
[0.2.1]: https://github.com/PcHockerTV/beamng-mod-manager/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/PcHockerTV/beamng-mod-manager/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/PcHockerTV/beamng-mod-manager/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/PcHockerTV/beamng-mod-manager/releases/tag/v0.1.0
