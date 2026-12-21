#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
DIST_DIR="${1:-${ROOT_DIR}/../dist}"
SIDE_CAR_BIN="${2:?usage: package_dmg.sh <dist_dir> <meerai_binary> [bridge_dylib]}"
BRIDGE_LIB="${3:-${ROOT_DIR}/rust/target/release/libmeerai_desktop_bridge.dylib}"
ARCHIVE_NAME="meerai-desktop-aarch64-apple-darwin.dmg"

APP_SRC="$(find "${ROOT_DIR}/build/macos/Build/Products/Release" -maxdepth 1 -name '*.app' -print -quit)"
if [ -z "${APP_SRC}" ] || [ ! -d "${APP_SRC}" ]; then
  echo "error: built macOS .app not found under ${ROOT_DIR}/build/macos/Build/Products/Release" >&2
  exit 1
fi
if [ ! -f "${BRIDGE_LIB}" ]; then
  echo "error: native bridge library not found at ${BRIDGE_LIB}" >&2
  exit 1
fi

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "${STAGE_DIR}"' EXIT

APP_DST="${STAGE_DIR}/Meerai.app"
ditto "${APP_SRC}" "${APP_DST}"
cp "${SIDE_CAR_BIN}" "${APP_DST}/Contents/MacOS/meerai"
chmod +x "${APP_DST}/Contents/MacOS/meerai"
mkdir -p "${APP_DST}/Contents/Frameworks"
cp "${BRIDGE_LIB}" "${APP_DST}/Contents/Frameworks/libmeerai_desktop_bridge.dylib"

ENTITLEMENTS_PATH="${ROOT_DIR}/macos/Runner/Release.entitlements"
if [ -n "${APPLE_SIGNING_IDENTITY:-}" ]; then
  if [ -d "${APP_DST}/Contents/Frameworks" ]; then
    find "${APP_DST}/Contents/Frameworks" -maxdepth 1 \( -name '*.dylib' -o -name '*.framework' \) -print0 | \
      while IFS= read -r -d '' item; do
        codesign --force --options runtime --timestamp --sign "${APPLE_SIGNING_IDENTITY}" "${item}"
      done
  fi
  codesign --force --options runtime --timestamp --sign "${APPLE_SIGNING_IDENTITY}" "${APP_DST}/Contents/MacOS/meerai"
  if [ -f "${ENTITLEMENTS_PATH}" ]; then
    codesign --force --options runtime --timestamp --entitlements "${ENTITLEMENTS_PATH}" --sign "${APPLE_SIGNING_IDENTITY}" "${APP_DST}"
  else
    codesign --force --options runtime --timestamp --sign "${APPLE_SIGNING_IDENTITY}" "${APP_DST}"
  fi
  codesign --verify --deep --strict --verbose=2 "${APP_DST}"
fi

DMG_STAGE="${STAGE_DIR}/dmg"
mkdir -p "${DMG_STAGE}"
ditto "${APP_DST}" "${DMG_STAGE}/Meerai.app"
ln -s /Applications "${DMG_STAGE}/Applications"

mkdir -p "${DIST_DIR}"
DMG_PATH="${DIST_DIR}/${ARCHIVE_NAME}"
rm -f "${DMG_PATH}"
hdiutil create \
  -volname "Meerai" \
  -srcfolder "${DMG_STAGE}" \
  -ov \
  -format UDZO \
  "${DMG_PATH}"

if [ -n "${APPLE_SIGNING_IDENTITY:-}" ]; then
  codesign --force --timestamp --sign "${APPLE_SIGNING_IDENTITY}" "${DMG_PATH}"
fi

if [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ] && [ -n "${APPLE_APP_PASSWORD:-}" ]; then
  xcrun notarytool submit "${DMG_PATH}" \
    --apple-id "${APPLE_ID}" \
    --team-id "${APPLE_TEAM_ID}" \
    --password "${APPLE_APP_PASSWORD}" \
    --wait
  xcrun stapler staple "${DMG_PATH}"
fi

(
  cd "${DIST_DIR}"
  shasum -a 256 "${ARCHIVE_NAME}" > "${ARCHIVE_NAME}.sha256"
)
echo "Packaged ${DMG_PATH}"
