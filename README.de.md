# BeamNG Mod Manager

[English](README.md) | **Deutsch**

Mod Manager für BeamNG.drive. Linux zuerst, Windows auch. Tauri 2 (Rust) + SvelteKit, Oberfläche im Liquid-Glass-Look.

> **Inoffizielles Fan-Projekt.** Nicht mit der BeamNG GmbH verbunden und von ihr weder
> unterstützt noch geprüft. „BeamNG“ und „BeamNG.drive“ sind Marken der BeamNG GmbH.
> Die App verteilt keine Mods: Sie lädt nur herunter, was du selbst auf den Seiten anklickst.
> Rechte an den Mods liegen bei ihren Autoren.

Hinweis: Dieses Projekt wurde mit KI erstellt. Code und Doku sind größtenteils von Claude (KI-Modell von Anthropic) geschrieben, im Auftrag und unter Aufsicht des Maintainers. Ja, wirklich. Bitte Fehler melden, statt still zu leiden.

## Screenshots

| Liste | Kacheln mit Vorschaubildern |
|---|---|
| ![Mod-Liste](docs/screenshots/liste.jpg) | ![Kachelansicht](docs/screenshots/kacheln.jpg) |
| **Konflikte** | **Downloads dieser Sitzung** |
| ![Konflikte](docs/screenshots/konflikte.jpg) | ![Download-Verlauf](docs/screenshots/downloads.jpg) |

| **„Andere Website“ mit Lesezeichen (englische Oberfläche)** | **Einstellungen: Sprache und Design** |
| ![Andere Website öffnen](docs/screenshots/website-en.jpg) | ![Einstellungen](docs/screenshots/einstellungen.jpg) |

<sub>Die Bilder stammen aus dem Demo-Modus, Mods und Pfade sind Beispieldaten.</sub>

## Funktionen

- **Spielerkennung:** findet BeamNG.drive automatisch, nativ unter Linux, über Steam/Proton und unter Windows. Eigene Ordner lassen sich dazu auswählen.
- **Mods verwalten:** aktivieren und deaktivieren, löschen (Papierkorb), mehrere auf einmal. Gesperrt, solange das Spiel läuft.
- **Mod-Infos und Kategorien:** Kategorie, Alpha/Beta-Hinweis, Version und Autor direkt in der Liste, mehr unter „Details“. Filtern nach Kategorie und Status, sortieren nach Name, Kategorie, Größe oder letztem Update.
- **Konflikte & Probleme:** zeigt Mods, die dieselben Dateien mitbringen, und erkennt typische Fehler (kaputte Zips, falsche Ordnerstruktur, unvollständige Autos oder Karten). Was in Ordnung ist, lässt sich ignorieren.
- **Profile:** mehrere Mod-Zusammenstellungen pro Installation, z. B. ein Testprofil. Beim Wechseln wird nur verschoben, nichts kopiert.
- **Mods finden:** beamng.com oder eine eigene Adresse im eingebauten Browser, Downloads landen direkt im Mod-Ordner. Lesezeichen und Download-Verlauf inklusive.
- **Repo durchsuchen:** Mods von beamng.com direkt in der App suchen und installieren, ohne Browserfenster (Daten aus einer inoffiziellen Community-API, siehe unten).
- **Updates** für Mods von beamng.com, **Zip-Datei installieren** von der Festplatte.
- **Installationsziel:** Linux nativ, Proton oder beide. Mods lassen sich zwischen Installationen kopieren.
- **Sicherheitsprüfung:** Mods mit Programmen oder Skripten fürs Betriebssystem werden nicht ohne Nachfrage installiert (kein Virenscanner, siehe unten).
- **Aufräumen:** Cache, alte Versionsordner, Update-Backups und Logs löschen (auf Wunsch alle Mods), pro Installation oder für alle, mit Häkchenliste und Größen.
- **Backup:** alle Mods samt Aktiv-Status exportieren und wieder einspielen.
- **Anzeigenamen**, **Liste oder Kacheln** mit Vorschaubildern, Oberfläche auf **Deutsch und Englisch**.
- **Einstellungen:** Sprache und Design (Standard Dunkel, dazu Klarglas und das alte Milchglas).

## Ziele

Was als Nächstes geplant ist, ohne festes Datum:

