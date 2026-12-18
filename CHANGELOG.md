# GachaHub v0.22.0 (in Arbeit)

## Alle Spiele direkt herunterladbar – und unter Linux ohne Einstellen startbar
- **Neu direkt herunterladen:** Punishing: Gray Raven (Kuro, wie Wuthering Waves), **Neverness to Everness** und
  **Tower of Fantasy** (Perfect World Patcher: verschlüsselte Dateiliste, Dateien als Ausschnitte großer
  Pak-Dateien per HTTP-Range), **Reverse: 1999** (Bluepoch-Update-Dienst, 7z-Archive, Diff-Updates).
  Alle live gegen die echten Server geprüft (Dateiliste, Beispieldateien mit Prüfsumme, Range-Antworten).
- **Blue Archive & Limbus Company** gibt es am PC nur bei Steam: „Über Steam installieren“ ermittelt jetzt die
  Steam-App-ID aus dem Store und öffnet direkt Steams Installationsdialog (`steam://install/<id>`).
- **Fehler behoben:** Steam-Namen werden exakt verglichen – „Arknights“ wurde bisher auch „Arknights: Endfield“
  zugeordnet (Suche und lokale Erkennung).
- **Linux:** 7-Zip wird bei Bedarf automatisch geladen (Linux: aktuelle Version von 7-zip.org, Windows: `7zr.exe`);
  beim allerersten Spielstart weist eine Meldung darauf hin, dass Proton einmalig geladen wird.
- Der Button „Dateien prüfen“ erscheint nur bei Spielen, die ihn unterstützen (nicht Endfield, Reverse: 1999).
- **Genshin unter Linux:** Der Import legt keinen festen Proton-Ordner mehr als Runner fest (Runtime bleibt
  „Automatisch“, umu verwaltet Proton) – ein später gelöschter Runner ließ SPIELEN sonst scheitern.
- Das Installationsfenster zeigt den echten Platzbedarf pro Spiel (gemessene Größen, bei Endfield/Reverse: 1999 inkl.
  Archiv-Spitze) statt pauschal 30 GB.
- **Linux-Test-Ergebnisse (CI, ohne GPU/WineD3D):** Arknights, Zenless Zone Zero (voll, 68,8 GB per Sophon) und
  Snowbreak laufen/öffnen Fenster; Tower of Fantasy startet (Teil-Install); HI3 startet, stürzt wegen
  Anti-Cheat-Treiber (`HoYoKProtect.sys`) ab; GFL2 und NTE beenden sich bei Teil-Installs (nicht aussagekräftig,
  NTE hat zudem Anti-Cheat); Genshin/HSR/Endfield/ToF/R1999 sind für den CI-Runner (~114 GB frei) zu groß und
  daher dort nicht komplett getestet.
- **Echter Linux-Test (Fedora-VM, volle Installationen, 90 s beobachtet):** Genshin, ZZZ, Arknights und Tower of Fantasy
  laufen stabil; GFL2 braucht unter Fedora `compat-ffmpeg4` (H.264); Star Rail/HI3 scheitern am Anti-Cheat-Treiber;
  Wuthering Waves/Endfield/NTE/PGR/Reverse: 1999 beenden sich (Anti-Cheat bzw. Exit-Code 222, Ursache offen).
  Stand pro Spiel in der README. Test-Skript: `scripts/linux-selftest.sh`.
- **Downloads robuster:** Abbrüche mitten in großen Dateien werden fortgesetzt statt gezählt; bei 403/429/5xx wird länger
  gewartet; Dateien, die das CDN dauerhaft verweigert (Snowbreak: eine Patchdatei), brechen die Installation nicht mehr ab.
- Neue CI-Prüfung „Linux game test“: lädt ein Spiel mit GachaHubs Downloader und startet es unter Proton.

# GachaHub v0.21.2 — Silver Palace auf dem Steam Deck

## Behoben
- **Silver Palace / Steam Deck: „404 Client Error“.** Ursache war nicht Silver Palace, sondern der Download
  von 7-Zip (zum Entpacken des Launchers): GachaHub hatte eine feste 7-Zip-Version hinterlegt, die 7-zip.org
  entfernt hat. Die aktuelle Version wird jetzt von der offiziellen Download-Seite ermittelt (Ausweichweg:
  offizielle 7-Zip-Releases auf GitHub). Klappt das Entpacken trotzdem nicht, startet GachaHub den
  offiziellen Installer unter Proton, statt abzubrechen.

