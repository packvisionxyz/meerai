# meerai — infrastructure

Repository knowledge for `.agents/skills/*`. Summary lives in [`profile.md`](profile.md) §9.

## Layout

| Path | Owns |
| :--- | :--- |
| `rust-toolchain.toml`, `rustfmt.toml`, `.editorconfig` | Toolchain `1.100.0` (`clippy`, `rustfmt`); `edition = "2024"`, `max_width = 100`, `tab_spaces = 4`; `lf` endings |
| `.github/workflows/ci.yml` | Push/PR verification on `ubuntu-24.04` |
| `.github/workflows/release.yml` | Release on a bump-subject `main` push or dispatch: tag/version detect, pure-bump check, notes, 3-target build, GitHub Release |
| `.github/workflows/bump.yml` | Manual `workflow_dispatch` version bump: rewrites `Cargo.toml` and `Cargo.lock`, commits, opens the bump PR |
| `.github/workflows/release-desktop.yml` | Manual desktop release: selectable platforms, `.dmg`/`.msi`/`.AppImage` |
| `.github/workflows/smoke.yml` | Manual live-provider smoke test (OpenRouter) |
| `.github/workflows/pages.yml` | Deploys `site/` to GitHub Pages (`meerai.packvision.xyz`) |
| `.github/scripts/` | `compose_installers.py` (splices `site/requirements.json`), `verify_release_version.py` (tag vs workspace version), `bump_version.py` (only writer of `[workspace.package] version`), `open_bump_pr.py`, `verify_bump_commit.py`, `generate_release_notes.py` |
| `site/` | Landing page, `install.sh`, `install.ps1`, `requirements.json`, `CNAME`, `.nojekyll` |
| `Makefile` | Local task entry points (`make help`); `install` and `package` build the Wasm bundle and enable `web` |
| `deny.toml` | `cargo-deny` policy for the CI audit |

## CI (`ci.yml`)

Triggers: push to `main`, pull request to `main`, `workflow_dispatch`.
Push and PR ignore `**/*.md`, `archive/**`, `docs/**`, `site/**`, `.agents/**`, and `LICENSE`, so a
docs-only or site-only change runs nothing. Concurrency group `ci-${{ github.ref }}` cancels
superseded runs. Permissions: `contents: read`. Every job skips a `main` push whose subject starts
with `chore(release): bump version to `.

`verify` on `ubuntu-24.04` (`timeout-minutes: 30`, `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_DEV_OPT_LEVEL=0`, checkout, Rust `1.100.0` with `rustfmt` and `clippy`, cache):

1. `cargo fmt --all -- --check`.
2. `python3 scripts/check-crate-boundaries.py`.
3. `cargo clippy --workspace --all-targets`.
4. `cargo check -p meerai-cli --no-default-features`.
5. `cargo check -p meerai-tui --no-default-features`.
6. `cargo check -p meerai-cli --features daemon`.
7. Install `cargo-nextest` via `taiki-e/install-action@v2`, build tests (`cargo nextest run --workspace --profile ci --no-run`), run tests (`cargo nextest run --workspace --profile ci`, `.config/nextest.toml` `status-level = "slow"`), then run doctests (`cargo test --workspace --doc`).

`audit` (`timeout-minutes: 15`) installs `cargo-deny` via `taiki-e/install-action@v2` and runs
`cargo deny --all-features check` (`deny.toml`) plus
`cargo deny --manifest-path meerai-desktop/rust/Cargo.toml check licenses` on every push to `main`
and on `workflow_dispatch`. On a PR it lists the PR files with `gh api .../pulls/<n>/files` and skips
the audit unless a `Cargo.toml`, `Cargo.lock`, or `deny.toml` changed.

`desktop` (`timeout-minutes: 20`) runs `cargo fmt -- --check`, `cargo clippy --all-targets`,
`cargo test --locked`, and debug/release `cargo build --locked` on `meerai-desktop/rust/Cargo.toml`,
then runs `flutter pub get`, `flutter analyze`, and `flutter test` in `meerai-desktop`.

