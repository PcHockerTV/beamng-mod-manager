# BeamNG Mod Manager

**English** | [Deutsch](README.de.md)

A mod manager for BeamNG.drive. Linux first, Windows too. Built with Tauri 2 (Rust) and SvelteKit, with a "liquid glass" look.

> **Unofficial fan project.** Not affiliated with, endorsed or reviewed by BeamNG GmbH.
> "BeamNG" and "BeamNG.drive" are trademarks of BeamNG GmbH.
> The app does not distribute mods: it only downloads what you click on yourself.
> All rights to the mods belong to their authors.

AI notice: This project was created with AI assistance. Most of the code and documentation was written by Claude (Anthropic's AI model) under the direction of and reviewed by the maintainer. Please report anything that looks wrong.

## Screenshots

| List | Tiles with previews |
|---|---|
| ![Mod list](docs/screenshots/en-list.jpg) | ![Tile view](docs/screenshots/en-tiles.jpg) |
| **Conflicts** | **Downloads this session** |
| ![Conflicts](docs/screenshots/en-conflicts.jpg) | ![Download history](docs/screenshots/en-downloads.jpg) |

| **"Other website" with bookmarks** | **Settings: language and design** |
| ![Open another website](docs/screenshots/website-en.jpg) | ![Settings](docs/screenshots/en-settings.jpg) |

<sub>Screenshots are from demo mode, mods and paths are sample data.</sub>

## Features

- **Game detection:** finds BeamNG.drive automatically, native on Linux, via Steam/Proton and on Windows. You can add your own folders too.
- **Manage mods:** enable, disable and delete (to the trash), several at once. Locked while the game is running.
- **Mod info and categories:** category, alpha/beta label, version and author right in the list, more under "Details". Filter by category and status, sort by name, category, size or last update.
- **Conflicts & problems:** shows mods that ship the same files and detects typical mistakes (broken zips, wrong folder structure, incomplete vehicles or maps). Anything that is fine can be ignored.
- **Profiles:** several mod sets per installation, e.g. a test profile. Switching only moves files, nothing is copied.
- **Find mods:** beamng.com or any address in the built-in browser, downloads go straight into the mods folder. Bookmarks and download history included.
- **Browse repository:** search and install mods from beamng.com right in the app, without a browser window (data from an unofficial community API, see below).
- **Updates** for mods from beamng.com, **install a zip file** from disk.
- **Install target:** Linux native, Proton or both. Mods can be copied between installations.
- **Safety check:** mods with programs or scripts for the operating system are not installed without asking (no virus scanner, see below).
- **Clean up:** delete cache, old version folders, update backups and logs (optionally all mods), per installation or for all, with a checklist and sizes.
- **Backup:** export all mods including their enabled state, and restore them.
- **Display names**, **list or tiles** with preview images, UI in **English and German**.
- **Settings:** language and design (dark by default, clear glass and the old frosted look are available too).

## Roadmap

Planned next, no fixed dates:

- [x] **Settings page:** "⚙ Settings" at the bottom left, with language and design. More options will follow.
- [ ] **Designs:** "Dark" is the default now. "Clear glass", "Frosted" and the two list variants stay available for comparison for the time being.
- [x] **Mod categories:** the mod list shows whether a mod is a vehicle, a map or something else, and can be filtered and sorted by it.
- [x] **Remember window size:** the app opens at the size and position it was last closed with (position not on Wayland).
- [ ] **BeamMP (idea, needs research):** check whether and how BeamMP can be supported: managing server mods and plugins (Lua resources), up to setting up a complete server with compatible mods.

Ideas and bug reports are welcome as issues.

## Install

Ready-made packages are under **Releases**:
- **Linux:** `.AppImage` (runs everywhere: `chmod +x` and start it), `.rpm` for Fedora, `.deb` for Debian/Ubuntu
- **Windows:** `…-setup.exe`

What changed in which version is in the [CHANGELOG](CHANGELOG.md).

**Conflicts:** two mods that ship the same file (case-insensitive). Files in a mod's root folder
(`info.json`, readmes), `mod_info/`, documentation and preview images do not count.

## Online sources

- **Browse repository (in the app):** search, categories and sorting come from the unofficial
  [BeamNG Mod Index API](https://github.com/Neon727/BeamNG-Mod-Index-API) by Neon727 (`beamng-api.neondoesstuff.com`).
  Its operator sees your IP address and search terms, so nothing is requested before you agree once. Answers are kept
  in memory for an hour and the app stays below the API's limit of 15 requests per minute and IP address. If you need more,
  get a free key from the operator and enter it under Settings (120 per minute). It is stored only on your computer
  (`<app data>/index-api-key`, unencrypted), is sent only to that API and never written to the log. Release builds can also contain a shared
  key that is only used when the anonymous limit is reached. Images and mod files are loaded directly from beamng.com. "All" hides the roughly 21,000 Automation exports, they have their own category.
- **Built-in browser:** "BeamNG repository" opens beamng.com in its own window, "Other website" asks for
  an address or a bookmark. The bar in that window has an address field and ☆ to bookmark pages
  (`<app data>/bookmarks.json`). Every download is intercepted, checked (must be a zip) and goes straight
  into the mods folder of the installation selected on the left. Zip-in-zip packages are unpacked,
  non-zips (.rar, .7z) are rejected.
- **Download history:** ⬇ in the browser bar (and on the left in the app) lists all downloads of this session
  with their status and the reason for any failure. The list lives in memory only and is gone after quitting.
- **Source:** the app remembers in `<app data>/installed.json` where a mod came from.
- **Updates:** for mods from beamng.com the mod page (`/resources/<id>/`) is queried and the version ID in
  the download link is compared. Subscriptions from the in-game repository (`mods/repo/`) are updated by
  the game itself. Other sites have no reliable version info, use "Open page" there.

## Profiles

Each installation has a main profile and as many extra profiles as you like (sidebar: "Profile", ⚙ to manage).
Only the active profile's mods are in `mods/`. The others are parked in `BeamNG.drive/bmm-profiles/<user folder>/`,
next to the user folder and therefore on the same drive, so switching just moves files. A mod can belong to several
profiles ("⋯" → "Profiles …"), each profile remembers which mods were enabled. New mods always go into the active
profile. Subscriptions from the in-game repository (`mods/repo/`) are managed by the game and stay in every profile.
Deleting a profile moves mods that only belonged to it to the trash. Backups cover the active profile.

## Problem detection

Besides conflicts, the "Conflicts & problems" tab lists typical mistakes, found by looking at the files only:
damaged zips, zip inside a zip, one folder level too many (`mymod/vehicles/…`), mods without loadable content,
new vehicles (with a main part) without `info.json` or without a configuration (`.pc`), maps with terrain but without
`main.level.json`/`.mis` or without `info.json`, `.rar`/`.7z` files and stray folders in `mods/`. Parts and
configuration packs for existing vehicles and add-ons for existing maps are not flagged. Conflicts and problems
can be ignored and shown again (`<app data>/ignored.json`).

## Clean up

On Windows the BeamNG launcher can clear the cache, on Linux the game starts straight away and you never
see it. "⚙ Settings → Clean up …" lists what can go, with size and a checkbox per entry:

| Entry | Where | Ticked by default |
|---|---|---|
| Cache | `current/temp/` (and old `cache*` folders) | yes |
| Old version folders | `BeamNG.drive/0.xx/` next to `current/`, and the older `…/BeamNG.drive/0.xx/` layout | yes |
| Logs & crash reports | `*.log`, `*.dmp` in the user folder | yes |
| Shader cache (Proton only) | `steamapps/shadercache/284160/` | no |
| Backups & other folders | `current/backup/` and unknown folders next to `current/` (e.g. update backups) | no |
| Parked profile mods | `BeamNG.drive/bmm-profiles/current/` | no |
| All mods | the whole `mods/` folder | no |

Choose "All" or a single installation (Linux native / Proton). Settings, vehicle configs, replays and
screenshots are never touched, and neither is any detected user folder. Deleting asks a second time,
is locked while BeamNG runs and deletes for good unless you tick "move to trash".

## Backup

"Backup" saves the whole mods folder of the selected installation (zips, unpacked mods, repository
subscriptions, `db.json`) plus the source data into one `.zip`, uncompressed because mods are already
packed. Restoring replaces mods with the same name (old ones go to the trash), takes the enabled state
from the backup and keeps everything else. Restoring is locked while BeamNG is running.

## Mod info and categories

Everything comes from the mod files themselves, the app makes no network requests for it.

- **Mods from the BeamNG repository** contain `mod_info/<ID>/info.json`. It provides title, author, version, category, dates, rating
  and the author's label (Alpha, Beta, Experimental, Outdated). Dates and rating are as of when that version was packed.
- **All other mods:** the category is detected from the content and marked as such in the details (e.g. an own map in `levels/`,
  an own vehicle with `info.json` and `.jbeam`, only paint designs = skin). Anything that can't be assigned is listed under "Other".
- **Status:** besides the repository label, only a clear "Alpha", "Beta", "WIP" etc. in the version number counts. The repository has no
  "Release" label, so the app only says that the author set no alpha or beta label.

## Display names and previews

- **Rename** (double-click the name or use the "⋯" menu) only changes the name inside the app
  (`<app data>/aliases.json`). The file stays as it is, so `db.json`, updates and conflict detection keep working.
- **Preview images** come from the mod itself, in this order: `mod_info/*/icon.*`, `vehicles/<car>/default.*`,
  map previews, images named "preview"/"thumb", configuration images. Mods from beamng.com without their
  own image use the icon of their mod page. Cache: `<app cache>/thumbs`.

## How the app treats websites

- All sites are shown in a real browser window, ads included.
- Other sites and file hosters work like in any browser (pages, wait times, ads). Only when you click a
  direct file link (.zip/.rar/.7z) there does the app save that file itself, because the built-in Linux
  browser cannot do that reliably. beamng.com download links are fetched directly.
- The app's own requests (update check and installs on beamng.com, the mod index) identify themselves as
  `BeamNG-Mod-Manager/<version> (+https://github.com/PcHockerTV/beamng-mod-manager)`, so site operators
  know who is asking and how to reach us.
- No logins, captchas or paywalls are bypassed, and no data is collected.
- Please only download mods where their creators published them.

## Safety check

**This is not a virus scanner.** The app only looks for obvious warning signs, "nothing found" does not mean "safe".
Download mods only from their creators' own pages.

- **Other websites:** when a download in the mod browser does not come from beamng.com, the app asks before installing it.
  "Don't ask again" or the settings turn this off.
- **Before installing:** mods containing programs or scripts for the operating system (.exe, .dll, .bat, .ps1, .sh …,
  also when disguised by file type) are not installed automatically. You get a warning and decide: "Install anyway" or "Discard".
  Zips with paths that would escape the mods folder, and zip bombs, are always rejected.
- **Installed mods:** "Conflicts & problems" lists mods with such files, plus hints for Lua code using functions mods rarely
  need (`os.execute`, `io.popen`, `ffi`, obfuscated code, web addresses). Those can be legitimate and can be ignored.
- **VirusTotal:** "⋯" → "Look up on VirusTotal" opens the search for the file's SHA-256 checksum. Nothing is uploaded.
  The checksum of every download is also in the log.

## Logs and bug reports

The app writes a log file (`beamng-mod-manager.log`, max. 2 MB, the last 3 files are kept): start and version,
detected installations, downloads, installs, profile switches and every error. "Logs" at the bottom left opens the folder.
Please attach the file to bug reports. Your user name and home folder are removed automatically before anything is written
(`/home/<name>` → `~`, `C:\Users\<name>` → `%USERPROFILE%`, other user folders and the bare user name → `<user>`),
also from log files of older versions on the next start.
Locations: Linux `~/.local/share/dev.pchocker.beamngmm/logs/`, Windows `%LOCALAPPDATA%\dev.pchocker.beamngmm\logs\`.

## Language and design

The UI is available in English and German. It follows the system language by default; you can pick one
under "⚙ Settings" at the bottom left.

The design is chosen there too. "Dark" is the default, "Clear glass" and "Frosted" (the look up to 0.4) can be picked.
In Dark and Clear glass
the refraction at the glass edges is not calculated live by the browser engine (WebKitGTK on Linux can't
do that), it is computed once per window size from the static background and baked into an image.
That way it looks the same on Linux and Windows. Buttons get the baked-in refraction too. The mod list scrolls, so it offers two variants
under Settings: "Almost glass" (background shows through, no bent edge) and "Real refraction (WebGL)", which
recalculates the edge on every scroll frame. Choice and language are saved.

## License

MIT, see [LICENSE](LICENSE).
