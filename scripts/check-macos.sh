#!/bin/bash
# Opens Fuka.app on a Mac the way a person would and walks through it with the pointer and the
# keyboard, taking a picture of every step. It fails when the app quits, when something that has to
# be on the screen is not, or when the log has a panic. It starts from an account that never ran
# Fuka, so it stops when there are settings already. The terminal it runs in needs the permissions
# for screen recording and accessibility, which GitHub's machines give their shell.
#
#   scripts/check-macos.sh Fuka.app seen
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
bundle="$(cd "${1:?which Fuka.app}" && pwd)"
seen="${2:-seen}"; mkdir -p "$seen"; seen="$(cd "$seen" && pwd)"
fuka="$bundle/Contents/MacOS/fuka"
config="$HOME/Library/Application Support/fuka"
log="$HOME/Library/Caches/fuka/fuka.log"
[ -e "$config" ] && { echo "Fuka has settings here already: $config"; exit 1; }

work="$(mktemp -d)"; songs="$HOME/Music/fuka-songs"
swiftc -O -o "$work/drive" "$here/check-macos.swift" || exit 1
drive() { "$work/drive" "$@"; }
pid=; bad=0
wrong() { echo "PROBLEM: $*" | tee -a "$seen/problems.txt"; bad=1; }
alive() { kill -0 "$pid" 2>/dev/null || { wrong "the app quit: $1"; finish; }; }
shot() { screencapture -x "$seen/$1.png" || wrong "no picture of $1"; alive "$1"; }
tree() { drive tree "$pid" > "$seen/$1.txt"; }
# the tree of a page can lag behind its picture, so a name is waited for
press() {
  for _ in 1 2 3 4 5 6; do drive press "$pid" "$1" 2>/dev/null && return 0; sleep 1; done
  wrong "'$1' is not on the screen${2:+ ($2)}"; return 1
}
# footprint is what Activity Monitor calls Memory
cost() {
  alive "$1"
  printf '%-28s footprint %-9s resident %4d MB\n' "$1" \
    "$(footprint -p "$pid" 2>/dev/null | sed -n 's/.*Footprint: \([0-9.]* [KMG]B\).*/\1/p' | head -1 | tr -d ' ')" \
    "$(($(ps -o rss= -p "$pid") / 1024))" | tee -a "$seen/cost.txt"
}
finish() {
  screencapture -x "$seen/end.png"
  cp "$log" "$seen/" 2>/dev/null || wrong "there is no log"
  cp "$config/settings.toml" "$seen/" 2>/dev/null
  find "$HOME/Library/Logs/DiagnosticReports" -iname '*fuka*' -exec cp {} "$seen/" \; 2>/dev/null
  ls "$seen" | grep -E '\.(ips|crash|hang|spin)$' && wrong "macOS wrote a crash report"
  grep -E ' panic: ' "$seen/fuka.log" && wrong "the log has a panic"
  kill "$pid" 2>/dev/null
  rm -rf "$work"
  exit "$bad"
}

# four tones of two minutes with a name and a cover each, so the glass has colours to take
mkdir -p "$songs"
python3 - "$songs" <<'PY'
import array, math, struct, sys, zlib
folder, rate, long = sys.argv[1], 16000, 120
def chunk(kind, body): return struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body))
def cover(one, two, size=600):
    rows = b''
    for y in range(size):
        row = bytearray([0])
        for x in range(size):
            near = math.hypot(x - size * .62, y - size * .4) < size * .23
            mix = (x + y) / (2 * size)
            row += bytes([255, 236, 190]) if near else bytes(int(a + (b - a) * mix) for a, b in zip(one, two))
        rows += bytes(row)
    return b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', size, size, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(rows)) + chunk(b'IEND', b'')