# GachaHub v0.21.1 — Silver Palace: Spielen öffnet den Launcher

## Behoben
- **Silver Palace:** Nach der Installation des Launchers blieb der Button auf „INSTALLIEREN“ – „SPIELEN“
  ging erst, wenn das Spiel komplett heruntergeladen und erkannt war. Jetzt gilt das Spiel als bereit, sobald
  der offizielle Launcher installiert ist: **SPIELEN** öffnet den Launcher, dort lädst du das Spiel und
  startest es mit „Start Game“. Ein bereits installierter Launcher wird beim Start von GachaHub erkannt.

# GachaHub v0.21.0 — Silver Palace, Snowbreak-Download & Steam Deck out of the box

## Steam Deck: einfacher installieren, mehr läuft von selbst
- **`GachaHub-Installer.desktop`** auf der Release-Seite: im Desktop-Modus doppelklicken – installiert
  GachaHub und trägt es **direkt in Steam** ein (`gachahub --add-to-steam`, auch vom Terminal-Installer genutzt).
- **Neu installierte Spiele landen automatisch in Steam** (nur auf SteamOS/CachyOS & Co., abschaltbar).
- **umu-Spiel-IDs pro Spiel**: Genshin, Zenless Zone Zero, Wuthering Waves und Arknights: Endfield starten mit
  ihren IDs aus der umu-Datenbank, damit die passenden Proton-Fixes greifen (vorher nur Genshin).
  GFL2 (Haoplay) startet mit der ID, die es unter Proton braucht.
- **WebView2 automatisch**: Für GFL2 (Haoplay) und den Silver-Palace-Launcher installiert GachaHub unter Linux
  einmalig Microsofts WebView2-Laufzeit (offizieller Standalone-Installer) in die Proton-Umgebung.
- Release-Seite übersichtlicher: Änderungen aus dem CHANGELOG statt Commit-Liste, Download-Tabelle für
  Windows, Steam Deck und Linux.

## Snowbreak direkt herunterladen
- Snowbreak: Containment Zone (Global-PC) kommt jetzt direkt vom offiziellen Seasun-CDN: öffentliche
  Dateiliste mit MD5 je Datei, fortsetzbar, Updates laden nur geänderte Dateien, „Dateien prüfen“ repariert.
  Die aktuelle Release-Linie wird automatisch aus dem CDN-Verzeichnis bestimmt; viele parallele
  Verbindungen, weil Seasun einzelne Verbindungen drosselt.

## Neu: Silver Palace
- Linux/Steam Deck: Der Launcher wird aus dem offiziellen Installer **entpackt** statt den Installer unter
  Proton auszuführen (Installer hängen dort oft) – wie Nadare. Fehlt 7-Zip (SteamOS), lädt GachaHub die
  offizielle Linux-Version von 7-zip.org. Danach startet der Launcher direkt zum Herunterladen des Spiels.
- Getestet auf echten CI-Rechnern: Windows (Launcher startet, „Download Game“) und Linux mit Proton/umu
  (Launcher entpackt, WebView2 installiert, Launcher öffnet sich). Start mit `--from-shortcut` wie Nadare.
- Im Katalog. GachaHub lädt den offiziellen Launcher über den Download-Link der offiziellen Website,
  installiert ihn (Windows nativ, Linux im Proton-Präfix) und erkennt das Spiel danach automatisch.
  Das Spiel startet nur über seinen Launcher – „Spielen“ öffnet ihn.

# GachaHub v0.20.0 — Steam Deck, Controller & Installationsort

## Steam Deck (SteamOS, CachyOS & Co.)
- **Controller-Steuerung im Launcher** (Xbox, PlayStation, Steam Deck über Steam Input): Steuerkreuz/linker
  Stick bewegen den Fokus (blauer Rahmen), Ⓐ auswählen, Ⓑ zurück/Dialog schließen, Ⓨ oder ☰ = Spielen/
  Installieren, Ⓧ = Spiele hinzufügen, LB/RB = vorheriges/nächstes Spiel, LT/RT = vorherige/nächste Seite,
  rechter Stick = scrollen. Tastenleiste unten rechts, solange ein Controller verbunden ist.
