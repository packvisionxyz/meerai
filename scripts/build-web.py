#!/usr/bin/env python3
from __future__ import annotations

import argparse
import gzip
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

REQUIRED_ASSETS = (
    "logo.svg",
    "favicon.svg",
    "favicon.ico",
    "favicon-16x16.png",
    "favicon-32x32.png",
    "apple-touch-icon.png",
)

LEGACY_FILES = (
    "app.js",
    "app_bg.wasm",
    "app.d.ts",
    "app_bg.wasm.d.ts",
    "boot.js",
    "styles.css",
    "index.html",
)

DEFAULT_MAX_WASM_GZIP_KB = 200
DEFAULT_MAX_BUNDLE_GZIP_KB = 750


def parse_args(default_out: Path) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        prog="build-web.py",
        description="Build the meerai-web-core Wasm package and React browser bundle.",
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=default_out,
        help="Output directory for the bundled web assets",
    )
    parser.add_argument(
        "--opt",
        action="store_true",
        help="Run wasm-opt -Oz on release builds of meerai-web-core",
    )
    parser.add_argument(
        "--dev",
        action="store_true",
        help="Build fast web-dev profile for meerai-web-core",
    )
    parser.add_argument(
        "--names",
        action="store_true",
        help="Keep Wasm function names in meerai-web-core",
    )
    parser.add_argument(
        "--core-only",
        action="store_true",
        help="Only compile meerai-web-core into app/src/wasm/pkg/ for pnpm dev",
    )
    parser.add_argument(
        "--max-wasm-gzip-kb",
        type=int,
        default=DEFAULT_MAX_WASM_GZIP_KB,
        help="Fail release builds when meerai-web-core.wasm gzip exceeds this KiB budget (0 disables)",
    )
    parser.add_argument(
        "--max-bundle-gzip-kb",
        type=int,
        default=DEFAULT_MAX_BUNDLE_GZIP_KB,
        help="Fail builds when total JS/CSS/Wasm gzip exceeds this KiB budget (0 disables)",
    )
    return parser.parse_args()


def capture(cmd: list[str]) -> str | None:
    try:
        res = subprocess.run(cmd, check=True, capture_output=True, text=True)
    except (OSError, subprocess.CalledProcessError):
        return None
    out = res.stdout.strip()
    return out or None


def resolve_cargo(env: dict[str, str]) -> str:
    if env.get("CARGO"):
        return env["CARGO"]
    rustup_cargo = capture(["rustup", "which", "cargo"])
    if rustup_cargo:
        return rustup_cargo
    cargo = shutil.which("cargo")
    if not cargo:
        sys.exit("cargo binary not found on PATH")
    return cargo


def ensure_favicons(repo_root: Path) -> None:
    assets_dir = repo_root / "crates" / "meerai-web" / "assets"
    if not all((assets_dir / name).is_file() for name in REQUIRED_ASSETS):
        subprocess.run(
            [
                sys.executable,
                str(repo_root / "scripts" / "gen-favicon.py"),
                "--out",
                str(assets_dir),
            ],
            check=True,
        )


