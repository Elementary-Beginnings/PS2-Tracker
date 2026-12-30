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

Outlines and lattice are stored in the app (`src/lib/map/regions.json`, from the
Census collections `map_region`, `map_hex` and `facility_link`).
