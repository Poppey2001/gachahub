# GachaHub

**Ein Launcher für alle Gacha-Spiele – komplett in Rust.**
Schluss mit „download every gacha launcher on earth“: Genshin Impact, Honkai: Star Rail,
Zenless Zone Zero, Honkai Impact 3rd, Wuthering Waves, Punishing: Gray Raven, Blue Archive, Limbus Company,
Snowbreak, Reverse: 1999, Tower of Fantasy, Neverness to Everness (NTE), Arknights, Arknights: Endfield und GIRLS' FRONTLINE 2
in einer einzigen, nativen App.

Ab v0.15 gibt es kein Web-Frontend mehr: Kein Node.js, kein WebView, kein Tauri. Die
Oberfläche ist eine native GPU-gerenderte Rust-GUI (egui/eframe), die Logik eine
eigenständige Rust-Bibliothek.

## Features

- **Bibliothek in der Seitenleiste** – Spiele per „+“ aus dem Katalog hinzufügen, per
  Rechtsklick sortieren/entfernen; laufende Spiele bekommen einen grünen Punkt.
- **Spielseite** – animierter Hintergrund in den Farben des Spiels (oder eigenes Artwork),
  großer *Spielen/Installieren*-Button, Live-Fortschritt, Status, Laufzeit und Spielzeit.
- **Downloads** – fortsetzbar (HTTP Range), Pause/Abbrechen, MD5-Prüfung, ETA.
- **Vorhandene Installation importieren** – Ordner wählen, die Spiel-EXE wird automatisch gefunden.
- **Runner (Linux)** – installierte Wine/Proton-Builds erkennen, GE-Proton, DW-Proton,
  CachyOS-Proton u. a. direkt herunterladen und entfernen.
- **Mods** – Bibliothek getrennt vom Spiel, Aktivieren per Kopie oder Symlink, ZIP/7z/RAR-Import,
  Konflikterkennung.
- **XXMI** – XXMI Launcher automatisch installieren/aktualisieren, Spiele mit GIMI/SRMI/ZZMI/WWMI/EFMI starten.
- **Spielzeit-Tracking**, **Deutsch/Englisch/Spanisch/Französisch**, Einstellungen global und pro Spiel.

## Wie kommen die Spiele auf den PC?

| Weg | Spiele |
|---|---|
| **Direkt in GachaHub herunterladen** (offizielle Server, Prüfsummen, fortsetzbar) | Genshin Impact, Honkai: Star Rail, Zenless Zone Zero, Honkai Impact 3rd (HoYoPlay/Sophon) · Wuthering Waves, Punishing: Gray Raven (Kuro) · GFL2 – Global (Darkwinter) oder Asien (Haoplay) · Arknights (Yostar) · Arknights: Endfield (Gryphline) · Snowbreak (Seasun) · Neverness to Everness, Tower of Fantasy (Perfect World) · Reverse: 1999 (Bluepoch) |
| **Über Steam** (ein Klick öffnet Steams Installationsdialog, GachaHub erkennt das Spiel und startet über Steam) | Blue Archive, Limbus Company – beide gibt es auf dem PC nur bei Steam; als Alternative auch bei Spielen mit Steam-Version |
| **Offizieller Launcher** (GachaHub installiert ihn, das Spiel lädst du dort) | Silver Palace |

Bereits über Steam installierte Spiele findet GachaHub beim Start automatisch.

## Windows & Linux

- **Windows**: Spiele starten nativ. Verlangt ein Spiel Administratorrechte (Anti-Cheat),
  fragt GachaHub automatisch per UAC nach. Die `gachahub.exe` enthält das App-Icon und
  öffnet kein Konsolenfenster.
- **Linux**: Start über `umu-run`/Proton oder Wine, optional mit GameMode, Gamescope, MangoHud.

Spiele ohne eigenen GachaHub-Downloader (z. B. NTE, Wuthering Waves, Arknights) installierst
du einmal mit dem offiziellen Launcher und klickst dann auf **Spiel importieren** – die
Spiel-EXE wird automatisch gefunden.

## Steam Deck (SteamOS, CachyOS Handheld & Co.)

**Installieren – ohne Terminal:**
1. Im **Desktop-Modus** von der Release-Seite `GachaHub-Installer.desktop` herunterladen.
2. Doppelklicken (bei Nachfrage „Ausführen“). GachaHub wird nach `~/.local` installiert – kein Root,
   auch auf dem schreibgeschützten SteamOS – **und direkt in Steam eingetragen**.
3. Steam neu starten → GachaHub ist im **Gaming-Modus** unter „Nicht-Steam“.

Alternativ im Terminal: `curl -fsSL https://raw.githubusercontent.com/Poppey2001/gachahub/main/packaging/linux/get.sh | bash`

**Was GachaHub auf dem Deck automatisch erledigt:**
- lädt **umu-launcher** (Proton außerhalb von Steam) beim ersten Spielstart, falls er fehlt;
- startet jedes Spiel mit seiner **umu-Spiel-ID**, damit die passenden Proton-Fixes greifen
  (Genshin, Zenless Zone Zero, Wuthering Waves, Arknights: Endfield); GFL2 (Haoplay) mit der ID, die es braucht;
- installiert **WebView2** einmalig in die Proton-Umgebung, wo ein Login-Fenster/Launcher es braucht
  (GFL2 Haoplay, Silver Palace);
- trägt **neu installierte Spiele automatisch in Steam** ein (abschaltbar unter Einstellungen → Steam & Steam Deck);
- Spiele starten im Gaming-Modus direkt (`gachahub --launch <spiel>`), Spielzeit wird gezählt.

