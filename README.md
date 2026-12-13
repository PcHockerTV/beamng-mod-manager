# BeamNG Mod Manager

Mod Manager für BeamNG.drive. Linux zuerst, Windows auch. Tauri 2 (Rust) + SvelteKit, Oberfläche im Liquid-Glass-Look.

> **Inoffizielles Fan-Projekt.** Nicht mit der BeamNG GmbH oder Modland verbunden und von ihnen weder
> unterstützt noch geprüft. „BeamNG“ und „BeamNG.drive“ sind Marken der BeamNG GmbH.
> Die App verteilt keine Mods: Sie lädt nur herunter, was du selbst auf den Seiten anklickst.
> Rechte an den Mods liegen bei ihren Autoren.

## Stand

- [x] Schritt 1: Spielerkennung, Mod-Liste (nur lesen), Glas-Oberfläche
- [x] Schritt 2: Aktivieren/Deaktivieren, Löschen (Papierkorb), Konflikterkennung, manuelle Ordnerwahl
- [x] Schritt 3: Installieren über eingebauten Browser (beamng.com, Modland), Zip-Datei installieren, Updates für beamng.com-Mods
- [x] Extra: Backup (Export/Import), Installieren nach Linux/Proton/beide, Mods zwischen Installationen kopieren
- [x] Extra: Mod-Ordner öffnen, Anzeigenamen (Datei bleibt unverändert), Kachelansicht mit Vorschaubildern
- [x] Schritt 4: AppImage, .rpm, .deb und Windows-Installer per GitHub Actions

## Installieren

Fertige Pakete gibt's unter **Releases**:
- **Linux:** `.AppImage` (läuft überall: `chmod +x` und starten), `.rpm` für Fedora, `.deb` für Debian/Ubuntu
- **Windows:** `…-setup.exe`

## Neue Version veröffentlichen

Version in `package.json`, `src-tauri/Cargo.toml` und `src-tauri/tauri.conf.json` hochzählen, committen,
dann `git tag v0.2.0 && git push --tags`. GitHub baut die Installer und hängt sie an ein Release.

## Entwickeln

