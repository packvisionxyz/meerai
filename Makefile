-include .env

ifeq ($(OS),Windows_NT)
	GIT_EXE := $(shell where git.exe 2>NUL)
	GIT_EXE_FIRST := $(firstword $(GIT_EXE))
	GIT_EXE_NORM := $(subst \,/,$(GIT_EXE_FIRST))
	DETECTED_BASH := $(subst /cmd/git.exe,/bin/bash.exe,$(GIT_EXE_NORM))

	ifeq ($(wildcard $(DETECTED_BASH)),)
		DETECTED_BASH := C:/Program Files/Git/bin/bash.exe
	endif

	SHELL := $(DETECTED_BASH)
	.SHELLFLAGS := -euo pipefail -c
else
	SHELL := /bin/bash
	.SHELLFLAGS := -euo pipefail -c
endif

BIN_NAME    := meerai
BIN_PKG     := meerai-cli
DIST_DIR    := dist
DESKTOP_DIR := meerai-desktop
FLUTTER     ?= flutter
DART        ?= dart

UNAME_S := $(shell uname -s 2>/dev/null || echo Windows)
UNAME_M := $(shell uname -m 2>/dev/null || echo x86_64)

ifeq ($(OS),Windows_NT)
	HOST_TARGET ?= x86_64-pc-windows-msvc
	BIN_EXT     := .exe
else ifeq ($(UNAME_S),Darwin)
	ifeq ($(UNAME_M),arm64)
		HOST_TARGET ?= aarch64-apple-darwin
	else
		HOST_TARGET ?= x86_64-apple-darwin
	endif
	BIN_EXT :=
else
	ifeq ($(UNAME_M),aarch64)
		HOST_TARGET ?= aarch64-unknown-linux-gnu
	else
		HOST_TARGET ?= x86_64-unknown-linux-gnu
	endif
	BIN_EXT :=
endif

BUILD_TARGET := $(if $(target),$(target),$(HOST_TARGET))

.DEFAULT_GOAL := help
.SILENT:

.PHONY: build build-debug \
	build-desktop-linux build-desktop-macos build-desktop-windows \
	check ci clean clean-desktop clean-dist clippy desktop-bridge desktop-bridge-release desktop-sidecar desktop-test dev fmt fmt-check format help \
	install install-cli install-desktop lint package prompt-lint prune-cache run run-desktop run-desktop-linux run-desktop-macos \
	run-desktop-windows run-daemon test verify watch sync-models models-check crate-boundaries

# =============================================================================
# Help & Information
# =============================================================================

##@ Help & Information

help: ## Show this help message
	@awk 'BEGIN {FS = ":.*##"; printf "\nUsage: make <target>\n"} \
		/^[a-zA-Z0-9_-]+:.*?##/ { printf "  %-20s %s\n", $$1, $$2 } \
		/^##@/ { printf "\n%s\n", substr($$0, 5) } ' $(MAKEFILE_LIST)

check: ## Check required toolchain commands
	@command -v rustup >/dev/null 2>&1 || { echo "rustup is not installed"; exit 1; }
	@command -v rustc >/dev/null 2>&1 || { echo "rustc is not installed"; exit 1; }
	@command -v cargo >/dev/null 2>&1 || { echo "cargo is not installed"; exit 1; }
	@echo "Toolchain OK: $$(rustc --version)"

# =============================================================================
# Development
# =============================================================================

##@ Development

run: ## Run the TUI locally in development mode (pass flags via ARGS="...")
	cargo run -p $(BIN_PKG) -- tui $(ARGS)

run-daemon: ## Run the headless meerai API daemon (pass flags via ARGS="...")
	cargo run -p $(BIN_PKG) --features daemon -- daemon start $(ARGS)

watch: ## Watch source changes and rerun meerai (requires watchexec)
	@command -v watchexec >/dev/null 2>&1 || { echo "Install watchexec first: cargo install watchexec-cli --locked"; exit 1; }
	watchexec --exts rs,toml,yml --ignore target --ignore dist cargo run -p $(BIN_PKG) -- $(ARGS)

