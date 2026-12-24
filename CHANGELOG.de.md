# Changelog

[English](CHANGELOG.md) | **Deutsch**

Alle nennenswerten Änderungen am BeamNG Mod Manager. Neueste Version oben.
Format angelehnt an [Keep a Changelog](https://keepachangelog.com/de/1.1.0/).

## [Unveröffentlicht]

## [0.7.0] – 2026-12-24

### Neu
- **Mod-Infos und Kategorien:** Die Mod-Liste zeigt pro Mod Kategorie (Fahrzeug, Karte, Skin …), Alpha/Beta-Hinweis des Autors, Titel, Autor und Version. „Details“ (Klick auf die Infozeile oder „⋯“) zeigt dazu Datum, Bewertung, enthaltene Fahrzeuge und Karten und den Link zur Mod-Seite. Filtern geht nach Kategorie und Status, sortieren nach Name, Kategorie, Größe oder letztem Update. Die Suche findet jetzt auch Titel und Autor. Alles wird aus den Mod-Dateien gelesen, ohne Netzabfrage.
- **Repo durchsuchen** (Prototyp): Mods von beamng.com direkt in der App suchen, filtern und installieren, ohne Browserfenster. Kacheln mit Kategorie und Downloadzahl, Details mit Version, Bewertung und Screenshots. Die Daten kommen aus der inoffiziellen [BeamNG Mod Index API](https://github.com/Neon727/BeamNG-Mod-Index-API) von Neon727, darauf weist die App vor der ersten Anfrage hin. Bilder und Mods kommen weiter direkt von beamng.com, Downloads laufen durch dieselbe Sicherheitsprüfung wie bisher. Der eingebaute Browser bleibt.
- **API-Schlüssel für „Repo durchsuchen“** (Einstellungen, freiwillig): Mit einem eigenen, kostenlosen Schlüssel vom Betreiber der API gehen 120 statt 15 Anfragen pro Minute. Ohne läuft alles wie bisher, und wenn das Limit erreicht ist, springt ein gemeinsamer Schlüssel ein, sofern der Build einen enthält.
- Hauptfenster und Mod-Browser merken sich Größe, Position und Maximiert-Zustand und öffnen sich so, wie sie geschlossen wurden. Unter Linux mit Wayland werden nur Größe und Maximiert-Zustand wiederhergestellt, weil Wayland Apps ihre Fenster nicht selbst platzieren lässt.

### Behoben
- Linux mit Nvidia: Beim Schließen des Mod-Browsers oder der App sollte das System keinen Absturz von „WebKitWebProcess“ mehr melden. Der Absturz passierte im Grafiktreiber, während der Seitenprozess aufräumte. Die App beendet diesen Prozess jetzt direkt.
- Linux: Downloads im Mod-Browser, deren Link nicht auf .zip, .rar oder .7z endet, laufen jetzt durch die App und landen im Mod-Ordner. Vorher landeten sie stillschweigend im normalen Downloads-Ordner.

### Sicherheit
- Kommt ein Download im Mod-Browser nicht von beamng.com, fragt die App vor dem Installieren nach. Mit „Nicht mehr nachfragen“ lässt sich das abschalten, in den Einstellungen wieder an. Die Warnung bei enthaltenen Programmen bleibt davon unberührt.
- Die App wurde vor diesem Release auf Sicherheitslücken durchgesehen. Webseiten im Mod-Browser sind jetzt strenger von der App getrennt, und das Hauptfenster lädt keinen fremden Code (Content Security Policy).
- Die Sicherheitsprüfung für Mods erkennt mehr getarnte Programme und Skripte. Dateien, die sich nicht prüfen lassen, werden gemeldet statt übergangen.
- Backups und Dateinamen aus dem Netz werden strenger geprüft, gleichzeitige Downloads kommen sich nicht mehr in die Quere.
- Beim Herunterladen von einem anderen Server wird nur noch die Startseite der Herkunft übermittelt, nicht mehr die genaue Adresse der Seite.

## [0.6.1] – 2026-12-18

### Behoben
- WebGL-Listenglas: Ein ausgeklappter Eintrag unter „Konflikte & Probleme“ zeigt keinen stark verzerrten, verschobenen Hintergrund mehr. Große Einträge bekommen jetzt wie die Panels nur einen schmalen gewölbten Rand statt der kompletten Glasstab-Biegung.

## [0.6.0] – 2026-12-18

### Neu
- **Aufräumen** (Einstellungen → „Aufräumen …“): löscht, was unter Windows die Support-Tools des Launchers erledigen, an die man unter Linux nicht rankommt, weil das Spiel direkt startet. Listet Cache (`temp/`), User-Ordner alter Spielversionen, Update-Backups und sonstige Ordner neben `current/`, Logs und Absturzberichte, den Steam-Shader-Cache (nur Proton), geparkte Profil-Mods und, wenn man wirklich will, alle Mods. Jeder Eintrag mit Größe und Haken. Vorausgewählt sind nur Cache, alte Versionen und Logs. Geht für alle Installationen auf einmal oder nur für eine (Linux nativ oder Proton). Löschen braucht eine zweite Bestätigung, ist gesperrt, solange BeamNG läuft, und kann wahlweise in den Papierkorb gehen.

## [0.5.1] – 2026-12-15

### Behoben
- **Sicherheitsprüfung: Fehlalarm bei `.bin`-Dateien.** Karten legen Rohdaten wie Höhen- oder Tiefenkarten als `.bin` ab, das wurde als Programm gemeldet und in Quarantäne geschoben. `.bin` wird nicht mehr nach der Endung bewertet. Echte Programme mit dieser Endung fallen trotzdem auf, weil bei jeder Datei der Kopf auf Windows- (MZ) und Linux-Programme (ELF) geprüft wird.
- Entpackte Mod-Ordner (keine Zip) werden unter „Konflikte & Probleme“ jetzt auch am Dateikopf geprüft, nicht nur an der Endung. Ein getarntes Programm fällt dort also ebenfalls auf.

## [0.5.0] – 2026-12-15

### Neu
- **Einstellungen:** „⚙ Einstellungen“ unten links. Die Sprachauswahl ist dorthin umgezogen.
- **Neue Designs:** „Dunkel“ (neuer Standard) und „Klarglas“ neben dem alten „Milchglas“. Die Lichtbrechung des Glases wird aus dem festen Hintergrund vorberechnet und sieht deshalb in WebKitGTK (Linux) und WebView2 (Windows) gleich aus. Buttons, Suchfeld und Tabs bekommen sie auch. Die Auswahl wird gespeichert.
- **Glas in der Mod-Liste (Einstellungen):** „Fast-Glas“ lässt den Hintergrund mit Lichtkante durchscheinen (Standard, kostet praktisch nichts). „Echte Brechung (WebGL)“ berechnet beim Scrollen den gebogenen Rand jedes sichtbaren Eintrags neu; geht WebGL nicht, wird automatisch Fast-Glas benutzt.

### Geändert
- **„Dunkel“ mit „Fast-Glas“ ist das Standard-Design.** Milchglas und Klarglas lassen sich weiter in den Einstellungen wählen.
- Der Hintergrund bei Dunkel und Klarglas hat geschwungene Linien, damit man die Lichtbrechung auch sieht. Buttons und Listeneinträge biegen wie ein Glasstab, große Flächen bekommen nur einen schmalen, weichen Rand.
- Auswahlfelder fallen in WebKitGTK nicht mehr auf das weiße System-Aussehen zurück.
- Neue README-Screenshots im dunklen Design.

### Behoben
- **AppImage:** „Mod-Ordner öffnen“, „Logs“ und die VirusTotal-Suche scheiterten mit `xdg-open … ExitStatus(1024)`. Das AppImage hat seine eigenen Bibliotheks- und Datenpfade an Dateimanager bzw. Browser weitergereicht, die dann abgestürzt sind. Die werden jetzt mit sauberer Umgebung gestartet. .rpm/.deb und Windows waren nicht betroffen.

## [0.4.0] – 2026-12-15

### Neu
- **Sicherheitsprüfung für Downloads:** Mods mit Programmen oder Skripten fürs Betriebssystem (.exe, .dll, .bat, .ps1 und Ähnliches, auch als andere Dateiart getarnt) werden nicht mehr automatisch installiert. Eine Warnung zeigt, was gefunden wurde, mit „Trotzdem installieren“ oder „Verwerfen“. Zips mit Pfaden, die aus dem Mod-Ordner ausbrechen würden, und Zip-Bomben werden immer abgelehnt.
- **Hinweise in „Konflikte & Probleme“:** installierte Mods mit Programmen und Lua-Code mit Funktionen, die Mods selten brauchen (os.execute, io.popen, ffi, verschleierter Code, Web-Adressen), werden aufgelistet. Die Lua-Hinweise sind nur Hinweise und lassen sich ignorieren.
- **VirusTotal-Suche:** „⋯“ → „Bei VirusTotal nachsehen“ öffnet die Suche nach der SHA-256-Prüfsumme der Datei im Browser. Hochgeladen wird nichts. Die Prüfsumme jedes Downloads steht im Log.
- Die Sicherheitsprüfung sucht nur nach offensichtlichen Warnzeichen und ersetzt keinen Virenscanner. „Nichts gefunden“ heißt nicht „sicher“.

### Geändert
- **Anonyme Logs:** Benutzername und Benutzerordner (`/home/<name>`, `/run/media/<name>`, `C:\Users\<name>` usw.) werden automatisch aus dem Log entfernt, auch aus Logdateien älterer Versionen. Die Datei kann ohne vorheriges Durchsehen an Fehlerberichte angehängt werden.

## [0.3.0] – 2026-12-14

### Neu
- **Profile:** mehrere Mod-Zusammenstellungen pro Installation, z. B. ein Testprofil neben dem Hauptprofil. Im Mod-Ordner liegen nur die Mods des aktiven Profils, die anderen parkt die App daneben auf demselben Laufwerk (Wechseln geht sofort). Neue Mods landen im aktiven Profil, ein Mod kann zu mehreren Profilen gehören („⋯“ → „Profile …“). Jedes Profil merkt sich, welche Mods aktiviert waren. Abos aus dem In-Game-Repo bleiben in jedem Profil.
- **Problem-Erkennung:** Der Tab „Konflikte & Probleme“ zeigt jetzt auch typische Fehler: kaputte Zips, Zip in der Zip, eine Ordnerebene zu viel, Mods ohne ladbaren Inhalt, neue Fahrzeuge ohne info.json oder Konfiguration, Karten ohne Hauptdatei oder info.json, .rar/.7z-Archive und verirrte Ordner im Mod-Ordner. Betroffene Mods bekommen in der Liste ein „Problem“-Schild.
- **Ignorieren:** Konflikte und Probleme, die in Ordnung sind, lassen sich ausblenden und später wieder anzeigen.
- **Logdatei:** Die App protokolliert Start, gefundene Installationen, Downloads, Installationen, Profilwechsel und jeden Fehler. „Logs“ unten links öffnet den Ordner, so lässt sich die Datei an einen Fehlerbericht anhängen.

## [0.2.1] – 2026-12-13

### Behoben
- Windows: „BeamNG-Repo“ und „Andere Website“ öffneten ein weißes, eingefrorenes Fenster, das auch die App lahmlegte. Das Browserfenster wird jetzt so erstellt, dass es den Hauptthread nicht mehr blockiert.

## [0.2.0] – 2026-12-13

### Neu
- **Englische Oberfläche:** Die App spricht Deutsch oder Englisch. Standard ist die Systemsprache, umstellen lässt sich das unten links unter „Sprache“.
- **Andere Website:** Statt eines festen zweiten Shops öffnet „Andere Website“ eine beliebige Adresse im eingebauten Browser. Downloads landen wie gewohnt direkt im Mod-Ordner.
- **Lesezeichen:** Seiten lassen sich im Browserfenster mit ☆ oder im Dialog „Andere Website“ merken und von dort wieder öffnen.
- **Adressfeld** in der Leiste des Browserfensters.
- **Download-Verlauf:** Unter ⬇ in der Browserleiste und links in der App steht, was in dieser Sitzung heruntergeladen wurde, was noch lädt und was fehlgeschlagen ist (mit Grund). Bei einem neuen Fehler klappt die Liste im Browserfenster von selbst auf.

### Geändert
- Die feste Verknüpfung zu einer Mod-Seite eines Drittanbieters ist entfernt. Bereits installierte Mods von dort bleiben erhalten und laufen jetzt unter „Web“.

### Behoben
- Im ⋯-Menü taten „Im Ordner zeigen“, „In andere Installation kopieren“ und „Löschen“ nichts. Das Menü hatte den Mod schon vergessen, bevor die Aktion lief.
- „Im Ordner zeigen“ öffnet den Ordner des Mods und markiert die Datei (z. B. in Dolphin). Kann der Dateimanager das nicht, geht stattdessen einfach der Ordner auf.

## [0.1.1] – 2026-12-13

### Behoben
- Downloads von anderen Seiten und Datei-Hostern funktionieren wieder: Direkte Datei-Links (.zip, .rar, .7z) speichert die App selbst, weil der eingebaute Linux-Browser das nicht zuverlässig kann.
- Links, die einen neuen Tab oder ein Popup öffnen wollen (externe Seiten, Hoster), öffnen sich jetzt im selben Fenster.

### Geändert
- Hinweis „Inoffizielles Fan-Projekt“ in App und README.
- Web-Abfragen melden sich mit Name, Version und Repo-Link.
- MIT-Lizenz hinzugefügt.

## [0.1.0] – 2026-12-13

Erste Version.

### Neu
- **Spielerkennung:** findet BeamNG.drive automatisch, nativ unter Linux, über Steam/Proton (alle Steam-Bibliotheken, auch Flatpak- und Snap-Steam) und unter Windows. Eigene Ordner lassen sich zusätzlich auswählen.
- **Mods verwalten:** aktivieren und deaktivieren (über BeamNGs `db.json`, mit Backup), löschen in den Papierkorb, Sperre solange das Spiel läuft.
- **Mehrfachauswahl:** mehrere Mods gemeinsam aktivieren, deaktivieren oder löschen.
- **Konflikterkennung:** zeigt Mods, die dieselben Dateien mitbringen. Readmes, Lizenzen, Vorschaubilder und Betriebssystem-Dateien werden ignoriert.
- **Mods finden:** beamng.com und weitere Seiten im eingebauten Browserfenster mit Navigationsleiste. Downloads landen automatisch im Mod-Ordner, Zip-in-Zip-Pakete werden ausgepackt.
- **Installationsziel:** Linux nativ, Proton oder beide gleichzeitig. Mods lassen sich zwischen Installationen kopieren.
- **Zip-Datei installieren** von der Festplatte.
- **Updates:** prüft Mods von beamng.com auf neue Versionen und aktualisiert sie mit einem Klick.
- **Backup:** alle Mods samt Aktiv-Status, Herkunft und Anzeigenamen exportieren und wieder einspielen.
- **Umbenennen:** eigener Anzeigename pro Mod, die Datei bleibt unverändert (Updates funktionieren weiter).
- **Ansichten:** Liste oder Kacheln mit Vorschaubildern aus den Mods.
- **Mod-Ordner öffnen** und einzelne Mods im Dateimanager zeigen.
- Oberfläche im Liquid-Glass-Look, eigenes App-Icon.
- Installer: AppImage, .rpm, .deb (Linux) und Setup/MSI (Windows), gebaut per GitHub Actions.

[Unveröffentlicht]: https://github.com/PcHockerTV/beamng-mod-manager/compare/v0.7.0...HEAD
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