`make verify` (alias `make ci`) runs `crate-boundaries`, `fmt-check`, `lint`, `prompt-lint`, `test`.
CI runs on `ubuntu-24.04` only; Windows `cmd /C` and Windows session-id rules are unit-tested but
not exercised on a Windows runner.

## Version bump (`bump.yml`)

`workflow_dispatch` only, with required `version` and optional `dry_run`. `version` is the target
workspace version; the run title is `Bump version <version>`. There is no level input. Job
permissions are `contents: write` and `pull-requests: write`; concurrency group `version-bump`.

Steps: checkout `main` with full history and tags, set a bot git identity, run
`bump_version.py --version <version>` (with `--dry-run` when `inputs.dry_run` is `true`), refuse a
version whose `v<version>` tag exists, prove both lockfiles (`Cargo.lock` and
`meerai-desktop/rust/Cargo.lock`) are consistent with `cargo metadata --locked --no-deps`, show the
diff and commit message, then `open_bump_pr.py` commits with the PR title, force-with-lease pushes
`release/bump-v<version>`, and opens or updates the PR against `main`.

`bump_version.py` updates `Cargo.toml`, `Cargo.lock`, `meerai-desktop/rust/Cargo.toml`,
`meerai-desktop/rust/Cargo.lock`, and `meerai-desktop/pubspec.yaml` (incrementing the `+build`
number). It refuses a version that is not strictly greater (SemVer 2.0.0 pre-release precedence) and
fails when a workspace member or `meerai-desktop-bridge` is missing or stale in a lockfile. The
commit subject is exactly `chore(release): bump version to <version>`; `release.yml` matches that
string. Squash-merge the PR and keep its title as the commit message, or the release does not start.

`bump.yml` needs one repository setting and one optional secret:

- Settings > Actions > General > Workflow permissions must allow
  `Allow GitHub Actions to create and approve pull requests`. Without it `POST /pulls` returns HTTP
  403.
- `BUMP_TOKEN` (fine-grained token with `contents: write` and `pull-requests: write`) bypasses that
  setting and makes the bump branch push start CI on its own. It falls back to `GITHUB_TOKEN`.

Without `BUMP_TOKEN`, GitHub opens the PR as `github-actions[bot]` and holds the `pull_request` run
of `ci.yml` until a maintainer clicks **Approve workflows to run**.

## Release (`release.yml`)

Triggers: a push to `main` that changes `Cargo.toml` **and** whose subject starts with
`chore(release): bump version to `, plus `workflow_dispatch` with an optional `tag` input. A
`dry_run` bump never commits, so it never triggers a release.

Jobs run `detect -> release-notes -> build -> publish`:

| Job | Content |
| :--- | :--- |
| `detect` | Full-history checkout of `github.sha`; `verify_release_version.py` with `TAG_FROM_VERSION=1` when no `tag` input, so the tag is `v<workspace version>`. `Require the bump commit message` compares `git log -1 --format=%s` with the bump subject and fails on a mismatch (warning on dispatch). `verify_bump_commit.py` proves a pure version bump. `gh release view` sets `skip=true` when the release exists. |
| `release-notes` | `generate_release_notes.py` writes `release-notes.md` and uploads it as the `release-notes` artifact (1 day). |
| `build` | Matrix, skipped when `skip` is true. Runs `cargo build --release --locked -p meerai-cli --features daemon --target <triple>`. Conditional macOS `codesign`/`notarytool` (`APPLE_CERTIFICATE` + Apple credentials) and Windows `signtool` (`WINDOWS_CERTIFICATE`), archive plus `.sha256` (LF-terminated), `actions/upload-artifact` (1-day retention). |
| `publish` | Checkout the release commit, download notes and artifacts, build `SHA256SUMS.txt` (normalizing line endings), then `gh release create <tag> --target <release sha> --title "meerai <tag>" --notes-file notes/release-notes.md` with `--prerelease` for a pre-release version. |