dev: ## Watch, rebuild, and restart `meerai serve` only after a green build (requires watchexec)
	python3 scripts/dev.py $(DEV_ARGS)

fmt: ## Format all workspace, desktop bridge Rust crates, and desktop Dart sources
	cargo fmt --all
	cargo fmt --manifest-path $(DESKTOP_DIR)/rust/Cargo.toml
	cd $(DESKTOP_DIR) && $(DART) format lib test integration_test

format: fmt ## Alias for fmt

fmt-check: ## Check workspace, desktop bridge, and desktop Dart formatting without modifying files
	cargo fmt --all -- --check
	cargo fmt --manifest-path $(DESKTOP_DIR)/rust/Cargo.toml -- --check
	cd $(DESKTOP_DIR) && $(DART) format --output=none --set-exit-if-changed lib test integration_test

clippy: ## Run clippy across all workspace and desktop bridge targets
	cargo clippy --workspace --all-targets -- -D warnings
	cargo clippy --manifest-path $(DESKTOP_DIR)/rust/Cargo.toml --all-targets -- -D warnings

lint: clippy ## Alias for clippy

test: ## Run all workspace tests
	cargo test --workspace

prompt-lint: ## Check prompt budgets and forbid prompt prose outside the registry
	cargo test -p meerai-core prompt::

crate-boundaries: ## Check direct production dependencies against crate boundaries
	python3 scripts/check-crate-boundaries.py

ci: crate-boundaries fmt-check lint prompt-lint test ## Run local CI verification

verify: ci ## Alias for ci, matching the CI "verify" job

##@ Desktop (Flutter Tray App)

desktop-bridge: ## Build the native Rust FFI bridge library for meerai-desktop
	cargo build --manifest-path $(DESKTOP_DIR)/rust/Cargo.toml

desktop-bridge-release: ## Build the release native Rust FFI bridge library for meerai-desktop
	cargo build --release --manifest-path $(DESKTOP_DIR)/rust/Cargo.toml

desktop-sidecar: ## Build the debug meerai sidecar binary with daemon+hub support
	cargo build -p $(BIN_PKG) --features daemon

run-desktop: desktop-sidecar desktop-bridge ## Run the Flutter desktop app on the current host OS (pass flags via DESKTOP_ARGS="...")
	@device=""; \
	ext="so"; prefix="lib"; \
	if [ "$(OS)" = "Windows_NT" ]; then \
		device="windows"; ext="dll"; prefix=""; \
	elif [ "$(UNAME_S)" = "Darwin" ]; then \
		device="macos"; ext="dylib"; \
	else \
		device="linux"; \
	fi; \
	bridge_lib="$(CURDIR)/$(DESKTOP_DIR)/rust/target/debug/$${prefix}meerai_desktop_bridge.$${ext}"; \
	cd $(DESKTOP_DIR) && MEERAI_BIN="$(CURDIR)/target/debug/$(BIN_NAME)$(BIN_EXT)" MEERAI_BRIDGE_LIB="$$bridge_lib" $(FLUTTER) run -d "$$device" $(DESKTOP_ARGS)

run-desktop-macos: desktop-sidecar desktop-bridge ## Run the Flutter desktop app on macOS (pass flags via DESKTOP_ARGS="...")
	cd $(DESKTOP_DIR) && MEERAI_BIN="$(CURDIR)/target/debug/$(BIN_NAME)" MEERAI_BRIDGE_LIB="$(CURDIR)/$(DESKTOP_DIR)/rust/target/debug/libmeerai_desktop_bridge.dylib" $(FLUTTER) run -d macos $(DESKTOP_ARGS)

