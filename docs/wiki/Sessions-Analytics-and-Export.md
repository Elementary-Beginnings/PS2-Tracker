# Sessions, Analytics and Export

![Analytics](https://raw.githubusercontent.com/Elementary-Beginnings/ps2-tracker/main/docs/screenshots/analytics.png)

## Live session

- **Values:** kills, deaths, K/D, KPM, headshots/HSR, revives, assists, XP/h,
  teamkills, suicides, vehicle kills, kill streak and best streak, kills/HS per
  weapon.
- **K/D incl. revives** as in game: deaths you were revived from (experience 7
  “Revive”, 53 “Squad Revive”) do not count. Optionally as the big K/D on the
  live page (*Settings → Big K/D on the live page*), as an overlay/OBS block and
  in all exports; the true K/D stays visible next to it. A lifetime comparison
  exists only for the true K/D (Census keeps no lifetime K/D adjusted for
  revives).
- **Kill feed** in the app, overlay and OBS: kill green, death orange, teamkill
  yellow, own headshot “HS” cyan, headshot taken “HS taken” coral, always with
  symbol and text (colour is never the only information, contrast checked by a
  test). Missing names are looked up later; without a name the reason is shown
  (Yourself, Environment, Looking up…, Unknown player).
- **Classes** (Infiltrator, Light Assault, Combat Medic, Engineer, Heavy
  Assault, MAX; NSO counts as the same classes): from the loadout IDs of Death
  and GainExperience events. The kill feed shows the class icon before the name
  (the victim's class for a kill, the attacker's for a death; optionally also
  your own class, *Overlay → Widgets → Show my class in the kill feed*). The
  collapsible section *Classes* on the live page shows kills and deaths by enemy
  class and your own classes of the session (kills, deaths, approximate time).
  The mapping loadout → class is built in
  (`crates/ps2-tracker-core/data/loadouts.json`); unknown IDs stay “–”.
  Sessions before data version 4 have no classes.
- **Comparison with lifetime values** (`characters_stat_history`,
  `characters_weapon_stat_by_faction`), also per weapon.
- **Accuracy** (hits per shot fired), per weapon and for the session, next to
  the lifetime accuracy. The event stream reports no shots, so the values come
  from the Census weapon stats (`characters_weapon_stat`, `weapon_fire_count`
  and `weapon_hit_count`): the lifetime counters at the session start are the
  baseline, the app reads them again every 5 minutes for your own characters
  and twice after the session ends (after 90 s and 5 min). Census updates the
  counters only when the game saves your stats, so during a session the values
  lag behind and catch up after the logout; an ended session gets its final
  values within a few minutes (online sync uploads the new version).
  Shotguns count every pellet that hits, so their accuracy can be above 100 %.
  If the lifetime values could not be loaded at the start, the first later
  reading becomes the baseline and the shots before it are not counted.
  Sessions before data version 5 have no accuracy. This is an evaluation after
  the fact from public stats: the tracker does not read or change anything in
  the game and offers no aiming aid.
- **Several characters** (e.g. one per faction); automatic start at login or
  the first event, end at logout or after inactivity. After a logout (or a
  game crash, when the server logs the character out) the session waits
  15 minutes by default for a relogin and then simply goes on; the time
  logged out does not count as playtime. *Settings → Sessions → Resume after
  logout/crash* sets the window (0 = a logout ends the session at once).
- **Session buttons on the live page.** *Start session* and *End session*
  start and end a session by hand. While a session waits for a relogin, the
  live page shows *Logged out – waiting for relogin (mm:ss left)* with two
  buttons:
  - *Resume now* continues the session at once, e.g. when the relogin was not
    detected (no event yet). The time since the logout counts as a pause.
  - *End session* ends it at the time of the logout – the same as when the
    window runs out – and saves it.

  Without a running session, *Resume last session* opens the most recently
  ended session of the selected character again and keeps counting in it:
  same entry in *History* (no copy), stats, kill feed and achievements go on,
  and the time between the end and the click counts as a pause, not as
  playtime. This works up to **6 hours** after the session ended – long
  enough for a meal, a server maintenance or a crash that outlasted the
  resume window, short enough that last night's session is not merged into
  today's. Older sessions cannot be resumed; the button is then disabled and
  its tooltip says why. Only your own characters (not squad members) can be
  resumed.
- **Achievements** as an own TOML rule set (multikill, streak, headshot series,
  revenge, vehicle kills …); own rules in `achievements.toml`
  (see [Getting Started](Getting-Started#configuration-and-data)).

![Live page with classes](https://raw.githubusercontent.com/Elementary-Beginnings/ps2-tracker/main/docs/screenshots/live-classes.png)

## History

Sessions are stored in SQLite (schema version 4, session data version 5; old
databases are migrated at startup without removing data; a damaged file is
moved aside and created anew): list, detail view, export and import. With
[online sync](Online-Sync) switched on, the list has an *Online* column with
the upload state of each session, and the detail view has *Upload now* /
*Retry upload*.

![History](https://raw.githubusercontent.com/Elementary-Beginnings/ps2-tracker/main/docs/screenshots/history.png)

## Export

*History → Session*:

- **Excel** (.xlsx) with the sheets Summary (with shots fired, hits and
  accuracy), Kills, Deaths (with the columns *Enemy class* and *My class*),
  Classes, Weapons (with shots fired, hits and accuracy), Vehicles, Revives & Assists,
  Achievements and Timeline (series per minute) as real Excel tables with
  number, percent and date formats (UTC).
- **JSON** in the versioned format `ps2-tracker-session` (schema:
  [`docs/session-file.schema.json`](https://github.com/Elementary-Beginnings/ps2-tracker/blob/main/docs/session-file.schema.json)).
- **CSV** as a simple event list. Name cells that start with `=`, `+`, `-`,
  `@`, tab or carriage return get a leading `'`, so a spreadsheet program does
  not run them as formulas. Excel and the CSV separator: see
  [FAQ](Troubleshooting-and-FAQ#faq).

Before writing, the app checks the file chosen in the save dialog: the
extension of the format, an existing folder, a plain file, and not inside the
app's own folders. The same applies to the chart image (Analytics → PNG) and
the voice pack ZIP export.

## Import

*History → Import session…*, only through the file dialog: JSON and Excel files
exported by the tracker. The session is also embedded as data in the .xlsx; if
a spreadsheet program saves the file again, that data is lost and the import
rejects the file with a notice. Checked are format, version, times, size
(25 MB) and list lengths; a session of the same character with the same start
time is not created twice.

## Analytics

Choose sessions by character and period (up to 50): charts of K/D, K/D incl.
revives, KPM, HSR, accuracy and XP/h across sessions, weapon comparison, aim
per weapon (shots, hits, accuracy, HSR and shots per kill over the selected
sessions, weapons with at least 50 shots), progress of one session, enemy factions (faction colours), enemy classes and session A vs. B
with differences; dark/light; PNG export per chart. *My class* filters K/D,
KPM, HSR and the weapons chart by the class you played at each kill and death
(sessions from data version 4; the other charts and metrics stay whole
sessions, sessions without classes leave a gap). Charts use Chart.js 4
(canvas, no `eval`, the CSP stays `script-src 'self'`; loaded only when the page
is opened).

Sessions from versions before 0.2.0 (marked “basic”) contain only kills, deaths
and vehicles in the detail view; XP progress, revives/assists, achievements and
the enemies' faction are missing there.
