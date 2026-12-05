#!/bin/bash
# E2E test of the stats overlay's transparency under Xvfb + xfwm4 (Linux, X11).
#
# Reads what the overlay window itself draws (its ARGB content through
# XComposite, tools/e2e/alphaprobe.c), not the screen, so the result does not
# depend on a compositor. Checked with a background opacity of 30 % while a
# session runs (tools/fake_ess.py, the duration and kill feed repaint the card):
#   1. the card's alpha matches the setting (30 % = 77, the gradient adds up
#      to 8 % at the bottom) and stays the same over 15 repaints, i.e. no
#      frame is painted over the previous one
#   2. the same after hiding and showing the overlay (--toggle-overlay) and
#      after the move mode (--toggle-edit, --finish-move)
#   3. the window has exactly the measured content size (it used to keep its
#      first, larger size, see `pin_size` in src-tauri/src/windows.rs)
#
# Run it with WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1
# in front to check the NVIDIA set-up of the app (the variables are passed on).
#
# Needs: Xvfb, xfwm4, xwininfo, dbus-daemon, gcc with the X11 and Xcomposite
# headers, Python with "websockets", a debug build (cargo build -p ps2-tracker)
# and the built frontend (pnpm build).
#
# Only processes on its own display are stopped at the end, never the desktop.
set -u
D=${E2E_DISPLAY:-:77}
PORT=${E2E_ESS_PORT:-8797}
REPO=$(cd "$(dirname "$0")/../.." && pwd)
O=$(mktemp -d /tmp/ps2t-e2e-alpha.XXXXXX)
cd "$REPO" || exit 1
gcc -O1 -o "$O/alphaprobe" tools/e2e/alphaprobe.c -lX11 -lXcomposite || exit 1

cleanup() {
  for n in ps2-tracker xfwm4 alphaprobe; do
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
python3 tools/fake_ess.py --own $OWN --kills 200 --interval 2 --port "$PORT" > "$O/fake_ess.log" 2>&1 & FAKE=$!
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
anchor = "bottom-right"
x = 0
y = 0
background_opacity = 0.3
show_toasts = false
EOF
env XDG_CONFIG_HOME="$T/config" XDG_DATA_HOME="$T/data" XDG_STATE_HOME="$T/state" \
  PS2_TRACKER_ESS_URL="ws://127.0.0.1:$PORT" PS2_TRACKER_NO_DMABUF_FIX=1 RUST_LOG=info \
  ./target/debug/ps2-tracker --hidden > "$O/stdout.log" 2>&1 &
cli() { env XDG_CONFIG_HOME="$T/config" XDG_DATA_HOME="$T/data" XDG_STATE_HOME="$T/state" timeout 15 ./target/debug/ps2-tracker "$@" > /dev/null 2>&1; }
L=$T/state/ps2-tracker/ps2-tracker.log
fail=0
ok() { echo "ok   $1"; }
bad() { echo "FAIL $1"; fail=1; }
sleep 12

XID=$(grep -o 'window="overlay" xid="0x[0-9a-f]*"' "$L" | head -1 | grep -o '0x[0-9a-f]*')
[ -n "$XID" ] && ok "overlay window found ($XID)" || { bad "no overlay window in the log"; exit 1; }
# card alpha of 15 samples: within 77..100 and constant (+-3)
check() {
  "$O/alphaprobe" "$XID" 1000 "$2" > "$O/$1.txt"
  modes=$(grep -o 'alpha_mode=[0-9]*' "$O/$1.txt" | cut -d= -f2 | sort -n)
  lo=$(echo "$modes" | head -1); hi=$(echo "$modes" | tail -1)
  if [ -z "$lo" ]; then bad "$1: no samples ($(head -1 "$O/$1.txt"))"; return; fi
  if [ "$lo" -ge 77 ] && [ "$hi" -le 100 ] && [ $((hi - lo)) -le 3 ]; then
    ok "$1: card alpha $lo..$hi for 30 % over $2 samples"
  else
    bad "$1: card alpha $lo..$hi, expected 77..100 and constant"
  fi
}
grep -q 'SESSION_STARTED' "$L" && ok "session running (fake ESS)" || bad "no session"
check repaints 15
cli --toggle-overlay; sleep 2; cli --toggle-overlay; sleep 2
check after-toggle 5
cli --toggle-edit; sleep 3; cli --finish-move; sleep 3
check after-move 5

want=$(grep -o 'stats placed: preset=[a-z]*, size=[0-9]*x[0-9]*' "$L" | tail -1 | grep -o '[0-9]*x[0-9]*$')
geo=$(xwininfo -id "$XID" | awk '/Width:/{w=$2} /Height:/{h=$2} END{print w "x" h}')
[ -n "$want" ] && [ "$geo" = "$want" ] && ok "window has the content size ($geo)" || bad "window $geo, placed as $want"
echo "logs: $O"
exit $fail
