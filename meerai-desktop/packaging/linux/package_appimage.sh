#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
DIST_DIR="${1:-${ROOT_DIR}/../dist}"
SIDE_CAR_BIN="${2:?usage: package_appimage.sh <dist_dir> <meerai_binary> [bridge_so]}"
BRIDGE_LIB="${3:-${ROOT_DIR}/rust/target/release/libmeerai_desktop_bridge.so}"
ARCHIVE_NAME="meerai-desktop-x86_64-unknown-linux-gnu.AppImage"

BUNDLE_DIR="${ROOT_DIR}/build/linux/x64/release/bundle"
if [ ! -d "${BUNDLE_DIR}" ]; then
  echo "error: built Linux release bundle not found at ${BUNDLE_DIR}" >&2
  exit 1
fi
if [ ! -f "${BRIDGE_LIB}" ]; then
  echo "error: native bridge library not found at ${BRIDGE_LIB}" >&2
  exit 1
fi

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "${STAGE_DIR}"' EXIT

APP_DIR="${STAGE_DIR}/Meerai.AppDir"
mkdir -p "${APP_DIR}/usr/bin" "${APP_DIR}/usr/bin/lib" "${APP_DIR}/usr/lib"
cp -a "${BUNDLE_DIR}/." "${APP_DIR}/usr/bin/"
cp "${SIDE_CAR_BIN}" "${APP_DIR}/usr/bin/meerai"
chmod +x "${APP_DIR}/usr/bin/meerai" "${APP_DIR}/usr/bin/meerai_desktop"
cp "${BRIDGE_LIB}" "${APP_DIR}/usr/bin/lib/libmeerai_desktop_bridge.so"
cp "${BRIDGE_LIB}" "${APP_DIR}/usr/lib/libmeerai_desktop_bridge.so"

cp "${ROOT_DIR}/packaging/linux/AppRun" "${APP_DIR}/AppRun"
chmod +x "${APP_DIR}/AppRun"
cp "${ROOT_DIR}/packaging/linux/meerai-desktop.desktop" "${APP_DIR}/meerai-desktop.desktop"
cp "${ROOT_DIR}/assets/tray/tray_running.png" "${APP_DIR}/meerai-desktop.png"
cp "${ROOT_DIR}/assets/tray/tray_running.png" "${APP_DIR}/.DirIcon"

mkdir -p "${DIST_DIR}"
OUT_PATH="${DIST_DIR}/${ARCHIVE_NAME}"
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 appimagetool --no-appstream "${APP_DIR}" "${OUT_PATH}"
chmod +x "${OUT_PATH}"

(
  cd "${DIST_DIR}"
  sha256sum "${ARCHIVE_NAME}" > "${ARCHIVE_NAME}.sha256"
)
echo "Packaged ${OUT_PATH}"