The run title is `Release from version bump` for the push trigger and `Release <tag>` (or `Release
from workspace version`) for dispatch. A `run-name` is evaluated before any job starts, so it cannot
read `detect` outputs; the job names carry the tag instead (`Build release notes (<tag>)`,
`Build <triple> (<tag>)`, `Publish <tag>`). Do not put `github.event.head_commit.message` in
`run-name`: a squash-merge message carries the PR body, and `run-name` is limited to 256 characters.

`verify_bump_commit.py` diffs `HEAD^..HEAD` with `--unified=0`. It requires the change set to
contain `Cargo.toml`, `Cargo.lock`, and any existing desktop manifests
(`meerai-desktop/rust/Cargo.toml`, `meerai-desktop/rust/Cargo.lock`, `meerai-desktop/pubspec.yaml`),
and nothing else. Every added and removed line in Cargo files must match `version = "<v>"`, the
added lines must carry the release version, and each `Cargo.toml` must contribute exactly one
change. `pubspec.yaml` must change exactly one `version:` line to `<base>+<build>`. A manual
dispatch downgrades every problem to a warning. The release needs no CI run of its own: the bump
commit cannot change code, and `build` compiles with `--locked`.

`generate_release_notes.py` picks the base tag from `PREVIOUS_TAG` or the highest `vX.Y.Z*` tag that
is an ancestor of `HEAD`, then builds the body from `git log`: workspace version transition, release
commit, a Breaking changes block when a `type!:` subject or `BREAKING CHANGE:` footer exists, commits
grouped by conventional type, a compare link, and the install snippet. It does not list changed
files. It caps the commit list at 100 (`NOTES_MAX_COMMITS`) and emits `previous_tag`, `base_sha`,
and `commit_count`.

Build matrix — three targets, each with the `daemon` feature and the embedded bundle:

| Target | Runner | Archive |
| :--- | :--- | :--- |
| `x86_64-unknown-linux-gnu` | `ubuntu-24.04` | `meerai-x86_64-unknown-linux-gnu.tar.gz` |
| `aarch64-apple-darwin` | `macos-15` | `meerai-aarch64-apple-darwin.tar.gz` |
| `x86_64-pc-windows-msvc` | `windows-latest` | `meerai-x86_64-pc-windows-msvc.zip` |

Tag/version gate: `verify_release_version.py` derives `v<workspace version>` when
`TAG_FROM_VERSION=1`; a manual dispatch may pass `INPUT_TAG` instead. It strips a leading `v` and any
`refs/tags/` prefix, then compares the result with the `version` inside `[workspace.package]` of the
root `Cargo.toml`. A tag passes when its full version equals the workspace version (so `0.1.0-rc.1`
matches `0.1.0-rc.1`), or when the tag is `vX.Y.Z[-pre][+build]` and the workspace version is that
same stable `X.Y.Z`. It writes `tag`/`version`/`prerelease` to `$GITHUB_OUTPUT` and fails on a
mismatch or malformed tag.

Release flow: run the `Bump version` workflow, squash-merge the PR with the title as the commit
message, and let `release.yml` verify the pure bump, build the three targets, and publish
`v<version>` with generated notes. No tag is pushed by hand; `gh release create` creates it at the
release commit. A `workflow_dispatch` release uses the checked-out `main` commit; the pure-bump check
becomes a warning there, so verify the commit before dispatch.

## Desktop release, smoke, Pages