- **Zu Steam hinzufügen:** GachaHub selbst und installierte Spiele werden als Nicht-Steam-Spiele in alle
  Steam-Konten eingetragen (`shortcuts.vdf`, bestehende Einträge bleiben, Sicherung wird angelegt) – im
  Gaming-Modus starten Spiele dann direkt. Einzeln über ••• → „Zu Steam hinzufügen“.
- **`gachahub --launch <spiel>`:** startet ein Spiel ohne Launcher-Fenster, läuft so lange wie das Spiel
  (Steam zeigt „spielt gerade“) und zählt die Spielzeit. Bei einem Fehler öffnet sich GachaHub mit der Meldung.
- **umu-launcher automatisch:** fehlt `umu-run` (z. B. SteamOS), lädt GachaHub die offizielle Zipapp-Version
  in sein eigenes Verzeichnis – kein Root, keine Systemänderung. Status/Download unter Einstellungen.
- Erkennung von SteamOS, CachyOS, Bazzite, ChimeraOS, Nobara; dort startet GachaHub maximiert.

## Installationsort wählen
- Ein Klick auf **INSTALLIEREN** öffnet jetzt ein Fenster: Installationsordner ändern (Textfeld oder
  „📁 Ändern…“), freier Platz auf dem Laufwerk (Warnung unter 30 GB), optional als Standard für weitere
  Spiele merken. Bei GFL2 erscheint es nach der Versionswahl. Ein angefangener Download wird ohne
  Nachfrage fortgesetzt.
- Die Zeile „Installationspfad“ zeigt jetzt immer den Ordner (die EXE steht im Tooltip).

## Behoben
- Einstellungen → „Spiel-spezifisch“: Die Spielauswahl brach nicht um und machte die Seite bei vielen Spielen
  breiter als das Fenster – Schalter und Eingabefelder rechts waren unsichtbar. Die Auswahl bricht jetzt um.
- Unter Windows standen bei über Steam erkannten Spielen Pfade wie `\\?\F:\SteamLibrary\…` – das Präfix
  wird entfernt, auch in bereits gespeicherten Einstellungen.

# GachaHub v0.19.0 — Arknights, Endfield, offizielle Icons & Spiele verschieben

## Spiele verschieben (z. B. auf eine andere SSD)
- Neu im •••-Menü: **📦 Spiel verschieben…** – Zielordner wählen, GachaHub zeigt Größe und freien Platz
  und verschiebt das Spiel. Alle gespeicherten Pfade (Installation, EXE, Mod-Ordner) werden angepasst.
- Gleiches Laufwerk: sofort (Umbenennen). Anderes Laufwerk: alles wird mit Fortschrittsanzeige kopiert und
  geprüft, erst danach wird der alte Ordner gelöscht. Abbrechen jederzeit möglich – bei Abbruch oder Fehler
  bleibt das Spiel unverändert am alten Ort.
- Steam-Spiele werden in Steam verschoben (Hinweis in GachaHub).

## Arknights & Arknights: Endfield direkt herunterladen
- **Arknights (Global/EN):** über die offizielle Yostar-Launcher-API (signierte Anfragen) – Datei für Datei
  mit CRC-64-Prüfsumme, fortsetzbar; Updates laden nur geänderte Dateien, „Dateien prüfen“ repariert.
- **Arknights: Endfield (Global):** über die offizielle Gryphline-Launcher-API – geteiltes ZIP-Archiv mit
  MD5 je Teil, fortsetzbar, wird nach dem Download entpackt. Updates laden die aktuelle Version komplett.
- Vorbild/Referenz: der Open-Source-Launcher Twintail (Endpunkte und Formate); live gegen die echten Server geprüft.

## Spiel-EXE zuverlässig erkennen (alle Spiele)
- Die EXE wird jetzt in drei Stufen gesucht (bis 8 Ordner tief): bekannter Dateiname → **Versionsinfos
  der EXE** (Produktname, Beschreibung, Originaldateiname – bleiben über Updates gleich, anders als
  ein Hash) → größte plausible EXE. Hinterlegt für alle 15 Spiele.
- Genshin-Import unter Windows ohne PowerShell-Skript (das nur `GenshinImpact.exe` kannte und von
  Virenscannern als verdächtig gewertet werden kann).
- Wird nichts gefunden, nennt die Meldung die Zahl der geprüften EXE-Dateien, und ein Button
  „Spiel-EXE selbst auswählen“ erscheint direkt darunter.

