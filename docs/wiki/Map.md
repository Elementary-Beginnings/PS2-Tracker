# Map

![Map](https://raw.githubusercontent.com/Elementary-Beginnings/ps2-tracker/main/docs/screenshots/map.png)

The map shows who holds which base on Indar, Hossin, Amerish, Esamir and Oshur.
It is meant to stay open on a second monitor while you play.

## Second monitor

- **Map → Open in its own window**, or *Open map window* in the tray menu.
- The first time it opens maximized on a monitor other than the one with the
  main window. After that it remembers its place and size.
- **Open the map window when the app starts** (Map page) opens it every time.
- **Keep on top** holds it above other windows; **F11** switches full screen.

Under native Wayland the desktop decides where the window opens. With the
default setting (XWayland) the app can place it.

## What it shows

- **Continents** at the top: the bar shows the share of each faction, the lock a
  continent held by one faction. The dot marks the continent you are on.
- **Follow my session** switches to the server and continent of the running
  session. Choosing another continent by hand switches it off.
- **Terrain** shows the landscape behind the territories, tinted in the colour of
  the owner. The buttons at the bottom left switch terrain, lattice, names, grid
  and details.
- **Lattice**: links between two factions are dashed; that is the front line.
- **Click a base** for its type, grid square, owner, connected bases and the
  factions that can attack it (they hold a linked base).
- **Captures under way** shows running timers with a ring and the time left, in the
  colour of the faction the time runs for; see [below](#timers-from-the-game-screen).
- **Contested** stripes bases that are probably fought over, in the colour of
  the likely attacker, and lists them; see [below](#probably-contested).
- **Latest captures** lists bases that were captured or defended in the last
  hour; a capture names the outfit if it was one. They stay marked on the map for five minutes: a pulsing line for a
  capture, a calm dotted one for a defence. A click shows the base.

Drag to move, scroll to zoom. Keyboard: arrow keys, `+`, `-`, `0` for the whole
continent.

## Data

Captures and defences come from the event stream (`FacilityControl`) the moment
they are decided. The owners of all bases come from the Census API (`map`), one
request every 30 seconds. Both run only while a map is visible. *Live* at the
bottom of the details means that the event stream is connected; without it a
capture shows up with the next request.

### Timers from the game screen

Census does not say where a capture is under way, but the game shows it on its
own map. With **Read timers from the game screen** (Map page, off by default) the
app looks at the picture of the game window while you have the in-game map open,
for example when you respawn, and takes over the bases with a timer. There is
nothing to press. With the in-game map closed the timers go on counting; a
capture or defence reported by Census ends them at once.

- The app finds the map at any screen format, position and zoom. Bases outside
  the visible part or behind other symbols keep their last timer.
- **The base you are at** is also read with the in-game map closed: name, time,
  holder and attacker stand around the minimap at the bottom left. The arrow in
  the bar tells for whom the time runs. This needs the minimap in its usual
  place.
- A fight elsewhere that starts later appears the next time you open the in-game map.
- A timer elsewhere can stop or start again while the in-game map is closed; *seen* says
  how old the reading is. 20 seconds after its end without a decision a timer is
  dropped.
- Only bases at the front can have a timer (they have a link to an enemy), and
  only an attacker with a link or the holder can be the one the time runs for.
  With all points held no timer starts with more than 5:30; with fewer it runs
  slower and shows more, which counts only if the digits are clear. The lattice in
  Census lacks a few links of the game; at a base without an enemy link a timer
  counts only if its ring and its digits can be read.
- The map of the app must show the server you play on.
- Linux: the game must run under X11 or XWayland (the default with Proton).
  Windows: windowed or borderless, with the game in the foreground.

Checked with seven pictures of one player (six parts of a screen, one full screen
of 5120 × 1440): 42 of 44 timers found. Up to 1.8.0 the last two gave some 30
timers each that did not exist; since 1.8.1 none is invented. 37 had a readable
time; one was 20 seconds off because a line of the map crosses the digit. The
digits were learned from the same pictures, so other screens can do worse; at 1080p the
last digit is sometimes misread. Several pictures in a row even that out.

The lines around the minimap were checked with two pictures (5120 × 1440, also
scaled to 1080 and 2160 rows): base, time and direction right. In front of
something bright the bar can be unreadable, then it stays open for whom the time
runs; if the text is unreadable too, nothing is taken over until the next
picture two seconds later. The log says which part was read (*lines around the
minimap*).

What the app reads and what happens to the pictures:
[Permissions and Privacy](Permissions-and-Privacy). BattlEye says that it
[bans only for cheats](https://www.battleye.com/support/faq/) and may kick for
some other programs; whether Daybreak objects to reading the screen is not known
to us. Hence the switch.

### Probably contested

Neither source says where a capture is under way or how much time is left, only
how it ended. The map therefore estimates. A base counts as contested when an
enemy holds a linked base and, in the last ten minutes,

- the base was defended, or
- the enemy captured one of the linked bases.

Measured on 8,111 decisions of two servers (29 and 30 December 2026):

| | decided within 10 minutes | captured within 10 minutes |
|---|---|---|
| probably contested | 56 % | 26 % |
| other bases at the front | 7 % | 3 % |

With fights along the whole front the estimate says less: in two busy hours on
Wainwright 44 % of the marked bases were decided within five minutes, of the
others at the front about 22 %.

When such a base was captured, the attacker shown was right in 85 % of the
cases. A fight that has just begun at a quiet base is missing until something is
decided there or next to it.

The map cannot show players or your own position: Census does not publish them.

The terrain pictures are game graphics and not part of the app. The first time a
continent is shown, its picture (up to 800 KB) is downloaded from the ELME player
guide (`playerguide.elme.games`) and kept in the cache folder; after that it
works offline. With **Terrain** switched off nothing is downloaded. The picture
at the top of this page is without terrain for the same reason.

Outlines and lattice are stored in the app (`src/lib/map/regions.json`, from the
Census collections `map_region`, `map_hex` and `facility_link`).
