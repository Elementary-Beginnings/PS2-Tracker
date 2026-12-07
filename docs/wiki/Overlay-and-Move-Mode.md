# Overlay and Move Mode

![Overlay styles](https://raw.githubusercontent.com/Elementary-Beginnings/ps2-tracker/main/docs/screenshots/overlay-styles.png)

## Overlay

A transparent, borderless, always-on-top and click-through window over the
game:

- blocks and presets (Minimal/Streamer/Full), three styles – **Card**
  (recommended), **Slim** (flat, no frame) and **Text only** (outline instead of
  a panel) –, size S/M/L/XL or automatic by monitor height;
- two separately positioned objects: the stats overlay and the
  achievement/voice pack pop-up (the pack image unchanged with its alpha
  channel, text with shadow, adjustable duration; image and text slide and
  scale in together and fade out, a pop-up that follows quickly replaces the
  text with a short pulse instead of flickering, and with *reduce motion* set
  in the system only a fade is used; the pop-up window is only mapped while a
  pop-up shows);
- widgets: session stats, comparison with lifetime, kill feed (optionally with
  your own class), weapon list, achievement and voice notifications, the pack's
  achievement background, compact mode (three kill feed rows), K/D incl.
  revives, and the optional block “Squad top 3”, see
  [Squad and Outfit Tracking](Squad-and-Outfit-Tracking);
- **Layout** (Overlay page, with a live preview on sample data): head line on
  or off; the stat tiles (K/D, K/D incl. revives, KPM, HSR, streak, kills,
  deaths, revives, XP/h) each on or off and in any order; the order of the
  blocks (session stats, comparison, kill feed, Squad top 3, weapons); the
  number of kill feed and weapon rows (1–10). *Default layout* goes back to the
  set of 1.3. The window always has exactly the size of its content and
  follows every change;
- kill feed rows are one line each: an icon (weapon for kills – or the
  picture of the weapon used, see *Settings → Appearance* –, skull for deaths,
  crossed-out person in violet for teamkills, vehicle for vehicle rows), a short label (*Kill*, *Death*, *Veh. kill*,
  *Veh. lost*, *TK*) and the other player with outfit tag; weapon names are
  shortened in the overlay (the quoted name such as *Butcher*, else the model
  code such as *LB00* or *MG-A1*; the tooltip and the live page show the full
  name);
- *Only show while the game window is active* hides the overlay while another
  window is in front (game window picker as on the
  [Crosshair](Crosshair#only-while-the-game-is-active) page);
- background opacity, font size, monitor, and the hotkey *Toggle overlay*
  (Ctrl+Shift+F10, see [Hotkeys](Hotkeys));
- position by anchor, offset and “Reset position” on the Overlay page, or
  directly over the game with the move layer; always fully on the monitor.

![Overlay page](https://raw.githubusercontent.com/Elementary-Beginnings/ps2-tracker/main/docs/screenshots/overlay.png)

## Move layer (Ctrl+F2)

![Move layer](https://raw.githubusercontent.com/Elementary-Beginnings/ps2-tracker/main/docs/screenshots/move-layer.png)

**Ctrl+F2** (or `ps2-tracker --toggle-edit`, or *Overlay → Move mode*) puts a
dimmed layer over the whole monitor of the game. On it, the stats overlay and
the pop-up are frames at their real size and position, with their real content.

- **Drag** with the mouse; the objects snap to the monitor edges and centre and
  to the other object (hold **Alt**: free), optionally a 10 px grid. The
  position in pixels is shown under the frame.
- **Keyboard** (always works): **Tab** switches the object, **arrow keys** 1 px,
  **Shift+arrows** 10 px, **Enter** or **Ctrl+F2** saves, **Esc** discards. The
  bar at the bottom also has *Save*, *Cancel*, *Reset* and *Move to monitor…*.
- **Finishing always works**: **Ctrl+Esc**, on Windows **Ctrl+Shift+F2** (key
  “Finish move mode”, changeable on the Overlay page) saves and ends – as a
  global hotkey for the whole move session, also while the game holds the
  cursor. Also: tray menu *Finish move mode*, the button on the Overlay page or
  the banner in the main window, `ps2-tracker --finish-move`, and by itself
  after 5 minutes without input (saves; adjustable or switchable off on the
  Overlay page). Discarding only with *Cancel* or Esc without a pointer grab.
- **If the game holds the mouse pointer** (mouse look), the layer shows *“The
  game holds the cursor”*: **press Esc in the game** (opens the game menu and
  releases the pointer) or work with Tab/arrow keys.
- Only when saving are the real windows moved, **once** (with a position check
  in the log). Positions are stored relative to the monitor (corner + offset).

![The game holds the cursor](https://raw.githubusercontent.com/Elementary-Beginnings/ps2-tracker/main/docs/screenshots/move-layer-grab.png)

**KDE/KWin and Ctrl+F2:** KWin often binds Ctrl+F2 to “Switch to Desktop 2”.
Then the app cannot register the key: the log shows
`hotkey registered failed hotkey=Ctrl+F2 …`, Settings and the Overlay page warn,
and the move layer suggests Ctrl+Escape or the tray menu. Free the key in the
KDE system settings (*Keyboard → Shortcuts → KWin*) or choose another key on the
Overlay page.

**Windows:** the layer maps positions through the area its window really has
(read from the backend), not through `devicePixelRatio` alone, and it is
placed with position first and size second, then checked again after 300 ms
(log `move layer does not cover the monitor, placing it again`). Before 1.4 a
move onto a monitor with another scale could rescale the layer and drop
objects off their real place, more the farther right. The overlay windows are
no longer created resizable on Windows (only GTK needs that), so they carry no
resize frame and no resize handles at their edges.

Technique: like the crosshair, the layer is an “on-screen display” window and
stays above the fullscreen game under KWin. Dragging happens inside the layer,
not through the window manager (KWin never moves OSD windows). The layer
requests the keyboard focus with `_NET_ACTIVE_WINDOW` and detects a pointer
grab with a short own `XGrabPointer` attempt. Log lines:
`move layer opened monitor=… focus=granted|denied pointer=free|grabbed`,
`move layer saved …` or `move layer cancelled`, then
`move layer finished via=hotkey|tray|button|cli|timeout`.

## KDE Plasma (Wayland)

Overlay and crosshair are separate, transparent Tauri/GTK windows.

### Why the app runs through XWayland

KWin orders windows in layers (`Window::belongsToLayer()` in
`kwin/src/window.cpp`):

`Above` (“Keep above others”) < `Notification` < `Active` (active fullscreen
window) < `Popup` < `CriticalNotification` < `OnScreenDisplay` < `Overlay`

A game in *Fullscreen Windowed* mode is an active fullscreen window and lies
**above** every “keep above” window. Only `CriticalNotification`,
`OnScreenDisplay` and `Overlay` are above it. A native Wayland window can choose
neither its position nor such a layer (GTK3/Tauri offer no layer shell); an X11
window through XWayland can set `_KDE_NET_WM_WINDOW_TYPE_ON_SCREEN_DISPLAY`.

That is why the app restarts itself once with `GDK_BACKEND=x11` in a Wayland
session (log: `backend="x11"`), sets the window type “on-screen display” for
crosshair and overlay (fallback `_NET_WM_WINDOW_TYPE_NOTIFICATION` for other
window managers) and maps the window once more. The windows take no focus and
stay click-through. The overlay has a fixed size (the measured size of its
content) and a position from anchor and offset; the log shows
`overlay placed: …` and `overlay position check requested=… actual=…`.

Switch off: untick *Settings → Appearance → Run windows through XWayland*
(`ui.x11_backend = false`) or set `PS2_TRACKER_WAYLAND=1`. Switch off only the
window type (diagnosis): `PS2_TRACKER_NO_OSD=1`.

### KWin window rule (recommended)

*System Settings → Window Management → Window Rules → Import* and load
`/usr/share/ps2-tracker/ps2-tracker.kwinrule` (in the repository
[`packaging/kde/ps2-tracker.kwinrule`](https://github.com/Elementary-Beginnings/ps2-tracker/blob/main/packaging/kde/ps2-tracker.kwinrule)).
The rule forces the **layer “On-screen display”** for overlay, pop-up and
crosshair (matched by window title), “Keep above others”, “Accept focus: no”,
and hides them from the taskbar, pager and window switcher. The rule property
“Layer” exists in KWin since at least 6.2. A KWin script is no alternative: in
the script API `layer` is read-only and `keepAbove` only lifts into `Above`.

### More

- **Transparency** needs a compositor; KWin always composites.
- **Click-through**: GTK input region; tao leaves a 1×1 pixel area at the top
  left clickable, which lies in the transparent border.
- **Hotkeys** under Wayland: see [Hotkeys](Hotkeys#desktop-shortcuts-wayland).
- **HiDPI/fractional scaling**: window size and position in physical pixels;
  the log names monitor, scaling and window position on every change.

## OBS browser source

Enable *Settings → OBS browser source* and add a browser source in OBS for
`http://127.0.0.1:47823/` (bound to `127.0.0.1` only). It shows the same blocks
as the overlay, including the kill feed and “Squad top 3”.

Use `127.0.0.1` or `localhost` with the configured port in the URL: the
endpoint answers only requests addressed to this computer (`Host`
`127.0.0.1:<port>`, `localhost:<port>` or `[::1]:<port>`); other names get
HTTP 421.