run-desktop-linux: desktop-sidecar desktop-bridge ## Run the Flutter desktop app on Linux (pass flags via DESKTOP_ARGS="...")
	cd $(DESKTOP_DIR) && MEERAI_BIN="$(CURDIR)/target/debug/$(BIN_NAME)" MEERAI_BRIDGE_LIB="$(CURDIR)/$(DESKTOP_DIR)/rust/target/debug/libmeerai_desktop_bridge.so" $(FLUTTER) run -d linux $(DESKTOP_ARGS)

run-desktop-windows: desktop-sidecar desktop-bridge ## Run the Flutter desktop app on Windows (pass flags via DESKTOP_ARGS="...")
	cd $(DESKTOP_DIR) && MEERAI_BIN="$(CURDIR)/target/debug/$(BIN_NAME).exe" MEERAI_BRIDGE_LIB="$(CURDIR)/$(DESKTOP_DIR)/rust/target/debug/meerai_desktop_bridge.dll" $(FLUTTER) run -d windows $(DESKTOP_ARGS)

desktop-test: desktop-bridge desktop-bridge-release ## Run Rust bridge tests, Flutter analyze, and unit/widget tests in meerai-desktop
	cargo test --manifest-path $(DESKTOP_DIR)/rust/Cargo.toml
	@ext="so"; \
	prefix="lib"; \
	if [ "$(OS)" = "Windows_NT" ]; then \
		ext="dll"; prefix=""; \
	elif [ "$(UNAME_S)" = "Darwin" ]; then \
		ext="dylib"; \
	fi; \
	bridge_lib="$(CURDIR)/$(DESKTOP_DIR)/rust/target/debug/$${prefix}meerai_desktop_bridge.$${ext}"; \
	cd $(DESKTOP_DIR) && MEERAI_BRIDGE_LIB="$$bridge_lib" $(FLUTTER) pub get && MEERAI_BRIDGE_LIB="$$bridge_lib" $(FLUTTER) analyze && MEERAI_BRIDGE_LIB="$$bridge_lib" $(FLUTTER) test

build-desktop-macos: ## Build the macOS release desktop bundle (SwiftPM, no CocoaPods)
	cd $(DESKTOP_DIR) && $(FLUTTER) build macos --release

build-desktop-linux: ## Build the Linux release desktop bundle
	cd $(DESKTOP_DIR) && $(FLUTTER) build linux --release

build-desktop-windows: ## Build the Windows release desktop bundle
	cd $(DESKTOP_DIR) && $(FLUTTER) build windows --release

# =============================================================================
# Build & Packaging
# =============================================================================

##@ Build & Packaging

build: ## Build release binary (optional target=<triple>, e.g. target=x86_64-unknown-linux-gnu)
	cargo build --release --locked -p $(BIN_PKG) $(if $(target),--target $(target),) $(ARGS)
	@BIN_PATH="target/$(if $(target),$(target)/,)release/$(BIN_NAME)$(BIN_EXT)"; \
	echo "Built binary: $$BIN_PATH"

build-debug: ## Build debug binary
	cargo build -p $(BIN_PKG) $(ARGS)

sync-models: ## Regenerate crates/meerai-common/models.yml from models.dev (pass flags via MODELS_ARGS="...")
	python3 scripts/sync-models.py $(MODELS_ARGS)

models-check: ## Fail when crates/meerai-common/models.yml is stale (needs network; pass MODELS_ARGS="--source PATH")
	@tmp="$$(mktemp)"; \
	trap 'rm -f "$$tmp"' EXIT; \
	python3 scripts/sync-models.py $(MODELS_ARGS) --output "$$tmp" >/dev/null; \
	if ! diff -u crates/meerai-common/models.yml "$$tmp" >/dev/null; then \
		diff -u crates/meerai-common/models.yml "$$tmp" | head -60; \
		echo "models.yml is stale: run make sync-models and commit the result"; \
		exit 1; \
	fi; \
	echo "models.yml is up to date"

install-cli: ## Build and install the hub+api+TUI release binary locally
	cargo install --path $(BIN_PKG) --locked --force --features daemon --target-dir target $(if $(target),--target $(target),) $(ARGS)
	@echo "Installed $(BIN_NAME) from $(BIN_PKG) with the daemon feature"

