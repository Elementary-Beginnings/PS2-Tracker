#!/usr/bin/env bash
# Builds the installers for tools/e2e/windows_update.py (Windows, Git Bash):
#   OUT/old-fixed.exe    the checked out code, its own version
#   OUT/old-control.exe  same, but without saving the sessions before the
#                        installer starts (state before 1.5.2) - the test has
#                        to notice the difference
#   OUT/dist/            the update (version NEW) with .sig and latest.json
# All are debug builds, because only they accept PS2_TRACKER_ESS_URL. The
# updater key is created here, used once and deleted; the real signing key is
# never involved. Endpoint, key and version are only overridden with
# `tauri build --config`, never in tauri.conf.json.
#
#   bash tools/e2e/windows_update_build.sh OUT NEW_VERSION ENDPOINT_BASE
set -euo pipefail
cd "$(dirname "$0")/../.."
OUT=$1
NEW=$2
BASE=$3
UPDATE_RS=src-tauri/src/update.rs
mkdir -p "$OUT/dist"
KEYS=$(mktemp -d)
trap 'rm -rf "$KEYS"; git checkout -q -- "$UPDATE_RS"' EXIT

PW=$(python -c 'import secrets; print(secrets.token_hex(16))')
[ -z "${GITHUB_ACTIONS:-}" ] || echo "::add-mask::$PW"
pnpm tauri signer generate --ci --password "$PW" --write-keys "$KEYS/test.key" > /dev/null

config() { # config FILE [VERSION]
  python - "$KEYS/test.key.pub" "$BASE" "$1" "${2:-}" <<'PY'
import json, sys
pub, base, out, version = sys.argv[1:5]
cfg = {"plugins": {"updater": {
    "pubkey": open(pub, encoding="utf-8").read().strip(),
    "endpoints": [f"{base}/latest.json"],
    "dangerousInsecureTransportProtocol": True,
}}}
if version:
    cfg["version"] = version
json.dump(cfg, open(out, "w", encoding="utf-8"))
PY
}

build() { # build CONFIG TARGET_FILE
  rm -rf target/debug/bundle/nsis
  pnpm tauri build --debug --bundles nsis --config "$1"
  cp target/debug/bundle/nsis/*-setup.exe "$2"
}

config "$KEYS/old.json"
config "$KEYS/new.json" "$NEW"

build "$KEYS/old.json" "$OUT/old-fixed.exe"

build "$KEYS/new.json" "$OUT/dist/ps2-tracker-x64-setup.exe"
TAURI_SIGNING_PRIVATE_KEY=$(cat "$KEYS/test.key") TAURI_SIGNING_PRIVATE_KEY_PASSWORD=$PW \
  bash tools/updater_sign.sh "$NEW" "$OUT/dist/ps2-tracker-x64-setup.exe"
python -I tools/updater_manifest.py "$NEW" "$OUT/dist" "$BASE" CHANGELOG.md > "$OUT/dist/latest.json"

# negative control: exactly the one line of the fix
python - "$UPDATE_RS" <<'PY'
import sys
path = sys.argv[1]
src = open(path, encoding="utf-8", newline="").read()
line = "crate::engine::shutdown(&handle);"
if src.count(line) != 1:
    sys.exit(f"{path}: expected exactly one '{line}', adapt the negative control")
open(path, "w", encoding="utf-8", newline="").write(src.replace(line, ""))
PY
git --no-pager diff -- "$UPDATE_RS"
build "$KEYS/old.json" "$OUT/old-control.exe"
ls -l "$OUT" "$OUT/dist"
