#!/usr/bin/env python3
from __future__ import annotations

import os
import pathlib
import shutil
import subprocess
import sys


def main() -> int:
    repo_root = pathlib.Path(__file__).resolve().parent.parent
    out = repo_root / "crates" / "meerai-web" / "app" / "src" / "protocol" / "generated"

    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True, exist_ok=True)

    env = os.environ.copy()
    env["TS_RS_EXPORT_DIR"] = str(out)
    env["TS_RS_LARGE_INT"] = "number"

    subprocess.run(
        [
            "cargo",
            "test",
            "-p",
            "meerai-web-protocol",
            "--features",
            "ts",
            "--lib",
            "export_bindings",
        ],
        cwd=repo_root,
        env=env,
        check=True,
    )

    ts_files = sorted(
        p.stem
        for p in out.glob("*.ts")
        if p.name != "index.ts"
    )
    if not ts_files:
        sys.exit(f"No TypeScript bindings were generated in {out}")

    index_lines = [f"export type * from './{name}'" for name in ts_files]
    (out / "index.ts").write_text("\n".join(index_lines) + "\n", encoding="utf-8")

    print(f"Generated {len(ts_files)} TypeScript protocol files in {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