install-desktop: desktop-bridge-release ## Build and install the desktop app locally with embedded sidecar and bridge
	@command -v $(FLUTTER) >/dev/null 2>&1 || { echo "error: $(FLUTTER) is not installed" >&2; exit 1; }
	cargo build --release --locked -p $(BIN_PKG) --features daemon $(if $(target),--target $(target),) $(ARGS)
	@if [ "$(OS)" = "Windows_NT" ]; then \
		platform="windows"; ext="dll"; prefix=""; \
	elif [ "$(UNAME_S)" = "Darwin" ]; then \
		platform="macos"; ext="dylib"; prefix="lib"; \
	else \
		platform="linux"; ext="so"; prefix="lib"; \
	fi; \
	sidecar_bin="$(CURDIR)/target/$(if $(target),$(target)/,)release/$(BIN_NAME)$(BIN_EXT)"; \
	bridge_lib="$(CURDIR)/$(DESKTOP_DIR)/rust/target/release/$${prefix}meerai_desktop_bridge.$${ext}"; \
	(cd $(DESKTOP_DIR) && $(FLUTTER) build "$$platform" --release); \
	bash "$(CURDIR)/$(DESKTOP_DIR)/packaging/install_local.sh" "$$sidecar_bin" "$$bridge_lib" "$(DESKTOP_APP_DIR)"

install: install-cli install-desktop ## Install both the TUI/daemon binary and the desktop app locally

package: ## Build and package the api-enabled archive + SHA256 into dist/ (optional target=<triple>)
	@mkdir -p $(DIST_DIR)
	cargo build --release --locked -p $(BIN_PKG) --features daemon --target $(BUILD_TARGET) $(ARGS)
	@ARCHIVE_BASE="$(BIN_NAME)-$(BUILD_TARGET)"; \
	if [[ "$(BUILD_TARGET)" == *windows* ]]; then \
		ARCHIVE="$$ARCHIVE_BASE.zip"; \
		powershell -NoProfile -Command "Compress-Archive -Force -Path 'target/$(BUILD_TARGET)/release/$(BIN_NAME).exe' -DestinationPath '$(DIST_DIR)/$$ARCHIVE'"; \
	else \
		ARCHIVE="$$ARCHIVE_BASE.tar.gz"; \
		tar -czf "$(DIST_DIR)/$$ARCHIVE" -C "target/$(BUILD_TARGET)/release" "$(BIN_NAME)"; \
	fi; \
	(cd $(DIST_DIR) && \
		if command -v sha256sum >/dev/null 2>&1; then \
			sha256sum "$$ARCHIVE" > "$$ARCHIVE.sha256"; \
		elif command -v shasum >/dev/null 2>&1; then \
			shasum -a 256 "$$ARCHIVE" > "$$ARCHIVE.sha256"; \
		else \
			openssl dgst -sha256 -r "$$ARCHIVE" | awk '{print $$1 "  " $$2}' > "$$ARCHIVE.sha256"; \
		fi); \
	echo "Packaged: $(DIST_DIR)/$$ARCHIVE"

# =============================================================================
# Cleanup
# =============================================================================

##@ Cleanup

clean: clean-dist clean-desktop ## Clean all Cargo, desktop, and release artifacts
	cargo clean

clean-desktop: ## Clean Flutter and desktop Rust bridge build caches
	cargo clean --manifest-path $(DESKTOP_DIR)/rust/Cargo.toml
	rm -rf $(DESKTOP_DIR)/build $(DESKTOP_DIR)/.dart_tool/flutter_build $(DESKTOP_DIR)/.tmp

clean-dist: ## Remove packaged release artifacts in dist/
	rm -rf $(DIST_DIR)

prune-cache: ## Prune stale Cargo and Flutter caches without a full rebuild (pass PRUNE_ARGS="--dry-run")
	python3 scripts/prune-caches.py $(PRUNE_ARGS)