- [x] **Einstellungsseite:** „⚙ Einstellungen“ unten links, mit Sprache und Design. Weitere Optionen kommen dazu.
- [ ] **Designs:** „Dunkel“ ist jetzt Standard. „Klarglas“, „Milchglas“ und die beiden Listen-Varianten bleiben vorerst zum Vergleichen drin.
- [x] **Mod-Kategorien:** Die Mod-Liste zeigt, ob ein Mod ein Fahrzeug, eine Karte oder etwas anderes ist, und lässt sich danach filtern und sortieren.
- [x] **Fenstergröße merken:** Die App öffnet sich in Größe und Position, in der sie zuletzt geschlossen wurde (Position nicht unter Wayland).
- [ ] **BeamMP (Idee, erst prüfen):** schauen, ob und wie sich BeamMP unterstützen lässt: Server-Mods und Plugins (Lua-Ressourcen) verwalten, bis hin zur kompletten Server-Einrichtung mit passenden Mods.

Ideen und Fehlerberichte gern als Issue.

## Installieren

Fertige Pakete gibt's unter **Releases**:
- **Linux:** `.AppImage` (läuft überall: `chmod +x` und starten), `.rpm` für Fedora, `.deb` für Debian/Ubuntu
- **Windows:** `…-setup.exe`

Was sich in welcher Version geändert hat, steht im [CHANGELOG](CHANGELOG.de.md).


**Konflikte:** Zwei Mods, die dieselbe Datei (Groß-/Kleinschreibung egal) mitbringen. Dateien im
Wurzelverzeichnis eines Mods (`info.json`, Readmes) und `mod_info/` zählen nicht.

## Online-Quellen