Voraussetzungen: Rust, Node 20+, unter Linux die [Tauri-Systempakete](https://v2.tauri.app/start/prerequisites/)
(Debian/Ubuntu: `libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libssl-dev`).

```sh
npm install
npm run tauri dev        # App starten
cd src-tauri && cargo test
```

`npm run dev` allein zeigt die Oberfläche im Browser mit Beispieldaten.

## Recherche-Notizen

**User-Ordner (dort liegt `mods/`):**

| Variante | Pfad |
|---|---|
| Linux nativ | `~/.local/share/BeamNG/BeamNG.drive/current` |
| Proton | `<Steam-Bibliothek>/steamapps/compatdata/284160/pfx/drive_c/users/steamuser/AppData/Local/BeamNG/BeamNG.drive/current` |
| Windows | `%LOCALAPPDATA%\BeamNG\BeamNG.drive\current` |
| Altes Layout | `.../BeamNG.drive/<version>` statt `current` |

Steam-App-ID 284160. Steam-Bibliotheken stehen in `steamapps/libraryfolders.vdf`
(gesucht in `~/.local/share/Steam`, `~/.steam`, Flatpak- und Snap-Steam; unter Windows über die Registry).

**`mods/db.json`:** wird vom Spiel gepflegt. `mods.<name>.active` steuert, ob ein Mod geladen wird.
Repo-Abos liegen in `mods/repo/`, Handinstalliertes direkt in `mods/`, entpackte Mods in `mods/unpacked/`.
Änderungen sollten nur bei geschlossenem Spiel passieren, sonst überschreibt BeamNG sie. Die App sperrt
deshalb alle Änderungen, solange ein `BeamNG.drive*`-Prozess läuft, und legt vor jedem Schreiben
`db.json.bak` an.

**Konflikte:** Zwei Mods, die dieselbe Datei (Groß-/Kleinschreibung egal) mitbringen. Dateien im
Wurzelverzeichnis eines Mods (`info.json`, Readmes) und `mod_info/` zählen nicht.

**Offizielles Repo:** keine öffentliche API. Das Spiel nutzt intern `api.beamng.com` mit einem Token,
das die Engine erzeugt. Mod-Seiten haben die Form `beamng.com/resources/<slug>.<id>/`; Downloads gehen
dort über die Webseite. Die Nutzungsbedingungen erlauben nur persönliche, nicht-kommerzielle Nutzung
und sagen nichts explizit zu Tools/Scraping. Also: höflich, mit Rate-Limit, und vor einer
Veröffentlichung bei BeamNG nachfragen.

**Modland:** keine API, kein RSS. Downloads liegen bei externen Hostern (z.B. Modsfire), also
Seite parsen und Hoster-Link folgen. Fragil: jede Layout-Änderung kann das brechen.

## Online-Quellen (Schritt 3)

- **Eingebauter Browser:** „Mods finden“ öffnet beamng.com bzw. Modland in einem eigenen Fenster.
  Jeder Download wird abgefangen, geprüft (muss eine Zip sein) und landet direkt im Mod-Ordner der
  links ausgewählten Installation. Zip-in-Zip-Pakete (häufig bei Modland) werden ausgepackt.
  Nicht-Zips (.rar, .7z) werden abgelehnt.
- **Herkunft:** Die App merkt sich in `<App-Daten>/installed.json`, woher ein Mod kam.
- **Updates:** Für Mods von beamng.com wird die Mod-Seite abgefragt (`/resources/<id>/`) und die
  Versions-ID im Download-Link verglichen. Abos aus dem In-Game-Repo (`mods/repo/`) aktualisiert das
  Spiel selbst. Für Modland gibt es keine verlässliche Versionsangabe, dort hilft „Seite öffnen“.

## Backup

„Backup“ sichert den kompletten Mod-Ordner der gewählten Installation (Zips, entpackte Mods,
Repo-Abos, `db.json`) plus die Herkunftsdaten in eine `.zip`. Ohne Kompression, weil Mods schon
gepackt sind. Beim Import werden gleichnamige Mods ersetzt (alte in den Papierkorb), der Aktiv-Status
aus dem Backup übernommen und alles andere behalten. Import ist gesperrt, solange BeamNG läuft.

## Anzeigenamen und Vorschaubilder

- **Umbenennen** (Doppelklick auf den Namen oder Menü „⋯“) ändert nur den Namen in der App
  (`<App-Daten>/aliases.json`). Die Datei bleibt, damit `db.json`, Updates und Konfliktsuche weiter passen.
- **Vorschaubilder** kommen aus dem Mod selbst, in dieser Reihenfolge: `mod_info/*/icon.*`,
  `vehicles/<auto>/default.*`, Karten-Previews, Bilder mit „preview“/„thumb“, Konfigurationsbilder.
  Für Mods von beamng.com ohne eigenes Bild wird das Icon der Mod-Seite genommen. Cache: `<App-Cache>/thumbs`.

## Umgang mit den Webseiten

- beamng.com und Modland werden in einem echten Browserfenster angezeigt, inklusive Werbung.
- Modland und Datei-Hoster laufen ganz normal im Browser (Seiten, Wartezeiten, Werbung). Erst wenn du dort
  auf einen direkten Datei-Link (.zip/.rar/.7z) klickst, speichert die App diese Datei selbst, weil der
  eingebaute Linux-Browser das nicht zuverlässig kann. beamng.com-Downloadlinks lädt sie direkt.
- Eigene Abfragen (nur Update-Prüfung auf beamng.com) laufen mit Pause dazwischen und mit der Kennung
  `BeamNG-Mod-Manager/<version> (+https://github.com/PcHockerTV/beamng-mod-manager)`, damit Betreiber
  wissen, wer anfragt und wie sie uns erreichen.
- Es werden keine Logins, Captchas oder Bezahlschranken umgangen und keine Daten gesammelt.

## Lizenz

MIT, siehe [LICENSE](LICENSE).
