#!/usr/bin/env bash
# Updater signature of one release file: tools/updater_sign.sh VERSION FILE
# Writes FILE.sig (minisign, trusted comment with version:VERSION, which the
# app's updater requires through requireSignedVersion). Runs in its own
# workflow step with TAURI_SIGNING_PRIVATE_KEY(_PASSWORD) in the environment,
# after the build; without the key it does nothing (no .sig, no latest.json).
set -euo pipefail
version="$1"
file="$2"
if [ -z "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
  echo "no updater signing key: $file stays unsigned"
  exit 0
fi
if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]]; then
  echo "invalid version: $version" >&2
  exit 1
fi
[ -f "$file" ] || { echo "missing: $file" >&2; exit 1; }
pnpm tauri signer sign --app-version "$version" "$file"
sig="$file.sig"
[ -s "$sig" ] || { echo "no signature written: $sig" >&2; exit 1; }
# the trusted comment carries the version (base64 of the minisign file)
if ! base64 -d "$sig" | grep -q "version:${version}\$"; then
  echo "signature does not carry version:$version" >&2
  exit 1
fi
echo "signed: $sig"
