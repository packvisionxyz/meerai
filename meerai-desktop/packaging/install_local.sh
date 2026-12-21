#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SIDE_CAR_BIN="${1:?usage: install_local.sh <meerai_binary> <bridge_lib> [dest_dir]}"
BRIDGE_LIB="${2:?usage: install_local.sh <meerai_binary> <bridge_lib> [dest_dir]}"
DEST_OVERRIDE="${3:-}"

if [ ! -f "${SIDE_CAR_BIN}" ]; then
  echo "error: meerai binary not found at ${SIDE_CAR_BIN}" >&2
  exit 1
fi
if [ ! -f "${BRIDGE_LIB}" ]; then
  echo "error: native bridge library not found at ${BRIDGE_LIB}" >&2
  exit 1
fi

UNAME_S="$(uname -s)"

case "${UNAME_S}" in
  Darwin)
    APP_SRC="$(find "${ROOT_DIR}/build/macos/Build/Products/Release" -maxdepth 1 -name '*.app' -print -quit)"
    if [ -z "${APP_SRC}" ] || [ ! -d "${APP_SRC}" ]; then
      echo "error: built macOS .app not found under ${ROOT_DIR}/build/macos/Build/Products/Release" >&2
      exit 1
    fi

    if [ -n "${DEST_OVERRIDE}" ]; then
      DEST_DIR="${DEST_OVERRIDE}"
    elif [ -w "/Applications" ]; then
      DEST_DIR="/Applications"
    else
      DEST_DIR="${HOME}/Applications"
    fi
    mkdir -p "${DEST_DIR}"

    STAGE_DIR="$(mktemp -d)"
    trap 'rm -rf "${STAGE_DIR}"' EXIT

    APP_DST="${STAGE_DIR}/Meerai.app"
    ditto "${APP_SRC}" "${APP_DST}"
    cp "${SIDE_CAR_BIN}" "${APP_DST}/Contents/MacOS/meerai"
    chmod +x "${APP_DST}/Contents/MacOS/meerai"
    mkdir -p "${APP_DST}/Contents/Frameworks"
    cp "${BRIDGE_LIB}" "${APP_DST}/Contents/Frameworks/libmeerai_desktop_bridge.dylib"
    if [ -d "${APP_DST}/Contents/Frameworks" ]; then
      find "${APP_DST}/Contents/Frameworks" -maxdepth 1 \( -name '*.dylib' -o -name '*.framework' \) -print0 | \
        while IFS= read -r -d '' item; do
          codesign --force --sign - "${item}"
        done
    fi
    codesign --force --sign - "${APP_DST}/Contents/MacOS/meerai"
    ENTITLEMENTS_PATH="${ROOT_DIR}/macos/Runner/Release.entitlements"
    if [ -f "${ENTITLEMENTS_PATH}" ]; then
      codesign --force --entitlements "${ENTITLEMENTS_PATH}" --sign - "${APP_DST}"
    else
      codesign --force --sign - "${APP_DST}"
    fi

    INSTALLED_APP="${DEST_DIR}/Meerai.app"
    rm -rf "${INSTALLED_APP}"
    ditto "${APP_DST}" "${INSTALLED_APP}"
    echo "Installed desktop app: ${INSTALLED_APP}"
    ;;

  Linux)
    BUNDLE_DIR="$(find "${ROOT_DIR}/build/linux" -maxdepth 3 -path '*/release/bundle' -type d -print -quit)"
    if [ -z "${BUNDLE_DIR}" ] || [ ! -d "${BUNDLE_DIR}" ]; then
      echo "error: built Linux release bundle not found under ${ROOT_DIR}/build/linux" >&2
      exit 1
    fi

    if [ -n "${DEST_OVERRIDE}" ]; then
      DEST_DIR="${DEST_OVERRIDE}"
    else
      DEST_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}/meerai-desktop"
    fi
    rm -rf "${DEST_DIR}"
    mkdir -p "${DEST_DIR}/lib"
    cp -a "${BUNDLE_DIR}/." "${DEST_DIR}/"
    cp "${SIDE_CAR_BIN}" "${DEST_DIR}/meerai"
    chmod +x "${DEST_DIR}/meerai" "${DEST_DIR}/meerai_desktop"
    cp "${BRIDGE_LIB}" "${DEST_DIR}/lib/libmeerai_desktop_bridge.so"

    mkdir -p "${HOME}/.local/bin" \
      "${HOME}/.local/share/applications" \
      "${HOME}/.local/share/icons/hicolor/256x256/apps"
    ln -sf "${DEST_DIR}/meerai_desktop" "${HOME}/.local/bin/meerai-desktop"
    cp "${ROOT_DIR}/assets/tray/tray_running.png" \
      "${HOME}/.local/share/icons/hicolor/256x256/apps/meerai-desktop.png"
    sed "s|^Exec=.*|Exec=${DEST_DIR}/meerai_desktop|" \
      "${ROOT_DIR}/packaging/linux/meerai-desktop.desktop" \
      > "${HOME}/.local/share/applications/meerai-desktop.desktop"
    echo "Installed desktop app: ${DEST_DIR} (launcher: ${HOME}/.local/bin/meerai-desktop)"
    ;;

  MINGW*|MSYS*|CYGWIN*)
    BUNDLE_DIR="$(find "${ROOT_DIR}/build/windows" -maxdepth 4 -path '*/runner/Release' -type d -print -quit)"
    if [ -z "${BUNDLE_DIR}" ] || [ ! -d "${BUNDLE_DIR}" ]; then
      echo "error: built Windows release bundle not found under ${ROOT_DIR}/build/windows" >&2
      exit 1
    fi

    if [ -n "${DEST_OVERRIDE}" ]; then
      DEST_DIR="${DEST_OVERRIDE}"
    else
      DEST_DIR="${LOCALAPPDATA}/Meerai"
    fi
    rm -rf "${DEST_DIR}"
    mkdir -p "${DEST_DIR}"
    cp -a "${BUNDLE_DIR}/." "${DEST_DIR}/"
    cp "${SIDE_CAR_BIN}" "${DEST_DIR}/meerai.exe"
    cp "${BRIDGE_LIB}" "${DEST_DIR}/meerai_desktop_bridge.dll"
    echo "Installed desktop app: ${DEST_DIR}"
    ;;

  *)
    echo "error: unsupported OS for local desktop install: ${UNAME_S}" >&2
    exit 1
    ;;
esac
