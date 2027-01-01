# Changelog

Format after [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), versions
after [SemVer](https://semver.org/).

## [Unreleased]

## [1.9.2] – 2027-01-01

### Security

- **Dependencies:** zbus 5.19.3 (Linux, D-Bus) fixes a deadlock that could stop a D-Bus service from answering (RUSTSEC-2026-0752).

## [1.9.1] – 2026-12-31

### Fixed

- **Map:** the timer of the base you are at was missing when the holder was taking the base back, when touching letters made the name unreadable, and at Jord Amp Station. A bright background hides less.

## [1.9.0] – 2026-12-31

### Added

- **Map:** the timer of the base you are at is read while you play, without opening the in-game map: from the name, the time and the capture bar around the minimap. The option is now called *Read timers from the game screen*; it stays off until you switch it on.

### Fixed

- **Map:** timers above 5:30 were dropped or misread since 1.8.1. The game does show them when an attacker holds only some of the points.

## [1.8.1] – 2026-12-31

### Changed

- **Map:** closer to the in-game map: bases as white symbols on the colour of their owner, dark borders, a ring and the time left at a base with a running capture. Names no longer cover each other; zoom in for the rest.

### Fixed

- **Map:** with *Read timers from the in-game map* nearly every small base could be listed as a capture without a readable time. The app had measured the symbols at half their size and took the white line around every base for a timer.
- **Map:** only bases with a link to an enemy can have a timer, no timer has more than 5:30, and only a faction with a link there (or the holder taking the base back) can be the one the time runs for.
- **Map:** troop markers beside a base are no longer taken for a timer; the link Scarred Mesa Skydock – Regent Rock Garrison was missing.
- **Map:** when the holder takes a base back, the new time counts at once.

## [1.8.0] – 2026-12-30

### Added

- **Map:** captures under way with the time left. With *Read timers from the in-game map* (Map page, off by default) the app reads them from the picture of the game window while you have the in-game map open, and goes on counting when it is closed. Any screen format and zoom. Pictures are neither stored nor sent.

### Fixed

- **Map:** a capture that was reported while the answer of Census was under way was undone until the next answer.

## [1.7.0] – 2026-12-30

### Added

- **Map:** captures appear at once instead of up to 30 seconds later, with the tag of the outfit. Bases that were just defended are listed and marked too, and the list covers the last hour from the start.
- **Map:** bases that are probably contested are striped in the colour of the likely attacker and listed. This is an estimate, not a report of the game: bases at the front that were defended in the last ten minutes, or next to a base the enemy took in that time. 56 % of them are decided within ten minutes, of other bases at the front 7 %. *Contested* switches it off.
- **Map:** the details of a base say which factions can attack it.

### Fixed

- **Map:** when a continent opened or was locked, every base of it was listed as captured.

## [1.6.0] – 2026-12-30

### Added

- **Map:** who holds which base on every continent, with lattice, front lines, shares per faction and the latest captures. It opens in its own window for a second monitor (Map page or tray), remembers its place, follows the server and continent of your session, and can start with the app. Terrain pictures lie behind the territories; each is downloaded once from the ELME player guide and then cached.

### Changed

- The interface is built with Svelte 5.63 and TypeScript 7.1.

### Fixed

- **Live and History:** the space before the headshot mark in the kill feed and before *My class* was missing.

### Security

- zbus 5.19.2 and zvariant 5.15.2: a crafted D-Bus message could cut the app off from D-Bus or use up its memory (RUSTSEC-2026-0724, -0740, -0741).

## [1.5.2] – 2026-12-26

### Fixed

- **Command line and desktop shortcuts:** calling the app again while it runs (`ps2-tracker --toggle-edit`, a second click on the icon) ended the running session in the database for up to a minute and, with online sync on, could upload it unfinished. It also deleted a voice pack that was just removed, so *Undo* failed. Only the running app cleans up now.
- **Inactivity:** XP now counts as activity. Before, a session with only XP (repairs, ammo, spawns) was ended after 30 minutes and split into several sessions of zero length.
- **Settings → Sessions:** *End after inactivity*, *Streak milestone* and *Kill feed length* take effect at once instead of after a restart.
- **Windows update:** a running session is ended and saved before the installer starts; before, up to a minute of it was lost.
- **Squad:** deleting the data of a player whose session was still running and tracking them again soon after no longer loses the new session.
- **Overlay:** saving a setting no longer resets the overlay and pop-up windows to an older size (cut-off content).
- **Analytics:** the date filter and the date in the export file name use local time, like the list; before, sessions around midnight counted for the wrong day.

## [1.5.1] – 2026-12-22

### Security

- **Voice pack import:** a crafted binary `.rtst_vpk` could crash the app (objects that refer to each other in circles), freeze it, or make it use far more memory than the file is large (repeated objects, shared data, long arrays). References, repeated objects and all arrays now count towards the import limits; such a file is refused with a message.
- **Online sync, sign out:** signing out while the sign-in was just being renewed could leave a valid sign-in in the keyring, and the app stayed signed in. *Sign out* now waits for the renewal and revokes the new sign-in.
- **Online sync, switching off:** switching the sync off, signing out or changing the server address during a running upload now stops it; before, up to 19 more waiting sessions were still sent.
- **OBS endpoint:** switching the endpoint off (or changing the port) also ends open connections; before, a browser source that was already open went on receiving the session data.
- **Session import:** a file without an end time and with a last event in the far future is rejected.

### Fixed

- **Online sync:** with a session waiting for its upload and the stats server not reachable (offline, server switched off), the app repeated the request without a pause, which used a lot of CPU and flooded the server. It now tries again once a minute.
- **Event stream:** a connection attempt that was accepted but never answered (for example a network drop at the wrong moment) blocked the live tracking until a restart. It now ends after 90 s and is repeated.
- **History:** a session that is still running can no longer be deleted. Before, everything played until its end was lost, because the session had no entry to be saved to.

## [1.5.0] – 2026-12-18

### Added

- **Accuracy:** hits per shot fired, per weapon and for the session, with the lifetime accuracy next to it – on the live page (weapons table, tile, lifetime comparison), in Analytics (accuracy trend, aim table per weapon with shots per kill, A vs. B) and in the Excel export (Summary and Weapons). The values come from the public Census weapon stats (`characters_weapon_stat`): the counters at the session start are the baseline, read again every 5 minutes and twice after the session ends. Census updates them only when the game saves the stats, so the values lag behind during a session. Session data version 5 (`aim`); the baseline stays local and is neither exported nor synced.
- **Analytics: filter by own class.** *My class* splits K/D, KPM, HSR and the weapons chart by the class you played at each kill and death (sessions from data version 4).

### Changed

- **Database:** the wait for a lock held by another program (a backup tool, a database browser) is set explicitly to 5 s instead of relying on the library default.
- **Roadmap** (`docs/roadmap.md`) brought up to date: it still described the state after 0.2.0.

## [1.4.2] – 2026-12-14

Maintenance release with no change in behaviour.

### Changed

- **Dependencies:** Tauri 2.13 (tauri 2.13.1, @tauri-apps/api 2.13.0, dialog plugin 2.9.0), Svelte 5.60.2, Vite 8.4.1, chart.js 4.6.3, windows-sys 0.101 (Windows), rustls 0.23.48, getrandom 0.4.4.
- **serde 1.0.230:** serde 1.0.229 was withdrawn from crates.io by its authors.

## [1.4.1] – 2026-12-07

1.4.0 was tagged but never published (the release build stopped on a Tauri version check); 1.4.1 ships all changes listed under 1.4.0.

### Fixed

- Release build: `@tauri-apps/api` is pinned to the minor version of the `tauri` crate (2.12), which `tauri build` requires.

## [1.4.0] – 2026-12-07

### Security

- serde_json 1.0.157 (RUSTSEC-2026-0649, RUSTSEC-2026-0650: a `RawValue` from a map skipped the JSON validation, and parsing a `Value` from untrusted input could overflow the stack).

### Fixed

- Overlay cut off at the bottom (Linux and Windows): the window took the size of its content only once per settings change, so later changes were missed – class icons arriving from Census, rows filling up (a squad or kill feed row with badge and icon was taller than an empty one), late fonts or another monitor scale. The last squad or weapon row and the lower edge of the card were cut off. The overlay and the pop-up now report every real size change of their content, and feed, squad and weapon rows have a fixed height.
- Move mode on Windows: the move layer is placed with position first and size second and checked again after 300 ms, and it maps positions through the area its window really has instead of the device pixel ratio alone. A move onto a monitor with another scale could rescale the layer before, so frames were drawn and dropped off their real place, more the farther right.
- Windows: the overlay windows are no longer created resizable (only GTK on Linux needs it). On Windows that gave them a resize frame and resize handles over the edges of the webview; positions at the screen edge could be off by a few pixels. The window is positioned before and after its size is set, so a scale change between monitors cannot undo the size.
- Kill feed: teamkills had almost the colour of deaths (orange/brown, in the light theme nearly identical). Teamkills – your own and being killed by your team, which the app tells apart by the team IDs of the event stream – are violet now and have their own symbol and label; *Vehicle lost* is steel blue with a vehicle symbol. All feed colours are theme variables and checked for WCAG AA in both themes and on the overlay card (`tools/contrast.mjs`, `src/lib/contrast.test.ts`).
- Kill feed of the overlay: every row is one line (short labels *Kill*, *Death*, *Veh. kill*, *Veh. lost*, *TK*; fixed columns); "Vehicle lost" wrapped onto two lines before.

### Added

- Overlay layout: stat tiles each on or off and in any order, the order of the blocks (stats, comparison, kill feed, Squad top 3, weapons), the head line on or off, and the number of kill feed and weapon rows (1–10), with a live preview of the real overlay on the Overlay page. Without a stored layout the overlay looks as before.
- Kill feed: details of the other player – faction, outfit tag, battle rank and ASP, lifetime K/D with kills and deaths – on the live page (next to the name, in a tooltip and in an expandable row) and the outfit tag in the overlay. They come with the existing batched name lookup (one Census request per second at most, cached for the run).
- Kill symbol: a small green weapon symbol instead of "✕", or optionally the picture of the weapon used (loaded once per weapon from the Census image server, cached, tinted in the row colour; *Settings → Appearance*, on by default). Deaths show a skull, vehicle rows a vehicle.
- Squad page: *Manage players* – tracked, paused and formerly tracked players in one list with search, filter, sorting and multiple selection; pause/resume, remove (sessions kept), track again, delete sessions, delete all formerly tracked. Removing waits 8 seconds with *Undo* instead of a confirmation dialog. Optional automatic clean-up after a number of days without activity (off by default; sessions are kept).
- Online sync: *My characters* – main character and alts with status (confirmed, pending, rejected); add a character (an officer confirms it), set as main, remove or withdraw (not the main or the last confirmed character). Sessions are uploaded only for confirmed characters. Servers without this feature (404) show a short note instead.
- Colour scheme switch (dark, light, follow system) at the top of the sidebar, in the tray menu (*Colour scheme*) and as buttons in *Settings → Appearance*.
- Crosshair size from 25 to 600 % in steps of 5 % (slider, −/+, number field, *100 %*), with a preview at real pixels and magnified. Built-in crosshairs are drawn again for every size, so they stay sharp and centred; custom PNGs scale by whole numbers.

### Changed

- Crosshairs: new installations start smaller (75 %). Existing settings keep their look: the old whole-number scale becomes the size (2× = 200 %).
- Crosshairs with German names got English names: `punkt` → `dot-white`, `kreuz` → `cross-white`, `kreuz-punkt-gruen` → `cross-dot-green`, `kreis` → `circle-white`. The library files and the settings (crosshair and hit feedback) are renamed at the first start.
- Overlay: weapon names are shortened (the quoted name such as "Butcher", else the model code such as LB00 or MG-A1); the tooltip and the live page keep the full name.

## [1.3.1] – 2026-12-05

### Security

- Imports accept only what the open dialog or a drop onto the window can give: an existing file with the expected type (session `.json`/`.xlsx`, voice pack `.rtst_vpk`/`.zip` or a folder, sound `.ogg`/`.mp3`/`.wav`/`.flac`, crosshair `.png`) outside the app's own folders. Before, the import commands read any path they were given.
- Census API answers are read with an upper limit of 32 MB; a larger or broken answer ends with an error instead of being held in memory.
- Release builds: the updater signing key is no longer in the environment of the build steps (vite and the build scripts of the dependencies run there); the AppImage and the Windows setup are signed in a separate step after the build (`tools/updater_sign.sh`). The signatures stay bound to the version.
- CI: the secret scan (gitleaks) also checks the whole Git history, not only the files; CI and release builds use a fixed Rust release (1.100.1) instead of the moving `stable`.

### Added

- Log line `overlay x11 diagnostics` (Linux, X11/XWayland) after the overlay is shown, hidden or the focus changes: reason, focus state, configured opacity, the window's XID, visual, depth, window type and `_NET_WM_WINDOW_OPACITY`; at most one line per window every two seconds. It helps to find out why the overlay can lose its transparency when switching programs; the wiki page *Troubleshooting* says which lines to send. No change in behaviour.
- `tools/e2e/overlay_focus.sh`: end-to-end test of the overlay across focus changes (game, another program, page changes in the main window, quick bursts), with and without auto hide; checks after every return to the game that the overlay window keeps the configured opacity, its visual, its window type and its size. No change in the app.

## [1.3.0] – 2026-12-05

### Fixed

- Overlay transparency: the stats overlay and the pop-up window kept their first, larger window size after their content had become smaller (for example 360×420 instead of 336×321). With a right or bottom anchor the real window then reached past the monitor edge, onto the neighbouring monitor with two screens, and the window manager could move it. The windows now always have exactly the size of their content; the log line `overlay position check` shows `size`, `actual_size` and `size_ok`.
- Overlay transparency: the card stays invisible until the overlay has loaded your settings. Before, its first frames (and all frames, if loading the settings failed once) used the built-in default background opacity of 70 % instead of yours; a failed load is now retried.

### Changed

- Main window: the sidebar, buttons, menus and form fields share one look – consistent spacing and hover, pressed and keyboard focus states; empty states have tighter spacing; in narrow windows the menu button no longer covers the page title.

### Added

- Icons for every entry in the sidebar and in the menus (import, export, edit, remove, conditions, custom sound) and on buttons that used text symbols before (start, resume, stop, play, remove, refresh). The icons are line icons from Lucide (ISC license), drawn inline; `THIRD-PARTY-NOTICES.md` lists them.
- `tools/e2e/overlay_alpha.sh`: end-to-end test that reads what the overlay window draws (through XComposite) while a session repaints it and checks the configured opacity and the window size.

## [1.2.5] – 2026-12-04

### Changed

- Dependencies updated (no change in behaviour): `rust_xlsxwriter` 0.104 (Excel export), `zip` 9.8.2 (session files), `toml` 1.2.3 (configuration file), `chart.js` 4.6.2 (charts) and `svelte` 5.59.2 (user interface). `THIRD-PARTY-NOTICES.md` lists the new versions.

## [1.2.4] – 2026-11-27

### Fixed

- Linux (NVIDIA): the stats overlay could look almost opaque although its background opacity was set low, as if it lay two or three times on top of itself. The app now also starts WebKitGTK with `WEBKIT_DISABLE_COMPOSITING_MODE=1` for the NVIDIA driver, so the transparent windows are painted without accelerated compositing. Switch off with `PS2_TRACKER_NO_COMPOSITING_FIX=1` or `webkit_compositing_workaround = false` under `[ui]` in `config.toml`; a value you set yourself is kept.
- Overlay: the background blur behind the card is only used in the OBS browser source; in the app window there is nothing behind the page to blur. The overlay keeps a single background layer with the configured opacity (checked by a test).

## [1.2.3] – 2026-11-25

### Changed

- Discord Rich Presence: official builds use the ELME Discord application by default (the same application as the online sync). The field is now *Custom Discord application ID (optional)*; leave it empty for the default. The default ID is not shown in the settings, the log or the configuration file. A custom ID stays as it is; a stored copy of the default is cleared at start. Builds without the default (self-built) still need a custom ID.
- Overlay page: the hint on hotkeys under Wayland points to the wiki page *Hotkeys* instead of the README.
- Build: the separate build variable for the Rich Presence application (`DISCORD_APP_ID`) is gone; the ELME application from `SYNC_DISCORD_CLIENT_ID` is used for both.

## [1.2.2] – 2026-11-24

### Fixed

- Linux: the app no longer stops at start when the tray library (libayatana-appindicator3) is missing. On GNOME without a tray extension, and wherever no tray icon can be shown, closing the main window quits the app instead of leaving it running unseen, and "Start in the tray" opens the window.
- Windows: "Open folder" opens the folder through the Windows shell instead of starting explorer.exe with the path as its command line.
- Voice packs: a pack whose voicepack.toml was written on Windows (backslashes in file paths, or file names that differ in upper/lower case from the files) now loads on Linux too.
- Linux: without an X server (pure Wayland session without XWayland) global hotkeys are shown as not registered, with a hint to bind the command line switches to desktop shortcuts, instead of appearing to work.
- Settings are saved more robustly: saves that happen at the same moment no longer share a temporary file, and on Windows a save briefly retries when another program holds the configuration file open.
- Flatpak: the tray icon works; the bundle now contains libayatana-appindicator, which the GNOME runtime does not provide.

## [1.2.1] – 2026-11-24

### Fixed

- Windows: signing in to online sync (and the privacy link) opened a File Explorer window instead of the browser. Links now open with the default browser.

## [1.2.0] – 2026-11-24

### Added

- **Online sync** for ELME members (opt-in, off by default; *Settings →
  Online sync*): finished sessions of your own characters are uploaded to the
  ELME stats server (stats.elme.games) in the background. Sign-in with Discord
  (authorization code with PKCE, loopback redirect on 127.0.0.1); the refresh
  token is kept only in the system keyring (Secret Service on Linux, Credential
  Manager on Windows) and the sign-in is refused when there is none. Only
  characters the server lists as linked to your account are uploaded, squad
  sessions never. Persistent upload queue with retries (30 s up to 1 h,
  `Retry-After` on HTTP 429); *History* shows per session whether it is not
  synced, queued, synced or failed (with the reason), with *Upload now* /
  *Retry upload* in the detail view and *Upload existing sessions…* in the
  settings. *Sign out* and *Delete my online data…* in the settings. Without
  switching it on and signing in, the app makes no request to the stats server.
  Changing the API address while a sign-in or token refresh is running never
  hands a token of one server to the other. See the wiki page *Online Sync*.
- Online sync: more robust handling of server address changes. The built-in
  Discord client ID is used only with the default address
  (stats.elme.games); another address needs its own client ID. Changing the
  address asks for confirmation, says that the sign-in goes to that address,
  and signs out at the previous one. A notice is shown while another address
  is set.
- Online sync: answers of the stats server are read up to a size limit (1 MiB
  for JSON, the first 4 KiB of an error text); a larger answer counts as an
  error.
- Online sign-in: the local sign-in page serves connections side by side with
  a shorter read timeout, so the browser's return is answered right away.
- Online sync: when the stats server has not confirmed the character link yet,
  the settings say so and the sign-in is kept; the tracker asks again after
  15 minutes. A full storage quota marks the session as failed with the
  reason (not retried by itself). The settings show the storage quota next to
  the used space when the server sends it.
- Online sign-in: the local sign-in ports are 47831, 47832 and 47833, apart
  from the default port of the OBS endpoint (47823).
- Flatpak: permission `--talk-name=org.freedesktop.secrets` for the keyring of
  the online sync.
- Official builds can embed the Discord client ID of the stats server
  (repository variable `SYNC_DISCORD_CLIENT_ID`).

### Changed

- Database schema 4: new table `sync_queue` (online sync); older databases are
  migrated at start, no data is removed.
- OBS endpoint: stricter request validation. Only requests addressed to
  `127.0.0.1`, `localhost` or `[::1]` with the configured port are answered,
  others get HTTP 421 (OBS browser sources with `http://127.0.0.1:<port>/`
  work as before).
- `ps2-tracker-core`: new default feature `app` for everything the desktop
  app needs. With `default-features = false` the crate only reads, checks and
  summarises session files and writes the Excel export, without the Census,
  ESS, SQLite, keyring and voice pack dependencies.
- Exports (session file, chart image, voice pack ZIP) check the file chosen in
  the save dialog before writing: the extension of the format, an existing
  folder, a plain file and not inside the app's own folders.

### Security

- Voice pack import: a `.rtst_vpk` imported directly (XML or binary) takes
  the sound files it names from the folder it lies in (e.g. Downloads). Only
  audio files (recognised by their content, at most 20 MB, checked before
  reading) are taken over; other files a pack definition names are skipped
  and never copied into the library.
- CSV export: name cells starting with `=`, `+`, `-`, `@`, tab or CR get a
  leading `'`, so a spreadsheet program does not run them as formulas (names
  can come from an imported session file).

## [1.1.1] – 2026-11-23

### Added

- Session buttons for the resume window on the live page: while a session
  waits for a relogin, a banner shows *Logged out – waiting for relogin* with
  the time left, *Resume now* (continue at once, e.g. when the relogin was not
  detected) and *End session* (ends at the time of the logout and saves).
- *Resume last session*: without a running session, the most recently ended
  session of the selected character can be opened again up to 6 hours after
  it ended. It continues in the same history entry (no copy); the time in
  between counts as a pause, not as playtime. Older sessions cannot be resumed
  (button disabled, the reason in the tooltip).
- New commands `resume_session`, `last_session` and `reopen_session`, allowed
  only for the main window.

### Changed

- Smoother pop-up animation: pack image and text slide and scale in together
  (about 220 ms, ease-out) and fade out in 300 ms, animating only opacity and
  transform; a pop-up that follows a visible one (kill chain) swaps the text
  with a short pulse instead of fading out and in. With *prefers-reduced-motion*
  only a fade is used. The display duration setting still applies.

### Fixed

- The duration in the *History* list leaves out the time logged out within
  the resume window, like the live page and the session detail.
- The achievement/voice pack pop-up no longer stays on screen as a still
  image (KDE Plasma/KWin over XWayland, NVIDIA): the pop-up window is now
  hidden after the fade-out and only mapped again for the next pop-up; the
  focus watcher no longer shows the empty window on every focus change to the
  game. The move mode still shows the pop-up for positioning.
- *End session* during the resume window and quitting the app while logged
  out end the session at the logout instead of counting the time logged out
  as playtime.
- The duration on the live page, in the overlay and in the session detail no
  longer counts paused time.

### Security

- Session import checks the pause times added with the resume window in 1.1.0:
  a file with negative pause seconds, more pause than session length, or a
  pause in a finished session is rejected instead of skewing playtime and
  rates.

### Documentation

- README, session file schema (`paused_at`, `paused_secs`) and *Permissions and
  Privacy* describe the resume window and the new import checks.

## [1.1.0] – 2026-11-23

### Added

- Resume a session after a logout or a game crash: after a logout the session
  waits for a relogin (default 15 minutes, *Settings → Sessions*, 0 = off) and
  then goes on instead of starting a new one. The time logged out does not
  count as playtime; if the window runs out, the session ends at the logout.

### Fixed

- Adding a squad member could hang for minutes during play, often right after
  the first one: every kill started its own Census name lookup, and with
  several tracked characters these queued up faster than the rate limit
  allows. Names are now collected for a second and looked up in one batch, and
  lookups you wait for (adding a character or squad member, outfit search,
  saving settings) use their own queue with a 15 s timeout. The add button
  shows "Searching …" meanwhile.
- The pack achievement pop-up could stay on screen after its display time
  (default 4 s): it only faded to opacity 0, and with a transparent window
  some compositors kept the last frame. The pack image and text are now
  removed after the fade, so the window is transparent again.
- The log no longer fills with "mapping packet failed (buffer underrun)"
  warnings from the Ogg decoder: some voice pack files end with an incomplete
  Ogg page. The sound plays in full; the decoder now only logs errors.

## [1.0.4] – 2026-11-23

### Security

- `cookie` 0.18.2 → 0.18.3 (RUSTSEC-2026-0594: private cookie nonces could
  repeat in processes that fork). Indirect dependency; lockfile only.

## [1.0.3] – 2026-11-23

### Fixed

- Flatpak bundle: built with Flathub's tooling (`flatpak-github-actions` in
  the `gnome-51` container) instead of Ubuntu 22.04's `flatpak-builder`, which
  lacks `appstream-compose` for the GNOME 51 runtime; 1.0.2 shipped without
  the bundle.

