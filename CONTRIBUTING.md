# Contributing

Thanks for your interest! The documentation is in English; the README is also
kept in German (`README.de.md`, update both). User guides live in the
[wiki](https://github.com/Elementary-Beginnings/ps2-tracker/wiki); its source
is `docs/wiki/` (one file per page, file name = page name, links between pages
as `[Text](Page-Name)`), published by `.github/workflows/wiki.yml` on every
push to `main`. Edit the files there, not the wiki itself – direct wiki edits
are overwritten. Everything that is public
is in English, because the ELME community is international: commit messages,
pull requests, issues, release notes, code comments and UI texts
(`src/lib/i18n/en.ts`). Commit and PR titles also show up in the community
Discord through repository webhooks.

## Ground rules

- **No game intervention.** The tracker only uses the public Daybreak Census API.
  No memory reading, injection, hooks into the game process or anything that could
  conflict with BattlEye.
- **No third-party content.** Do not add sounds, images or packs from Recursion
  Tracker, PlanetSide 2 or other sources. Test data must be synthetic
  (see `tools/gen_test_ogg.py` and `crates/ps2-tracker-core/tests/`).
- **No secrets.** Never commit a Census service ID, tokens or personal data. A
  gitleaks pre-commit hook is included: `git config core.hooksPath .githooks`.
- **No real players.** Fixtures, screenshots and examples use synthetic names
  and IDs (`DemoSoldier…`, `5428000000000000042`). Real ESS payloads must be
  pseudonymised before they go into `tests/fixtures/`.
- **No hit detection.** The Census event stream has no damage or hit events for
  infantry; features must not pretend otherwise (see
  [Crosshair](docs/wiki/Crosshair.md#hit-feedback) in the wiki).

## Development

Requirements: Rust (stable), Node.js and pnpm, the Tauri 2 Linux dependencies
(webkit2gtk-4.1, libayatana-appindicator, librsvg, alsa-lib).

```bash
pnpm install
pnpm tauri dev                  # run the app
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm check && pnpm test
```

Windows can be checked from Linux with `cargo xwin clippy --target
x86_64-pc-windows-msvc -p ps2-tracker`.

New Tauri commands go into the `invoke_handler` (`src-tauri/src/main.rs`),
`COMMANDS` (`src-tauri/build.rs`) and the capability of the window that uses them
(`src-tauri/capabilities/*.json`); the test `every_command_is_declared_and_allowed`
fails otherwise. Screenshots for the README and the wiki come from the browser preview with
demo data (`pnpm build`, `vite preview`, URL parameters in `src/lib/demo.ts`).
For end-to-end tests without the game, `tools/fake_ess.py` serves synthetic
events on `ws://127.0.0.1:8765`; a debug build connects to it with
`PS2_TRACKER_ESS_URL=ws://127.0.0.1:8765` (release builds ignore the variable).
`tools/e2e/move_layer.sh` tests the move layer under Xvfb + xfwm4 against a
fullscreen window that holds the pointer (`tools/e2e/grabwin.c`), with Ctrl+F2
taken by another client like KWin does (`tools/e2e/grabkey.c`): every way out of
the move mode is checked. `tools/e2e/squad_live.sh` adds a squad member at
runtime (debug-only CLI `--debug-squad-add <id> <name>`) and checks the live ESS
subscription and the OBS/overlay snapshot. `tools/e2e/overlay_alpha.sh` reads
the ARGB content of the stats overlay window through XComposite
(`tools/e2e/alphaprobe.c`) while a session repaints it, and checks that the
card keeps the configured opacity (also after hiding/showing and the move mode)
and that the window has the measured content size; prefix it with
`WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1` for the
NVIDIA set-up. `tools/e2e/overlay_focus.sh` measures the same after many focus
changes between a fullscreen game stand-in (`tools/e2e/grabwin.c`), another
program (`tools/e2e/plainwin.c`) and page changes in the main window, with
`AUTO_HIDE=true|false`. All of them need a debug build and `pnpm build`, and
only stop processes on their own display.
`tools/e2e/windows_update.py` checks the in-app update on Windows: with a session
running, it installs an update through the settings page and compares the
database before the click, after the exit and after the restart, once with the
current code and once with the save before the installer removed (negative
control). It runs in `.github/workflows/windows-update-test.yml` with an updater
key created on the runner.
After changing dependencies, regenerate `THIRD-PARTY-NOTICES.md` with
`python3 -I tools/third_party_notices.py`. Releases, the update signature and
the AUR package are described in `docs/release.md`.

## Issues

Issues use forms (`.github/ISSUE_TEMPLATE/`): bug report, feature request,
voice pack problem and question. They set the labels `bug`, `enhancement`,
`voice-pack` and `question`. Never attach voice pack files (third-party
content) – a link or the source is enough. Questions and chat also fit the
[Discord](https://discord.elme.games/).

## Pull requests

- One topic per pull request, with tests for new logic (the core crate
  `ps2-tracker-core` is pure and easy to test).
- The CI workflow must be green (format, clippy, tests, audit, licenses,
  links; Linux and Windows).
- Describe user-visible changes in `CHANGELOG.md`.

## Security

Security problems: please follow [`SECURITY.md`](SECURITY.md) (private
vulnerability report, not a public issue).

## License

By contributing you agree that your contribution is licensed under
`MIT OR Apache-2.0`, like the rest of the project, without additional terms.

---