def frame(kind, body): return kind + struct.pack('>IH', len(body), 0) + body
for number, (name, artist, note, one, two) in enumerate([
    ('Harbour Light', 'The Tones', 220, (230, 60, 90), (40, 20, 120)),
    ('Low Tide', 'The Tones', 262, (20, 150, 160), (10, 30, 70)),
    ('Paper Boat', 'Still Water', 330, (250, 170, 40), (170, 40, 40)),
    ('Deep Blue', 'Still Water', 196, (60, 110, 240), (20, 10, 50)),
], 1):
    wave = [int(5000 * math.sin(2 * math.pi * note * at / rate)) for at in range(rate)]
    sound = array.array('h', wave * long).tobytes()
    words = b''.join(frame(kind, b'\x03' + text.encode()) for kind, text in
        ((b'TIT2', name), (b'TPE1', artist), (b'TALB', 'Songs of ' + artist), (b'TRCK', str(number))))
    tags = words + frame(b'APIC', b'\x00image/png\x00\x03\x00' + cover(one, two))
    size = len(tags)
    tags = b'ID3\x03\x00\x00' + bytes([size >> 21 & 127, size >> 14 & 127, size >> 7 & 127, size & 127]) + tags
    tags += b'\x00' * (len(tags) % 2)
    body = b'WAVEfmt ' + struct.pack('<IHHIIHH', 16, 1, 1, rate, rate * 2, 2, 16) + b'data' + struct.pack('<I', len(sound)) + sound + b'id3 ' + struct.pack('<I', len(tags)) + tags
    open(f'{folder}/{number} {name}.wav', 'wb').write(b'RIFF' + struct.pack('<I', len(body)) + body)
PY
mkdir -p "$config"
# Fuka reads the file again whenever it changes, so a look is a matter of writing it
look() {
  printf '[general]\nlanguage = "%s"\n\n[library]\nfolders = ["%s"]\n\n[appearance]\n%s\n' \
    "$1" "$songs" "$2" > "$config/settings.toml"
  sleep 3
}
look en-US ''

drive allowed | tee "$seen/machine.txt"
drive screen 1440 900 | tee -a "$seen/machine.txt"; sleep 3
{ sw_vers; system_profiler SPDisplaysDataType SPAudioDataType; sysctl hw.memsize hw.ncpu; } >> "$seen/machine.txt"
open -n "$bundle"
for _ in $(seq 30); do pid="$(pgrep -x fuka | head -1)"; [ -n "$pid" ] && break; sleep 1; done
[ -n "$pid" ] || { wrong "the app does not start"; finish; }
sleep 12
drive windows "$pid" | tee "$seen/windows.txt"
drive tree "$pid" > /dev/null; sleep 2
shot welcome; tree welcome; cost started
drive menus "$pid" > "$seen/menus.txt"
press 'Continue offline' || finish
sleep 6
shot home-narrow; tree home; cost home

pages=('General' 'Music sources' 'Storage' 'Appearance' 'Liquid glass' 'Player' 'Screensaver' 'Lyrics' 'Playback' 'Sound' 'Connections' 'Keybinds' 'About')
walk() {
  for page in "${pages[@]}"; do
    press "$page" "$1" || continue
    sleep 2; shot "$1-$page"; tree "$1-$page"
  done
}
drive key cmd-,; sleep 3
drive place "$pid" 40 40 920 640; sleep 2
walk narrow; cost 'narrow walk'
drive place "$pid" 40 40 1400 860; sleep 2
walk wide; cost 'wide walk'