## Offizielle Icons für alle Spiele
- Auch nicht installierte Spiele zeigen jetzt ihr echtes Icon. GachaHub lädt es zur Laufzeit aus
  offiziellen Quellen – HoYoPlay-Launcher-API (Genshin, Star Rail, ZZZ, HI3), Apples App Store
  (offizielles App-Icon) oder die Website des Spiels – und speichert es 30 Tage lokal.
  Nichts davon ist im Programm selbst enthalten. Abschaltbar unter *Einstellungen → Oberfläche*.
- Reihenfolge: eigenes Artwork › offizielles Icon › Icon aus der Spiel-EXE › GachaHub-Emblem.

## Icons unter Windows
- Spiel-Icons aus der EXE und eigene Artworks wurden unter Windows nicht geladen (rotes ▲ in der
  Seitenleiste): die Datei-Adresse war `file://C:\…` statt `file:///C:/…`. Behoben; schlägt ein Bild
  trotzdem fehl, zeigt GachaHub sein eigenes Spiel-Icon.

## Installer
- Der Setup beendet laufende GachaHub-Instanzen selbst und schiebt die alte `gachahub.exe` vor dem
  Kopieren zur Seite – behebt „MoveFile schlug fehl; Code 5. Zugriff verweigert“ beim Update über eine
  bestehende Installation. Im CI wird jetzt auch ein Update über eine laufende Installation getestet.
- Alte Startmenü-/Desktop-Verknüpfungen werden vor der Installation entfernt und neu angelegt.

# GachaHub v0.18.0 — Steam, Wuthering Waves & neue Spiele

## Steam-Integration
- GachaHub liest die lokalen Steam-Bibliotheken (`libraryfolders.vdf`, `appmanifest_*.acf`) und
  **erkennt installierte Steam-Spiele automatisch** – sie landen mit Pfad und EXE in der Bibliothek.
- Steam-Spiele starten **über Steam** (Spielzeit wird über den Spielprozess erfasst).
- **„Über Steam installieren“** öffnet das Spiel im Steam-Client; danach sucht GachaHub
  zwei Stunden lang automatisch nach der neuen Installation.
- Gilt u. a. für GFL2, Wuthering Waves, Blue Archive, Limbus Company.

## Spanisch & Französisch
- GachaHub gibt es jetzt auf **Deutsch, Englisch, Spanisch und Französisch** – umschaltbar über 🌐 oben rechts
  oder unter *Einstellungen → Oberfläche → Sprache*. Übersetzt sind alle Texte der Oberfläche sowie
  Spielbeschreibungen und Kompatibilitätshinweise; ein Test stellt sicher, dass kein Text fehlt.

## Selbst-Update ohne Antivirus-Fehlalarm
- Der Updater kopiert sich unter Windows nicht mehr nach `%TEMP%` und startet keine Hilfsprozesse
  mehr (das Muster „Kopie in Temp + Selbstlöschung“ wurde z. B. von Bitdefender als verdächtig blockiert).
  Die alte EXE wird jetzt nur neben der neuen in `gachahub.exe.old` umbenannt und beim nächsten Start gelöscht.

## GFL2 direkt herunterladen: Darkwinter & Haoplay
- Beim Installieren von GFL2 wählst du die Version: **Global (Darkwinter)** oder **Asien (Haoplay)**.
- GachaHub lädt das Spiel **selbst** von den offiziellen Servern: Launcher-Konfiguration
  (`flexible_config`), Client-Paket `GF2_Exilium_Origin.zip` und alle Asset-Bundles aus der
  `Version.txt` – mit MD5-Prüfung, Fortsetzen, Updates (nur geänderte Dateien) und „Dateien prüfen“.
  Sprachpakete lädt das Spiel selbst; GachaHub behält sie bei Updates.
- Jede Version bekommt einen eigenen Ordner, ein Wechsel ist jederzeit über ••• möglich.
- Alternativ: offiziellen Installer über GachaHub starten (danach automatische Erkennung) oder Steam.

## Wuthering Waves direkt herunterladen
- Neuer Kuro-Downloader: Dateiliste aus dem offiziellen Launcher-Index, paralleler Download mit
  MD5-Prüfung und Fortsetzen; derselbe Weg macht Updates (nur geänderte Dateien) und „Dateien prüfen“.
- Unterstützt das aktuelle Index-Format mit Ressourcen-Paketen (Qualität HD wie der offizielle Launcher,
  Start mit `-krqlv=hd`), gzip-komprimierte Indexdateien und mehrere CDNs mit Ausweich-Server.

