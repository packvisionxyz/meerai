#!/usr/bin/env python3
"""Bump workspace and desktop manifest versions and matching lockfile entries."""

from __future__ import annotations

import argparse
import os
import re
import sys
from pathlib import Path

try:
    import tomllib
except ModuleNotFoundError:
    tomllib = None

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import verify_release_version as gate

CARGO_TOML = Path(os.environ.get("CARGO_TOML", "Cargo.toml"))
CARGO_LOCK = Path(os.environ.get("CARGO_LOCK", "Cargo.lock"))
DESKTOP_CARGO_TOML = Path("meerai-desktop/rust/Cargo.toml")
DESKTOP_CARGO_LOCK = Path("meerai-desktop/rust/Cargo.lock")
DESKTOP_PUBSPEC = Path("meerai-desktop/pubspec.yaml")
DESKTOP_BRIDGE_PACKAGE = "meerai-desktop-bridge"
RELEASE_SUBJECT = "chore(release): bump version to "
VERSION_LINE = re.compile(
    r"(?P<indent>\s*)version\s*=\s*(?P<quote>['\"])(?P<value>[^'\"]*)(?P=quote)"
)
PUBSPEC_VERSION_LINE = re.compile(
    r"^(?P<prefix>version\s*:\s*)(?P<base>[^\s+#]+)(?:\+(?P<build>[0-9]+))?(?P<suffix>\s*(?:#.*)?)$"
)


def fail(message: str) -> None:
    print(f"::error::{message}", file=sys.stderr)
    raise SystemExit(1)


def notice(message: str) -> None:
    print(f"::notice::{message}")


def semver_key(version: str):
    parts = gate.SEMVER.fullmatch(version)
    if parts is None:
        fail(f"{version!r} is not a valid semantic version")
    pre = parts.group("pre") or ""
    if pre:
        idents = tuple(
            (0, int(ident)) if ident.isdigit() else (1, ident)
            for ident in pre[1:].split(".")
        )
        return (
            int(parts.group("major")),
            int(parts.group("minor")),
            int(parts.group("patch")),
            0,
            idents,
        )
    return (
        int(parts.group("major")),
        int(parts.group("minor")),
        int(parts.group("patch")),
        1,
        (),
    )


def normalize(version: str) -> str:
    version = version.strip()
    if version[:1] in ("v", "V"):
        version = version[1:]
    if gate.SEMVER.fullmatch(version) is None:
        fail(f"{version!r} is not a valid semantic version")
    return version


def _parse_members_fallback(text: str) -> list[str]:
    in_workspace = False
    collecting = False
    raw_items = []
    for line in text.splitlines():
        clean = line.split("#", 1)[0].strip()
        if not clean:
            continue
        if not collecting and clean.startswith("[") and clean.endswith("]"):
            in_workspace = clean[1:-1].strip() == "workspace"
            continue
        if not in_workspace:
            continue
        if not collecting and re.match(r"^members\s*=\s*\[", clean):
            collecting = True
            rest = clean.split("[", 1)[1]
            if "]" in rest:
                raw_items.append(rest.split("]", 1)[0])
                break
            raw_items.append(rest)
        elif collecting:
            if "]" in clean:
                raw_items.append(clean.split("]", 1)[0])
                break
            raw_items.append(clean)
    return re.findall(r"['\"]([^'\"]+)['\"]", " ".join(raw_items))


def _parse_package_name_fallback(text: str) -> str:
    in_package = False
    for line in text.splitlines():
        clean = line.split("#", 1)[0].strip()
        if not clean:
            continue
        if clean.startswith("[") and clean.endswith("]"):
            in_package = clean[1:-1].strip() == "package"
            continue
        if not in_package:
            continue
        match = re.fullmatch(r"name\s*=\s*['\"]([^'\"]+)['\"]", clean)
        if match:
            return match.group(1)
    return ""