- **Repo durchsuchen (in der App):** Suche, Kategorien und Sortierung kommen aus der inoffiziellen
  [BeamNG Mod Index API](https://github.com/Neon727/BeamNG-Mod-Index-API) von Neon727 (`beamng-api.neondoesstuff.com`).
  Der Betreiber sieht deine IP-Adresse und Suchbegriffe, deshalb fragt die App erst an, wenn du einmal zugestimmt hast.
  Antworten bleiben eine Stunde im Arbeitsspeicher, und die App bleibt unter dem Limit von 15 Anfragen pro Minute und IP-Adresse.
  Wem das nicht reicht: Beim Betreiber gibt es kostenlos einen Schlüssel, der in die Einstellungen kommt (120 pro Minute). Er liegt nur
  auf deinem Rechner (`<App-Daten>/index-api-key`, unverschlüsselt), geht nur an diese API und kommt nie ins Log. Release-Versionen können zusätzlich einen
  gemeinsamen Schlüssel enthalten, der nur einspringt, wenn das anonyme Limit erreicht ist. Bilder und Mod-Dateien lädt die App direkt von beamng.com. „Alle“ blendet die rund 21.000 Automation-Exporte aus, die haben eine eigene Kategorie.
- **Eingebauter Browser:** „BeamNG-Repo“ öffnet beamng.com in einem eigenen Fenster, „Andere Website“
  fragt nach einer Adresse oder einem Lesezeichen. Die Leiste im Fenster hat ein Adressfeld und ☆ zum
  Merken von Seiten (`<App-Daten>/bookmarks.json`). Jeder Download wird abgefangen, geprüft (muss eine
  Zip sein) und landet direkt im Mod-Ordner der links ausgewählten Installation. Zip-in-Zip-Pakete werden ausgepackt,
  Nicht-Zips (.rar, .7z) werden abgelehnt.
- **Download-Verlauf:** ⬇ in der Browserleiste (und links in der App) zeigt alle Downloads dieser Sitzung mit
  Status und Fehlergrund. Die Liste lebt nur im Speicher und ist nach dem Beenden weg.
- **Herkunft:** Die App merkt sich in `<App-Daten>/installed.json`, woher ein Mod kam.
- **Updates:** Für Mods von beamng.com wird die Mod-Seite abgefragt (`/resources/<id>/`) und die
  Versions-ID im Download-Link verglichen. Abos aus dem In-Game-Repo (`mods/repo/`) aktualisiert das
  Spiel selbst. Für andere Seiten gibt es keine verlässliche Versionsangabe, dort hilft „Seite öffnen“.

## Profile

Jede Installation hat ein Hauptprofil und beliebig viele weitere (Seitenleiste: „Profil“, ⚙ zum Verwalten).
In `mods/` liegen nur die Mods des aktiven Profils. Die anderen parkt die App in `BeamNG.drive/bmm-profiles/<User-Ordner>/`,
also neben dem User-Ordner und damit auf demselben Laufwerk, Wechseln ist nur Verschieben. Ein Mod kann zu mehreren
Profilen gehören („⋯“ → „Profile …“), jedes Profil merkt sich, welche Mods aktiviert waren. Neue Mods landen immer im
aktiven Profil. Abos aus dem In-Game-Repo (`mods/repo/`) verwaltet das Spiel, die bleiben in jedem Profil.
Wird ein Profil gelöscht, landen Mods, die nur dort waren, im Papierkorb. Backups sichern das aktive Profil.

## Problem-Erkennung

Neben Konflikten zeigt der Tab „Konflikte & Probleme“ typische Fehler, nur anhand der Dateien erkannt:
kaputte Zips, Zip in der Zip, eine Ordnerebene zu viel (`meinmod/vehicles/…`), Mods ohne ladbaren Inhalt,
neue Fahrzeuge (mit Hauptteil) ohne `info.json` oder ohne Konfiguration (`.pc`), Karten mit Gelände, aber ohne
`main.level.json`/`.mis` oder ohne `info.json`, `.rar`/`.7z`-Dateien und verirrte Ordner in `mods/`. Teile und
Konfigurationspakete für vorhandene Autos und Erweiterungen vorhandener Karten zählen nicht als Problem.
Konflikte und Probleme lassen sich ignorieren und wieder anzeigen (`<App-Daten>/ignored.json`).

## Aufräumen

Unter Windows kann der BeamNG-Launcher den Cache leeren, unter Linux startet das Spiel direkt und man
sieht ihn nie. „⚙ Einstellungen → Aufräumen …“ listet, was weg kann, mit Größe und Haken pro Eintrag:

| Eintrag | Wo | Vorausgewählt |
|---|---|---|
| Cache | `current/temp/` (und alte `cache*`-Ordner) | ja |
| Alte Versionsordner | `BeamNG.drive/0.xx/` neben `current/` und das ältere Layout `…/BeamNG.drive/0.xx/` | ja |
| Logs & Absturzberichte | `*.log`, `*.dmp` im User-Ordner | ja |
| Shader-Cache (nur Proton) | `steamapps/shadercache/284160/` | nein |
| Backups & sonstige Ordner | `current/backup/` und unbekannte Ordner neben `current/` (z. B. Update-Backups) | nein |
| Geparkte Profil-Mods | `BeamNG.drive/bmm-profiles/current/` | nein |
| Alle Mods | der komplette `mods/`-Ordner | nein |

Wählbar für „Alle“ oder nur eine Installation (Linux nativ / Proton). Einstellungen, Fahrzeug-Configs,
Replays und Screenshots werden nie angefasst, erkannte User-Ordner auch nicht. Löschen fragt ein zweites
Mal nach, ist gesperrt, solange BeamNG läuft, und löscht endgültig, außer man hakt „Papierkorb“ an.

## Backup

„Backup“ sichert den kompletten Mod-Ordner der gewählten Installation (Zips, entpackte Mods,
Repo-Abos, `db.json`) plus die Herkunftsdaten in eine `.zip`. Ohne Kompression, weil Mods schon
gepackt sind. Beim Import werden gleichnamige Mods ersetzt (alte in den Papierkorb), der Aktiv-Status
aus dem Backup übernommen und alles andere behalten. Import ist gesperrt, solange BeamNG läuft.

## Mod-Infos und Kategorien

Alles kommt aus den Mod-Dateien selbst, die App fragt dafür nichts im Netz ab.

- **Mods aus dem BeamNG-Repo** enthalten `mod_info/<ID>/info.json`. Daraus stammen Titel, Autor, Version, Kategorie, Datum, Bewertung
  und die Kennzeichnung des Autors (Alpha, Beta, Experimental, Outdated). Datum und Bewertung sind auf dem Stand, als die Version gepackt wurde.
- **Alle anderen Mods:** Die Kategorie wird am Inhalt erkannt und in den Details so gekennzeichnet (z. B. eigene Karte in `levels/`,
  eigenes Fahrzeug mit `info.json` und `.jbeam`, nur Lackierungen = Skin). Was sich nicht zuordnen lässt, steht unter „Sonstige“.
- **Status:** Neben der Kennzeichnung im Repo zählt nur noch ein klares „Alpha“, „Beta“, „WIP“ usw. in der Versionsnummer. Eine Kennzeichnung
  „Release“ gibt es im Repo nicht, deshalb steht dort nur, dass der Autor keinen Alpha- oder Beta-Hinweis gesetzt hat.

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
- Eigene Abfragen (Update-Prüfung und Installationen von beamng.com, Mod-Index) laufen mit der Kennung
  `BeamNG-Mod-Manager/<version> (+https://github.com/PcHockerTV/beamng-mod-manager)`, damit Betreiber
  wissen, wer anfragt und wie sie uns erreichen.
- Es werden keine Logins, Captchas oder Bezahlschranken umgangen und keine Daten gesammelt.
- Bitte lade Mods nur dort, wo ihre Ersteller sie selbst veröffentlicht haben.

## Sicherheitsprüfung

**Das ist kein Virenscanner.** Die App sucht nur nach offensichtlichen Warnzeichen, „nichts gefunden“ heißt nicht „sicher“.
Mods am besten nur von der Seite ihrer Ersteller laden.

- **Andere Webseiten:** Kommt ein Download im Mod-Browser nicht von beamng.com, fragt die App vor dem Installieren nach.
  Mit „Nicht mehr nachfragen“ oder in den Einstellungen lässt sich das abschalten.
- **Vor dem Installieren:** Mods mit Programmen oder Skripten fürs Betriebssystem (.exe, .dll, .bat, .ps1, .sh …, auch
  getarnt als andere Dateiart) werden nicht automatisch installiert. Es kommt eine Warnung, du entscheidest: „Trotzdem
  installieren“ oder „Verwerfen“. Zips mit Pfaden, die aus dem Mod-Ordner ausbrechen würden, und Zip-Bomben werden immer abgelehnt.
- **Installierte Mods:** „Konflikte & Probleme“ zeigt Mods mit solchen Dateien und Hinweise auf Lua-Code mit Funktionen,
  die Mods selten brauchen (`os.execute`, `io.popen`, `ffi`, verschleierter Code, Web-Adressen). Das kann legitim sein
  und lässt sich ignorieren.
- **VirusTotal:** „⋯“ → „Bei VirusTotal nachsehen“ öffnet die Suche nach der SHA-256-Prüfsumme der Datei. Hochgeladen wird
  nichts. Die Prüfsumme jedes Downloads steht außerdem im Log.

## Logs und Fehlerberichte

Die App schreibt eine Logdatei (`beamng-mod-manager.log`, max. 2 MB, die letzten 3 bleiben): Start und Version,
gefundene Installationen, Downloads, Installationen, Profilwechsel und jeden Fehler. „Logs“ unten links öffnet den Ordner.
Bei Fehlerberichten bitte die Datei anhängen. Benutzername und Benutzerordner werden automatisch entfernt, bevor etwas in der Datei landet
(`/home/<name>` → `~`, `C:\Users\<name>` → `%USERPROFILE%`, andere Benutzerordner und der Benutzername selbst → `<user>`),
auch in Logdateien älterer Versionen beim nächsten Start.
Ablage: Linux `~/.local/share/dev.pchocker.beamngmm/logs/`, Windows `%LOCALAPPDATA%\dev.pchocker.beamngmm\logs\`.

## Sprache und Design

Die Oberfläche gibt es auf Deutsch und Englisch. Standard ist die Systemsprache, unter
„⚙ Einstellungen“ unten links lässt sie sich fest einstellen.

Dort wird auch das Design gewählt. Standard ist „Dunkel“, dazu gibt es „Klarglas“ und „Milchglas“ (das Aussehen bis 0.4).
Bei Dunkel und Klarglas gilt:
Die Lichtbrechung am Glasrand rechnet nicht die Browser-Engine live aus (WebKitGTK unter Linux kann das nicht),
sondern sie wird einmal pro Fenstergröße aus dem festen Hintergrund berechnet und als Bild eingebacken.
So sieht es unter Linux und Windows gleich aus. Auch die Buttons bekommen die eingebackene Brechung. Die Mod-Liste scrollt, deshalb gibt es dort in den
Einstellungen zwei Varianten: „Fast-Glas“ (Hintergrund scheint durch, ohne gebogenen Rand) und „Echte Brechung (WebGL)“,
die den Rand bei jedem Scroll-Frame neu berechnet. Auswahl und Sprache werden gespeichert.

## Lizenz

MIT, siehe [LICENSE](LICENSE).
