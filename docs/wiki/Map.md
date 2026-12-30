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
- **Click a base** for its type, grid square, owner and connected bases.
- **Latest captures** lists bases that changed hands while the map was open, up
  to one hour. They stay outlined on the map for five minutes. A click shows the
  base.

Drag to move, scroll to zoom. Keyboard: arrow keys, `+`, `-`, `0` for the whole
continent.

## Data

The owners come from the Census API (`map`), one request every 30 seconds and
only while a map is visible. Census itself can lag behind the game. The map
cannot show players or your own position: Census does not publish them.

The terrain pictures are game graphics and not part of the app. The first time a
continent is shown, its picture (up to 800 KB) is downloaded from the ELME player
guide (`playerguide.elme.games`) and kept in the cache folder; after that it
works offline. With **Terrain** switched off nothing is downloaded. The picture
at the top of this page is without terrain for the same reason.

Outlines and lattice are stored in the app (`src/lib/map/regions.json`, from the
Census collections `map_region`, `map_hex` and `facility_link`).
