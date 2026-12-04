#!/usr/bin/env python3
"""Prepare one clean, history-free trial in a new sandbox directory."""
from __future__ import annotations

import argparse
import io
import json
from pathlib import Path
import subprocess
import tarfile


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
SPEC = json.loads((HERE / "preregistration.json").read_text())


def git(directory, *args):
    return subprocess.check_output(["git", "-C", str(directory), *args])


def is_treatment(path):
    return (path == "AGENTS.md" or path.startswith(("docs/", ".meerai/agents/"))
            or path == ".meerai/instructions.md"
            or (path.startswith(".agents/") and path != ".agents/LICENSE"))


def prepare(destination, condition):
    archive = git(ROOT, "archive", SPEC["source_revision"])
    destination.mkdir(mode=0o700)
    with tarfile.open(fileobj=io.BytesIO(archive)) as src:
        members = src.getmembers()
        for member in members:
            path = Path(member.name)
            if path.is_absolute() or ".." in path.parts or not (member.isfile() or member.isdir()):
                raise ValueError(f"Unsupported archive entry: {member.name}")
        src.extractall(destination, members=members)
    if condition != "A":
        for p in sorted(destination.rglob("*")):
            if p.is_file() and is_treatment(p.relative_to(destination).as_posix()):
                if condition == "B" and p.is_relative_to(destination / "docs") and p.name not in {
                    "_template.md", "refactor-review.md",
                }:
                    continue
                p.unlink()
        (destination / "AGENTS.md").write_text(SPEC["conditions"]["C"].partition(": ")[2])
    for p in sorted(destination.rglob("*"), reverse=True):
        if p.is_dir() and not any(p.iterdir()):
            p.rmdir()
    # An empty template prevents user-configured templates from installing hooks.
    git(destination, "init", "--quiet", "--template=", "--initial-branch=trial")
    git(destination, "add", "--force", ".")
    git(destination, "-c", "user.name=Trial", "-c", "user.email=trial@example.invalid",
        "-c", "commit.gpgSign=false", "-c", "core.hooksPath=/dev/null",
        "commit", "--quiet", "-m", "Trial baseline")
    original = git(ROOT, "ls-tree", "-rz", SPEC["source_revision"])
    trial = git(destination, "ls-tree", "-rz", "HEAD")

    def non_treatment(raw):
        return [row for row in raw.split(b"\0") if row and
                not is_treatment(row.split(b"\t", 1)[1].decode())]

    if non_treatment(original) != non_treatment(trial) or git(destination, "status", "--porcelain"):
        raise RuntimeError("Trial is dirty or has non-treatment differences")
    if git(destination, "remote") or git(destination, "rev-list", "--count", "HEAD") != b"1\n":
        raise RuntimeError("Trial contains history or remotes")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("condition", choices=SPEC["conditions"])
    parser.add_argument("destination", type=Path, help="nonexistent path outside the source checkout")
    args = parser.parse_args()
    destination = args.destination.resolve()
    if destination.is_relative_to(ROOT):
        parser.error("use a location outside the source checkout")
    try:
        prepare(destination, args.condition)
    except FileExistsError:
        parser.error(f"destination already exists: {destination}")


if __name__ == "__main__":
    main()