- `release-desktop.yml` (`workflow_dispatch`): optional `tag`, `platforms`
  (`all`/`macos`/`windows`/`linux`/`custom`), per-platform booleans for `custom`, and
  `publish_release`. `prepare` runs `verify_release_version.py` so root, desktop bridge, and
  `pubspec.yaml` versions match the tag. Each platform job downloads the prebuilt sidecar archive
  and verifies its `.sha256` checksum (falling back to a locked source build), builds the native
  Rust bridge with `--locked`, and packages the installer. macOS uses SwiftPM (no CocoaPods) and
  `meerai-desktop/packaging/macos/package_dmg.sh`; Windows uses
  `meerai-desktop/packaging/windows/package_msi.ps1`; Linux builds an AppImage with
  `APPIMAGE_EXTRACT_AND_RUN=1`. When `publish_release` is set, `publish-desktop` merges new
  checksums into any existing `SHA256SUMS-desktop.txt` so partial-platform runs preserve other
  platforms' entries, then uploads to the GitHub Release.
- `smoke.yml` (`workflow_dispatch`): one headless turn against OpenRouter when
  `OPENROUTER_API_KEY` is set (`MEERAI_PROVIDER=openrouter`, `MEERAI_MODEL` from
  `vars.MEERAI_SMOKE_MODEL` or `openrouter/auto`), with `--mode plan --json`, checking for
  `"type":"turnCompleted"`. Without the secret it prints a notice and skips.
- `pages.yml`: push to `main` touching `site/**`, `.github/scripts/compose_installers.py`, or the
  workflow itself; plus `workflow_dispatch`. Runs
  `python3 .github/scripts/compose_installers.py --out-dir _site`, uploads the directory as a Pages
  artifact, and deploys it. Permissions: `contents: read`, `pages: write`, `id-token: write`;
  concurrency group `pages`.

## Installers

`site/install.sh` (POSIX `sh`) and `site/install.ps1` (PowerShell) resolve a target triple from the
host, download `meerai-<triple>.<ext>` plus its `.sha256` from GitHub Releases, verify the checksum,
and install into a user bin directory. Both install the web-enabled binary, so `meerai daemon` works
after install; no separate web archive is published.

- `site/requirements.json` is the single source for the "missing requirement" checks; the block
  between `# BEGIN GENERATED REQUIREMENTS` and `# END GENERATED REQUIREMENTS` in each installer is
  generated. Regenerate with `python3 .github/scripts/compose_installers.py --in-place` after editing
  the JSON, never by hand.
- `site/install.sh` publishes for Linux `x86_64` and macOS `arm64` (including Rosetta-translated
  processes); Linux `aarch64` and Intel macOS exit with an unsupported-architecture error.
- Windows publishes the x64 build only. On an ARM64 host the installer downloads
  `meerai-x86_64-pc-windows-msvc.zip` and warns that the binary runs under emulation; unsupported
  architectures fail with an actionable message. The shell tool uses `cmd /C` on Windows.

## Gaps

- **Signing secrets not provisioned.** `release.yml` includes conditional macOS `codesign` +
  `xcrun notarytool` (`APPLE_CERTIFICATE`, `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD`) and
  Windows `signtool.exe` (`WINDOWS_CERTIFICATE`) steps, but archives remain unsigned until those
  repository secrets are added.
- No Terraform, Dockerfiles, or self-hosted runners. All jobs use GitHub-hosted runners.
- Host-coverage limits: `ExecutionWorld` runs `SeatbeltWorld` (macOS) and `BubblewrapWorld` (Linux),
  falling back to `HostWorld` on Windows or when sandboxing is disabled/unavailable
  (`MEERAI_DISABLE_SANDBOX`); `LspToolset` scrubs env vars without OS sandboxing; injection screening
  (`screen_run`/`screen_untrusted_text`) and secret redaction (`redact_run`) are heuristic/regex
  best-effort (documented in `docs/threat-model.md`).
- Product backlog: OpenCode ACP preset, M14 (`meerai acp`), and remaining items in
  `docs/harness-spec.md` §4.1. Landed: subagents, replay, headless `--continue`/`--resume`/`--fork`,
  project-root config discovery, pruning and opt-in retention, definition discovery, OS sandbox,
  `cargo-deny` audit, threat model, injection screening, keychain credential storage, checkpoints/
  rewind (M6), hooks (M7), ACP client (M13), and the Hub engine.