## Live-Prüfung gegen die echten Server
- Neuer Workflow *Live check*: prüft bei Änderungen und wöchentlich, ob die Downloader noch zu den
  Servern von Sunborn/Darkwinter, Haoplay und Kuro passen (Konfiguration, Dateiliste, Client-Paket,
  Stichprobe mit MD5).

## Neue Spiele
- Blue Archive, Limbus Company, Punishing: Gray Raven, Snowbreak: Containment Zone,
  Reverse: 1999, Tower of Fantasy – jeweils mit eigenem Icon.
- Katalog mit Suchfeld und Scrollen.

# GachaHub v0.17.0 — Installer & Verbesserungen

## Windows-Installer
- Neuer **`gachahub-setup.exe`**: installiert nach `%LOCALAPPDATA%\Programs\GachaHub` (ohne Adminrechte),
  mit Startmenü-Eintrag, optionaler Desktop-Verknüpfung und Deinstallation über „Apps & Features“.
  Der Selbst-Updater funktioniert in der installierten Version weiter.
- Der Release-Workflow baut den Installer und testet stille Installation + Deinstallation automatisch.

## Spielseite
- **Spiel beenden** (⏹) für laufende Spiele.
- Menü **•••**: Spielordner öffnen, Spiel-Einstellungen, **Deinstallieren**. Gelöscht werden nur Ordner,
  die GachaHub selbst installiert hat – fremde Installationen werden nur aus GachaHub entfernt.

## Spielzeit
- Verfolgt jetzt das eigentliche Spiel, auch wenn ein Starter (umu-run, Launcher, XXMI) sich vorher beendet.

## Mods
- **Mod-Profile**: aktuelles Setup unter einem Namen speichern und später mit einem Klick anwenden.
- **Import aus dem GIMI Mod Manager**: Bibliotheks- und Mods-Ordner aus dessen Konfiguration übernehmen.

## Weiteres
- **Honkai Impact 3rd** im Katalog (Download über HoYoPlay, XXMI/HIMI).
- Spieltexte und Kompatibilitätshinweise auf Deutsch und Englisch.
- Mehr Tests: EXE-Erkennung, Mod-Manager (Aktivieren, Deaktivieren, Profile, Konflikte), Prozesserkennung.

# GachaHub v0.16.0 — Installieren, Updaten, Reparieren

## GachaHub aktualisiert sich selbst
- Neuer **Auto-Updater**: prüft beim Start die GitHub-Releases, lädt die neue Version,
  prüft die SHA-256-Prüfsumme und ersetzt die laufende EXE (Windows & Linux). Ein Klick auf
  „Neu starten“ aktiviert sie. Einstellungen → Allgemein → GachaHub.
- **Update-Kanal** wählbar: „Stabil“ oder „Vorabversionen“.
- Jeder Push auf `main` erzeugt automatisch ein **Pre-Release** (`vX.Y.Z-pre.N`); die 5 neuesten bleiben erhalten.

## Spiele wirklich installieren
- **Sophon-Downloader** für Genshin Impact, Honkai: Star Rail und ZZZ (HoYoPlay-Chunk-Verteilung):
  Dateien werden aus MD5-geprüften, zstd-komprimierten Chunks zusammengesetzt, mehrere parallel.
- **Updates**: Beim Start wird die neueste Version abgefragt. Ein Update lädt nur geänderte Dateien;
  „Automatische Updates“ (global oder pro Spiel) installiert es direkt.
- **Dateien prüfen**: vergleicht alle Spieldateien mit dem Manifest und lädt beschädigte neu.
- **Direkte Pakete** werden nach dem Download entpackt (auch aufgeteilte `.zip.001…`, `.7z` über 7-Zip),
  der Download-Cache wird gelöscht und die Spiel-EXE automatisch eingetragen.
- Abgebrochene Installationen lassen sich mit **„Fortsetzen“** weiterführen.
- Netzwerkfehler werden bis zu 5× automatisch wiederholt; einstellbare Parallelität und Bandbreitenlimit.
- Sprachpaket (Englisch, Japanisch, Chinesisch, Koreanisch) wählbar.

## Fehlerbehebungen
- HoYoverse-Downloads schlugen am Ende wegen einer falschen Größenprüfung fehl (entpackte statt Download-Größe).

