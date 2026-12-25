#!/usr/bin/env python3
from __future__ import annotations

import json
from pathlib import Path
import subprocess
import sys


# Dev dependencies do not ship. Build, optional, and target-specific edges still count.
ONLY = {
    "meerai-commands": frozenset(),
    "meerai-protocol": frozenset({"serde"}),
    "meerai-client-core": frozenset({"comrak", "meerai-commands", "serde", "serde_json"}),
    "meerai-studio-core": frozenset({"serde", "serde_json", "serde_yaml", "regex", "thiserror", "sha2"}),
}
FORBID = {
    "meerai-tui": frozenset({
        "meerai-acp", "meerai-hub", "meerai-mcp", "meerai-providers", "meerai-tools", "meerai-daemon",
        "meerai-studio", "meerai-studio-core", "meerai-studio-render", "meerai-studio-physics",
    }),
    "meerai-hub": frozenset({
        "meerai-tui", "meerai-daemon", "hyper", "ratatui", "crossterm",
        "meerai-studio", "meerai-studio-core", "meerai-studio-render", "meerai-studio-physics",
    }),
    "meerai-studio": frozenset({
        "meerai-hub", "meerai-tui", "meerai-daemon", "hyper", "ratatui", "crossterm",
    }),
    "meerai-studio-render": frozenset({
        "meerai-hub", "meerai-tui", "meerai-daemon", "hyper", "ratatui", "crossterm",
    }),
    "meerai-studio-physics": frozenset({
        "meerai-hub", "meerai-tui", "meerai-daemon", "hyper", "ratatui", "crossterm",
    }),
}


def violations(metadata):
    members = set(metadata["workspace_members"])
    packages = {p["name"]: p for p in metadata["packages"] if p["id"] in members}
    for crate in sorted(ONLY.keys() | FORBID.keys()):
        if crate not in packages:
            yield f"{crate}: checked crate is missing from the workspace"
            continue
        for dep in sorted({
            entry["name"] for entry in packages[crate]["dependencies"] if entry["kind"] != "dev"
        }):
            if (crate in ONLY and dep not in ONLY[crate]) or dep in FORBID.get(crate, ()):
                yield f"{crate}: forbidden direct dependency on {dep}"


def main() -> int:
    root = Path(__file__).resolve().parents[1]
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked", "--offline"],
        cwd=root,
    ))
    errors = list(violations(metadata))
    if errors:
        print("\n".join(errors), file=sys.stderr)
    return int(bool(errors))


if __name__ == "__main__":
    sys.exit(main())