def build_wasm_core(repo_root: Path, app_dir: Path, args: argparse.Namespace) -> None:
    core_dir = repo_root / "crates" / "meerai-web-core"
    manifest = core_dir / "Cargo.toml"
    env = os.environ.copy()
    cargo = resolve_cargo(env)
    if not env.get("RUSTUP_TOOLCHAIN"):
        active = capture(["rustup", "show", "active-toolchain"])
        if active:
            env["RUSTUP_TOOLCHAIN"] = active.split()[0]

    meta_raw = subprocess.check_output(
        [
            cargo,
            "metadata",
            "--manifest-path",
            str(manifest),
            "--format-version",
            "1",
            "--no-deps",
        ],
        env=env,
        text=True,
    )
    meta = json.loads(meta_raw)
    target_dir = Path(meta["target_directory"])
    workspace_root = Path(meta["workspace_root"])
    bindgen_env = env.copy()

    if args.dev:
        profile = "web-dev"
        build_flags = [
            "--profile",
            "web-dev",
            "--config",
            'profile.web-dev.inherits="dev"',
            "--config",
            "profile.web-dev.debug=0",
            "--config",
            'profile.web-dev.package."*".opt-level=1',
        ]
        run_opt = False
    else:
        profile = "release"
        build_flags = ["--release"]
        run_opt = args.opt
        env.setdefault("CARGO_PROFILE_RELEASE_OPT_LEVEL", "s")
        env.setdefault("CARGO_PROFILE_RELEASE_LTO", "thin")
        env.setdefault("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "1")
        env.setdefault("CARGO_PROFILE_RELEASE_DEBUG", "0")
        env.setdefault("CARGO_PROFILE_RELEASE_STRIP", "debuginfo")
        home = str(Path.home())
        cargo_home = env.get("CARGO_HOME", str(Path.home() / ".cargo"))
        remap = (
            f"--remap-path-prefix={home}=/home --remap-path-prefix={cargo_home}=/cargo"
        )
        env["RUSTFLAGS"] = f"{env.get('RUSTFLAGS', '')} {remap}".strip()

    artifact = target_dir / "wasm32-unknown-unknown" / profile / "meerai_web_core.wasm"
    subprocess.run(
        [
            cargo,
            "build",
            "--manifest-path",
            str(manifest),
            "-p",
            "meerai-web-core",
            "--target",
            "wasm32-unknown-unknown",
            *build_flags,
            "--lib",
        ],
        env=env,
        check=True,
    )
    if not artifact.is_file():
        sys.exit(f"cargo finished but {artifact} is missing.")

    pkg_dir = app_dir / "src" / "wasm" / "pkg"
    pkg_tmp = pkg_dir.parent / ".pkg.next"
    if pkg_tmp.exists():
        shutil.rmtree(pkg_tmp)
    pkg_tmp.mkdir(parents=True)

    bindgen_cmd = [
        cargo,
        "run",
        "--manifest-path",
        str(workspace_root / "Cargo.toml"),
        "-p",
        "meerai-web-bindgen",
        "--",
        "--out-dir",
        str(pkg_tmp),
        "--out-name",
        "meerai_web_core",
    ]
    if not args.dev and not args.names:
        bindgen_cmd.append("--remove-name-section")
    bindgen_cmd.append(str(artifact))
    subprocess.run(bindgen_cmd, env=bindgen_env, check=True)

    if run_opt:
        wasm_path = pkg_tmp / "meerai_web_core_bg.wasm"
        opt_path = pkg_tmp / "meerai_web_core_bg.opt.wasm"
        opt_cmd = ["wasm-opt", "-Oz"]
        if args.names:
            opt_cmd.append("-g")
        opt_cmd.extend(
            [
                "--enable-bulk-memory",
                "--enable-nontrapping-float-to-int",
                "--enable-sign-ext",
                "--enable-reference-types",
                "--enable-exception-handling",
                str(wasm_path),
                "-o",
                str(opt_path),
            ]
        )
        subprocess.run(opt_cmd, env=env, check=True)
        opt_path.replace(wasm_path)

    pkg_gitignore = pkg_tmp / ".gitignore"
    if pkg_gitignore.exists():
        pkg_gitignore.unlink()

    if pkg_dir.exists():
        shutil.rmtree(pkg_dir)
    pkg_tmp.replace(pkg_dir)

    wasm_file = pkg_dir / "meerai_web_core_bg.wasm"
    raw = wasm_file.read_bytes()
    gz = gzip.compress(raw, mtime=0)
    print(f"{wasm_file}: {len(raw):,} bytes raw, {len(gz):,} bytes gzip ({profile})")
    if not args.dev and args.max_wasm_gzip_kb > 0:
        limit_bytes = args.max_wasm_gzip_kb * 1024
        if len(gz) > limit_bytes:
            sys.exit(
                f"Wasm gzip budget exceeded: {len(gz):,} bytes > {limit_bytes:,} bytes ({args.max_wasm_gzip_kb} KiB)"
            )
        print(
            f"Wasm gzip budget OK: {len(gz):,} / {limit_bytes:,} bytes ({args.max_wasm_gzip_kb} KiB)"
        )


def build_react(app_dir: Path, out: Path, max_bundle_gzip_kb: int) -> None:
    pnpm = shutil.which("pnpm")
    if not pnpm:
        sys.exit("pnpm binary not found on PATH; install pnpm >= 12 to build the browser UI")

    out.mkdir(parents=True, exist_ok=True)
    next_dir = out / ".next"
    if next_dir.exists():
        shutil.rmtree(next_dir)

    subprocess.run(
        [pnpm, "install", "--frozen-lockfile", "--prefer-offline"],
        cwd=app_dir,
        check=True,
    )
    subprocess.run([pnpm, "typecheck"], cwd=app_dir, check=True)
    subprocess.run(
        [pnpm, "exec", "vite", "build", "--outDir", str(next_dir), "--emptyOutDir"],
        cwd=app_dir,
        check=True,
    )

    for name in LEGACY_FILES:
        (out / name).unlink(missing_ok=True)
    legacy_assets = out / "assets"
    if legacy_assets.is_dir():
        shutil.rmtree(legacy_assets)
    elif legacy_assets.exists():
        legacy_assets.unlink()
    for stale in out.glob("Inter-*.ttf"):
        stale.unlink(missing_ok=True)

    for entry in next_dir.iterdir():
        dest = out / entry.name
        if entry.is_dir() and dest.exists():
            shutil.rmtree(dest)
        elif dest.is_dir():
            shutil.rmtree(dest)
        entry.replace(dest)
    next_dir.rmdir()

    assets_dir = out / "assets"
    bundle_files = sorted(
        list(assets_dir.glob("*.js"))
        + list(assets_dir.glob("*.css"))
        + list(assets_dir.glob("*.wasm"))
    )
    raw_total = sum(p.stat().st_size for p in bundle_files)
    gz_total = sum(len(gzip.compress(p.read_bytes(), mtime=0)) for p in bundle_files)
    print(
        f"{assets_dir}: {raw_total:,} bytes raw, {gz_total:,} bytes gzip across {len(bundle_files)} JS/CSS/Wasm file(s)"
    )
    if max_bundle_gzip_kb > 0:
        limit_bytes = max_bundle_gzip_kb * 1024
        if gz_total > limit_bytes:
            sys.exit(
                f"Web bundle gzip budget exceeded: {gz_total:,} bytes > {limit_bytes:,} bytes ({max_bundle_gzip_kb} KiB)"
            )
        print(
            f"Web bundle gzip budget OK: {gz_total:,} / {limit_bytes:,} bytes ({max_bundle_gzip_kb} KiB)"
        )


def main() -> int:
    repo_root = Path(__file__).resolve().parent.parent
    app_dir = repo_root / "crates" / "meerai-web" / "app"
    args = parse_args(repo_root / "target" / "web")
    out = args.out.resolve()

    started = time.monotonic()
    ensure_favicons(repo_root)
    build_wasm_core(repo_root, app_dir, args)
    if args.core_only:
        elapsed = int(time.monotonic() - started)
        print(f"Built meerai-web-core in {elapsed} s.")
        return 0

    build_react(app_dir, out, 0 if args.dev else args.max_bundle_gzip_kb)
    elapsed = int(time.monotonic() - started)
    print(f"Built web bundle in {elapsed} s. Static folder: {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
