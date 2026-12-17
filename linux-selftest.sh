#!/usr/bin/env bash
# GachaHub Linux-Test: bereitet eine frische Linux-Maschine (VM, Steam Deck, PC) vor,
# installiert nacheinander Spiele mit GachaHubs eigenem Downloader, startet sie unter Proton
# und sammelt alle Berichte in EINER Datei zum Zurueckschicken.
#
# Benutzung:
#   bash linux-selftest.sh                    # nur gfl2 (erster Test)
#   bash linux-selftest.sh all                # alle Spiele nacheinander
#   bash linux-selftest.sh genshin gfl2       # nur diese Spiele
#   KEEP=1 bash linux-selftest.sh wuwa        # Spiel nach dem Test NICHT loeschen
#   WORK=/mnt/gross bash linux-selftest.sh    # anderer Ordner (braucht ~150-250 GB frei)
#   TAG=v0.22.0-pre.58 bash linux-selftest.sh # bestimmte Version statt der neuesten
set -u
# Ziel-Festplatte: WORK=/pfad setzen, sonst Auswahl aus ALLEN Laufwerken (auch nicht eingehaengten)
choose_drive() {
  echo "Laufwerke und Partitionen:"
  lsblk -o NAME,SIZE,FSTYPE,LABEL,MOUNTPOINT,TYPE 2>/dev/null | grep -v loop
  echo
  mapfile -t PARTS < <(lsblk -rno PATH,TYPE,FSTYPE,MOUNTPOINT 2>/dev/null | awk '$2=="part" && $3!="" && $3!~/swap|vfat|crypto/ {print $1" "$4}')
  i=0; for l in "${PARTS[@]}"; do i=$((i+1)); echo "  $i) ${l%% *}  ${l#* }" | sed 's/  $/  (nicht eingehaengt)/'; done
  echo "  p) Pfad selbst eintippen"
  read -rp "Nummer oder p waehlen (Enter = $HOME): " pick
  if [ "$pick" = p ]; then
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
mkdir -p "$WORK" 2>/dev/null || sudo mkdir -p "$WORK" && sudo chown "$USER" "$WORK" 2>/dev/null
cd "$WORK" || { echo "Kein Zugriff auf $WORK (Laufwerk eingehaengt und beschreibbar?)"; exit 1; }
echo "Arbeitsordner: $WORK"
say() { printf '\n== %s\n' "$*"; }

say "1/4 Abhaengigkeiten"
if command -v apt-get >/dev/null; then
  sudo apt-get update -qq && sudo apt-get install -y python3 curl tar gzip libudev1 xvfb x11-utils \
    mesa-vulkan-drivers libgl1-mesa-dri ffmpeg gstreamer1.0-libav gstreamer1.0-plugins-good gstreamer1.0-plugins-bad \
    libgtk-3-0 libxkbcommon-x11-0 || echo "(apt teilweise fehlgeschlagen, ich versuche trotzdem weiter)"
elif command -v pacman >/dev/null; then
  sudo pacman -S --needed --noconfirm python curl tar xorg-server-xvfb xorg-xwininfo vulkan-icd-loader \
    mesa ffmpeg gst-libav gst-plugins-good gst-plugins-bad gtk3 libxkbcommon-x11 || true
else
  echo "Unbekannte Distribution: bitte python3, curl, Vulkan-Treiber und gstreamer-libav selbst installieren."
fi

say "2/4 Speicherplatz"
df -h "$WORK" | tail -1
FREE_GB=$(df -BG --output=avail "$WORK" | tail -1 | tr -dc 0-9)
[ "${FREE_GB:-0}" -lt 150 ] && echo "ACHTUNG: nur ${FREE_GB} GB frei. Endfield/ToF/Genshin brauchen 130-180 GB; kleine Spiele gehen."

say "3/4 GachaHub laden"
TAG="${TAG:-$(curl -fsSL "https://api.github.com/repos/Poppey2001/gachahub/releases?per_page=1" | python3 -c 'import json,sys;print(json.load(sys.stdin)[0]["tag_name"])')}"
echo "Version: $TAG"
curl -fL -o gachahub.tar.gz "https://github.com/Poppey2001/gachahub/releases/download/$TAG/gachahub-linux-x86_64.tar.gz" || exit 1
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