| Spiel | Weg unter Linux / auf dem Deck | Stand |
|---|---|---|
| Genshin, ZZZ, Wuthering Waves, Endfield | Direkt-Download + umu mit Proton-Fixes | laut Community spielbar |
| Star Rail, HI3, Arknights, PGR, Snowbreak, Reverse: 1999, Tower of Fantasy, GFL2 (Darkwinter) | Direkt-Download + umu | laut Community meist spielbar |
| GFL2 (Haoplay) | Direkt-Download + umu-ID 0 + WebView2 | Anmeldefenster laut Community ok, mehr ungetestet |
| Blue Archive, Limbus Company | Steam (Proton von Steam) | wie die Steam-Version |
| Silver Palace | offizieller Launcher (entpackt) + WebView2 | Launcher öffnet sich unter Proton (CI-Test), Spiel ungetestet |
| NTE | Direkt-Download, aber Anti-Cheat | Download ja – ob es unter Proton startet, ist unsicher |

Spiele laufen über Proton mit **umu-launcher**. Auf CachyOS werden vorhandene Pakete
(`umu-launcher`, `proton-cachyos`) genutzt.

**Controller:** Steuerkreuz/Stick = Fokus bewegen, Ⓐ = auswählen, Ⓑ = zurück, Ⓨ/☰ = Spielen,
Ⓧ = Spiele hinzufügen, LB/RB = Spiel wechseln, LT/RT = Seite wechseln, rechter Stick = scrollen.
Im Gaming-Modus für GachaHub die Steam-Eingabe-Vorlage **„Gamepad“** wählen (nicht „Maus“).

## Download & Installation

Fertige Builds gibt es unter **Releases** auf GitHub.

**Windows:** `gachahub-setup.exe` herunterladen und ausführen – installiert GachaHub mit
Startmenü-Eintrag (keine Adminrechte nötig, deinstallierbar über „Apps & Features“).
Portabel ohne Installation: `gachahub.exe`. (SmartScreen-Warnung: „Weitere Informationen“ → „Trotzdem ausführen“.)

**Linux** (x86_64), eine Zeile im Terminal:

```bash
curl -fsSL https://raw.githubusercontent.com/Poppey2001/gachahub/main/packaging/linux/get.sh | bash
```

Oder `gachahub-linux-x86_64.tar.gz` herunterladen, entpacken und `./install.sh` ausführen
(`sudo ./install.sh --system` für alle Benutzer). GachaHub erscheint danach im Anwendungsmenü.
Deinstallieren: `~/.local/share/gachahub/uninstall.sh`.

### Updates

GachaHub aktualisiert sich selbst: Beim Start wird nach einer neuen Version gesucht, oben rechts
erscheint dann „⬆ GachaHub x.y“. Unter *Einstellungen → Allgemein → GachaHub* lässt sich der
Kanal wählen: **Stabil** oder **Vorabversionen** (werden bei jeder Änderung auf `main` automatisch gebaut).

### Neues Release erstellen

- **Vorabversion:** passiert automatisch bei jedem Push auf `main`.
- **Stabiles Release:** GitHub → *Actions → Release → Run workflow*, Version eintragen (z. B. `v0.17.0`).
  Danach die Version in `Cargo.toml` erhöhen.

## Selbst bauen

Voraussetzung: [Rust](https://rustup.rs) (stable).

```bash
cargo run --release
```

Das Binary liegt danach unter `target/release/gachahub` (Windows: `target\release\gachahub.exe`).
Unter Windows reicht die Rust-Installation mit den MSVC Build Tools (Visual Studio Installer →
„Desktopentwicklung mit C++“).

Unter Linux werden zur Laufzeit die üblichen Grafik-/Fenster-Bibliotheken
(X11 oder Wayland, OpenGL) benötigt – auf jedem Desktop-System sind diese vorhanden.
Für Datei-Dialoge wird das XDG-Desktop-Portal verwendet.

Tests:

```bash
cargo test --workspace
```

## Projektstruktur

```text
crates/
├── gachahub-core/   # Logik: Provider, Downloads, Runner, Mods, XXMI, Einstellungen
│   ├── game-manifests/   # games.json + compatibility.json
│   └── postinstall/      # Post-Install-Profile (Genshin)
└── gachahub-app/    # Native GUI (egui/eframe), Binary „gachahub“
    └── assets/           # Icon + Inter-Schrift (SIL OFL)
assets/
├── branding/        # App-Icon
└── game-assets/     # optionale Artworks pro Spiel
```

## Spiel-Icons

Jedes Spiel hat ein eigenes GachaHub-Icon (`assets/game-icons/*.svg`, eigene Gestaltung,
keine offiziellen Logos). Sobald ein Spiel installiert/importiert ist, liest GachaHub das
**offizielle Icon direkt aus der Spiel-EXE** aus (funktioniert auch unter Linux) und zeigt
dieses an. Zusätzlich lädt GachaHub für alle Spiele das offizielle Icon zur Laufzeit (HoYoPlay-API,
App Store oder Spiel-Website, abschaltbar). Reihenfolge: eigenes Artwork › offizielles Icon ›
Icon aus der EXE › GachaHub-Icon.

## Eigene Artworks

Lege Bilder unter `~/.local/share/gachahub/game-assets/<spiel-id>/` (oder `assets/game-assets/`) ab:
`background.webp|png|jpg`, `icon.*`, `logo.*`. Ohne Artwork nutzt GachaHub einen
generierten Hintergrund in den Akzentfarben des Spiels.

## Einstellungen

Alle Einstellungen werden als JSON gespeichert:
Linux `~/.config/gachahub/config.json`, Windows `%APPDATA%\gachahub\config\config.json`.

Weitere Doku: [ARCHITECTURE.md](ARCHITECTURE.md), [RUNNERS.md](RUNNERS.md),
[XXMI.md](XXMI.md), [COMPATIBILITY.md](COMPATIBILITY.md).
