#!/usr/bin/env python3
"""Prove the release commit changes only the version lines of the workspace and desktop manifests."""

from __future__ import annotations

import os
import re
import subprocess
import sys

REQUIRED_PATHS = ("Cargo.toml", "Cargo.lock")
OPTIONAL_PATHS = (
    "meerai-desktop/rust/Cargo.toml",
    "meerai-desktop/rust/Cargo.lock",
    "meerai-desktop/pubspec.yaml",
)
CARGO_VERSION_LINE = re.compile(r'^version = "([^"]+)"\s*$')
PUBSPEC_VERSION_LINE = re.compile(r'^version:\s*([^\s+#]+)(?:\+[1-9][0-9]*)?\s*$')


def fail(message: str) -> None:
    print(f"::error::{message}", file=sys.stderr)
    raise SystemExit(1)


def notice(message: str) -> None:
    print(f"::notice::{message}")


def warning(message: str) -> None:
    print(f"::warning::{message}")


def git(*args: str) -> str:
    result = subprocess.run(("git",) + args, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        fail(f"git {' '.join(args)} failed: {result.stderr.strip()}")
    return result.stdout


def exists_at_head(path: str) -> bool:
    result = subprocess.run(
        ("git", "cat-file", "-e", f"HEAD:{path}"),
        capture_output=True,
        text=True,
        check=False,
    )
    return result.returncode == 0


def changed_paths(parent: str, head: str) -> list[str]:
    output = git("diff", "--name-only", "--no-renames", parent, head)
    return [line.strip() for line in output.splitlines() if line.strip()]


def diff_lines(parent: str, head: str, path: str) -> tuple[list[str], list[str]]:
    output = git("diff", "--unified=0", "--no-renames", parent, head, "--", path)
    removed: list[str] = []
    added: list[str] = []
    for line in output.splitlines():
        if line.startswith(("+++", "---")):
            continue
        if line.startswith("+"):
            added.append(line[1:])
        elif line.startswith("-"):
            removed.append(line[1:])
    return removed, added


def collect_cargo_version_problems(
    path: str, removed: list[str], added: list[str], version: str
) -> list[str]:
    problems: list[str] = []
    for side, lines in (("removes", removed), ("adds", added)):
        for line in lines:
            if not CARGO_VERSION_LINE.match(line):
                problems.append(f"{path} {side} a line that is not a version line: {line.strip()}")
    if len(removed) != len(added):
        problems.append(f"{path} removes {len(removed)} version lines but adds {len(added)}")
    if not added:
        problems.append(f"{path} has no version line change")
    for line in added:
        match = CARGO_VERSION_LINE.match(line)
        if match and match.group(1) != version:
            problems.append(f"{path} sets version {match.group(1)}, but the release is {version}")
    return problems


def collect_pubspec_version_problems(
    path: str, removed: list[str], added: list[str], version: str
) -> list[str]:
    problems: list[str] = []
    base_version = version.split("+", 1)[0]
    expected_added = re.compile(rf'^version:\s*{re.escape(base_version)}\+[1-9][0-9]*\s*$')
    for side, lines in (("removes", removed), ("adds", added)):
        for line in lines:
            if not PUBSPEC_VERSION_LINE.match(line):
                problems.append(f"{path} {side} a line that is not a version line: {line.strip()}")
    if len(removed) != 1 or len(added) != 1:
        problems.append(
            f"{path} must remove and add exactly one version line, got -{len(removed)}/+{len(added)}"
        )
    for line in added:
        if not expected_added.match(line):
            problems.append(
                f"{path} adds {line.strip()!r}, expected version: {base_version}+<build>"
            )
    return problems


def report(problems: list[str], event: str, tag: str, head: str) -> None:
    if not problems:
        return
    if event == "workflow_dispatch":
        warning(f"Manual dispatch on {head[:7]}, which is not a pure bump commit:")
        for problem in problems:
            warning(f"- {problem}")
        return
    for problem in problems:
        print(f"::error::{problem}", file=sys.stderr)
    fail(f"{tag} is not a pure version bump commit.")


def main() -> None:
    version = os.environ.get("VERSION", "").strip()
    event = os.environ.get("EVENT", "").strip()
    tag = os.environ.get("TAG", "").strip() or f"v{version}"
    if not version:
        fail("VERSION is required")

    head = git("rev-parse", "HEAD").strip()
    parent_res = subprocess.run(
        ("git", "rev-parse", "-q", "--verify", "HEAD^"),
        capture_output=True,
        text=True,
        check=False,
    )
    parent = parent_res.stdout.strip() if parent_res.returncode == 0 else ""
    if not parent:
        notice(f"{head[:7]} is the first commit; nothing to compare.")
        return

    expected_paths = list(REQUIRED_PATHS) + [
        path for path in OPTIONAL_PATHS if exists_at_head(path)
    ]
    paths = changed_paths(parent, head)
    problems: list[str] = []
    unexpected = [path for path in paths if path not in expected_paths]
    if unexpected:
        problems.append("the release commit also changes: " + ", ".join(unexpected))
    if not paths:
        problems.append("the release commit changes no files")

    summary_parts: list[str] = []
    for path in expected_paths:
        if path not in paths:
            problems.append(f"the release commit does not change {path}")
            continue
        removed, added = diff_lines(parent, head, path)
        if path.endswith("pubspec.yaml"):
            problems.extend(collect_pubspec_version_problems(path, removed, added, version))
            summary_parts.append(path)
        else:
            problems.extend(collect_cargo_version_problems(path, removed, added, version))
            if path.endswith("Cargo.toml") and len(added) != 1:
                problems.append(f"{path} must change exactly one version line, not {len(added)}")
            if path.endswith("Cargo.lock"):
                summary_parts.append(f"{path} ({len(added)} entries)")
            else:
                summary_parts.append(path)

    report(problems, event, tag, head)
    if problems:
        return

    notice(
        f"{tag} is a pure version bump: {head[:7]} changes only version lines in "
        + ", ".join(summary_parts)
        + "."
    )
    print(f"Verified {tag} at {head}")


if __name__ == "__main__":
    main()
