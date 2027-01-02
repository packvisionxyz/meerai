use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use serde::Deserialize;

pub use meerai_host::{WorkspaceGitAuthor as StudioGitAuthor, detect_default_git_author};

use meerai_studio_core::kernel::{
    STUDIO_AGENTS_MD_REL_PATH, STUDIO_CONSTITUTION_REL_PATH, STUDIO_MANIFEST_REL_PATH,
    STUDIO_PROMPTS_DIR, STUDIO_RENDERS_DIR, STUDIO_ROLES_DIR, StudioManifest, StudioModuleId,
    StudioTemplate, render_manifest_jsonc, sha256_hex,
};

use crate::error::StudioError;

const VISUAL_PM_PROMPT_TEMPLATE: &str = include_str!("../templates/prompts/product-manager.md");

fn has_visual_module(modules: &[StudioModuleId]) -> bool {
    modules.iter().any(|m| {
        matches!(
            m,
            StudioModuleId::Game
                | StudioModuleId::Spatial3d
                | StudioModuleId::Design
                | StudioModuleId::Video
                | StudioModuleId::Motion
        )
    })
}

pub(crate) const STUDIO_LOCAL_RUNTIME_IGNORES: &[&str] = &[
    ".meerai/artifacts/",
    ".meerai/bin/",
    ".meerai/cache/",
    ".meerai/tmp/",
    ".meerai/board-runtime.json",
    ".meerai/checkpoints/",
    ".meerai/worktrees/",
    ".meerai/notifications.jsonc",
    "studio/renders/*",
    "!studio/renders/.gitkeep",
    "!studio/renders/baseline/",
    "!studio/renders/baseline/**",
];