### Changed

- Release workflow: can also be started by button (*Run workflow* with the
  version); it then creates the tag itself and builds that commit. The
  Flatpak build is a workflow of its own that can be run before a tag
  (manually and on pull requests touching the packaging). Helper jobs run on
  Ubuntu 24.04; the Linux binaries stay on 22.04 for the older glibc.

## [1.0.2] – 2026-11-23

### Fixed

- Release workflow: the Flatpak MetaInfo is validated with the current
  `appstreamcli` from `org.flatpak.Builder`; the older one in Ubuntu 22.04
  rejected the valid `<developer>` tag and the `vcs-browser` URL, so 1.0.1
  shipped without the Flatpak bundle.

## [1.0.1] – 2026-11-23

### Added

- **Built-in Discord application in official builds**: Rich Presence works
  without an own application ID (`PS2_DEFAULT_DISCORD_APP_ID` at compile time).
  An own valid ID in the settings still wins.
- **In-app updates are set up**: the public key of the update signature
  (minisign ID `9D64F76BBF11AD27`) is in the app, and GitHub releases carry
  signed AppImage/Windows setup files plus `latest.json`. Checking stays
  opt-in (off by default), installing needs a click.

### Fixed

- Release workflow: the Flatpak job installs a current `tomlkit` (pinned by
  hash) for flatpak-cargo-generator, and release files are collected in
  `out/` instead of the frontend build folder `dist/`.

