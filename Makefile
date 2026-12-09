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

AUTONOMY_HOME     ?= $(HOME)/.local/state/meerai-autonomy
AUTONOMY_WORKTREE ?= $(CURDIR)
AUTONOMY_BASE_REF ?=
AUTONOMY_PORT     ?= 28960
AUTONOMY_MCP_PORT ?= 28961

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

.PHONY: autonomy autonomy-auth autonomy-check autonomy-status build build-debug \
	build-desktop-linux build-desktop-macos build-desktop-windows build-web build-web-core \
	check ci clean clean-dist desktop-sidecar desktop-test dev fmt fmt-check format help \
	install lint package prompt-lint run run-desktop run-desktop-linux run-desktop-macos \
	run-desktop-windows run-web test verify watch sync-models models-check crate-boundaries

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

run-web: build-web ## Build the web bundle and run meerai web (pass flags via ARGS="...")
	cargo run -p $(BIN_PKG) --features web -- web $(ARGS)

watch: ## Watch source changes and rerun meerai (requires watchexec)
	@command -v watchexec >/dev/null 2>&1 || { echo "Install watchexec first: cargo install watchexec-cli --locked"; exit 1; }
	watchexec --exts rs,toml,yml --ignore target --ignore dist cargo run -p $(BIN_PKG) -- $(ARGS)

dev: ## Watch, rebuild, and restart `meerai serve` only after a green build (requires watchexec)
	python3 scripts/dev.py $(DEV_ARGS)

autonomy: build-web ## Build and run the dev-only Hub autonomy supervisor on the current branch
	cargo build -p $(BIN_PKG) --features web
	cargo build -p meerai-autonomy
	@mkdir -p "$(AUTONOMY_HOME)/bin"
	@cp "target/debug/meerai-autonomy$(BIN_EXT)" "$(AUTONOMY_HOME)/bin/meerai-autonomy$(BIN_EXT)"
	"$(AUTONOMY_HOME)/bin/meerai-autonomy$(BIN_EXT)" run \
		--worktree "$(AUTONOMY_WORKTREE)" \
		--home "$(AUTONOMY_HOME)" \
		$(if $(AUTONOMY_BASE_REF),--base-ref "$(AUTONOMY_BASE_REF)",) \
		--port "$(AUTONOMY_PORT)" \
		--mcp-port "$(AUTONOMY_MCP_PORT)" \
		--initial-bin "target/debug/$(BIN_NAME)$(BIN_EXT)" \
		$(if $(AUTONOMY_ORCHESTRATOR),--orchestrator "$(AUTONOMY_ORCHESTRATOR)",) \
		$(AUTONOMY_ARGS)

autonomy-auth: ## Manage Hub provider credentials inside the isolated autonomy profile (pass ARGS="...")
	env -u MEERAI_DB_PATH -u MEERAI_HUB_DB_PATH -u MEERAI_SESSION_DIR \
		XDG_CONFIG_HOME="$(AUTONOMY_HOME)/xdg/config" \
		XDG_DATA_HOME="$(AUTONOMY_HOME)/xdg/data" \
		cargo run -p $(BIN_PKG) -- auth --hub $(ARGS)

autonomy-status: ## Print the current autonomy supervisor manifest (upgrade.json)
	cargo run -p meerai-autonomy -- status --home "$(AUTONOMY_HOME)"

autonomy-check: ## Check protected paths in the autonomy repository
	cargo run -p meerai-autonomy -- check-paths --worktree "$(AUTONOMY_WORKTREE)" $(if $(AUTONOMY_BASE_REF),--base-ref "$(AUTONOMY_BASE_REF)",)

fmt: ## Format all workspace Rust crates
	cargo fmt --all

format: fmt ## Alias for fmt

fmt-check: ## Check workspace formatting without modifying files
	cargo fmt --all -- --check

lint: ## Run clippy across all workspace targets
	cargo clippy --workspace --all-targets

test: ## Run all workspace tests
	cargo test --workspace

prompt-lint: ## Check prompt budgets and forbid prompt prose outside the registry
	cargo test -p meerai-core prompt::

crate-boundaries: ## Check direct production dependencies against crate boundaries
	python3 scripts/check-crate-boundaries.py

ci: crate-boundaries fmt-check lint prompt-lint test ## Run local CI verification

verify: ci ## Alias for ci, matching the CI "verify" job

##@ Desktop (Flutter Tray App)

desktop-sidecar: build-web ## Build the debug meerai sidecar binary with web+hub support
	cargo build -p $(BIN_PKG) --features web

run-desktop: desktop-sidecar ## Run the Flutter tray app on the current host OS (pass flags via DESKTOP_ARGS="...")
	@device=""; \
	if [ "$(OS)" = "Windows_NT" ]; then \
		device="windows"; \
	elif [ "$(UNAME_S)" = "Darwin" ]; then \
		device="macos"; \
	else \
		device="linux"; \
	fi; \
	cd $(DESKTOP_DIR) && MEERAI_BIN="$(CURDIR)/target/debug/$(BIN_NAME)$(BIN_EXT)" $(FLUTTER) run -d "$$device" $(DESKTOP_ARGS)

run-desktop-macos: desktop-sidecar ## Run the Flutter tray app on macOS (pass flags via DESKTOP_ARGS="...")
	cd $(DESKTOP_DIR) && MEERAI_BIN="$(CURDIR)/target/debug/$(BIN_NAME)" $(FLUTTER) run -d macos $(DESKTOP_ARGS)

run-desktop-linux: desktop-sidecar ## Run the Flutter tray app on Linux (pass flags via DESKTOP_ARGS="...")
	cd $(DESKTOP_DIR) && MEERAI_BIN="$(CURDIR)/target/debug/$(BIN_NAME)" $(FLUTTER) run -d linux $(DESKTOP_ARGS)

run-desktop-windows: desktop-sidecar ## Run the Flutter tray app on Windows (pass flags via DESKTOP_ARGS="...")
	cd $(DESKTOP_DIR) && MEERAI_BIN="$(CURDIR)/target/debug/$(BIN_NAME).exe" $(FLUTTER) run -d windows $(DESKTOP_ARGS)

desktop-test: ## Run Flutter analyze and unit/widget tests in meerai-desktop
	cd $(DESKTOP_DIR) && $(FLUTTER) pub get && $(FLUTTER) analyze && $(FLUTTER) test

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

build-web: ## Build the React + Wasm browser bundle into target/web (pass flags via WEB_ARGS="...")
	python3 scripts/build-web.py $(WEB_ARGS)

build-web-core: ## Build only the meerai-web-core Wasm package for Vite HMR dev
	python3 scripts/build-web.py --core-only $(WEB_ARGS)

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

install: build-web ## Build the hub+web release binary and install it locally, replacing the installed version
	cargo install --path $(BIN_PKG) --locked --force --features web --target-dir target $(if $(target),--target $(target),) $(ARGS)
	@echo "Installed $(BIN_NAME) from $(BIN_PKG) with the web feature"

package: build-web ## Build and package the web-enabled archive + SHA256 into dist/ (optional target=<triple>)
	@mkdir -p $(DIST_DIR)
	cargo build --release --locked -p $(BIN_PKG) --features web --target $(BUILD_TARGET) $(ARGS)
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

clean: clean-dist ## Clean Cargo build and release artifacts
	cargo clean

clean-dist: ## Remove packaged release artifacts in dist/
	rm -rf $(DIST_DIR)