const STUDIO_BASE_GITIGNORE: &str = "\
.DS_Store
*.log
.env
.env.*
!.env.example
.meerai/artifacts/
.meerai/bin/
.meerai/cache/
.meerai/tmp/
.meerai/board-runtime.json
.meerai/checkpoints/
.meerai/worktrees/
.meerai/notifications.jsonc
studio/renders/*
!studio/renders/.gitkeep
!studio/renders/baseline/
!studio/renders/baseline/**
";

pub(crate) const PROJECT_STRUCTURE_DOC: &str = "# Project Structure (Agentic Studio)\n\n\
- `AGENTS.md` — Repository instructions for all agents in both standalone Agent mode and Studio mode.\n\
- `studio.jsonc` — Project manifest, `issue_key_prefix`, modules, asset roots, and budgets.\n\
- `CONSTITUTION.md` — Creative & technical rules followed by every worker.\n\
- `src/` — Runnable application code (`src/generated/studio/` holds Studio bindings).\n\
- `tsconfig.json` & `vite.config.ts` — TypeScript compiler and Vite build config (`base: './'`) for Three.js projects.\n\
- `assets/` — 3D models, sprites, textures, shaders, audio, design, and generated media.\n\
- `studio/roles/` — Custom worker role metadata (`*.yml`, no inline prompt text).\n\
- `studio/prompts/` — Role-specific instructions (`<role>.md`) for built-in and custom roles.\n\
- `studio/renders/` — Turntable, viewport, browser probe, and video renders (gitignored except `.gitkeep` and `studio/renders/baseline/`).\n\
- `studio/plan.json` — Git-tracked initiatives, epics, change requests, and subtasks.\n\
- `studio/reviews.json` — Git-tracked anchored review pins and comments.\n\
- `.meerai/` — Created on demand; gitignored local runtime (`artifacts/`, `bin/`, `cache/`, `tmp/`, `board-runtime.json`, `checkpoints/`, `worktrees/`) and workspace extensions (`mcp.json`, `tools/`, `skills/`, `hooks.json`).\n\
- `docs/WORKERS_GUIDE.md` — Per-worker LLM tier, optional MCP list, built-in skills, and customization steps.\n\
- `docs/` — Project documentation and design notes.\n";

pub(crate) const THREEJS_VITE_CONFIG_TS: &str =
    include_str!("../templates/ts-webgpu/vite.config.ts");
pub(crate) const THREEJS_TSCONFIG_JSON: &str = include_str!("../templates/ts-webgpu/tsconfig.json");
pub(crate) const THREEJS_MAIN_TS: &str = include_str!("../templates/ts-webgpu/src/main.ts");

const TEMPLATE_VERSIONS_JSON: &str = include_str!("../templates/versions.json");

#[derive(Clone, Debug, Deserialize)]
struct TemplateVersionSpec {
    version: u32,
    #[serde(default)]
    changelog: HashMap<String, String>,
}

static TEMPLATE_VERSIONS: LazyLock<HashMap<String, TemplateVersionSpec>> = LazyLock::new(|| {
    serde_json::from_str(TEMPLATE_VERSIONS_JSON)
        .expect("crates/meerai-studio/templates/versions.json must be valid JSON")
});

pub fn template_version_for(target_runtime: &str) -> Option<u32> {
    let needle = target_runtime.trim().to_ascii_lowercase();
    TEMPLATE_VERSIONS.get(&needle).map(|spec| spec.version)
}

pub fn template_changelog_between(
    target_runtime: &str,
    from_version: u32,
    to_version: u32,
) -> Vec<(u32, String)> {
    let needle = target_runtime.trim().to_ascii_lowercase();
    let Some(spec) = TEMPLATE_VERSIONS.get(&needle) else {
        return Vec::new();
    };
    let mut entries: Vec<(u32, String)> = spec
        .changelog
        .iter()
        .filter_map(|(k, v)| {
            let ver = k.parse::<u32>().ok()?;
            (ver > from_version && ver <= to_version).then(|| (ver, v.clone()))
        })
        .collect();
    entries.sort_by_key(|(ver, _)| *ver);
    entries
}

pub struct StarterTemplateSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub summary: &'static str,
    pub gitignore_extra: &'static str,
    pub files: &'static [(&'static str, &'static str)],
}

const STARTER_TEMPLATES: &[StarterTemplateSpec] = &[
    StarterTemplateSpec {
        id: "ts_webgpu",
        label: "TypeScript WebGPU",
        summary: "Vite + TypeScript + Three.js WebGPU starter with WebGL2 fallback, QA hooks, and justfile.",
        gitignore_extra: "node_modules/\ndist/\n",
        files: &[
            (
                "package.json",
                include_str!("../templates/ts-webgpu/package.json"),
            ),
            (
                "index.html",
                include_str!("../templates/ts-webgpu/index.html"),
            ),
            ("tsconfig.json", THREEJS_TSCONFIG_JSON),
            ("vite.config.ts", THREEJS_VITE_CONFIG_TS),
            ("src/main.ts", THREEJS_MAIN_TS),
            ("justfile", include_str!("../templates/ts-webgpu/justfile")),
        ],
    },
    StarterTemplateSpec {
        id: "rust_gpu",
        label: "Rust GPU (Native + Web)",
        summary: "Engine-free wgpu 24 + winit 0.30 starter with procedural GLB generator and WASM probe hook.",
        gitignore_extra: "/target/\n/dist/\n",
        files: &[
            (
                "Cargo.toml",
                include_str!("../templates/rust-gpu/Cargo.toml"),
            ),
            (
                "src/main.rs",
                include_str!("../templates/rust-gpu/src/main.rs"),
            ),
            (
                "src/shader.wgsl",
                include_str!("../templates/rust-gpu/src/shader.wgsl"),
            ),
            (
                "src/bin/mesh_gen.rs",
                include_str!("../templates/rust-gpu/src/bin/mesh_gen.rs"),
            ),
            (
                "index.html",
                include_str!("../templates/rust-gpu/index.html"),
            ),
            ("justfile", include_str!("../templates/rust-gpu/justfile")),
        ],
    },
    StarterTemplateSpec {
        id: "c_webgl",
        label: "C99 WebGL2 (Native + Web)",
        summary: "Engine-free C99 + GLSL ES 3.00 starter with Emscripten WebGL2 build and procedural GLB tool.",
        gitignore_extra: "/build/\n/dist/\n",
        files: &[
            (
                "src/game.h",
                include_str!("../templates/c-webgl/src/game.h"),
            ),
            (
                "src/game.c",
                include_str!("../templates/c-webgl/src/game.c"),
            ),
            (
                "src/game_test.c",
                include_str!("../templates/c-webgl/src/game_test.c"),
            ),
            (
                "src/main.c",
                include_str!("../templates/c-webgl/src/main.c"),
            ),
            (
                "src/shaders/main.vert",
                include_str!("../templates/c-webgl/src/shaders/main.vert"),
            ),
            (
                "src/shaders/main.frag",
                include_str!("../templates/c-webgl/src/shaders/main.frag"),
            ),
            (
                "tools/mesh_gen.c",
                include_str!("../templates/c-webgl/tools/mesh_gen.c"),
            ),
            (
                "web/index.html",
                include_str!("../templates/c-webgl/web/index.html"),
            ),
            ("justfile", include_str!("../templates/c-webgl/justfile")),
        ],
    },
    StarterTemplateSpec {
        id: "ts_fullstack",
        label: "TypeScript Fullstack (Bun)",
        summary: "Bun workspace with shared types, Bun.serve API, Vite web app, and justfile.",
        gitignore_extra: "node_modules/\ndist/\n",
        files: &[
            (
                "package.json",
                include_str!("../templates/ts-fullstack/package.json"),
            ),
            (
                "tsconfig.base.json",
                include_str!("../templates/ts-fullstack/tsconfig.base.json"),
            ),
            (
                ".env.example",
                include_str!("../templates/ts-fullstack/.env.example"),
            ),
            (
                "justfile",
                include_str!("../templates/ts-fullstack/justfile"),
            ),
            (
                "packages/shared/package.json",
                include_str!("../templates/ts-fullstack/packages/shared/package.json"),
            ),
            (
                "packages/shared/src/index.ts",
                include_str!("../templates/ts-fullstack/packages/shared/src/index.ts"),
            ),
            (
                "apps/api/package.json",
                include_str!("../templates/ts-fullstack/apps/api/package.json"),
            ),
            (
                "apps/api/src/index.ts",
                include_str!("../templates/ts-fullstack/apps/api/src/index.ts"),
            ),
            (
                "apps/web/package.json",
                include_str!("../templates/ts-fullstack/apps/web/package.json"),
            ),
            (
                "apps/web/index.html",
                include_str!("../templates/ts-fullstack/apps/web/index.html"),
            ),
            (
                "apps/web/vite.config.ts",
                include_str!("../templates/ts-fullstack/apps/web/vite.config.ts"),
            ),
            (
                "apps/web/src/main.ts",
                include_str!("../templates/ts-fullstack/apps/web/src/main.ts"),
            ),
        ],
    },
    StarterTemplateSpec {
        id: "rust_api",
        label: "Rust API",
        summary: "Zero-dependency Cargo HTTP API starter with /health route, tests, and justfile.",
        gitignore_extra: "/target/\n",
        files: &[
            (
                "Cargo.toml",
                include_str!("../templates/rust-api/Cargo.toml"),
            ),
            (
                "src/main.rs",
                include_str!("../templates/rust-api/src/main.rs"),
            ),
            (
                ".env.example",
                include_str!("../templates/rust-api/.env.example"),
            ),
            ("justfile", include_str!("../templates/rust-api/justfile")),
        ],
    },
    StarterTemplateSpec {
        id: "go_api",
        label: "Go API",
        summary: "Stdlib Go HTTP API starter with /health route, httptest suite, and justfile.",
        gitignore_extra: "/bin/\n",
        files: &[
            ("go.mod", include_str!("../templates/go-api/go.mod")),
            (
                "cmd/server/main.go",
                include_str!("../templates/go-api/cmd/server/main.go"),
            ),
            (
                "cmd/server/main_test.go",
                include_str!("../templates/go-api/cmd/server/main_test.go"),
            ),
            (
                ".env.example",
                include_str!("../templates/go-api/.env.example"),
            ),
            ("justfile", include_str!("../templates/go-api/justfile")),
        ],
    },
    StarterTemplateSpec {
        id: "python_aec",
        label: "Python AEC (Open Standards)",
        summary: "Stdlib Python 3 starter generating IFC, DXF, GeoJSON, calc sheet, and BOQ.",
        gitignore_extra: ".venv/\n__pycache__/\n*.pyc\n",
        files: &[
            (
                "pyproject.toml",
                include_str!("../templates/python-aec/pyproject.toml"),
            ),
            ("justfile", include_str!("../templates/python-aec/justfile")),
            (
                "scripts/generate_aec_pack.py",
                include_str!("../templates/python-aec/scripts/generate_aec_pack.py"),
            ),
        ],
    },
    StarterTemplateSpec {
        id: "python_eda",
        label: "Python EDA (KiCad / SPICE)",
        summary: "Stdlib Python 3 starter generating KiCad schematic, PCB, Gerber, SPICE, and BOM.",
        gitignore_extra: ".venv/\n__pycache__/\n*.pyc\n",
        files: &[
            (
                "pyproject.toml",
                include_str!("../templates/python-eda/pyproject.toml"),
            ),
            ("justfile", include_str!("../templates/python-eda/justfile")),
            (
                "scripts/generate_eda_pack.py",
                include_str!("../templates/python-eda/scripts/generate_eda_pack.py"),
            ),
        ],
    },
    StarterTemplateSpec {
        id: "python_hdl",
        label: "Python HDL (SV / VCD / DEF)",
        summary: "Stdlib Python 3 starter generating SystemVerilog, SDC, VCD, DEF, and timing checks.",
        gitignore_extra: ".venv/\n__pycache__/\n*.pyc\n",
        files: &[
            (
                "pyproject.toml",
                include_str!("../templates/python-hdl/pyproject.toml"),
            ),
            ("justfile", include_str!("../templates/python-hdl/justfile")),
            (
                "scripts/generate_hdl_pack.py",
                include_str!("../templates/python-hdl/scripts/generate_hdl_pack.py"),
            ),
        ],
    },
    StarterTemplateSpec {
        id: "polyglot_monorepo",
        label: "Polyglot Monorepo",
        summary: "Neutral apps/services/packages/contracts monorepo with delegating root justfile.",
        gitignore_extra: "node_modules/\ndist/\ntarget/\nbin/\n.venv/\n__pycache__/\n*.pyc\n",
        files: &[
            (
                "justfile",
                include_str!("../templates/polyglot-monorepo/justfile"),
            ),
            (
                "apps/.gitkeep",
                include_str!("../templates/polyglot-monorepo/apps/.gitkeep"),
            ),
            (
                "services/.gitkeep",
                include_str!("../templates/polyglot-monorepo/services/.gitkeep"),
            ),
            (
                "packages/.gitkeep",
                include_str!("../templates/polyglot-monorepo/packages/.gitkeep"),
            ),
            (
                "contracts/README.md",
                include_str!("../templates/polyglot-monorepo/contracts/README.md"),
            ),
            (
                ".env.example",
                include_str!("../templates/polyglot-monorepo/.env.example"),
            ),
        ],
    },
];

pub fn built_in_starter_templates() -> &'static [StarterTemplateSpec] {
    STARTER_TEMPLATES
}

pub fn find_starter_template(id: &str) -> Option<&'static StarterTemplateSpec> {
    let needle = id.trim().to_ascii_lowercase();
    STARTER_TEMPLATES.iter().find(|spec| spec.id == needle)
}

fn render_starter_content(raw: &str, project_name: &str, package_name: &str) -> String {
    let crate_name = package_name.replace('-', "_");
    raw.replace("{{project_name}}", project_name)
        .replace("{{package_name}}", package_name)
        .replace("{{crate_name}}", &crate_name)
}

pub(crate) fn render_starter_file(raw: &str, project_name: &str) -> String {
    let safe_pkg = safe_package_name(project_name);
    let package_name = if safe_pkg.is_empty() {
        "meerai-studio-app"
    } else {
        &safe_pkg
    };
    render_starter_content(raw, project_name, package_name)
}

fn write_starter_template(
    root: &Path,
    starter: &StarterTemplateSpec,
    project_name: &str,
) -> Result<(), StudioError> {
    for (rel_path, content) in starter.files {
        let dest = root.join(rel_path);
        if !dest.exists() {
            let rendered = render_starter_file(content, project_name);
            write_file_atomic(&dest, rendered.as_bytes())?;
        }
    }
    Ok(())
}

pub(crate) fn safe_package_name(project_name: &str) -> String {
    project_name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

pub fn write_file_atomic(path: &Path, bytes: &[u8]) -> Result<(), StudioError> {
    let parent = path.parent().ok_or_else(|| {
        StudioError::Io(format!("missing parent directory for {}", path.display()))
    })?;
    fs::create_dir_all(parent)?;
    let mut nonce = [0u8; 8];
    getrandom::fill(&mut nonce).map_err(|err| StudioError::Internal(err.to_string()))?;
    let suffix: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("studio.tmp");
    let tmp_path = parent.join(format!(".{file_name}.{suffix}.tmp"));
    let write_res = (|| -> Result<(), std::io::Error> {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp_path, path)?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(StudioError::Io(err.to_string()));
    }
    Ok(())
}

pub fn ensure_scaffold_files(
    root: &Path,
    template: &StudioTemplate,
    manifest: &StudioManifest,
    git_author: Option<&StudioGitAuthor>,
) -> Result<Option<String>, StudioError> {
    let manifest_path = root.join(STUDIO_MANIFEST_REL_PATH);
    if !manifest_path.exists() {
        let rendered = if manifest.template_version.is_none() {
            let mut stamped = manifest.clone();
            stamped.template_version = stamped
                .target_runtime
                .as_deref()
                .and_then(template_version_for);
            render_manifest_jsonc(&stamped)?
        } else {
            render_manifest_jsonc(manifest)?
        };
        write_file_atomic(&manifest_path, rendered.as_bytes())?;
    }
    let constitution_path = root.join(STUDIO_CONSTITUTION_REL_PATH);
    if !constitution_path.exists() {
        write_file_atomic(
            &constitution_path,
            template.constitution_markdown.as_bytes(),
        )?;
    }
    let mut created_dirs = Vec::new();
    for asset_root in &manifest.asset_roots {
        let trimmed = asset_root.trim();
        if !trimmed.is_empty() && !trimmed.contains("..") {
            let dir = root.join(trimmed);
            let _ = fs::create_dir_all(&dir);
            created_dirs.push(dir);
        }
    }
    for dir_name in [
        "docs",
        STUDIO_ROLES_DIR,
        STUDIO_PROMPTS_DIR,
        STUDIO_RENDERS_DIR,
    ] {
        let dir = root.join(dir_name);
        let _ = fs::create_dir_all(&dir);
        created_dirs.push(dir);
    }
    if has_visual_module(&manifest.modules) {
        let pm_prompt_path = root.join(STUDIO_PROMPTS_DIR).join("product-manager.md");
        if !pm_prompt_path.exists() {
            write_file_atomic(&pm_prompt_path, VISUAL_PM_PROMPT_TEMPLATE.as_bytes())?;
        }
    }
    let structure_doc = root.join("docs/PROJECT_STRUCTURE.md");
    if !structure_doc.exists() {
        let _ = write_file_atomic(&structure_doc, PROJECT_STRUCTURE_DOC.as_bytes());
    }
    let workers_guide_doc = root.join("docs/WORKERS_GUIDE.md");
    if !workers_guide_doc.exists() {
        let guide = render_workers_guide(&manifest.modules);
        let _ = write_file_atomic(&workers_guide_doc, guide.as_bytes());
    }
    let starter = manifest
        .target_runtime
        .as_deref()
        .and_then(find_starter_template);
    let agents_md_path = root.join(STUDIO_AGENTS_MD_REL_PATH);
    if !agents_md_path.exists() {
        let agents_md = render_workspace_agents_md(manifest, starter);
        write_file_atomic(&agents_md_path, agents_md.as_bytes())?;
    }
    let readme_path = root.join("README.md");
    if !readme_path.exists() {
        let readme = render_project_readme(manifest, starter);
        write_file_atomic(&readme_path, readme.as_bytes())?;
    }
    let license_md_path = root.join("LICENSE.md");
    let license_plain_path = root.join("LICENSE");
    if !license_md_path.exists() && !license_plain_path.exists() {
        let license = render_project_license(manifest, git_author);
        write_file_atomic(&license_md_path, license.as_bytes())?;
    }
    if let Some(starter) = starter {
        write_starter_template(root, starter, &manifest.project_name)?;
    }
    let gitignore = match starter {
        Some(spec) if !spec.gitignore_extra.is_empty() => {
            format!("{}{STUDIO_BASE_GITIGNORE}", spec.gitignore_extra)
        }
        _ => STUDIO_BASE_GITIGNORE.to_string(),
    };
    for dir in &created_dirs {
        meerai_host::ensure_gitkeep_if_empty(dir);
    }
    let _ = meerai_host::init_workspace_git_repo(
        root,
        Some(&gitignore),
        git_author,
        "Meerai Studio",
        "studio@meerai.local",
        "chore(studio): initial project scaffold",
    );
    let _ = meerai_host::ensure_git_local_excludes(root, STUDIO_LOCAL_RUNTIME_IGNORES);
    read_manifest_sha256(root)
}

fn starter_commands(starter: Option<&StarterTemplateSpec>, runtime: &str) -> &'static str {
    match starter.map(|s| s.id).unwrap_or(runtime) {
        "ts_webgpu" => {
            "- Install: `bun install`\n\
             - Dev server: `bun run dev`\n\
             - Build: `bun run build`\n\
             - Typecheck: `bunx tsc --noEmit`\n\
             - Tests: `bun test`"
        }
        "rust_gpu" => {
            "- Native run: `cargo run --bin <app>` (`just dev`)\n\
             - Procedural GLB: `cargo run --bin mesh_gen -- assets/models/hero.glb` (`just mesh-gen`)\n\
             - Browser WASM (`dist/`): `just web` (requires `wasm32-unknown-unknown` and `wasm-bindgen`)\n\
             - Check / Test: `cargo clippy --all-targets` and `cargo test`"
        }
        "c_webgl" => {
            "- Unit tests: `just test`\n\
             - Procedural GLB: `just mesh-gen`\n\
             - Browser WebGL2 (`dist/`): `just web` (requires `emcc`)\n\
             - Check: `just check`"
        }
        "ts_fullstack" => {
            "- Install: `bun install`\n\
             - Dev / Build / Check: see `justfile` (`just --list`)\n\
             - Tests: `bun test`"
        }
        "rust_api" => {
            "- Check: `cargo check`\n\
             - Test: `cargo test`\n\
             - Format check: `cargo fmt --check`"
        }
        "go_api" => {
            "- Test: `go test ./...`\n\
             - Vet: `go vet ./...`\n\
             - Build: `go build ./...`"
        }
        "python_aec" | "python_eda" | "python_hdl" => {
            "- Run generator/checks: see `justfile` (`just --list`) or `uv run python ...`\n\
             - Keep generated artifacts open-standard and flag drafts for human engineering review."
        }
        "polyglot_monorepo" => {
            "- Commands: run `just --list` at repo root and follow per-app/service `AGENTS.md` files."
        }
        _ => {
            "- Discover build, test, and lint commands from project manifests (`package.json`, `Cargo.toml`, `go.mod`, `pyproject.toml`, or `justfile`)."
        }
    }
}

fn current_year() -> i64 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }
    year
}

fn render_starter_prerequisites(starter_id: &str) -> String {
    let reqs = meerai_studio_core::kernel::starter_requirements(starter_id);
    if reqs.is_empty() {
        return "- None required upfront. Discover stack requirements with Director or project manifests.".to_string();
    }
    reqs.into_iter()
        .map(|r| {
            let scope = match r.tier {
                meerai_studio_core::kernel::StudioRequirementTier::Core => "required",
                meerai_studio_core::kernel::StudioRequirementTier::WebBuild => "web build",
                meerai_studio_core::kernel::StudioRequirementTier::Optional => "optional",
            };
            let source = match r.install_source {
                meerai_studio_core::kernel::StudioInstallSource::CuratedBinary => "curated binary",
                meerai_studio_core::kernel::StudioInstallSource::System => "system install",
            };
            format!(
                "- **{}** ({scope}, {source}): {} — {}",
                r.label, r.purpose, r.install_hint
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn render_project_readme(
    manifest: &StudioManifest,
    starter: Option<&StarterTemplateSpec>,
) -> String {
    let runtime = manifest.target_runtime.as_deref().unwrap_or("none");
    let starter_id = starter.map(|s| s.id).unwrap_or(runtime);
    let modules = if manifest.modules.is_empty() {
        "none".to_string()
    } else {
        manifest
            .modules
            .iter()
            .map(|m| m.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let prerequisites = render_starter_prerequisites(starter_id);
    let commands = starter_commands(starter, runtime);
    format!(
        "# {project_name}\n\n\
Studio Kind: `{studio_kind}` · Runtime: `{runtime}` · Modules: `{modules}`\n\n\
## Prerequisites\n\n\
{prerequisites}\n\n\
## Getting Started\n\n\
{commands}\n\n\
## Project Docs\n\n\
- `AGENTS.md` — Agent instructions for standalone and Studio workflows.\n\
- `CONSTITUTION.md` — Project invariants and quality rules.\n\
- `studio.jsonc` — Studio manifest, asset roots, and budgets.\n\
- `docs/PROJECT_STRUCTURE.md` — Repository layout overview.\n\
- `docs/WORKERS_GUIDE.md` — Worker roles, models, and optional MCPs.\n\n\
## License\n\n\
See [LICENSE.md](LICENSE.md).\n",
        project_name = manifest.project_name,
        studio_kind = manifest.studio_kind.as_str(),
    )
}

pub(crate) fn render_project_license(
    manifest: &StudioManifest,
    git_author: Option<&StudioGitAuthor>,
) -> String {
    let holder = git_author
        .and_then(|a| a.name.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{} contributors", manifest.project_name));
    let year = current_year();
    format!(
        "# MIT License\n\n\
Copyright (c) {year} {holder}\n\n\
Permission is hereby granted, free of charge, to any person obtaining a copy\n\
of this software and associated documentation files (the \"Software\"), to deal\n\
in the Software without restriction, including without limitation the rights\n\
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell\n\
copies of the Software, and to permit persons to whom the Software is\n\
furnished to do so, subject to the following conditions:\n\n\
The above copyright notice and this permission notice shall be included in all\n\
copies or substantial portions of the Software.\n\n\
THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR\n\
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,\n\
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE\n\
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER\n\
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,\n\
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE\n\
SOFTWARE.\n"
    )
}

pub(crate) fn render_workspace_agents_md(
    manifest: &StudioManifest,
    starter: Option<&StarterTemplateSpec>,
) -> String {
    let runtime = manifest.target_runtime.as_deref().unwrap_or("none");
    let modules = if manifest.modules.is_empty() {
        "none".to_string()
    } else {
        manifest
            .modules
            .iter()
            .map(|m| m.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let starter_id = starter.map(|s| s.id).unwrap_or(runtime);
    let prerequisites = render_starter_prerequisites(starter_id);
    let commands = starter_commands(starter, runtime);
    let prefix = if manifest.issue_key_prefix.trim().is_empty() {
        "PRO"
    } else {
        manifest.issue_key_prefix.trim()
    };
    format!(
        "# AGENTS.md — {project_name}\n\n\
Repository instructions for every agent operating in this workspace (both standalone **Agent mode** and **Studio mode**).\n\n\
## Project Identity\n\n\
- **Project:** `{project_name}`\n\
- **Studio Kind:** `{studio_kind}`\n\
- **Target Runtime:** `{runtime}`\n\
- **Issue Key Prefix:** `{prefix}`\n\
- **Modules:** `{modules}`\n\n\
## Binding Rules\n\n\
- Read `CONSTITUTION.md` and `studio.jsonc` before making substantive changes.\n\
- If a nested directory contains its own `AGENTS.md`, follow it for files in that subtree.\n\
- Preserve existing interfaces, serialized formats, and tests unless a task explicitly changes them.\n\
- Keep edits scoped and avoid unrelated refactors.\n\n\
## Code & Communication Style\n\n\
{style_rules}\n\n\
## Working Independently in Agent Mode (`meerai`) vs Studio Mode\n\n\
- This repository must work standalone in Agent mode without requiring Studio-only tools (`studio-*`).\n\
- In **Agent mode**, use normal file, shell, test, and MCP tools (project MCP servers live in `.meerai/mcp.json` when configured).\n\
- In **Studio mode**, Director, Product Manager, workers, and QA reviewers follow this file alongside `CONSTITUTION.md` and track work in `studio/plan.json` and `studio/reviews.json`.\n\
- Prefer `.meerai/bin/<tool>` when present; otherwise use standard tools on `PATH`.\n\
- Place temporary scratch scripts under `.meerai/tmp/` (gitignored), not `/tmp`.\n\n\
## Repository Layout\n\n\
- `AGENTS.md` — These workspace instructions.\n\
- `CONSTITUTION.md` — Product, technical, and creative invariants.\n\
- `studio.jsonc` — Project manifest, modules, asset roots, and budgets.\n\
- `src/` — Application source code and tests.\n\
- `assets/` — Project assets and generated media.\n\
- `studio/plan.json` — Git-tracked initiatives, epics, tickets, and subtasks.\n\
- `studio/reviews.json` — Git-tracked review pins and comments.\n\
- `studio/renders/baseline/` — Committed visual baseline renders (other files under `studio/renders/` are transient and gitignored).\n\
- `docs/` — Project specs, structure, and worker guides.\n\n\
## Prerequisites & Setup\n\n\
{prerequisites}\n\n\
For Studio Director setup: call `studio-inspect_environment` to verify host toolchains first. Request missing curated binaries (`just`, `bun`, `uv`, etc.) via `studio-request_permission(kind: \"binary\")`, and give the operator exact install instructions for missing system tools.\n\n\
## Common Commands\n\n\
{commands}\n\n\
## Git & Hygiene\n\n\
- Never commit `.meerai/artifacts/`, `.meerai/bin/`, `.meerai/cache/`, `.meerai/tmp/`, `.meerai/board-runtime.json`, `.meerai/checkpoints/`, `.meerai/worktrees/`, `.meerai/notifications.jsonc`, or transient `studio/renders/*` files.\n\
- Commit intentional visual baselines under `studio/renders/baseline/`.\n\
- Use Conventional Commits: `<type>(<scope>): <description> ({prefix}-<N>)` for ticket work, or `<type>(<scope>): <description>` for standalone maintenance.\n",
        project_name = manifest.project_name,
        studio_kind = manifest.studio_kind.as_str(),
        style_rules = meerai_core::prompt::STUDIO_AGENTS_STYLE_RULES,
    )
}

pub fn read_manifest_sha256(root: &Path) -> Result<Option<String>, StudioError> {
    let path = manifest_path(root);
    if !path.is_file() {
        return Ok(None);
    }
    let bytes = fs::read(&path)?;
    Ok(Some(sha256_hex(&bytes)))
}

fn worker_recommendations(role_id: &str) -> (&'static str, &'static str) {
    match role_id {
        "director" => (
            "director (planning, vision)",
            "none required (`context7` optional)",
        ),
        "product-manager" => ("director (planning, specs)", "none required"),
        "critic-qa" => ("critic (vision, QA)", "`playwright`"),
        "storyteller" => ("fast / director", "none required"),
        "artist-2d" => (
            "builder (vision, SVG)",
            "`image-gen`, `comfyui`, `pixellab`, `aseprite`",
        ),
        "artist-3d" => (
            "builder (spatial, Three.js)",
            "`trellis`, `hunyuan3d`, `tripo3d`, `meshy`, `rodin`, `blender`",
        ),
        "tech-artist-3d" => ("builder (geometry, UVs)", "`blender` (optional)"),
        "animator" => ("builder (kinematics)", "`blender` (optional)"),
        "gfx-vfx" => ("builder (shaders)", "`comfyui` (textures)"),
        "audio-designer" => ("builder / fast", "`kokoro`, `elevenlabs`, `stable-audio`"),
        "level-designer" => ("builder (spatial)", "none required"),
        "ui-designer" => ("builder (Canvas UI)", "`image-gen`"),
        "physics-engineer" => ("builder (math)", "none required"),
        "gameplay-coder" => ("builder (TypeScript)", "`context7`"),
        "screenwriter" => ("fast / director", "none required"),
        "storyboard-artist" => ("builder (vision)", "`image-gen`, `comfyui`"),
        "video-director" => (
            "director (vision)",
            "`wan`, `ltx-video`, `veo`, `runway`, `kling`, `luma`",
        ),
        "video-editor" => ("builder", "`whisper`"),
        "motion-designer" => ("builder", "`image-gen`"),
        "colorist" => ("critic (vision)", "none required"),
        "composer" => ("builder / fast", "`ace-step`, `stable-audio`, `suno`"),
        "foley-artist" => ("fast / builder", "`elevenlabs`, `stable-audio`"),
        "voice-director" => (
            "fast / director",
            "`kokoro`, `chatterbox`, `elevenlabs`, `cartesia`",
        ),
        "mixing-engineer" => ("builder (DSP)", "none required"),
        "podcast-editor" => ("fast / builder", "`whisper`"),
        "brand-strategist" => ("director", "none required"),
        "ui-ux-designer" => ("builder (vision)", "`penpot`, `figma`"),
        "illustrator" => ("builder (vision)", "`image-gen`, `comfyui`"),
        "icon-smith" => ("builder (SVG)", "`image-gen`"),
        "accessibility-auditor" => ("critic (vision)", "`playwright`"),
        "design-coder" => ("builder", "`playwright`"),
        "dev" => ("builder", "`context7`, `playwright`"),
        "api-architect" => ("director (architecture, schemas)", "`context7`"),
        "frontend-engineer" => (
            "builder (UI, TypeScript/Flutter)",
            "`context7`, `playwright`",
        ),
        "backend-engineer" => ("builder (APIs, DB, auth)", "`context7`"),
        "devops-release" => ("builder (CI/CD, containers)", "`context7`"),
        "prompt-architect" => ("director / builder", "`context7`"),
        "eval-engineer" => ("builder", "`context7`"),
        "workflow-builder" => ("builder", "`context7`"),
        "mcp-engineer" => ("builder", "`context7`"),
        "red-teamer" => ("critic (security)", "none required"),
        "product-stager" => ("builder (Three.js PBR)", "`blender`, `trellis`, `meshy`"),
        "comic-letterer" => ("builder (vision)", "`image-gen`, `comfyui`"),
        "curriculum-designer" => ("director / fast", "`kokoro`, `elevenlabs`"),
        _ => ("builder", "`custom`"),
    }
}

pub(crate) fn render_workers_guide(
    modules: &[meerai_studio_core::kernel::StudioModuleId],
) -> String {
    let roles = meerai_studio_core::kernel::roles_for_modules(modules);
    let mut out = String::from(
        "# Workers Guide\n\n\
Active worker roles, recommended LLM tiers, and optional MCP services.\n\
External MCPs stay optional; workers build code, Three.js, SVG, shaders, and DSP directly.\n\n\
| Role ID | Profile | Default Approval | Recommended Tier | Optional MCPs |\n\
| --- | --- | --- | --- | --- |\n",
    );
    for role in roles {
        let (tier, mcps) = worker_recommendations(&role.role_id);
        out.push_str(&format!(
            "| `{}` | `{}` | `{}` | {} | {} |\n",
            role.role_id, role.default_tool_profile, role.default_approval_mode, tier, mcps
        ));
    }
    let active_skills = crate::skills::builtin_studio_skills_for_module_ids(modules);
    if !active_skills.is_empty() {
        out.push_str("\n## Built-In Studio Craft Skills\n\n");
        for skill in active_skills {
            out.push_str(&format!(
                "- `{}` — {}\n",
                skill.id,
                skill.description.unwrap_or_default()
            ));
        }
    }
    out.push_str(
        "\n## Built-In Tools & Preview\n\n\
- `studio-validate_shader` — Validates WGSL, GLSL, and `.vfx.json` assets with `naga`.\n\
- `studio-build_rigged_glb` — Builds static or bone-rigged PBR `.glb` assets with procedural or keyframed clips.\n\
- `studio-audit_3d_scene` — Audits `.map3d.json` scenes for missing assets, grounding, clipping, and blockout sheets.\n\
- `studio-render_pose_guide` — Renders beat-locked skeleton guides and hand-protected garment masks for hybrid AI video.\n\
- `studio-inspect_motion` — Audits `.motion.json` easing, stagger, aspect clipping, and renders filmstrip + onion-skin PNGs.\n\
- `studio-audit_timeline` — Audits `.timeline.json` assets, gaps, beat sync, and A/V duration deltas.\n\
- `studio-render_timeline` — Pre-flight audits and masters `.timeline.json` via opt-in `ffmpeg` (`bt709`, `-nostdin`, `loudnorm`).\n\
- `studio-capture_turntable` — Renders 6-angle turntables into `studio/renders/`.\n\
- `studio-migrate_project` — Upgrades older Studio projects with a safety checkpoint.\n\
- Preview Web App — `/api/studio/projects/<project_id>/preview` (Sound, Effect, 3D Model, 2D/Spine, Tilemap, Scene).\n\
\n## Modify Workers, Models & MCPs\n\n\
- **Models & tier defaults:** Project Settings -> Models & Routing.\n\
- **Per-worker overrides:** Project Settings -> Workers -> Configure (`provider`, `model`, `effort`, `tool_profile`, `approval_mode`, `mcp_servers`, `max_cost_usd`).\n\
- **MCP servers:** Project Settings -> MCPs & Tools -> Open MCP Vault, or `.meerai/mcp.json`.\n\
- **Custom role instructions:** `studio/prompts/<role_id>.md` (used for both built-in and custom roles).\n\
- **Custom roles:** `studio/roles/<role_id>.yml` (`role_id`, `label`, `discipline_group`, `summary`, `tool_profile`, `approval_mode`, `mcp_servers`, `max_cost_usd`). Put instructions in `studio/prompts/<role_id>.md`.\n\
- **Media endpoints (`studio-generate_media`):** Studio Settings -> Media Providers.\n",
    );
    out
}

pub fn manifest_path(root: &Path) -> PathBuf {
    root.join(STUDIO_MANIFEST_REL_PATH)
}

pub fn new_project_id() -> Result<String, StudioError> {
    crate::ids::new_prefixed_id::<12>("stu")
}

#[cfg(test)]
mod tests {
    use super::*;
    use meerai_studio_core::kernel::{default_manifest_for_template, find_template};

    #[test]
    fn ensure_scaffold_creates_and_commits_readme_and_license_without_overwriting() {
        let dir = tempfile::tempdir().unwrap();
        let template = find_template("game").unwrap();
        let manifest = default_manifest_for_template(&template, "Sky Fort", None);
        let author = StudioGitAuthor {
            name: Some("Alice Dev".to_string()),
            email: Some("alice@example.com".to_string()),
        };

        ensure_scaffold_files(dir.path(), &template, &manifest, Some(&author)).unwrap();

        let readme = fs::read_to_string(dir.path().join("README.md")).unwrap();
        let license = fs::read_to_string(dir.path().join("LICENSE.md")).unwrap();
        let pm_prompt = dir.path().join("studio/prompts/product-manager.md");
        assert!(readme.contains("# Sky Fort"));
        assert!(readme.contains("LICENSE.md"));
        assert!(license.contains("MIT License"));
        assert!(license.contains("Alice Dev"));
        assert!(pm_prompt.is_file());

        let output = std::process::Command::new("git")
            .args(["ls-files"])
            .current_dir(dir.path())
            .output()
            .unwrap();
        let tracked = String::from_utf8_lossy(&output.stdout);
        assert!(tracked.lines().any(|line| line == "README.md"));
        assert!(tracked.lines().any(|line| line == "LICENSE.md"));
        assert!(
            tracked
                .lines()
                .any(|line| line == "studio/prompts/product-manager.md")
        );

        fs::write(dir.path().join("README.md"), "# Custom\n").unwrap();
        fs::write(dir.path().join("LICENSE.md"), "Custom License\n").unwrap();
        fs::write(&pm_prompt, "# Custom PM\n").unwrap();
        ensure_scaffold_files(dir.path(), &template, &manifest, Some(&author)).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join("README.md")).unwrap(),
            "# Custom\n"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("LICENSE.md")).unwrap(),
            "Custom License\n"
        );
        assert_eq!(fs::read_to_string(&pm_prompt).unwrap(), "# Custom PM\n");

        let c_dir = tempfile::tempdir().unwrap();
        let mut c_manifest = default_manifest_for_template(&template, "Tiny GL", None);
        c_manifest.target_runtime = Some("c_webgl".to_string());
        ensure_scaffold_files(c_dir.path(), &template, &c_manifest, None).unwrap();
        let c_readme = fs::read_to_string(c_dir.path().join("README.md")).unwrap();
        let c_agents = fs::read_to_string(c_dir.path().join("AGENTS.md")).unwrap();
        for text in [&c_readme, &c_agents] {
            assert!(text.contains("C99 compiler (cc)"));
            assert!(text.contains("Emscripten (emcc)"));
            assert!(text.contains("**just**"));
        }
        assert!(c_agents.contains("studio-inspect_environment"));
    }
}
