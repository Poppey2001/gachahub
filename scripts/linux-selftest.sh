#!/usr/bin/env bash
# GachaHub Linux-Test: bereitet eine frische Linux-Maschine (VM, Steam Deck, PC) vor,
# installiert nacheinander Spiele mit GachaHubs eigenem Downloader, startet sie unter Proton
# und sammelt alle Berichte in EINER Datei zum Zurueckschicken.
#
# Benutzung:
#   bash linux-selftest.sh                    # ALLE Spiele nacheinander
#   bash linux-selftest.sh gfl2               # nur ein Spiel
#   bash linux-selftest.sh genshin gfl2       # nur diese Spiele
#   KEEP=1 bash linux-selftest.sh wuwa        # Spiel nach dem Test NICHT loeschen
#   WORK=/mnt/gross bash linux-selftest.sh    # anderer Ordner (braucht ~150-250 GB frei)
#   TAG=v0.22.0-pre.58 bash linux-selftest.sh # bestimmte Version statt der neuesten
set -u
GAMES=("$@")
# Standard: ALLE Spiele nacheinander (jedes wird danach geloescht). Einzelne: IDs als Parameter.
[ ${#GAMES[@]} -eq 0 ] && GAMES=(all)
[ "${GAMES[0]}" = all ] && GAMES=(gfl2 wuwa genshin hsr pgr tof nte endfield reverse1999 snowbreak arknights zzz hi3 silverpalace)
say() { printf '\n== %s\n' "$*"; }
if [ "$(id -u)" = 0 ] && [ "${ALLOW_ROOT:-0}" != 1 ]; then
  echo "Bitte NICHT als root starten (Proton/umu laufen als root oft nicht, alle Spiele enden dann mit Code 1)."
  echo "Starte als normaler Benutzer; sudo wird bei Bedarf selbst gefragt. (Trotzdem als root: ALLOW_ROOT=1)"
  exit 1
fi
say "1/4 Abhaengigkeiten"
if command -v apt-get >/dev/null; then
  sudo apt-get update -qq && sudo apt-get install -y util-linux e2fsprogs parted python3 curl tar gzip libudev1 xvfb x11-utils \
    mesa-vulkan-drivers libgl1-mesa-dri ffmpeg gstreamer1.0-libav gstreamer1.0-plugins-good gstreamer1.0-plugins-bad \
    libgtk-3-0 libxkbcommon-x11-0 || echo "(apt teilweise fehlgeschlagen, ich versuche trotzdem weiter)"
elif command -v dnf >/dev/null; then
  # Fedora: Grundpakete; H.264-Codecs gibt es nur ueber RPM Fusion (fuer GFL2 u.a. noetig)
  sudo dnf install -y util-linux e2fsprogs parted python3 curl tar gzip systemd-libs xorg-x11-server-Xvfb \
    xorg-x11-utils ImageMagick mesa-vulkan-drivers mesa-dri-drivers vulkan-loader gtk3 libxkbcommon-x11 \
    gstreamer1-plugins-good gstreamer1-plugins-bad-free || echo "(dnf teilweise fehlgeschlagen, ich versuche trotzdem weiter)"
  if ! rpm -q rpmfusion-free-release >/dev/null 2>&1; then
    sudo dnf install -y "https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm" || true
  fi
  # Protons eingebautes gst-libav braucht FFmpeg 4 (libavfilter.so.7), Fedora hat nur neuere
  sudo dnf install -y compat-ffmpeg4 || echo "(compat-ffmpeg4 fehlt: GFL2-Videos gehen evtl. nicht)"
  sudo dnf install -y --allowerasing ffmpeg gstreamer1-plugin-libav || echo "(Codecs nicht installiert: GFL2 kann sich beenden)"
elif command -v pacman >/dev/null; then
  sudo pacman -S --needed --noconfirm util-linux e2fsprogs parted python curl tar xorg-server-xvfb xorg-xwininfo vulkan-icd-loader \
    mesa ffmpeg gst-libav gst-plugins-good gst-plugins-bad gtk3 libxkbcommon-x11 || true
else
  echo "Unbekannte Distribution: bitte python3, curl, Vulkan-Treiber und gstreamer-libav selbst installieren."
fi

# Neue/leere Platte einrichten: partitionieren, formatieren, einhaengen (loescht ALLES darauf!)
setup_new_disk() {
  echo "Ganze Laufwerke:"; lsblk -dno PATH,SIZE,MODEL,TYPE | awk '$NF=="disk"'
  read -rp "Welches Laufwerk einrichten? (z.B. /dev/sdb): " disk
  [ -b "$disk" ] || { echo "$disk ist kein Laufwerk"; exit 1; }
  rootdisk=$(lsblk -no PKNAME "$(findmnt -no SOURCE /)" 2>/dev/null | head -1)
  if [ -n "$rootdisk" ] && [ "/dev/$rootdisk" = "$disk" ]; then echo "Das ist die System-Platte, Abbruch."; exit 1; fi
  if lsblk -rno MOUNTPOINT "$disk" | grep -q .; then echo "$disk hat eingehaengte Partitionen, Abbruch (erst aushaengen)."; exit 1; fi
  echo; lsblk "$disk"
  echo "ACHTUNG: ALLE Daten auf $disk werden GELOESCHT."
  read -rp "Zur Bestaetigung genau '$disk' eintippen: " ok
  [ "$ok" = "$disk" ] || { echo "Abgebrochen."; exit 1; }
  sudo parted -s "$disk" mklabel gpt mkpart gachahub ext4 1MiB 100% || exit 1
  sudo partprobe "$disk" 2>/dev/null; sleep 2
  part=$(lsblk -rno PATH,TYPE "$disk" | awk '$2=="part"{print $1; exit}')
  [ -b "$part" ] || { echo "Partition nicht gefunden"; exit 1; }
  sudo mkfs.ext4 -F -L gachahub "$part" || exit 1
  mp="/mnt/gachahub"; sudo mkdir -p "$mp" && sudo mount "$part" "$mp" && sudo chown "$USER" "$mp" || exit 1
  echo "Eingerichtet: $part -> $mp (nur bis zum Neustart eingehaengt)"
  WORK="$mp/GachaHub-selftest"
}
# Ziel-Festplatte: WORK=/pfad setzen, sonst Auswahl aus ALLEN Laufwerken (auch nicht eingehaengten)
choose_drive() {
  echo "Laufwerke und Partitionen:"
  lsblk -o NAME,SIZE,FSTYPE,LABEL,MOUNTPOINT,TYPE 2>/dev/null | grep -v loop
  echo
  mapfile -t PARTS < <(lsblk -rno PATH,TYPE,FSTYPE,MOUNTPOINT 2>/dev/null | awk '$2=="part" && $3!="" && $3!~/swap|vfat|crypto/ {print $1" "$4}')
  i=0; for l in "${PARTS[@]}"; do i=$((i+1)); echo "  $i) ${l%% *}  ${l#* }" | sed 's/  $/  (nicht eingehaengt)/'; done
  echo "  p) Pfad selbst eintippen"
  echo "  n) NEUE/leere Platte einrichten (formatiert sie!)"
  read -rp "Nummer, p oder n waehlen (Enter = $HOME): " pick
  if [ "$pick" = n ]; then
    setup_new_disk
  elif [ "$pick" = p ]; then
    read -rp "Ordner (z.B. /mnt/hdd): " WORK
  elif [[ "$pick" =~ ^[0-9]+$ ]] && [ "$pick" -ge 1 ] && [ "$pick" -le "${#PARTS[@]}" ]; then
    dev="${PARTS[$((pick-1))]%% *}"; mp="$(lsblk -no MOUNTPOINT "$dev" | head -1)"
    if [ -z "$mp" ]; then
      mp="/mnt/gachahub-$(basename "$dev")"; echo "Haenge $dev nach $mp ein ..."
      sudo mkdir -p "$mp" && sudo mount "$dev" "$mp" || { echo "Einhaengen fehlgeschlagen (Dateisystem? Neue Platte erst formatieren: sudo mkfs.ext4 $dev)"; exit 1; }
      sudo chown "$USER" "$mp" 2>/dev/null
    fi
    WORK="$mp/GachaHub-selftest"
  else
    WORK="$HOME/GachaHub-selftest"
  fi
}
[ -z "${WORK:-}" ] && choose_drive
# Ordner anlegen und dem aktuellen Benutzer geben (auch Reste eines frueheren root-Laufs)
mkdir -p "$WORK" 2>/dev/null || sudo mkdir -p "$WORK"
if [ ! -w "$WORK" ] || [ -n "$(find "$WORK" -maxdepth 3 ! -user "$(id -un)" -print -quit 2>/dev/null)" ]; then
  sudo chown -R "$(id -un):$(id -gn)" "$WORK" || echo "chown fehlgeschlagen"
fi
cd "$WORK" || { echo "Kein Zugriff auf $WORK (Laufwerk eingehaengt und beschreibbar?)"; exit 1; }
echo "Arbeitsordner: $WORK"

say "2/4 Speicherplatz"
df -h "$WORK" | tail -1
FREE_GB=$(df -BG --output=avail "$WORK" | tail -1 | tr -dc 0-9)
[ "${FREE_GB:-0}" -lt 150 ] && echo "ACHTUNG: nur ${FREE_GB} GB frei. Endfield/ToF/Genshin brauchen 130-180 GB; kleine Spiele gehen."

say "3/4 GachaHub laden"
TAG="${TAG:-$(curl -fsSL "https://api.github.com/repos/Poppey2001/gachahub/releases?per_page=1" | python3 -c 'import json,sys;print(json.load(sys.stdin)[0]["tag_name"])')}"
echo "Version: $TAG"
rm -f gachahub.tar.gz; curl -fL -o gachahub.tar.gz "https://github.com/Poppey2001/gachahub/releases/download/$TAG/gachahub-linux-x86_64.tar.gz" || exit 1
rm -rf bin && mkdir bin && tar -xzf gachahub.tar.gz -C bin
BIN=$(find bin -type f -name gachahub | head -1)
[ -z "$BIN" ] && { echo "gachahub-Programm im Archiv nicht gefunden"; exit 1; }
chmod +x "$BIN"

say "4/4 Spiele testen (jeweils ca. 10-60 Min.)"
REPORT="$WORK/ergebnis.txt"
{
  echo "GachaHub $TAG"; uname -a; grep PRETTY /etc/os-release
  lspci 2>/dev/null | grep -iE "vga|3d" || echo "(keine GPU erkannt: Software-Rendering)"
} > "$REPORT"
# Mit Desktop-Anzeige direkt starten, sonst virtuelle Anzeige (xvfb)
RUN=("$BIN")
[ -z "${DISPLAY:-}" ] && RUN=(xvfb-run -a -s "-screen 0 1280x800x24" "$BIN")
# Vorab-Test: startet umu/Proton ohne Spiel und schreibt die Ausgabe in den Bericht
UMU="$HOME/.local/share/gachahub/tools/umu/umu/umu-run"
if [ -x "$UMU" ]; then
  say "Vorab-Test umu/Proton (wineboot)"
  { echo; echo "##### umu-Vorabtest (Benutzer: $(id -un), DISPLAY=${DISPLAY:-leer})"
    GAMEID=0 PROTONPATH=GE-Proton PROTON_USE_WINED3D=1 timeout 600 "${RUN[@]:0:0}" "$UMU" wineboot -u 2>&1 | tail -40 | cut -c1-240
    echo "Exit: ${PIPESTATUS[0]}"; } | tee -a "$REPORT"
fi
for g in "${GAMES[@]}"; do
  say "Test: $g"
  d="$WORK/games/$g"; mkdir -p "$d"
  ( cd "$WORK" && "${RUN[@]}" --selftest "$g" "$d" ) 2>&1 | tee "$WORK/log-$g.txt"
  { echo; echo "##### $g"; cat "$WORK/gachahub-selftest-$g.txt" 2>/dev/null || echo "kein Bericht (Absturz?)"
    for l in "$d"/proton-logs/*.log; do [ -f "$l" ] && { echo "--- $(basename "$l") (Fehlerzeilen)"; grep -aE "err:|Unhandled|Failed" "$l" | tail -25 | cut -c1-240; }; done
  } >> "$REPORT"
  [ "${KEEP:-0}" = 1 ] || rm -rf "$d"
done
tar -czf "$WORK/gachahub-testergebnis.tar.gz" -C "$WORK" ergebnis.txt log-*.txt 2>/dev/null
say "FERTIG. Schick mir diese Datei: $WORK/gachahub-testergebnis.tar.gz (oder den Inhalt von ergebnis.txt)"
