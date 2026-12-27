use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub use meerai_host::{WorkspaceGitAuthor as StudioGitAuthor, detect_default_git_author};

use meerai_studio_core::kernel::{
    STUDIO_CONSTITUTION_REL_PATH, STUDIO_MANIFEST_REL_PATH, STUDIO_PROMPTS_DIR, STUDIO_RENDERS_DIR,
    STUDIO_ROLES_DIR, StudioManifest, StudioTemplate, render_manifest_jsonc, sha256_hex,
};

use crate::error::StudioError;

const STUDIO_BASE_GITIGNORE: &str = "\
.DS_Store
*.log
.env
.env.*
!.env.example
.meerai/bin/
.meerai/tmp/
.meerai/board-runtime.json
.meerai/checkpoints/
.meerai/notifications.jsonc
studio/renders/*
!studio/renders/.gitkeep
!studio/renders/baseline/
";

pub(crate) const PROJECT_STRUCTURE_DOC: &str = "# Project Structure (Agentic Studio)\n\n\
- `studio.jsonc` — Project manifest, `issue_key_prefix`, modules, asset roots, and budgets.\n\
- `CONSTITUTION.md` — Creative & technical rules followed by every worker.\n\
- `src/` — Runnable application code (`src/generated/studio/` holds Studio bindings).\n\
- `tsconfig.json` & `vite.config.ts` — TypeScript compiler and Vite build config (`base: './'`) for Three.js projects.\n\
- `assets/` — 3D models, sprites, textures, shaders, audio, design, and generated media.\n\
- `studio/roles/` — Custom worker role metadata (`*.yml`, no inline prompt text).\n\
- `studio/prompts/` — Role-specific instructions (`<role>.md`) for built-in and custom roles.\n\
- `studio/renders/` — Turntable, viewport, browser probe, and video renders (gitignored except `.gitkeep` and `studio/renders/baseline/`).\n\
- `studio/plan.json` — Git-tracked milestones, change requests, and subtasks.\n\
- `studio/reviews.json` — Git-tracked anchored review pins and comments.\n\
- `.meerai/` — Created on demand; gitignored local runtime (`bin/`, `tmp/`, `board-runtime.json`, `checkpoints/`) and workspace extensions (`mcp.json`, `tools/`, `skills/`, `hooks.json`).\n\
- `docs/WORKERS_GUIDE.md` — Per-worker LLM tier, optional MCP list, built-in skills, and customization steps.\n\
- `docs/` — Project documentation and design notes.\n";

pub(crate) const THREEJS_VITE_CONFIG_TS: &str =
    include_str!("../templates/ts-threejs/vite.config.ts");
pub(crate) const THREEJS_TSCONFIG_JSON: &str =
    include_str!("../templates/ts-threejs/tsconfig.json");
pub(crate) const THREEJS_MAIN_TS: &str = include_str!("../templates/ts-threejs/src/main.ts");

pub struct StarterTemplateSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub summary: &'static str,
    pub gitignore_extra: &'static str,
    pub files: &'static [(&'static str, &'static str)],
}

const STARTER_TEMPLATES: &[StarterTemplateSpec] = &[
    StarterTemplateSpec {
        id: "ts_threejs",
        label: "TypeScript Three.js",
        summary: "Vite + TypeScript + Three.js WebGPU starter with QA hooks and justfile.",
        gitignore_extra: "node_modules/\ndist/\n",
        files: &[
            (
                "package.json",
                include_str!("../templates/ts-threejs/package.json"),
            ),
            (
                "index.html",
                include_str!("../templates/ts-threejs/index.html"),
            ),
            ("tsconfig.json", THREEJS_TSCONFIG_JSON),
            ("vite.config.ts", THREEJS_VITE_CONFIG_TS),
            ("src/main.ts", THREEJS_MAIN_TS),
            (
                "justfile",
                include_str!("../templates/ts-threejs/justfile"),
            ),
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
            (
                "justfile",
                include_str!("../templates/python-aec/justfile"),
            ),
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
            (
                "justfile",
                include_str!("../templates/python-eda/justfile"),
            ),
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
            (
                "justfile",
                include_str!("../templates/python-hdl/justfile"),
            ),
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
    raw.replace("{{project_name}}", project_name)
        .replace("{{package_name}}", package_name)
}

fn write_starter_template(
    root: &Path,
    starter: &StarterTemplateSpec,
    project_name: &str,
) -> Result<(), StudioError> {
    let safe_pkg = safe_package_name(project_name);
    let package_name = if safe_pkg.is_empty() {
        "meerai-studio-app"
    } else {
        &safe_pkg
    };
    for (rel_path, content) in starter.files {
        let dest = root.join(rel_path);
        if !dest.exists() {
            let rendered = render_starter_content(content, project_name, package_name);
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
        let rendered = render_manifest_jsonc(manifest)?;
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
    read_manifest_sha256(root)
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
        "frontend-engineer" => ("builder (UI, TypeScript/Flutter)", "`context7`, `playwright`"),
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
- `studio_validate_shader` — Validates WGSL, GLSL, and `.vfx.json` assets with `naga`.\n\
- `studio_capture_turntable` — Renders 6-angle turntables into `studio/renders/`.\n\
- `studio_migrate_project` — Upgrades older Studio projects with a safety checkpoint.\n\
- Preview Web App — `/api/studio/projects/<project_id>/preview` (Sound, Effect, 3D Model, 2D/Spine, Tilemap, Scene).\n\
\n## Modify Workers, Models & MCPs\n\n\
- **Models & tier defaults:** Project Settings -> Models & Routing.\n\
- **Per-worker overrides:** Project Settings -> Workers -> Configure (`provider`, `model`, `effort`, `tool_profile`, `approval_mode`, `mcp_servers`, `max_cost_usd`).\n\
- **MCP servers:** Project Settings -> MCPs & Tools -> Open MCP Vault, or `.meerai/mcp.json`.\n\
- **Custom role instructions:** `studio/prompts/<role_id>.md` (used for both built-in and custom roles).\n\
- **Custom roles:** `studio/roles/<role_id>.yml` (`role_id`, `label`, `discipline_group`, `summary`, `tool_profile`, `approval_mode`, `mcp_servers`, `max_cost_usd`). Put instructions in `studio/prompts/<role_id>.md`.\n\
- **Media endpoints (`studio_generate_media`):** Studio Settings -> Media Providers.\n",
    );
    out
}

pub fn manifest_path(root: &Path) -> PathBuf {
    root.join(STUDIO_MANIFEST_REL_PATH)
}

pub fn new_project_id() -> Result<String, StudioError> {
    let mut bytes = [0u8; 12];
    getrandom::fill(&mut bytes).map_err(|err| StudioError::Internal(err.to_string()))?;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("stu_{hex}"))
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;
    use meerai_studio_core::kernel::find_template;

    #[test]
    fn threejs_starter_scaffolds_visible_layout_without_meerai_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("visible-game");
        let tpl = find_template("game").unwrap();
        let manifest =
            meerai_studio_core::kernel::default_manifest_for_template(&tpl, "Visible Game", None);
        let author = StudioGitAuthor {
            name: Some("Alice Dev".to_string()),
            email: Some("alice@example.com".to_string()),
        };
        ensure_scaffold_files(&root, &tpl, &manifest, Some(&author)).unwrap();

        for rel in [
            ".gitignore",
            "studio.jsonc",
            "CONSTITUTION.md",
            "package.json",
            "index.html",
            "tsconfig.json",
            "vite.config.ts",
            "src/main.ts",
            "docs/PROJECT_STRUCTURE.md",
            "docs/WORKERS_GUIDE.md",
        ] {
            assert!(root.join(rel).is_file(), "missing {rel}");
        }
        let manifest_raw = fs::read_to_string(root.join("studio.jsonc")).unwrap();
        assert!(manifest_raw.contains("\"issue_key_prefix\": \"VIS\""));
        let pkg_raw = fs::read_to_string(root.join("package.json")).unwrap();
        assert!(pkg_raw.contains("\"@types/bun\""));
        let tsconfig = fs::read_to_string(root.join("tsconfig.json")).unwrap();
        assert!(tsconfig.contains("\"strict\": true"));
        assert!(tsconfig.contains("\"moduleResolution\": \"bundler\""));
        let vite_config = fs::read_to_string(root.join("vite.config.ts")).unwrap();
        assert!(vite_config.contains("base: './'"));
        let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
        assert!(gitignore.contains("node_modules/"));
        assert!(gitignore.contains(".env"));
        assert!(gitignore.contains("studio/renders/*"));
        assert!(gitignore.contains("!studio/renders/.gitkeep"));
        assert!(gitignore.contains("!studio/renders/baseline/"));
        assert!(!gitignore.contains("studio/proxies/"));
        assert!(root.join(".git").exists(), "expected initialized .git dir");
        let head = Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["rev-parse", "--verify", "HEAD"])
            .output()
            .unwrap();
        assert!(head.status.success(), "expected initial commit on HEAD");
        let status = Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["status", "--porcelain"])
            .output()
            .unwrap();
        assert!(status.status.success());
        assert!(
            String::from_utf8_lossy(&status.stdout).trim().is_empty(),
            "expected clean working tree after scaffold"
        );
        let local_name = Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["config", "--local", "--get", "user.name"])
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&local_name.stdout).trim(),
            "Alice Dev"
        );
        let local_email = Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["config", "--local", "--get", "user.email"])
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&local_email.stdout).trim(),
            "alice@example.com"
        );
        let log_author = Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["log", "-1", "--format=%an <%ae>"])
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&log_author.stdout).trim(),
            "Alice Dev <alice@example.com>"
        );
        for dir in ["studio/roles", "studio/prompts", "studio/renders"] {
            assert!(root.join(dir).is_dir(), "missing dir {dir}");
            assert!(
                root.join(dir).join(".gitkeep").is_file(),
                "missing .gitkeep in {dir}"
            );
        }
        assert!(root.join("assets").is_dir(), "missing dir assets");
        assert!(
            !manifest.asset_roots.is_empty(),
            "expected template asset_roots"
        );
        for asset_root in &manifest.asset_roots {
            assert!(
                root.join(asset_root).join(".gitkeep").is_file(),
                "missing .gitkeep in {asset_root}"
            );
        }
        assert!(
            !root.join("docs/.gitkeep").exists(),
            "non-empty docs/ must not contain .gitkeep"
        );
        let tracked = Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["ls-files"])
            .output()
            .unwrap();
        let tracked_str = String::from_utf8_lossy(&tracked.stdout);
        assert!(tracked_str.contains("studio/renders/.gitkeep"));
        assert!(tracked_str.contains("studio/roles/.gitkeep"));
        assert!(tracked_str.contains(&format!("{}/.gitkeep", manifest.asset_roots[0])));
        let ignored_probe = Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["check-ignore", "studio/renders/probe.png"])
            .output()
            .unwrap();
        assert!(
            ignored_probe.status.success(),
            "studio/renders/probe.png should be ignored"
        );
        let ignored_baseline = Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["check-ignore", "studio/renders/baseline/hero.png"])
            .output()
            .unwrap();
        assert!(
            !ignored_baseline.status.success(),
            "studio/renders/baseline/hero.png should not be ignored"
        );
        let guide = fs::read_to_string(root.join("docs/WORKERS_GUIDE.md")).unwrap();
        assert!(guide.contains("artist-3d"));
        assert!(guide.contains("Modify Workers, Models & MCPs"));
        assert!(guide.contains("studio/prompts/<role_id>.md"));
        assert!(guide.contains("studio/roles/<role_id>.yml"));
        let main_ts = fs::read_to_string(root.join("src/main.ts")).unwrap();
        assert!(main_ts.contains("ACESFilmicToneMapping"));
        assert!(main_ts.contains("__MEERAI_STUDIO__"));
        assert!(main_ts.contains("setCamera"));
        assert!(
            !root.join(".meerai").exists(),
            "new projects must not scaffold .meerai/"
        );
    }

    #[test]
    fn scaffold_skips_git_init_when_inside_existing_git_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let parent = tmp.path();
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(parent)
                .arg("init")
                .output()
                .unwrap()
                .status
                .success()
        );
        fs::write(parent.join("README.md"), "# parent\n").unwrap();
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(parent)
                .args(["add", "README.md"])
                .output()
                .unwrap()
                .status
                .success()
        );
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(parent)
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@meerai.local",
                    "-c",
                    "commit.gpgsign=false",
                    "commit",
                    "--no-gpg-sign",
                    "-m",
                    "parent init",
                ])
                .output()
                .unwrap()
                .status
                .success()
        );
        let parent_head_before = String::from_utf8_lossy(
            &Command::new("git")
                .arg("-C")
                .arg(parent)
                .args(["rev-parse", "HEAD"])
                .output()
                .unwrap()
                .stdout,
        )
        .trim()
        .to_string();

        let nested = parent.join("nested-game");
        let tpl = find_template("game").unwrap();
        let manifest =
            meerai_studio_core::kernel::default_manifest_for_template(&tpl, "Nested Game", None);
        ensure_scaffold_files(&nested, &tpl, &manifest, None).unwrap();

        assert!(nested.join(".gitignore").is_file());
        assert!(!nested.join(".git").exists());
        let parent_head_after = String::from_utf8_lossy(
            &Command::new("git")
                .arg("-C")
                .arg(parent)
                .args(["rev-parse", "HEAD"])
                .output()
                .unwrap()
                .stdout,
        )
        .trim()
        .to_string();
        assert_eq!(parent_head_before, parent_head_after);
    }

    #[test]
    fn ts_fullstack_starter_scaffolds_workspace_without_placeholders() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("acme-app");
        let tpl = find_template("dev").unwrap();
        let mut manifest =
            meerai_studio_core::kernel::default_manifest_for_template(&tpl, "Acme App", None);
        manifest.target_runtime = Some("ts_fullstack".to_string());
        ensure_scaffold_files(&root, &tpl, &manifest, None).unwrap();

        for rel in [
            "package.json",
            "tsconfig.base.json",
            ".env.example",
            "justfile",
            "packages/shared/package.json",
            "packages/shared/src/index.ts",
            "apps/api/package.json",
            "apps/api/src/index.ts",
            "apps/web/package.json",
            "apps/web/index.html",
            "apps/web/vite.config.ts",
            "apps/web/src/main.ts",
        ] {
            let content = fs::read_to_string(root.join(rel)).unwrap();
            assert!(!content.contains("{{project_name}}"), "unrendered placeholder in {rel}");
            assert!(!content.contains("{{package_name}}"), "unrendered placeholder in {rel}");
        }
        let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
        assert!(gitignore.contains("node_modules/"));
    }

    #[test]
    fn rust_api_starter_scaffolds_cargo_project_with_target_gitignore() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("rust-svc");
        let tpl = find_template("dev").unwrap();
        let mut manifest =
            meerai_studio_core::kernel::default_manifest_for_template(&tpl, "Rust Svc", None);
        manifest.target_runtime = Some("rust_api".to_string());
        ensure_scaffold_files(&root, &tpl, &manifest, None).unwrap();

        let cargo = fs::read_to_string(root.join("Cargo.toml")).unwrap();
        assert!(cargo.contains("name = \"rust-svc\""));
        assert!(root.join("src/main.rs").is_file());
        assert!(root.join("justfile").is_file());
        assert!(fs::read_to_string(root.join(".gitignore")).unwrap().contains("/target/"));
    }

    #[test]
    fn go_api_starter_scaffolds_go_module_with_bin_gitignore() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("go-svc");
        let tpl = find_template("dev").unwrap();
        let mut manifest =
            meerai_studio_core::kernel::default_manifest_for_template(&tpl, "Go Svc", None);
        manifest.target_runtime = Some("go_api".to_string());
        ensure_scaffold_files(&root, &tpl, &manifest, None).unwrap();

        let gomod = fs::read_to_string(root.join("go.mod")).unwrap();
        assert!(gomod.contains("module go-svc"));
        assert!(root.join("cmd/server/main.go").is_file());
        assert!(root.join("cmd/server/main_test.go").is_file());
        assert!(root.join("justfile").is_file());
        assert!(fs::read_to_string(root.join(".gitignore")).unwrap().contains("/bin/"));
    }

    #[test]
    fn none_runtime_scaffolds_studio_shell_only_without_language_files() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("custom-repo");
        let tpl = find_template("dev").unwrap();
        let mut manifest =
            meerai_studio_core::kernel::default_manifest_for_template(&tpl, "Custom Repo", None);
        manifest.target_runtime = None;
        ensure_scaffold_files(&root, &tpl, &manifest, None).unwrap();

        assert!(root.join("studio.jsonc").is_file());
        assert!(root.join("CONSTITUTION.md").is_file());
        assert!(root.join("docs/WORKERS_GUIDE.md").is_file());
        assert!(!root.join("package.json").exists());
        assert!(!root.join("Cargo.toml").exists());
        assert!(!root.join("go.mod").exists());
        assert!(!root.join("justfile").exists());
    }

    #[test]
    fn python_aec_starter_scaffolds_open_standard_generator_and_gitignore() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("pavilion");
        let tpl = find_template("architecture").unwrap();
        let mut manifest =
            meerai_studio_core::kernel::default_manifest_for_template(&tpl, "Pavilion", None);
        manifest.target_runtime = Some("python_aec".to_string());
        ensure_scaffold_files(&root, &tpl, &manifest, None).unwrap();

        let pyproj = fs::read_to_string(root.join("pyproject.toml")).unwrap();
        assert!(pyproj.contains("name = \"pavilion\""));
        assert!(root.join("justfile").is_file());
        assert!(root.join("scripts/generate_aec_pack.py").is_file());
        let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
        assert!(gitignore.contains(".venv/"));
        assert!(gitignore.contains("__pycache__/"));
    }

    #[test]
    fn python_eda_and_hdl_starters_scaffold_cleanly() {
        let tmp = tempfile::tempdir().unwrap();

        let eda_root = tmp.path().join("sensor-pcb");
        let eda_tpl = find_template("pcb_electronics").unwrap();
        let mut eda_manifest =
            meerai_studio_core::kernel::default_manifest_for_template(&eda_tpl, "Sensor PCB", None);
        eda_manifest.target_runtime = Some("python_eda".to_string());
        ensure_scaffold_files(&eda_root, &eda_tpl, &eda_manifest, None).unwrap();
        assert!(eda_root.join("pyproject.toml").is_file());
        assert!(eda_root.join("scripts/generate_eda_pack.py").is_file());

        let hdl_root = tmp.path().join("alu-core");
        let hdl_tpl = find_template("ic_design").unwrap();
        let mut hdl_manifest =
            meerai_studio_core::kernel::default_manifest_for_template(&hdl_tpl, "ALU Core", None);
        hdl_manifest.target_runtime = Some("python_hdl".to_string());
        ensure_scaffold_files(&hdl_root, &hdl_tpl, &hdl_manifest, None).unwrap();
        assert!(hdl_root.join("pyproject.toml").is_file());
        assert!(hdl_root.join("scripts/generate_hdl_pack.py").is_file());
    }

    #[test]
    fn polyglot_monorepo_starter_scaffolds_workspace_and_gitignore() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("mono");
        let tpl = find_template("dev").unwrap();
        let mut manifest =
            meerai_studio_core::kernel::default_manifest_for_template(&tpl, "Mono App", None);
        manifest.target_runtime = Some("polyglot_monorepo".to_string());
        ensure_scaffold_files(&root, &tpl, &manifest, None).unwrap();

        for rel in [
            "justfile",
            "apps/.gitkeep",
            "services/.gitkeep",
            "packages/.gitkeep",
            "contracts/README.md",
            ".env.example",
        ] {
            assert!(root.join(rel).is_file(), "missing {rel}");
        }
        let contracts = fs::read_to_string(root.join("contracts/README.md")).unwrap();
        assert!(contracts.contains("Mono App"));
        assert!(!contracts.contains("{{project_name}}"));
        let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
        for pat in [
            "node_modules/",
            "dist/",
            "target/",
            "bin/",
            ".venv/",
            "__pycache__/",
            "*.pyc",
        ] {
            assert!(gitignore.contains(pat), "missing gitignore entry {pat}");
        }
    }
}
