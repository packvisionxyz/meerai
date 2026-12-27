#!/usr/bin/env bash
set -euo pipefail

REPO="ggml-org/llama.cpp"
INSTALL_ROOT="$HOME/.local/share/llama.cpp"
BIN_DIR="$HOME/.local/bin"

VERSION="${1:-}"
if [ -z "$VERSION" ]; then
  echo "Fetching latest release tag..." >&2
  VERSION="$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" \
    | python3 -c 'import json, sys; print(json.load(sys.stdin)["tag_name"])')"
fi

if [ -z "$VERSION" ]; then
  echo "Error: could not determine version." >&2
  exit 1
fi

# shellcheck disable=SC2076
case "$VERSION" in
  *[!A-Za-z0-9._-]*|.*|..|*..*|*.tgz|*.tar*)
    echo "Error: invalid version '$VERSION'." >&2
    exit 1 ;;
esac

ARCH="$(uname -m)"
if [ "$ARCH" != "arm64" ]; then
  echo "Error: expected arm64 macOS, got $ARCH." >&2
  exit 1
fi

TARBALL="llama-${VERSION}-bin-macos-arm64.tar.gz"
URL="https://github.com/${REPO}/releases/download/${VERSION}/${TARBALL}"
TARGET_DIR="${INSTALL_ROOT}/${VERSION}"

case "$TARGET_DIR/" in
  "$INSTALL_ROOT"/*) ;;
  *)
    echo "Error: refusing to install outside $INSTALL_ROOT" >&2
    exit 1 ;;
esac

if [ -d "$TARGET_DIR" ] && [ -z "${FORCE_UPDATE:-}" ]; then
  echo "Version $VERSION is already installed at $TARGET_DIR"
  echo "Use FORCE_UPDATE=1 to reinstall."
  exit 0
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "Downloading $URL..." >&2
curl -fSL -o "$TMP_DIR/$TARBALL" "$URL"

mkdir -p "$TMP_DIR/extracted"
tar -xzf "$TMP_DIR/$TARBALL" -C "$TMP_DIR/extracted"

SRC_DIR="$TMP_DIR/extracted"
ENTRY_COUNT="$(find "$TMP_DIR/extracted" -mindepth 1 -maxdepth 1 | wc -l | tr -d ' ')"
if [ "$ENTRY_COUNT" = "1" ]; then
  SINGLE_ENTRY="$(find "$TMP_DIR/extracted" -mindepth 1 -maxdepth 1)"
  if [ -d "$SINGLE_ENTRY" ]; then
    SRC_DIR="$SINGLE_ENTRY"
  fi
fi

# Verify before touching symlinks or old versions.
if [ ! -x "$SRC_DIR/llama-server" ]; then
  echo "Error: expected llama-server in $SRC_DIR" >&2
  exit 1
fi

xattr -dr com.apple.quarantine "$SRC_DIR" 2>/dev/null || true

mkdir -p "$INSTALL_ROOT" "$BIN_DIR"
rm -rf -- "$TARGET_DIR"
mv "$SRC_DIR" "$TARGET_DIR"

if [ ! -x "$TARGET_DIR/llama-server" ]; then
  echo "Error: expected llama-server in $TARGET_DIR" >&2
  exit 1
fi

# Refuse to overwrite regular files in ~/.local/bin.
for link in "$BIN_DIR"/*; do
  [ -e "$link" ] || continue
  if [ ! -L "$link" ]; then
    continue
  fi
  target="$(readlink "$link")"
  case "$target" in
    "$INSTALL_ROOT"/*)
      case "$link" in
        "$TARGET_DIR"/*) ;;
        *) rm -f "$link" ;;
      esac
      ;;
  esac
done

while IFS= read -r -d '' bin; do
  dest="$BIN_DIR/$(basename "$bin")"
  if [ -e "$dest" ] && [ ! -L "$dest" ]; then
    echo "Error: refusing to overwrite regular file $dest" >&2
    exit 1
  fi
  ln -sf "$bin" "$dest"
done < <(find "$TARGET_DIR" -maxdepth 2 -type f -name 'llama-*' -perm -111 -print0)

for dir in "$INSTALL_ROOT"/*; do
  [ -d "$dir" ] || continue
  [ "$dir" = "$TARGET_DIR" ] && continue
  if pgrep -f "$dir/llama-server" >/dev/null 2>&1; then
    echo "Skipping in-use version: $dir" >&2
    continue
  fi
  echo "Removing old version: $dir" >&2
  rm -rf -- "$dir"
done

echo "Installed llama.cpp $VERSION to $TARGET_DIR"
echo "Symlinked binaries into $BIN_DIR"

case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *) echo "Note: add 'export PATH=\"\$HOME/.local/bin:\$PATH\"' to ~/.zprofile" ;;
esac