"$fuka" play "$songs"/*.wav; sleep 5
"$fuka" current | tee "$seen/current.json"
sleep 3; "$fuka" current | tee -a "$seen/current.json"
shot playing; tree playing; cost playing

press 'General'
for preset in Light Balanced Beautiful Balanced; do
  press "$preset" preset; sleep 4; shot "preset-$preset"; cost "preset $preset"
done

drive key /; sleep 1
drive type 'blur'; sleep 2; shot search; tree search
drive key return; sleep 2; shot search-results
drive key escape; sleep 1; drive key escape; sleep 1

cost 'glass off'
glass='Liquid glass@AXCheckBox'
press 'Liquid glass'; sleep 2; press "$glass"; sleep 4
shot glass-settings; tree glass-settings; cost 'glass on'
press 'General'; sleep 2; shot glass-general
press 'Player'; sleep 2; press 'Water moves with the music@AXCheckBox'; sleep 2; press 'General'; sleep 2
# a choice of one's own is what the last card brings back
press 'Light' preset; sleep 3; press 'Custom' preset; sleep 3; shot preset-Custom
press 'Beautiful' preset; sleep 3
press 'Home'; sleep 3; shot glass-home; tree glass-home
press 'Songs'; sleep 3; shot glass-songs; tree glass-songs
drive context "$pid" 'Low Tide'; sleep 2; shot glass-menu; tree glass-menu
drive key escape; sleep 1
press 'Albums'; sleep 2; press 'Songs of The Tones'; sleep 3; shot glass-album; tree glass-album
press 'Queue'; sleep 3; shot glass-queue
press 'Lyrics'; sleep 3; shot glass-lyrics
press 'Lyrics'; sleep 1
press 'Playback speed'; sleep 2; shot glass-speed
drive key escape; sleep 1
press 'Playlists'; sleep 2; press 'New playlist'; sleep 2; shot glass-dialog; tree glass-dialog
drive key escape; sleep 1
drive key cmd-k; sleep 2; shot glass-powerbar
drive key escape; sleep 1
"$fuka" next; sleep 2
press 'Now playing'; sleep 4; shot glass-now-playing; tree now-playing
drive key escape; sleep 2
drive key f; sleep 4; shot glass-player; drive key f; sleep 2
cost 'glass walk'

look en-US $'theme = "fuka/day"\nliquid = true'; shot day-glass
press 'Songs'; sleep 3; drive context "$pid" 'Low Tide'; sleep 2; shot day-menu; drive key escape
look en-US 'theme = "fuka/day"'; shot day
look vi 'liquid = true'; drive key cmd-,; sleep 3; shot vi-settings
look en-US ''

"$fuka" play "$songs/2 Low Tide.wav"; sleep 2
drive key m; sleep 3; shot mini; drive windows "$pid" | tee -a "$seen/windows.txt"
"$fuka" mini; sleep 2
[ "$(drive windows "$pid" | awk '$5 == 380' | wc -l)" -eq 0 ] || wrong 'the mini player stays open'

drive key cmd-,; sleep 2
press 'Screensaver'; sleep 1; press 'Try it' && sleep 5
shot saver; cost screensaver
drive click 600 400; sleep 2; shot saver-left

# what belongs to macOS rather than to the window
drive click 70 12; sleep 2; shot menu-bar; drive key escape; sleep 1
# macOS 26 draws the icon in a window of its own, so its place comes from the menu bar it belongs to
x="$(drive menus "$pid" | sed -n "s/.*AXMenuBarItem '.*' \([0-9]*\),[0-9]* .*/\1/p" | tail -1)"
drive click $((x + 17)) 12; sleep 2; shot menu-extra; drive key escape; sleep 1
drive context "$(pgrep -x Dock)" Fuka; sleep 2; shot dock-menu; drive key escape; sleep 1
drive key ctrl-cmd-f; sleep 4; shot full-screen; drive key ctrl-cmd-f; sleep 4; shot full-screen-left
drive key cmd-w; sleep 3; shot closed; alive 'the window closed'
drive windows "$pid" | tee -a "$seen/windows.txt"
open "$bundle"; sleep 5; shot reopened; tree reopened
drive has "$pid" Home || wrong 'the window does not come back'
drive key cmd-,; sleep 3
press 'Keybinds'; sleep 2; drive scroll 950 500 1200; sleep 2; shot keybinds-end

press 'Liquid glass'; sleep 2; press "$glass"; sleep 3; cost 'glass on again'
press "$glass"; sleep 3
shot glass-off; cost 'glass off again'
"$fuka" pause
sleep 90; cost 'idle for 90 s'

# a window dragged to a size comes back to it from the full screen; AppKit forgets a size that came
# from the accessibility API, as `place` sets it, so that one says nothing
size() { drive windows "$pid" | awk '$2 == 0 && $6 > 300 {print $5 "x" $6; exit}'; }
drive place "$pid" 60 40 1000 660; sleep 2
drive drag 1059 699 1299 769; sleep 2; before="$(size)"
drive key ctrl-cmd-f; sleep 5; echo "$before, full $(size)" | tee "$seen/sizes.txt"
drive key ctrl-cmd-f; sleep 5; after="$(size)"
[ "$before" = "$after" ] || wrong "the full screen turns a window of $before into one of $after"
finish
