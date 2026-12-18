# Roadmap

State after 1.4.2 plus the unreleased changes in `CHANGELOG.md`. Rough effort:
**S** = up to a day, **M** = a few days, **L** = a week or more. What is done is
in the [changelog](../CHANGELOG.md); this page lists only what is open.

## Done since the last version of this page (0.2.0)

- Session data versions 3–5: server and continent, classes of both sides of a
  kill/death, shots fired and hits per weapon (accuracy, unreleased).
- Analytics: accuracy trend and aim table per weapon, filter by own class
  (K/D, KPM, HSR and weapons per class; unreleased).
- Squad top 3 in the overlay, continent/server in Squad, side bar and Rich
  Presence.
- Signed in-app updates: the public key is in `src-tauri/tauri.conf.json`, the
  release signs the artifacts (`tools/updater_sign.sh`, see `docs/release.md`).
- Continuous fuzzing of the parsers for untrusted input with cargo-fuzz
  (`fuzz/`, `.github/workflows/fuzz.yml`: short runs on changes, longer ones
  weekly).

## Open

### Analytics and export

- **Filter by weapon** (S–M): the own-class filter exists; a weapon filter for
  the trend would use the kill lines the same way.
- **Lifetime comparison in the Excel sheet Summary** (S): server and continent
  are in the session (data version 3), lifetime values would need a Census
  request at export time.
- **Several sessions in one Excel file** (S–M).
- **Time zone**: Excel times are UTC; local time as an option (S).
- **Accuracy per class** (M): Census counts shots per weapon only, not per
  class; possible only for weapons a single class can use.

### Sounds

- `SESSION_ENDED`, `SESSION_RESUMED`, `SESSION_SAVED` have no event yet (S).
- `SUICIDE_BOMBER`, `VIP_KILL`/`VIP_TEAM_KILL`, `QUAD_DAMAGE`: no preset without
  reliable data; freely assignable through “Choose a condition…”. Check again if
  Census/ESS get suitable fields (S).
- Cache the background images of the packs on the Sounds page instead of encoding
  them again on every opening (S; noticeable only with many packs with large
  images).

### Crosshair

- Centring on the game window instead of the monitor as an option (M; today's
  behaviour stays the default).
- Hit feedback: swap PNGs larger than the crosshair are cut off today – the window
  size is deliberately not changed (the positioning logic stays untouched).

### Quality

- Check the accuracy values against the live Census API before the release
  (S): both stat names in one request, and how soon Census updates the counters
  after a logout.
- Automate tests under KWin/Plasma on real hardware (L; today Xvfb + xfwm4 and
  manual checks).
