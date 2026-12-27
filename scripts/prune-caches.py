#!/usr/bin/env python3
"""Prune stale Cargo and Flutter cache artifacts while preserving recent builds."""

from __future__ import annotations

import argparse
import re
import shutil
import time
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
HASHED_ARTIFACT_RE = re.compile(r"^(?P<prefix>.+)-(?P<hash>[0-9a-f]{16})(?P<suffix>\..+)$")


def entry_size_and_count(path: Path) -> tuple[int, int]:
    if path.is_symlink() or path.is_file():
        try:
            return path.lstat().st_size, 1
        except OSError:
            return 0, 0
    if not path.is_dir():
        return 0, 0
    total_bytes = 0
    total_files = 0
    for item in path.rglob("*"):
        if item.is_symlink() or item.is_file():
            try:
                total_bytes += item.lstat().st_size
                total_files += 1
            except OSError:
                continue
    return total_bytes, total_files


def entry_mtime(path: Path) -> float:
    try:
        return path.lstat().st_mtime
    except OSError:
        return 0.0


def remove_path(path: Path, dry_run: bool, totals: dict[str, int]) -> None:
    size, count = entry_size_and_count(path)
    totals["bytes"] += size
    totals["files"] += count
    totals["entries"] += 1
    if dry_run:
        print(f"[dry-run] remove {path} ({format_bytes(size)})")
        return
    try:
        if path.is_symlink() or path.is_file():
            path.unlink(missing_ok=True)
        elif path.is_dir():
            shutil.rmtree(path, ignore_errors=True)
    except OSError as exc:
        print(f"warning: failed to remove {path}: {exc}")


def format_bytes(num_bytes: int) -> str:
    value = float(num_bytes)
    for unit in ("B", "KiB", "MiB", "GiB", "TiB"):
        if value < 1024.0 or unit == "TiB":
            return f"{value:.2f} {unit}"
        value /= 1024.0
    return f"{num_bytes} B"


def prune_cargo_target(
    target_dir: Path, cutoff: float, dry_run: bool, totals: dict[str, int]
) -> None:
    if not target_dir.is_dir():
        return
    for profile_dir in target_dir.iterdir():
        if not profile_dir.is_dir() or profile_dir.name in ("doc", "package", "tmp"):
            continue

        inc_dir = profile_dir / "incremental"
        if inc_dir.is_dir():
            for crate_dir in inc_dir.iterdir():
                if not crate_dir.is_dir():
                    continue
                sessions = sorted(
                    (p for p in crate_dir.iterdir() if p.is_dir() and p.name.startswith("s-")),
                    key=entry_mtime,
                    reverse=True,
                )
                for stale in sessions[1:]:
                    if entry_mtime(stale) < cutoff:
                        remove_path(stale, dry_run, totals)

        deps_dir = profile_dir / "deps"
        if deps_dir.is_dir():
            groups: dict[tuple[str, str], list[Path]] = defaultdict(list)
            for item in deps_dir.iterdir():
                match = HASHED_ARTIFACT_RE.match(item.name)
                if not match:
                    continue
                key = (match.group("prefix"), match.group("suffix"))
                groups[key].append(item)
            for items in groups.values():
                if len(items) <= 1:
                    continue
                ordered = sorted(items, key=entry_mtime, reverse=True)
                for stale in ordered[1:]:
                    if entry_mtime(stale) < cutoff:
                        remove_path(stale, dry_run, totals)
                        dsym = stale.with_name(stale.name + ".dSYM")
                        if dsym.exists() and dsym != stale:
                            remove_path(dsym, dry_run, totals)


def prune_flutter(
    desktop_dir: Path,
    cutoff: float,
    keep_flutter_builds: int,
    dry_run: bool,
    totals: dict[str, int],
) -> None:
    flutter_build_dir = desktop_dir / ".dart_tool" / "flutter_build"
    if flutter_build_dir.is_dir():
        hash_dirs = sorted(
            (p for p in flutter_build_dir.iterdir() if p.is_dir()),
            key=entry_mtime,
            reverse=True,
        )
        keep_count = max(keep_flutter_builds, 0)
        for stale in hash_dirs[keep_count:]:
            remove_path(stale, dry_run, totals)

    tmp_dir = desktop_dir / ".tmp"
    if tmp_dir.is_dir():
        for item in tmp_dir.iterdir():
            if entry_mtime(item) < cutoff:
                remove_path(item, dry_run, totals)

    build_dir = desktop_dir / "build"
    if build_dir.is_dir():
        for item in build_dir.glob("*.cache.dill*"):
            if entry_mtime(item) < cutoff:
                remove_path(item, dry_run, totals)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dry-run", action="store_true", help="Print removals without deleting.")
    parser.add_argument(
        "--max-age-days",
        type=float,
        default=3.0,
        help="Minimum age in days for stale incremental/deps/tmp/dill entries (default: 3).",
    )
    parser.add_argument(
        "--keep-flutter-builds",
        type=int,
        default=2,
        help="Number of newest .dart_tool/flutter_build/<hash> dirs to keep (default: 2).",
    )
    parser.add_argument(
        "--root",
        type=Path,
        default=ROOT,
        help="Repository root directory (defaults to parent of scripts/).",
    )
    args = parser.parse_args()

    cutoff = time.time() - max(args.max_age_days, 0.0) * 86400.0
    totals = {"bytes": 0, "files": 0, "entries": 0}
    repo_root = args.root.resolve()

    prune_cargo_target(repo_root / "target", cutoff, args.dry_run, totals)
    prune_cargo_target(
        repo_root / "meerai-desktop" / "rust" / "target", cutoff, args.dry_run, totals
    )
    prune_flutter(
        repo_root / "meerai-desktop",
        cutoff,
        args.keep_flutter_builds,
        args.dry_run,
        totals,
    )

    verb = "Would remove" if args.dry_run else "Removed"
    print(
        f"{verb} {totals['entries']} stale entries "
        f"({totals['files']} files, {format_bytes(totals['bytes'])})."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