## Environments & secrets

CI, release, and Pages work without repository secrets by default (release signing steps are
conditional on `APPLE_CERTIFICATE` and `WINDOWS_CERTIFICATE`). `BUMP_TOKEN` and
`OPENROUTER_API_KEY` are optional.

Provider API keys are runtime configuration, not CI secrets. Resolution order per provider is
credential store (AEAD `VaultSecretStore` with an OS keychain DEK) → configured `api_key` → provider
environment variables.

- Native OS keychain (macOS through `/usr/bin/security`, Linux `secret-tool`, Windows Credential
  Manager, disabled via `MEERAI_DISABLE_KEYCHAIN`). The macOS grant covers Apple's tool, not meerai,
  so it survives rebuilds but is not a per-application boundary. Without a keychain the vault
  requires `MEERAI_VAULT_PASSPHRASE` and fails closed; there is no `auth.json` fallback.
- Environment variables from the bundled `crates/meerai-common/providers.yml`, for example
  `OPENROUTER_API_KEY`, `GEMINI_API_KEY`, `OPENAI_API_KEY`.
- `MEERAI_PROVIDER` / `MEERAI_MODEL` select defaults; `MEERAI_SESSION_DIR` overrides the session
  root; `MEERAI_DB_PATH` overrides the SQLite store; `MEERAI_HUB_DB_PATH` overrides the Hub store.
- `.env` is gitignored and is **not** loaded implicitly. Only `MEERAI_LOAD_DOTENV=1|true|yes` loads
  `./.env`, and `--env-file <PATH>` loads an explicit file (a missing file is an error).

Never commit `.env`, API keys, or personal config files.

## Local checks

Run in order (`fmt -> clippy -> test`) before concluding any code change, or use `make verify`
(which also runs `crate-boundaries` and `prompt-lint`):

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets
cargo test --workspace
```

For infrastructure edits, also validate syntax:

```sh
ruby -ryaml -e 'ARGV.each{|f| YAML.load_file(f)}' .github/workflows/*.yml
sh -n site/install.sh
python3 -m py_compile .github/scripts/*.py
actionlint .github/workflows/*.yml
```

PyYAML is not installed in the dev environment, so use `ruby -ryaml` for the YAML parse. `actionlint`
is available at `~/go/bin/actionlint`; it checks expressions, action inputs, and job wiring.

The scripts run locally without GitHub:

```sh
GITHUB_OUTPUT=/dev/null EVENT_NAME=push REF_NAME=main TAG_FROM_VERSION=1 \
  python3 .github/scripts/verify_release_version.py
GITHUB_OUTPUT=/dev/null EVENT_NAME=workflow_dispatch INPUT_TAG=v0.0.1 \
  python3 .github/scripts/verify_release_version.py
python3 .github/scripts/bump_version.py --version 0.1.0 --dry-run
VERSION=0.0.2 TAG=v0.0.2 PREVIOUS_VERSION=0.0.1 NOTES_OUT=target/notes.md \
  python3 .github/scripts/generate_release_notes.py
VERSION=0.0.2 TAG=v0.0.2 EVENT=push python3 .github/scripts/verify_bump_commit.py
```

`verify_bump_commit.py` reads the two commits from `git`; run it on a scratch clone after a dry bump.

## Escalate

Stop and ask the user before:

- Changing the pinned Rust version in `rust-toolchain.toml` or workspace edition in `Cargo.toml`.
- Changing release targets, release triggers, job permissions, or crate publishing metadata
  (`publish = false` in `[workspace.package]`).
- Adding codesigning/notarization secrets or any other repository secret.
- Adding new outbound network hosts, telemetry, or credential storage mechanisms.
- Modifying `.agents/skills/` (shared skill bundle) when a change only belongs in `.agents/repo/`.
