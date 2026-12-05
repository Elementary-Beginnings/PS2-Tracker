#!/bin/bash
# E2E stress test: the stats overlay across focus changes (Linux, X11).
#
# Xvfb + xfwm4, a fullscreen stand-in for the game (tools/e2e/grabwin.c, same
# WM_CLASS as PlanetSide 2), another program (tools/e2e/plainwin.c) and the
# main window. A session runs (tools/fake_ess.py) with a background opacity of
# 30 %. Many focus changes: game <-> other program, quick bursts, and page
# changes in the main window in between. After every return to the game the
# overlay window is measured (tools/e2e/alphaprobe.c, its own ARGB content):
#   - mapped (with auto hide) or still mapped (without)
#   - card alpha 77..100 and constant, the same X window, visual and depth
#   - window type still on-screen display, size = measured content size
#
#   AUTO_HIDE=true|false (default true), CYCLES (default 20)
# Prefix WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 to
# check the NVIDIA set-up. Needs what tools/e2e/overlay_alpha.sh needs plus
# xdotool and xprop. Only processes on its own display are stopped.
set -u
D=${E2E_DISPLAY:-:76}
PORT=${E2E_ESS_PORT:-8796}
AUTO_HIDE=${AUTO_HIDE:-true}
CYCLES=${CYCLES:-20}
REPO=$(cd "$(dirname "$0")/../.." && pwd)
O=$(mktemp -d /tmp/ps2t-e2e-focus.XXXXXX)
cd "$REPO" || exit 1
for c in alphaprobe grabwin plainwin; do
  libs="-lX11"; [ $c = alphaprobe ] && libs="-lX11 -lXcomposite"
  gcc -O1 -o "$O/$c" "tools/e2e/$c.c" $libs || exit 1
done

cleanup() {
  for n in ps2-tracker xfwm4 alphaprobe grabwin plainwin; do
    for p in $(pgrep -x "$n"); do
      tr '\0' '\n' < "/proc/$p/environ" 2>/dev/null | grep -qx "DISPLAY=$D" && kill "$p"
    done
  done
  for v in FAKE VITE XVFB; do [ -n "${!v:-}" ] && kill "${!v}" 2>/dev/null; done
  [ -s "$O/dbus.pid" ] && kill "$(cat "$O/dbus.pid")" 2>/dev/null
}
trap cleanup EXIT

export DISPLAY=$D
dbus-daemon --session --fork --print-address=1 --print-pid=1 > "$O/dbus.out"
export DBUS_SESSION_BUS_ADDRESS=$(sed -n 1p "$O/dbus.out")
sed -n 2p "$O/dbus.out" > "$O/dbus.pid"
OWN=5428000000000000042
python3 tools/fake_ess.py --own $OWN --kills 500 --interval 2 --port "$PORT" > "$O/fake_ess.log" 2>&1 & FAKE=$!
pnpm exec vite preview --port 1420 --strictPort > "$O/vite.log" 2>&1 & VITE=$!
Xvfb "$D" -screen 0 1920x1080x24 > "$O/xvfb.log" 2>&1 & XVFB=$!
sleep 2
xfwm4 --compositor=off > "$O/xfwm4.log" 2>&1 &
sleep 1
T=$O/home
mkdir -p "$T/config/ps2-tracker"
cat > "$T/config/ps2-tracker/config.toml" <<EOF
[[character]]
name = "E2eOwn"
id = "$OWN"
faction_id = 2

[overlay]
enabled = true
anchor = "top-right"
x = 24
y = 24
background_opacity = 0.3
show_toasts = false
auto_hide = $AUTO_HIDE

[ui]
setup_done = true
EOF
env XDG_CONFIG_HOME="$T/config" XDG_DATA_HOME="$T/data" XDG_STATE_HOME="$T/state" \
  PS2_TRACKER_ESS_URL="ws://127.0.0.1:$PORT" PS2_TRACKER_NO_DMABUF_FIX=1 RUST_LOG=info \
  ./target/debug/ps2-tracker > "$O/stdout.log" 2>&1 &
L=$T/state/ps2-tracker/ps2-tracker.log
"$O/grabwin" 0 0 1920 1080 0 900 > "$O/grabwin.log" 2>&1 &
"$O/plainwin" "Other program" 900 &
sleep 12
fail=0
ok() { echo "ok   $1"; }
bad() { echo "FAIL $1"; fail=1; }