## Runner
- Proton-Archive werden auf die Festplatte gestreamt statt komplett in den RAM geladen,
  mit Fortschrittsanzeige und SHA-512-Prüfung (sofern veröffentlicht). Entpacken blockiert nichts mehr.

## XXMI
- Startet unter Linux mit dem Proton/Runner und Prefix des jeweiligen Spiels (statt eines separaten Wine-Setups).
- „Ohne GUI starten“ wird jetzt beachtet; Spielzeit wird auch beim Start über XXMI erfasst.

## Aufgeräumt
- Einstellungen ohne Funktion entfernt (Download-Ordner, Preloads, Update-Kanal, Prüfen vor Start,
  Debug-Log, Mod-Profil, Mods standardmäßig aktiv, XXMI-Wine-Pfade).
- Einheitlicher User-Agent; neue Tests (Sophon-Install/Update/Reparatur und Direkt-Download gegen lokalen Testserver).

# GachaHub v0.15.0 — Rust rewrite

## Komplett auf Rust umgebaut

- Das React/TypeScript-Frontend und Tauri wurden entfernt. GachaHub ist jetzt eine
  native Rust-App (egui/eframe) ohne Node.js, WebView oder npm.
- Backend-Logik als eigenständige Bibliothek `gachahub-core` (Cargo-Workspace).
  Fortschritts-Events laufen über ein `EventSink` statt `AppHandle::emit`.
- Einstellungen werden als JSON im Konfigurationsordner gespeichert statt im `localStorage`.

## Neu: Neverness to Everness (NTE)

- NTE im Katalog (Hotta Studio / Perfect World), Import einer bestehenden Installation
  mit automatischer EXE-Erkennung.

## Releases

- Release-Workflow baut bei jedem `v*`-Tag eine Windows-EXE (+ ZIP) und ein Linux-Paket
  mit `install.sh`/`uninstall.sh`, Desktop-Eintrag und Icon und veröffentlicht sie als GitHub-Release.
- Linux-Ein-Zeilen-Installer: `packaging/linux/get.sh`.

## Spiel-Icons

- Eigene SVG-Icons für alle 8 Spiele in Seitenleiste, Katalog, Mods, Downloads und Einstellungen.
- Offizielles Icon wird automatisch aus der installierten Spiel-EXE extrahiert und zwischengespeichert.

## Windows

- Automatische UAC-Elevation, wenn ein Spiel Administratorrechte verlangt (Spielzeit wird weiter erfasst).
- Windows-Standardpfade (`%LOCALAPPDATA%\GachaHub`), App-Icon in der EXE, kein Konsolenfenster.
- CI baut und testet unter Windows und Linux.

## Neue Oberfläche

- Animierte, farbige Spiel-Bühne mit Glow, Partikeln und großem Gradient-Play-Button.
- Seitenleiste mit Spiele-Bibliothek (Sortieren/Entfernen per Rechtsklick) und Katalog-Dialog.
- Überarbeitete Seiten für Downloads (inkl. ETA), Mods (Toggles, Suche), Runner und Einstellungen.
- Inter-Schrift, Toast-Benachrichtigungen, Deutsch/Englisch umschaltbar.
- Spielzeit-Tracking und automatische EXE-Erkennung beim Import bestehender Installationen.

# GachaHub v0.14.2

## Upgrade repair

- Added repair for accidental `src/src/` trees created by extracting an in-place patch from inside `src/`.
- Removed obsolete legacy `src/components/Sidebar.tsx` from the clean source tree.
- Keeps the corrected `Game` settings model and Tauri 2 launch invoke arguments in the canonical `src/` tree.
- Added `scripts/repair-source-tree.sh` for already-contaminated working directories.
- Keeps all v0.14 download pause/resume functionality.

# GachaHub v0.14.1

## Build fixes

- Replaced the removed `GameManifest` type in `SettingsNav` with the current `Game` model.
- Fixed Tauri 2 `InvokeArgs` typing for `launch_game`.
- Added upgrade compatibility for stale legacy `Sidebar.tsx` files when applying the patch over older working trees.

## v0.14 downloader milestone

- Pause and resume direct-package downloads.
- Pause/resume all active downloads.
- HTTP Range recovery from `.part` files.
- Preserve partial files for later continuation.
- Reset speed accounting after a resume.
- Localized pause/resume controls for DE / EN / FR / ES.

## v0.14.3
- Added project-wide i18n audit script with strict missing-translation, fallback, placeholder, duplicate, unused-key and hard-coded UI checks.
