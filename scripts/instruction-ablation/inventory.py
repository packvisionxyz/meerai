#!/usr/bin/env python3
"""Print the audit's baseline inventory from Git, independent of working-tree edits."""
from pathlib import PurePosixPath

from prepare import ROOT, SPEC, git, is_treatment


def main():
    print("bytes\tclass_of_file\tpath")
    for entry in git(ROOT, "ls-tree", "-rlz", SPEC["source_revision"]).split(b"\0"):
        if not entry:
            continue
        meta, raw_path = entry.split(b"\t", 1)
        _, kind, _, size = meta.split()
        if kind != b"blob":
            continue
        path = raw_path.decode()
        p = PurePosixPath(path)
        if path == ".agents/LICENSE":
            label = "legal"
        elif path.startswith("meerai-skills/skills/"):
            label = "shipped-prompt"
        elif is_treatment(path):
            label = "treatment"
        elif p.suffix.lower() in {".md", ".mdc"} or p.name == ".cursorrules":
            label = "other-doc-or-rule"
        else:
            continue
        print(size.decode(), label, path, sep="\t")


if __name__ == "__main__":
    main()