XID=$(grep -o 'window="overlay" xid="0x[0-9a-f]*"' "$L" | head -1 | grep -o '0x[0-9a-f]*')
GAME=$(xdotool search --class steam_app_218230 | head -1)
OTHER=$(xdotool search --name '^Other program$' | head -1)
MAIN=$(xdotool search --name '^PS2 Session Tracker$' | head -1)
[ -n "$XID" ] && [ -n "$GAME" ] && [ -n "$OTHER" ] && [ -n "$MAIN" ] && ok "windows found (overlay $XID)" \
  || { bad "windows missing: overlay=$XID game=$GAME other=$OTHER main=$MAIN"; exit 1; }
grep -q 'SESSION_STARTED' "$L" && ok "session running" || bad "no session"

focus() { xdotool windowactivate --sync "$1" 2> /dev/null || xdotool windowactivate "$1"; sleep "${2:-0.7}"; }
# nav entries of the main window (sidebar, 1280x820): Live .. Settings
NAV_Y=(116 154 192 230 305 343 381 446 484)
page() { focus "$MAIN" 0.4; xdotool mousemove --window "$MAIN" 70 "${NAV_Y[$1]}" click 1; sleep 0.4; }
measure() { # label -> one line in $O/samples.txt
  local line type
  line=$("$O/alphaprobe" "$XID" 100 1)
  type=$(xprop -id "$XID" _NET_WM_WINDOW_TYPE 2>/dev/null | grep -o 'ON_SCREEN_DISPLAY' | head -1)
  echo "$1 $line type=${type:-none}" >> "$O/samples.txt"
}

focus "$GAME" 1.5
measure start
for i in $(seq 1 "$CYCLES"); do
  focus "$OTHER"
  measure "c$i-other"
  [ $((i % 3)) = 0 ] && page $((i % 9))
  [ $((i % 4)) = 0 ] && for k in 1 2 3 4 5; do focus "$OTHER" 0.1; focus "$GAME" 0.1; done
  focus "$GAME" 0.9
  measure "c$i-game"
done

# the page changes really happen: Settings page, then a picture of it
page 8; import -window "$MAIN" "$O/main-settings.png"
first=$(grep '^start ' "$O/samples.txt")
vis=$(echo "$first" | grep -o 'visual=0x[0-9a-f]*'); depth=$(echo "$first" | grep -o 'depth=[0-9]*')
want=$(grep -o 'stats placed: preset=[a-z]*, size=[0-9]*x[0-9]*' "$L" | tail -1 | grep -o '[0-9]*x[0-9]*$')
games=$(grep -E '^(start|c[0-9]+-game) ' "$O/samples.txt")
n=$(echo "$games" | wc -l)
modes=$(echo "$games" | grep -o 'alpha_mode=[0-9]*' | cut -d= -f2 | sort -n)
lo=$(echo "$modes" | head -1); hi=$(echo "$modes" | tail -1)
[ "$(echo "$games" | grep -c 'alpha_mode=')" = "$n" ] && ok "overlay mapped after every return to the game ($n)" || bad "overlay not mapped after some returns: $(echo "$games" | grep -v alpha_mode | head -3 | tr '\n' ';')"
[ -n "$lo" ] && [ "$lo" -ge 77 ] && [ "$hi" -le 100 ] && [ $((hi - lo)) -le 3 ] && ok "card alpha $lo..$hi for 30 % in all $n samples" || bad "card alpha $lo..$hi"
[ "$(echo "$games" | grep -c "$vis")" = "$n" ] && [ "$(echo "$games" | grep -c "$depth ")" = "$n" ] && ok "same window, $depth, $vis throughout" || bad "visual/depth changed"
[ "$(echo "$games" | grep -c 'type=ON_SCREEN_DISPLAY')" = "$n" ] && ok "window type stays on-screen display" || bad "window type lost: $(echo "$games" | grep -c 'type=none') samples"
[ "$(echo "$games" | grep -c "size=$want ")" = "$n" ] && ok "window size $want throughout" || bad "size differs from $want"
others=$(grep -E '^c[0-9]+-other ' "$O/samples.txt")
if [ "$AUTO_HIDE" = true ]; then
  [ "$(echo "$others" | grep -c unmapped)" = "$CYCLES" ] && ok "hidden while the other program has the focus" || bad "not hidden in $((CYCLES - $(echo "$others" | grep -c unmapped))) cycles"
else
  [ "$(echo "$others" | grep -c alpha_mode)" = "$CYCLES" ] && ok "stays visible without auto hide" || bad "hidden without auto hide"
fi
echo "focus changes logged: $(grep -c 'game focus changed' "$L"); samples: $O/samples.txt"
exit $fail