def workspace_members(root: Path) -> list[str]:
    manifest = root / "Cargo.toml"
    manifest_text = manifest.read_text(encoding="utf-8")
    if tomllib is not None:
        data = tomllib.loads(manifest_text)
        patterns = data.get("workspace", {}).get("members", [])
    else:
        patterns = _parse_members_fallback(manifest_text)
    names: list[str] = []
    for pattern in patterns:
        for path in sorted(root.glob(pattern)):
            member = path / "Cargo.toml"
            if not member.is_file():
                continue
            member_text = member.read_text(encoding="utf-8")
            if tomllib is not None:
                package = tomllib.loads(member_text).get("package", {})
                name = package.get("name")
            else:
                name = _parse_package_name_fallback(member_text)
            if isinstance(name, str) and name and name not in names:
                names.append(name)
    if not names:
        fail(f"could not resolve workspace members from {manifest}")
    return names


def rewrite_manifest(text: str, version: str, section: str = "workspace.package") -> str:
    lines = text.splitlines(keepends=True)
    in_section = False
    for index, raw in enumerate(lines):
        stripped = raw.split("#", 1)[0].strip()
        if stripped.startswith("[") and stripped.endswith("]"):
            in_section = stripped[1:-1].strip() == section
            continue
        if not in_section:
            continue
        match = VERSION_LINE.fullmatch(stripped)
        if match is None or not match.group("value"):
            continue
        newline = "\n" if raw.endswith("\n") else ""
        quote = match.group("quote")
        lines[index] = f"{match.group('indent')}version = {quote}{version}{quote}{newline}"
        return "".join(lines)
    fail(f"could not find version under [{section}]")


def rewrite_pubspec(text: str, version: str) -> tuple[str, str]:
    base_version = version.split("+", 1)[0]
    lines = text.splitlines(keepends=True)
    for index, raw in enumerate(lines):
        body = raw.rstrip("\r\n")
        match = PUBSPEC_VERSION_LINE.match(body)
        if match is None:
            continue
        build_raw = match.group("build")
        next_build = int(build_raw) + 1 if build_raw is not None else 1
        new_version = f"{base_version}+{next_build}"
        lines[index] = f"{match.group('prefix')}{new_version}{match.group('suffix')}\n"
        return "".join(lines), new_version
    fail("could not find top-level version in pubspec.yaml")


def lock_blocks(lines: list[str]) -> list[dict]:
    blocks = []
    current = None
    for index, line in enumerate(lines):
        if line.strip() == "[[package]]":
            if current is not None:
                blocks.append(current)
            current = {"name": None, "version": None}
            continue
        if current is None:
            continue
        stripped = line.strip()
        if current["name"] is None and stripped.startswith("name = "):
            current["name"] = stripped.split("=", 1)[1].strip().strip('"')
        elif current["version"] is None and stripped.startswith("version = "):
            current["version"] = index
    if current is not None:
        blocks.append(current)
    return blocks


def rewrite_lock(text: str, names: set[str], version: str) -> tuple[str, set[str]]:
    lines = text.splitlines(keepends=True)
    touched: set[str] = set()
    for block in lock_blocks(lines):
        name = block["name"]
        if name not in names or block["version"] is None:
            continue
        raw = lines[block["version"]]
        newline = "\n" if raw.endswith("\n") else ""
        indent = raw[: len(raw) - len(raw.lstrip())]
        lines[block["version"]] = f'{indent}version = "{version}"{newline}'
        touched.add(name)
    return "".join(lines), touched


def verify_lock(text: str, names: set[str], version: str, required: set[str] | None = None) -> None:
    found: dict[str, str] = {}
    lines = text.splitlines(keepends=True)
    for block in lock_blocks(lines):
        if block["name"] in names:
            index = block["version"]
            found[block["name"]] = (
                lines[index].split("=", 1)[1].strip().strip('"') if index is not None else ""
            )
    must_have = names if required is None else required
    missing = sorted(must_have - set(found))
    if missing:
        fail(f"Cargo.lock has no entry for package(s): {', '.join(missing)}")
    stale = sorted(name for name, value in found.items() if value != version)
    if stale:
        fail(f"Cargo.lock still records an old version for: {', '.join(stale)}")