### Changed

- **The project moved to GitHub**
  (<https://github.com/Elementary-Beginnings/ps2-tracker>): links in the app,
  the README files, the PKGBUILDs and the Flatpak metainfo point there, and so
  does the updater endpoint (`releases/latest/download/latest.json`).
- Releases are built by GitHub Actions (Linux, Arch, Windows natively,
  Flatpak) and carry build provenance attestations
  (`gh attestation verify`). Security reports go through GitHub private
  vulnerability reporting; `SECURITY.md` names the supported versions (1.x)
  and the response times.
- Code scanning with CodeQL (Rust, JavaScript/TypeScript, workflows), OpenSSF
  Scorecard and dependency review on pull requests (vulnerabilities from
  moderate up, no GPL/AGPL/LGPL dependencies).
- **Guides moved to the GitHub wiki** (source in `docs/wiki/`, published by a
  workflow); the README files are short overviews with links. *Settings →
  Advanced → About* shows the wiki and issue addresses; the Flatpak metainfo
  links the wiki and the FAQ.
- Issues use forms: bug report, feature request, voice pack problem, question.
- Six advisories of transitive dependencies (gtk-rs 0.18 via Tauri, zbus 5,
  chrono via a never-compiled Linux dependency) are documented as accepted
  (`.cargo/audit.toml`, wiki page Security).

### Fixed

- The Discord settings no longer claim that continent and server are never
  shown; they appear once the running session knows them.

## [1.0.0] – 2026-11-22

### Added

- **Built-in Census service ID in official builds**: the app works without an
  own service ID. Order: `PS2_SERVICE_ID` > own ID from the settings > built-in
  default (compile time, `PS2_DEFAULT_SERVICE_ID`) > `example`. The built-in
  value is readable from the binary, but never written to `config.toml`, never
  logged and never shown; Settings shows only where the ID in use comes from.
  An empty field means "default"; a stored `example` from older versions is
  cleared. Details in `docs/permissions.md`.
- **Official class icons** in the kill feed, Squad, Squad top 3, the overlay
  and the class tables: loaded at runtime from Census
  (`/files/ps2/images/static/<id>.png`, IDs 204/62/65/201/59/207), checked
  (PNG, max. 64 KB and 256×256) and cached; no Daybreak graphic in the
  repository. Without network, and in the OBS source, the own symbols stay.
- **Version shown in the app**: “v1.0.0” at the bottom of the sidebar and
  version, commit and build date under *Settings → Advanced → About*; a click
  copies the line for bug reports. Log start and `--version` print the same.

### Changed

- Documentation in English (README, docs/, CHANGELOG, CONTRIBUTING,
  SECURITY); the German README stays as `README.de.md`. `docs/berechtigungen.md`
  is now `docs/permissions.md`.
- Releases: `tools/release.sh patch|minor|major` counts the version up from
  `Cargo.toml` and sets it everywhere; `tools/check_versions.sh` (CI job
  `check`) fails when the version files disagree or a tag does not match.

### Fixed

- **Binary Recursion packs: sounds dropped on import.** The sound list of an
  event was only read directly on the entry; Deadpool v2 keeps it in
  `dynamicSounds.sounds`, so every event with several sounds lost them
  (Deadpool v2: 63 of 342 embedded files taken over, PER_KILL and DEATH_INSULT
  without files, normal kills silent; now 206, PER_KILL 3, DEATH_INSULT 2,
  HEAD_SHOT 3). The list is now read there too, and as a fallback every
  embedded sound named anywhere inside an event is taken over, plus numbered
  variants of a sound of
  the same event (`… 002.ogg`) that no event names. The import dialog lists
  events whose sounds could not be taken over and the number of embedded
  sounds without an event. Packs need to be imported again.
- **No sound on normal kills with packs without `PER_KILL`**: the pack card in
  *Sounds* warns “No sound for every kill (PER_KILL)” and offers a key of the
  pack for “Use this pack key for every kill” (proposal: the key with the most
  sounds).
- Every kill/death now leaves a `voice:` line in the log, also when no rule
  produced a sound event.

## [0.2.0] – 2026-11-22

### Added

- **Move layer**: Ctrl+F2 puts a dimmed layer over the game's monitor; overlay
  and pop-up can be dragged there directly over the game (snapping to edges,
  centre and the other object, Alt = free, optional grid, coordinate display),
  keyboard as before, Enter/Ctrl+F2 saves, Esc discards, bar with
  Save/Cancel/Reset/“Move to monitor…”. If the game holds the cursor, a hint
  appears (“Esc in the game”); the keyboard always works. The real windows stay
  OSD and click-through meanwhile.
- **Finish move mode even when Ctrl+F2 is taken**: own key “Finish move mode”
  (default Ctrl+Esc, on Windows Ctrl+Shift+F2 – Ctrl+Esc is reserved for the
  Start menu there –, fallback Ctrl+Alt+F2; existing Windows configurations
  with Ctrl+Esc are switched on start and logged; changeable, with conflict
  detection), valid during the whole move session, also while the game grabs
  the cursor; also a tray entry “Finish move mode”, a button on the Overlay page
  and a banner in the main window, CLI `--finish-move`, and on its own after
  5 minutes without input (saves, adjustable/can be switched off). Hotkeys that
  cannot be registered are logged (`hotkey registered … ok|failed`) and shown
  in the settings, on the Overlay page and on the move layer; log
  `move layer finished via=…`.
- **Classes**: class icon (own SVG icons) before the name in the kill feed of
  app, overlay and OBS – victim on a kill, attacker on a death –, optionally the
  own class (“Show my class in the kill feed”); current class per member in
  “Squad top 3” and in the squad table (column *Class*); Live page with
  kills/deaths by enemy class and own class usage; Analytics chart “Enemy
  classes”; Excel export with columns *Enemy class*/*My class* and sheet
  *Classes*. Mapping from the Census collection `loadout` (24 loadouts,
  built in, no new query).
- **More bundled crosshairs** (generated by the project, CC0): `cross` in three
  sizes, `cross-dashed` and `dot` in green/magenta/red, range ladder
  `range-ladder` (orange) for 1440p and 4K; tests for dimensions, symmetry and
  centre. Large previews in the library are limited.
- The pop-up can be on a different monitor than the overlay (`popup_monitor`).
- **Overlay block “Squad top 3”**: the three best characters of the running
  sessions by K/D, kills or KPM (minimum number of kills for K/D and KPM), with
  faction badge, own row marked; also in the OBS endpoint. Fixed size: always
  three rows, no size change during the session.
- **Server and continent** in the squad table, in the sidebar and optionally in
  Discord Rich Presence; names through Census (`world`/`zone`, only occupied
  IDs, in the name cache).
- **Binary Recursion packs** (`.rtst_vpk`): SharpSerializer (Deadpool, C&C V6,
  Camikaze78), .NET BinaryFormatter and protobuf (ArnoldVoicePackBETA); all
  simple SharpSerializer types (among them `guid`), entries
  `fileName`/`dataType`/`data`, background image through `backgroundImage`,
  can be switched off with `backgroundImageDisable`; ZIPs over 20 MB.
- **Background image of the pop-up** (`AchievementBG.png`) from the pack.
- **One event system for sounds**: pack keys serve the base events (kill →
  `DOUBLE_KILL` … > `HEAD_SHOT` > `PER_KILL`; own death → `DEATH_INSULT`;
  session start → `SESSION_STARTED`); the standard tones are only the last
  resort. Option “Use this pack key for every kill” for packs without
  `PER_KILL`. Log per event with the checked key chain.
- **Remove pack** with a confirmation dialog and 10 s undo; newly imported
  packs are activated at rank 1; hint when no pack is active; import summary
  (format, events, sounds embedded/loose, background image).
- **Interface v2**: faction-neutral colours with a faction accent, grouped
  navigation, first-start assistant, contrast check (WCAG).
- **Overlay v2**: rounded card in the style of the app, faction accent, clear
  hierarchy, styles Card/Slim/text only, size S/M/L/XL or automatic by monitor
  height, kill feed with symbols (kill green, death orange, own headshot “HS”
  in its own colour, headshot taken “HS taken”). The same design in the OBS
  endpoint, which now also shows pop-ups.
- **Overlay position** through anchor and offset; always fully on the monitor.
- **Achievement pop-up as an object of its own**: pack image without a frame
  with its own alpha, text with shadow (can be switched off), fade, duration,
  integer scaling, own position.
- **Move mode (Ctrl+F2)** in the game: drag both objects, Tab/arrow keys/
  Enter/Esc as temporary global hotkeys; “Reset position” per object.
- **K/D incl. revives** as in the game (revived deaths do not count),
  selectable as the large K/D, as an overlay/OBS block and in all exports.
- **Kill feed colours in the app too** (kill green, death orange, teamkill
  yellow, “HS” cyan, “HS taken” coral orange) with a contrast test; missing
  names are looked up, otherwise the reason is shown (Yourself, Environment,
  Looking up…, Unknown player).
- **New Events page**: base events at the top with an expandable key chain and
  “last played”, special achievements below; **conditions per event in the
  interface** (template + parameters, several rules, reset, “No trigger”),
  saved in `config.toml`.
- **Hit feedback in the crosshair**: flash or image change on kill, headshot
  kill, kill assist, destroyed vehicle and vehicle damage (ESS events only;
  the API does not deliver single hits).
- **Excel export** (.xlsx with eight sheets), **versioned JSON format** with a
  schema and **import** of JSON/Excel (validation, limits, duplicate
  detection).
- **Analytics page**: filter and compare sessions, charts (Chart.js) with PNG
  export.
- **Squad/outfit mode**: follow up to 20 more characters live (Squad page,
  outfit import, sessions per character, delete function); sounds and hit
  feedback only for own characters.
- **Discord Rich Presence** (optional, own application ID).
- **Updates in the app** (optional, signed; AppImage/Windows), set up once the
  signing key is stored.
- **AUR package `ps2-tracker-bin`** (PKGBUILD, .SRCINFO generated in CI on
  tags, instructions in `docs/release.md`) and binary tarball as a release
  file.
- **Session data version 2**: revives/assists/captures, XP per minute,
  achievements and the enemy's faction are stored; database migration to
  schema 2 on start.
- **Game window selection** for “only while the game is active” (list of
  windows, automatic PS2 detection, own rule).
- **Windows version** (NSIS setup, cross build), **Flatpak**, Arch package and
  AppImage from the CI, `SHA256SUMS`, release job for tags `v*`.
- Shared menu component: kept inside the window, keyboard, click outside
  closes.
- Docs: `docs/permissions.md` (all access with code references),
  `docs/roadmap.md`.

### Changed

- Session data version 4 (loadouts of both sides per kill/death and the last
  own loadout); sessions of older versions stay readable, only without classes.
- Session data version 3 (`world_id`, `zone_id`), SQLite schema 3; older
  sessions stay readable.
- CI: the AppImage is no longer a job artefact (artefact limit of the
  instance); on tags the job uploads it straight into the Generic Package
  Registry.
- The overlay is treated like the crosshair: not focusable, fixed size from the
  measured content, no more change of the window type (no moving by dragging;
  positioning is done on the Overlay page). Default: top right, 24 px.
- Own sounds per event are copied into the data folder.
- Audio: without a device choice the ALSA device `pipewire` first; a saved
  “Default Audio Device” is switched to the system default.
- Tighter Tauri permissions per window; a test checks that every command is
  declared and allowed.
- Overlay styles refined: Card (recommended) with gradient and blur, Slim flat
  with an accent bar and full opacity, Text only with a real outline; empty
  rows without “–”.
- JSON export in the new format `ps2-tracker-session` (the old one is still
  read on import).
- Demo data and screenshots with clearly synthetic names.
- `SECURITY.md`: reporting through a confidential GitLab issue, supported
  versions, handling of third-party packs.
- CI: one job for lint and tests, caches, cancelling outdated pipelines,
  apt-get with a time limit and retries.

### Fixed

- **Windows: no more console window on start.** Release builds use the GUI
  subsystem; started from a terminal, the app attaches to its console
  (`--help`, new `--version`, messages of the CLI switches). New debug mode
  `--debug-console` or *Settings → Advanced → Show debug console on start*: log
  level debug, on Windows with its own console window, on Linux in the calling
  terminal. The Win32 calls (AttachConsole, AllocConsole, plus GetClipCursor
  for the move layer) go through `windows-sys` in a single module
  `win_console.rs`; `unsafe_code` stays forbidden everywhere else (`deny`,
  checked by a test).
- **Windows: the move layer detects the cursor grab** of the game
  (`GetClipCursor`) and then shows “The game holds the cursor” as on Linux.
- **Squad**: an added member did not appear in the overlay. Causes: “Squad top
  3” only showed characters with a running session and at least the minimum
  number of kills, and a squad change rebuilt the ESS connection without
  sending overlay/OBS a new state. Now changes are subscribed or unsubscribed
  on the open connection and reported to the Squad page, overlay and OBS at
  once; members below the minimum are shown dimmed behind the others. The Squad
  page points out when the block is off.
- **Hang after Enter/Ctrl+Esc** in the move layer (intermittent): registering
  the hotkeys again ran into the key release; the plugin held its lock on the
  main thread while the X11 hotkey thread waited for the same lock with the
  release. Hotkeys are now registered again only after the release (at most
  1.5 s wait).
- A forwarded command line call (`--toggle-edit` and similar, e.g. as a KDE
  shortcut) rotated the log of the running app; its lines ended up in `.log.1`
  and were lost on the next start.
- A damaged session database made the app quit silently on start; now it is
  moved aside as `tracker.sqlite3.corrupt-<time>`, a new one is created and a
  notice is shown.
- Many events in a short time (fights with a squad, many XP events): every
  event sent the full snapshot and the status to all windows; from a few dozen
  events per second on, the event stream could not keep up and the connection
  dropped. Now waiting events are processed together and the windows updated
  once (status at most once per second); 5000 events at 200/s without a
  connection drop.
- Permissions: unused commands removed (`voice_preview_path` played an
  arbitrary path, `crosshair_next`, `overlay_toggle`, `overlay_nudge`); the main
  window only gets the commands it calls.
- Sounds: errors visible, output reopens after a failure; preview reports
  errors.
- The crosshair stays above the fullscreen game (KDE on-screen display type,
  XWayland).
- Grey window with NVIDIA (`WEBKIT_DISABLE_DMABUF_RENDERER=1` when the driver
  is detected, can be switched off).
- Import “value of guid has an unknown type” with SharpSerializer packs.
- The tracker's own window does not count as a foreign window for focus.
- The import menu ran out of the window on the left.
- Overlay in the Slim style was cut off on the right.
- CI: `windows-nsis` did not find `cargo-xwin` (PATH after the change of
  `CARGO_HOME`); `arch-package` failed on write permissions of the pnpm store.
- Faster CI: one Linux release build for AppImage and Arch package, sccache,
  mold; release files in the Generic Package Registry (permanent URLs).

### For developers

- `tools/fake_ess.py`: local event stream with synthetic kills; debug builds
  connect to it with `PS2_TRACKER_ESS_URL`.
- `tools/e2e/move_layer.sh` and `tools/e2e/grabwin.c`: E2E test of the move
  layer under Xvfb + xfwm4 with a fullscreen window that holds the cursor with
  `XGrabPointer`.

## [0.1.0] – 2026-11-21

First version: Census connection (REST and event stream), sessions,
achievements, overlay, crosshair, voice packs (own format, Recursion XML),
tray, OBS endpoint.
