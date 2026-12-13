# BeamNG Mod Manager

Mod Manager für BeamNG.drive. Linux zuerst, Windows auch. Tauri 2 (Rust) + SvelteKit, Oberfläche im Liquid-Glass-Look.

> **Inoffizielles Fan-Projekt.** Nicht mit der BeamNG GmbH verbunden und von ihr weder
> unterstützt noch geprüft. „BeamNG“ und „BeamNG.drive“ sind Marken der BeamNG GmbH.
> Die App verteilt keine Mods: Sie lädt nur herunter, was du selbst auf den Seiten anklickst.
> Rechte an den Mods liegen bei ihren Autoren.

AI notice: This project was created with AI assistance. Most of the code and documentation was written by Claude (Anthropic's AI model) under the direction of and reviewed by the maintainer. Please report anything that looks wrong.

Hinweis: Dieses Projekt wurde mit KI erstellt. Code und Doku sind größtenteils von Claude (KI-Modell von Anthropic) geschrieben, im Auftrag und unter Aufsicht des Maintainers. Ja, wirklich. Bitte Fehler melden, statt still zu leiden.

## Stand

- [x] Schritt 1: Spielerkennung, Mod-Liste (nur lesen), Glas-Oberfläche
- [x] Schritt 2: Aktivieren/Deaktivieren, Löschen (Papierkorb), Konflikterkennung, manuelle Ordnerwahl
- [x] Schritt 3: Installieren über eingebauten Browser (beamng.com oder eigene Adresse), Zip-Datei installieren, Updates für beamng.com-Mods
- [x] Extra: Backup (Export/Import), Installieren nach Linux/Proton/beide, Mods zwischen Installationen kopieren
- [x] Extra: Mod-Ordner öffnen, Anzeigenamen (Datei bleibt unverändert), Kachelansicht mit Vorschaubildern
- [x] Schritt 4: AppImage, .rpm, .deb und Windows-Installer per GitHub Actions
- [x] Extra: Oberfläche auf Deutsch und Englisch, Lesezeichen im eingebauten Browser

## Installieren

Fertige Pakete gibt's unter **Releases**:
- **Linux:** `.AppImage` (läuft überall: `chmod +x` und starten), `.rpm` für Fedora, `.deb` für Debian/Ubuntu
- **Windows:** `…-setup.exe`

Was sich in welcher Version geändert hat, steht im [CHANGELOG](CHANGELOG.md).


**Konflikte:** Zwei Mods, die dieselbe Datei (Groß-/Kleinschreibung egal) mitbringen. Dateien im
Wurzelverzeichnis eines Mods (`info.json`, Readmes) und `mod_info/` zählen nicht.

## Online-Quellen

- **Eingebauter Browser:** „BeamNG-Repo“ öffnet beamng.com in einem eigenen Fenster, „Andere Website“
  fragt nach einer Adresse oder einem Lesezeichen. Die Leiste im Fenster hat ein Adressfeld und ☆ zum
  Merken von Seiten (`<App-Daten>/bookmarks.json`). Jeder Download wird abgefangen, geprüft (muss eine
  Zip sein) und landet direkt im Mod-Ordner der links ausgewählten Installation. Zip-in-Zip-Pakete werden ausgepackt.
- **Download-Verlauf:** ⬇ in der Browserleiste (und links in der App) zeigt alle Downloads dieser Sitzung mit
  Status und Fehlergrund. Die Liste lebt nur im Speicher und ist nach dem Beenden weg.
  Nicht-Zips (.rar, .7z) werden abgelehnt.
- **Herkunft:** Die App merkt sich in `<App-Daten>/installed.json`, woher ein Mod kam.
- **Updates:** Für Mods von beamng.com wird die Mod-Seite abgefragt (`/resources/<id>/`) und die
  Versions-ID im Download-Link verglichen. Abos aus dem In-Game-Repo (`mods/repo/`) aktualisiert das
  Spiel selbst. Für andere Seiten gibt es keine verlässliche Versionsangabe, dort hilft „Seite öffnen“.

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

- Alle Seiten werden in einem echten Browserfenster angezeigt, inklusive Werbung.
- Andere Seiten und Datei-Hoster laufen ganz normal im Browser (Seiten, Wartezeiten, Werbung). Erst wenn du dort
  auf einen direkten Datei-Link (.zip/.rar/.7z) klickst, speichert die App diese Datei selbst, weil der
  eingebaute Linux-Browser das nicht zuverlässig kann. beamng.com-Downloadlinks lädt sie direkt.
- Eigene Abfragen (nur Update-Prüfung auf beamng.com) laufen mit Pause dazwischen und mit der Kennung
  `BeamNG-Mod-Manager/<version> (+https://github.com/PcHockerTV/beamng-mod-manager)`, damit Betreiber
  wissen, wer anfragt und wie sie uns erreichen.
- Es werden keine Logins, Captchas oder Bezahlschranken umgangen und keine Daten gesammelt.
- Bitte lade Mods nur dort, wo ihre Ersteller sie selbst veröffentlicht haben.

## Sprache

Die Oberfläche gibt es auf Deutsch und Englisch. Standard ist die Systemsprache, unten links unter
„Sprache“ / „Language“ lässt sie sich fest einstellen.

## Lizenz

MIT, siehe [LICENSE](LICENSE).