def write_output(pairs: dict[str, str]) -> None:
    output_path = os.environ.get("GITHUB_OUTPUT")
    if not output_path:
        return
    with open(output_path, "a", encoding="utf-8") as handle:
        for key, value in pairs.items():
            handle.write(f"{key}={value}\n")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--version", required=True)
    parser.add_argument("--message-out", default="")
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--root", default=".")
    args = parser.parse_args()

    root = Path(args.root).resolve()
    manifest = root / CARGO_TOML
    lock = root / CARGO_LOCK
    for path in (manifest, lock):
        if not path.is_file():
            fail(f"cannot find {path}")

    current = gate.workspace_version(manifest)
    if not current:
        fail(f"could not read [workspace.package] version from {manifest}")

    wanted = normalize(args.version)
    if semver_key(wanted) <= semver_key(current):
        fail(f"new version {wanted} is not greater than the current version {current}")

    names = set(workspace_members(root))
    manifest_text = manifest.read_text(encoding="utf-8")
    lock_text = lock.read_text(encoding="utf-8")

    new_manifest = rewrite_manifest(manifest_text, wanted, section="workspace.package")
    new_lock, touched = rewrite_lock(lock_text, names, wanted)
    if touched != names:
        fail(f"Cargo.lock is missing workspace members: {', '.join(sorted(names - touched))}")
    verify_lock(new_lock, names, wanted)

    writes: list[tuple[Path, str]] = [(manifest, new_manifest), (lock, new_lock)]

    desktop_manifest = root / DESKTOP_CARGO_TOML
    if desktop_manifest.is_file():
        new_desktop_manifest = rewrite_manifest(
            desktop_manifest.read_text(encoding="utf-8"), wanted, section="package"
        )
        writes.append((desktop_manifest, new_desktop_manifest))

    desktop_lock = root / DESKTOP_CARGO_LOCK
    if desktop_lock.is_file():
        desktop_names = names | {DESKTOP_BRIDGE_PACKAGE}
        new_desktop_lock, desktop_touched = rewrite_lock(
            desktop_lock.read_text(encoding="utf-8"), desktop_names, wanted
        )
        if DESKTOP_BRIDGE_PACKAGE not in desktop_touched:
            fail(f"{desktop_lock} is missing entry for {DESKTOP_BRIDGE_PACKAGE}")
        verify_lock(new_desktop_lock, desktop_names, wanted, required={DESKTOP_BRIDGE_PACKAGE})
        writes.append((desktop_lock, new_desktop_lock))

    desktop_version = ""
    desktop_pubspec = root / DESKTOP_PUBSPEC
    if desktop_pubspec.is_file():
        new_pubspec, desktop_version = rewrite_pubspec(
            desktop_pubspec.read_text(encoding="utf-8"), wanted
        )
        writes.append((desktop_pubspec, new_pubspec))

    subject = f"{RELEASE_SUBJECT}{wanted}"
    tag = f"v{wanted}"

    if not args.dry_run:
        for path, content in writes:
            path.write_text(content, encoding="utf-8")

    if args.message_out:
        message_path = Path(args.message_out)
        message_path.parent.mkdir(parents=True, exist_ok=True)
        message_path.write_text(subject + "\n", encoding="utf-8")

    outputs = {
        "version": wanted,
        "previous_version": current,
        "tag": tag,
        "subject": subject,
        "members": str(len(names)),
    }
    if desktop_version:
        outputs["desktop_version"] = desktop_version
    write_output(outputs)

    prefix = "dry run: " if args.dry_run else ""
    extra = f", desktop {desktop_version}" if desktop_version else ""
    print(f"{prefix}{current} -> {wanted} ({len(names)} workspace packages{extra}, tag {tag})")
    print(f"commit message: {subject}")
    if args.dry_run:
        targets = ", ".join(str(path.relative_to(root)) for path, _ in writes)
        print(f"{targets} would be rewritten; nothing was written")
    notice(f"Bumped {current} to {wanted}")


if __name__ == "__main__":
    main()
