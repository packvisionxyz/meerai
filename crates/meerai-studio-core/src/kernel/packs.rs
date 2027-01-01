use serde::{Deserialize, Serialize};

use crate::kernel::manifest::{StudioKindId, StudioModuleId};
use crate::kernel::templates::{StudioTemplate, StudioTemplateCategory, built_in_templates};

pub const EDA_PACK_DISCLAIMER: &str = "Preliminary automated check only. Full ERC, DRC, DFM, and qualified electrical engineer review are required before fabrication.";
pub const HDL_PACK_DISCLAIMER: &str = "Preliminary automated check only. Full simulation, formal verification, STA, DRC, and LVS signoff are required before tapeout or deployment.";
pub const AEC_PACK_DISCLAIMER: &str = "Preliminary draft — licensed architect or Professional Engineer (PE) review required before construction.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioPackSource {
    Builtin,
    UserPack,
}

impl StudioPackSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
            Self::UserPack => "user_pack",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioRequirementTier {
    Core,
    WebBuild,
    Optional,
}

impl StudioRequirementTier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::WebBuild => "web_build",
            Self::Optional => "optional",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioInstallSource {
    CuratedBinary,
    System,
}

impl StudioInstallSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CuratedBinary => "curated_binary",
            Self::System => "system",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioStarterRequirement {
    pub toolchain_id: String,
    pub label: String,
    pub tier: StudioRequirementTier,
    pub install_source: StudioInstallSource,
    pub purpose: String,
    pub install_hint: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioStarterOption {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub requirements: Vec<StudioStarterRequirement>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioStarterPromptSpec {
    pub icon: String,
    pub title: String,
    pub prompt: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioWorkbenchPanelSpec {
    pub id: String,
    pub label: String,
    pub section: String,
    pub module_id: String,
    pub viewport_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inspect_endpoint: Option<String>,
    #[serde(default)]
    pub asset_kinds: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disclaimer: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioPackRoleSpec {
    pub role_id: String,
    pub label: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default = "default_role_profile")]
    pub default_tool_profile: String,
    #[serde(default = "default_role_cost")]
    pub default_max_cost_usd: f64,
    #[serde(default)]
    pub instructions: String,
}

fn default_role_profile() -> String {
    "creative".to_string()
}

fn default_role_cost() -> f64 {
    2.5
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioPackSkillSpec {
    pub id: String,
    pub description: String,
    pub body: String,
    #[serde(default)]
    pub supporting_files: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioPackSpec {
    pub id: String,
    pub name: String,
    pub tagline: String,
    pub description: String,
    pub studio_kind: StudioKindId,
    #[serde(default)]
    pub modules: Vec<StudioModuleId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_runtime: Option<String>,
    pub category: StudioTemplateCategory,
    #[serde(default = "default_user_source")]
    pub source: StudioPackSource,
    #[serde(default = "default_icon_key")]
    pub icon_key: String,
    #[serde(default)]
    pub asset_roots: Vec<String>,
    #[serde(default)]
    pub constitution_markdown: String,
    #[serde(default)]
    pub starter_options: Vec<StudioStarterOption>,
    #[serde(default)]
    pub starter_prompts: Vec<StudioStarterPromptSpec>,
    #[serde(default)]
    pub workbench_panels: Vec<StudioWorkbenchPanelSpec>,
    #[serde(default)]
    pub roles: Vec<StudioPackRoleSpec>,
    #[serde(default)]
    pub skills: Vec<StudioPackSkillSpec>,
}

fn default_user_source() -> StudioPackSource {
    StudioPackSource::UserPack
}

fn default_icon_key() -> String {
    "widgets".to_string()
}

impl StudioPackSpec {
    pub fn to_template(&self) -> StudioTemplate {
        StudioTemplate {
            id: self.id.clone(),
            name: self.name.clone(),
            tagline: self.tagline.clone(),
            description: self.description.clone(),
            studio_kind: self.studio_kind,
            modules: self.modules.clone(),
            target_runtime: self.target_runtime.clone(),
            category: self.category,
            asset_roots: self.asset_roots.clone(),
            constitution_markdown: self.constitution_markdown.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RejectedStudioPack {
    pub id: String,
    pub path: String,
    pub reasons: Vec<String>,
}

fn req(
    toolchain_id: &str,
    label: &str,
    tier: StudioRequirementTier,
    install_source: StudioInstallSource,
    purpose: &str,
    install_hint: &str,
) -> StudioStarterRequirement {
    StudioStarterRequirement {
        toolchain_id: toolchain_id.to_string(),
        label: label.to_string(),
        tier,
        install_source,
        purpose: purpose.to_string(),
        install_hint: install_hint.to_string(),
    }
}

pub fn starter_requirements(starter_id: &str) -> Vec<StudioStarterRequirement> {
    let just = req(
        "just",
        "just",
        StudioRequirementTier::Core,
        StudioInstallSource::CuratedBinary,
        "task runner for justfile recipes",
        "Install via Studio curated binaries or https://github.com/casey/just.",
    );
    let bun = |purpose: &str| {
        req(
            "bun",
            "Bun",
            StudioRequirementTier::Core,
            StudioInstallSource::CuratedBinary,
            purpose,
            "Install via Studio curated binaries or https://bun.sh.",
        )
    };
    let rustc = req(
        "rustc",
        "Rust compiler (rustc)",
        StudioRequirementTier::Core,
        StudioInstallSource::System,
        "compile Rust code",
        "Install via rustup (https://rustup.rs).",
    );
    let cargo = req(
        "cargo",
        "Cargo",
        StudioRequirementTier::Core,
        StudioInstallSource::System,
        "build, clippy, and test Rust crates",
        "Install via rustup (https://rustup.rs).",
    );
    match starter_id {
        "ts_webgpu" => vec![just, bun("install, dev server, build, test, and typecheck")],
        "rust_gpu" => vec![
            just,
            rustc,
            cargo,
            req(
                "rust_wasm32",
                "Rust wasm32 target",
                StudioRequirementTier::WebBuild,
                StudioInstallSource::System,
                "browser WASM build (just web)",
                "Run: rustup target add wasm32-unknown-unknown",
            ),
            req(
                "wasm_bindgen",
                "wasm-bindgen CLI",
                StudioRequirementTier::WebBuild,
                StudioInstallSource::System,
                "JS/WASM glue for dist/ (just web)",
                "Run: cargo install wasm-bindgen-cli",
            ),
        ],
        "c_webgl" => vec![
            just,
            req(
                "cc",
                "C99 compiler (cc)",
                StudioRequirementTier::Core,
                StudioInstallSource::System,
                "unit tests, native build, and GLB tool",
                "macOS: xcode-select --install; Linux: install clang or build-essential; Windows: install MinGW or LLVM.",
            ),
            req(
                "emcc",
                "Emscripten (emcc)",
                StudioRequirementTier::WebBuild,
                StudioInstallSource::System,
                "WebGL2 browser build (just web)",
                "Install Emscripten SDK (https://emscripten.org/docs/getting_started/downloads.html) or brew install emscripten.",
            ),
        ],
        "ts_fullstack" => vec![
            just,
            bun("workspace install, dev, build, test, and typecheck"),
        ],
        "rust_api" => vec![just, rustc, cargo],
        "go_api" => vec![
            just,
            req(
                "go",
                "Go",
                StudioRequirementTier::Core,
                StudioInstallSource::System,
                "run, build, vet, and test Go code",
                "Install Go (https://go.dev/dl/).",
            ),
        ],
        "python_aec" | "python_eda" | "python_hdl" => vec![
            just,
            req(
                "python3",
                "Python 3",
                StudioRequirementTier::Core,
                StudioInstallSource::System,
                "run stdlib generator and checks",
                "Install Python 3 or uv (https://docs.astral.sh/uv/).",
            ),
        ],
        "polyglot_monorepo" => vec![just],
        _ => Vec::new(),
    }
}

fn starter(id: &str, label: &str, summary: &str, tags: &[&str]) -> StudioStarterOption {
    StudioStarterOption {
        id: id.to_string(),
        label: label.to_string(),
        summary: summary.to_string(),
        tags: tags.iter().map(|t| (*t).to_string()).collect(),
        requirements: starter_requirements(id),
    }
}

fn prompt(icon: &str, title: &str, text: &str) -> StudioStarterPromptSpec {
    StudioStarterPromptSpec {
        icon: icon.to_string(),
        title: title.to_string(),
        prompt: text.to_string(),
    }
}

fn pack_role(
    role_id: &str,
    label: &str,
    summary: &str,
    default_tool_profile: &str,
    default_max_cost_usd: f64,
    instructions: &str,
) -> StudioPackRoleSpec {
    StudioPackRoleSpec {
        role_id: role_id.to_string(),
        label: label.to_string(),
        summary: summary.to_string(),
        default_tool_profile: default_tool_profile.to_string(),
        default_max_cost_usd,
        instructions: instructions.to_string(),
    }
}

fn aec_panel(id: &str, label: &str, section: &str, module_id: &str) -> StudioWorkbenchPanelSpec {
    StudioWorkbenchPanelSpec {
        id: id.to_string(),
        label: label.to_string(),
        section: section.to_string(),
        module_id: module_id.to_string(),
        viewport_kind: "domain_inspect".to_string(),
        inspect_endpoint: Some("aec/inspect".to_string()),
        asset_kinds: vec![
            "ifc_model".to_string(),
            "cad_drawing".to_string(),
            "geo_json".to_string(),
            "calc_sheet".to_string(),
            "bim_schedule".to_string(),
        ],
        disclaimer: Some(AEC_PACK_DISCLAIMER.to_string()),
    }
}

fn eda_panel() -> StudioWorkbenchPanelSpec {
    StudioWorkbenchPanelSpec {
        id: "eda_workbench".to_string(),
        label: "PCB & Electronics".to_string(),
        section: "EDA".to_string(),
        module_id: "eda".to_string(),
        viewport_kind: "domain_inspect".to_string(),
        inspect_endpoint: Some("eda/inspect".to_string()),
        asset_kinds: vec![
            "schematic".to_string(),
            "pcb_layout".to_string(),
            "gerber".to_string(),
            "spice_netlist".to_string(),
            "bom_schedule".to_string(),
        ],
        disclaimer: Some(EDA_PACK_DISCLAIMER.to_string()),
    }
}

fn hdl_panel() -> StudioWorkbenchPanelSpec {
    StudioWorkbenchPanelSpec {
        id: "hdl_workbench".to_string(),
        label: "IC, RTL & Waveforms".to_string(),
        section: "HDL".to_string(),
        module_id: "hdl".to_string(),
        viewport_kind: "domain_inspect".to_string(),
        inspect_endpoint: Some("hdl/inspect".to_string()),
        asset_kinds: vec![
            "rtl_source".to_string(),
            "timing_constraint".to_string(),
            "waveform_vcd".to_string(),
            "ic_layout".to_string(),
            "calc_sheet".to_string(),
        ],
        disclaimer: Some(HDL_PACK_DISCLAIMER.to_string()),
    }
}

fn icon_for_template(id: &str) -> &'static str {
    match id {
        "game" => "sports_esports",
        "video" => "movie",
        "audio" => "graphic_eq",
        "design" => "palette",
        "dev" => "code",
        "motion" => "animation",
        "spatial_3d" => "view_in_ar",
        "comic_story" => "menu_book",
        "course_docs" => "school",
        "architecture" => "architecture",
        "civil" => "engineering",
        "home_design" => "home",
        "interior_design" => "chair",
        "pcb_electronics" => "memory",
        "ic_design" => "developer_board",
        _ => "widgets",
    }
}

fn default_starters_for(id: &str) -> Vec<StudioStarterOption> {
    let none = starter(
        "none",
        "None (setup with Director)",
        "Scaffold only the Studio shell for existing repos or custom stacks.",
        &["empty", "custom", "existing"],
    );
    let ts_webgpu = starter(
        "ts_webgpu",
        "TypeScript WebGPU",
        "Vite + TypeScript + Three.js WebGPU starter with WebGL2 fallback and QA hooks.",
        &[
            "typescript",
            "ts",
            "threejs",
            "webgpu",
            "webgl2",
            "vite",
            "browser",
        ],
    );
    let rust_gpu = starter(
        "rust_gpu",
        "Rust GPU (Native + Web)",
        "Engine-free wgpu 24 + winit 0.30 starter with procedural GLB generator and WASM probe hook.",
        &[
            "rust", "wgpu", "winit", "glam", "webgpu", "webgl2", "wasm", "native", "glb",
        ],
    );
    let c_webgl = starter(
        "c_webgl",
        "C99 WebGL2 (Native + Web)",
        "Engine-free C99 + GLSL ES 3.00 starter with Emscripten WebGL2 build and procedural GLB tool.",
        &[
            "c",
            "c99",
            "emscripten",
            "webgl2",
            "gles3",
            "wasm",
            "native",
            "glb",
        ],
    );
    let fullstack = starter(
        "ts_fullstack",
        "TypeScript Fullstack (Bun)",
        "Bun workspace with shared types, API, and web app.",
        &["typescript", "ts", "bun", "fullstack", "api", "web"],
    );
    let rust_api = starter(
        "rust_api",
        "Rust API",
        "Cargo HTTP API starter with /health.",
        &["rust", "cargo", "http", "api", "backend"],
    );
    let go_api = starter(
        "go_api",
        "Go API",
        "Stdlib Go HTTP API starter with tests.",
        &["go", "golang", "http", "api", "backend"],
    );
    let python_aec = starter(
        "python_aec",
        "Python AEC (Open Standards)",
        "Stdlib Python starter generating IFC, DXF, GeoJSON, calc, and BOQ.",
        &["python", "aec", "ifc", "dxf", "geojson", "boq"],
    );
    let python_eda = starter(
        "python_eda",
        "Python EDA (KiCad / SPICE)",
        "Stdlib Python starter generating KiCad schematic, PCB, Gerber, SPICE, and BOM.",
        &["python", "eda", "kicad", "pcb", "spice", "gerber"],
    );
    let python_hdl = starter(
        "python_hdl",
        "Python HDL (SV / VCD / DEF)",
        "Stdlib Python starter generating SystemVerilog, SDC, VCD, DEF, and timing checks.",
        &[
            "python",
            "hdl",
            "systemverilog",
            "rtl",
            "vcd",
            "asic",
            "fpga",
        ],
    );
    let polyglot = starter(
        "polyglot_monorepo",
        "Polyglot Monorepo",
        "Neutral apps/services/packages/contracts skeleton with delegating root justfile.",
        &["monorepo", "polyglot", "multi-service"],
    );
    match id {
        "game" => vec![ts_webgpu, rust_gpu, c_webgl, none],
        "dev" => vec![none, fullstack, rust_api, go_api, polyglot],
        "architecture" | "civil" | "home_design" | "interior_design" => vec![none, python_aec],
        "pcb_electronics" => vec![none, python_eda],
        "ic_design" => vec![none, python_hdl],
        "custom" => vec![
            none, fullstack, rust_api, go_api, polyglot, ts_webgpu, rust_gpu, c_webgl, python_aec,
            python_eda, python_hdl,
        ],
        _ => vec![none],
    }
}

fn default_prompts_for(id: &str) -> Vec<StudioStarterPromptSpec> {
    match id {
        "game" => vec![
            prompt(
                "architecture",
                "Design game architecture & constitution",
                "Design the game architecture and update CONSTITUTION.md",
            ),
            prompt(
                "sports_esports",
                "Scaffold a playable Three.js prototype plan",
                "Scaffold a playable Three.js WebGPU prototype plan and list needed assets",
            ),
            prompt(
                "palette",
                "Plan hero sprite sheet & animations",
                "Plan the hero character sprite sheet, animations, and state machine",
            ),
            prompt(
                "checklist",
                "Design 60 Hz physics colliders & controls",
                "Design deterministic 60 Hz Rapier physics colliders and player controls",
            ),
        ],
        "video" => vec![
            prompt(
                "movie",
                "Write a 60-second shot list & storyboard",
                "Write a 60-second shot list and storyboard outline for this project",
            ),
            prompt(
                "graphic_eq",
                "Plan voiceover, SFX cues & captions",
                "Plan voiceover script, SFX cues, and caption timing",
            ),
            prompt(
                "architecture",
                "Design a multi-track OTIO timeline",
                "Design a multi-track OTIO timeline structure with safe areas",
            ),
        ],
        "audio" => vec![
            prompt(
                "graphic_eq",
                "Design stem layout & -14 LUFS master chain",
                "Design a stem layout and -14 LUFS mastering chain for this project",
            ),
            prompt(
                "checklist",
                "Create a Foley & SFX cue sheet",
                "Create a Foley and SFX cue sheet organized by scene",
            ),
            prompt(
                "movie",
                "Outline podcast structure & cut markers",
                "Outline a podcast episode structure with transcript cut markers",
            ),
        ],
        "design" => vec![
            prompt(
                "palette",
                "Define W3C DTCG OKLCH semantic tokens",
                "Define W3C DTCG 2025.10 OKLCH semantic color and spacing tokens",
            ),
            prompt(
                "architecture",
                "Plan responsive artboards & WCAG checks",
                "Plan responsive artboards and WCAG AA contrast checks",
            ),
            prompt(
                "checklist",
                "Outline reusable Flutter & React components",
                "Outline reusable components for Flutter and React export",
            ),
        ],
        "dev" => vec![
            prompt(
                "architecture",
                "Design frontend, backend & API contracts",
                "Design the frontend, backend, database schema, and shared API contracts",
            ),
            prompt(
                "checklist",
                "Break down fullstack initiatives across workers",
                "Break down fullstack initiatives across API, frontend, backend, and QA workers",
            ),
            prompt(
                "palette",
                "Wire UI tokens, auth & automated QA tests",
                "Wire design tokens, auth/validation rules, and automated tests",
            ),
            prompt(
                "extension",
                "Add optional AI prompts, evals & MCP tools",
                "Add optional AI prompt templates, golden eval suites, and MCP tools",
            ),
        ],
        "architecture" => vec![
            prompt(
                "architecture",
                "Declare units, datum & IFC4 spatial hierarchy",
                "Update CONSTITUTION.md with units and datum, and plan the IFC4 spatial hierarchy",
            ),
            prompt(
                "checklist",
                "Generate floor plan DXF & massing IFC",
                "Generate a parametric floor plan (.dxf) and massing model (.ifc) with layer checks",
            ),
            prompt(
                "receipt_long",
                "Draft a CSI-division BOQ schedule",
                "Draft a Bill of Quantities (.boq.json) with contingency and flag items needing architect review",
            ),
        ],
        "civil" => vec![
            prompt(
                "public",
                "Define site CRS, parcel & GeoJSON alignments",
                "Document the site CRS/datum in CONSTITUTION.md and generate a GeoJSON parcel and road alignment",
            ),
            prompt(
                "calculate",
                "Create preliminary structural calc sheets",
                "Create preliminary .calc.json checks with utilization ratios and licensed PE review flags",
            ),
            prompt(
                "receipt_long",
                "Estimate earthwork & concrete BOQ",
                "Build a civil Bill of Quantities (.boq.json) for earthwork, concrete, and utilities",
            ),
        ],
        "home_design" => vec![
            prompt(
                "home",
                "Plan residential floor layout & circulation",
                "Draft a single-family floor plan (.dxf) with room zoning and Neufert/NKBA metric clearances",
            ),
            prompt(
                "checklist",
                "Audit kitchen work triangle & bathroom spacing",
                "Check kitchen aisles (1070-1220 mm), work triangle (4000-8000 mm), and bathroom fixture clearances",
            ),
            prompt(
                "receipt_long",
                "Estimate renovation BOQ & finishes",
                "Create a residential BOQ (.boq.json) covering framing, finishes, fixtures, and contingency",
            ),
        ],
        "interior_design" => vec![
            prompt(
                "chair",
                "Create room palette, DTCG tokens & material board",
                "Define an interior color/material palette using DTCG tokens and room furniture zoning",
            ),
            prompt(
                "lightbulb",
                "Specify 3-layer lighting (Kelvin & CRI 90+)",
                "Design ambient, task, and accent lighting schedules with CCT 2200K-3000K and CRI >= 90 specs",
            ),
            prompt(
                "receipt_long",
                "Build an FF&E procurement schedule",
                "Build an FF&E schedule (.boq.json) with dimensions, finish codes, lead times, and budget totals",
            ),
        ],
        "pcb_electronics" => vec![
            prompt(
                "memory",
                "Plan schematic blocks, rails & net classes",
                "Design the schematic architecture, power rails, decoupling plan, and differential pair naming",
            ),
            prompt(
                "checklist",
                "Generate starter KiCad PCB & DFM check",
                "Generate a sample KiCad schematic, 2-layer PCB, Gerber, and BOM then run EDA inspection",
            ),
            prompt(
                "calculate",
                "Verify SPICE simulation & BOM cost rollup",
                "Inspect the SPICE netlist and evaluate BOM populated/DNP counts and batch cost",
            ),
        ],
        "ic_design" => vec![
            prompt(
                "developer_board",
                "Design synthesizable SystemVerilog RTL spec",
                "Draft a clean SystemVerilog RTL block spec with clock/reset strategy and CDC boundaries",
            ),
            prompt(
                "timeline",
                "Build testbench, SDC & VCD waveform check",
                "Generate RTL, SDC constraints, and a VCD waveform, then inspect lint and timing diagram",
            ),
            prompt(
                "layers",
                "Plan floorplan DEF & tapeout signoff checklist",
                "Inspect LEF/DEF die area and create a preliminary timing/power signoff checklist",
            ),
        ],
        _ => vec![
            prompt(
                "architecture",
                "Review project & update constitution",
                "Review this project and update CONSTITUTION.md with goals",
            ),
            prompt(
                "checklist",
                "Break down next initiative across workers",
                "Break down the next initiative across specialist workers",
            ),
            prompt(
                "palette",
                "Design templates & quality checks",
                "Design templates, assets, and quality checks for this project",
            ),
        ],
    }
}

fn default_panels_for(id: &str) -> Vec<StudioWorkbenchPanelSpec> {
    match id {
        "architecture" | "home_design" | "interior_design" => {
            vec![aec_panel(
                "aec_bim",
                "BIM & CAD",
                "Architecture",
                "architecture",
            )]
        }
        "civil" => vec![aec_panel(
            "aec_civil",
            "Site, Calcs & BOQ",
            "Civil",
            "civil",
        )],
        "pcb_electronics" => vec![eda_panel()],
        "ic_design" => vec![hdl_panel()],
        _ => Vec::new(),
    }
}

fn default_roles_for(id: &str) -> Vec<StudioPackRoleSpec> {
    match id {
        "home_design" => vec![
            pack_role(
                "residential-architect",
                "Residential Architect",
                "Designs home floor plans, zoning, daylighting, egress, and building envelope specs.",
                "creative",
                2.5,
                "Focus on residential layout, metric clearances (900-1200 mm corridors, 600-900 mm bed clearance), daylighting, and egress. Flag all plans for licensed architect/PE review.",
            ),
            pack_role(
                "space-planner",
                "Space Planner",
                "Optimizes room adjacency, NKBA kitchen triangles, bathroom clearances, and door swings.",
                "creative",
                2.0,
                "Verify NKBA kitchen work triangle (4000-8000 mm), single/multi-cook aisles (1070/1220 mm), WC centerline (500 mm), and door-swing conflict checks.",
            ),
        ],
        "interior_design" => vec![
            pack_role(
                "interior-designer",
                "Interior Designer",
                "Designs room ergonomics, color/material palettes, millwork, and spatial mood.",
                "creative",
                2.5,
                "Keep primary walkways 900-1200 mm, sofa-to-coffee-table 400-450 mm, and dining elbow width 600-750 mm. Express material palettes with DTCG tokens.",
            ),
            pack_role(
                "lighting-designer",
                "Lighting Designer",
                "Specifies layered ambient, task, and accent lighting with Kelvin CCT and CRI targets.",
                "creative",
                2.0,
                "Layer ambient, task, and accent lighting. Specify 2700K for living/bedroom, 3000K for kitchen/bath, and CRI >= 90 (95+ R9 for art and natural wood).",
            ),
            pack_role(
                "ffe-specifier",
                "FF&E Specifier",
                "Authors furniture, fixture, and equipment schedules with finish codes and cost rollups.",
                "creative",
                2.0,
                "Track item ID, category, dimensions (W x D x H mm), finish/RAL code, qty, unit cost, lead time, and status in .boq.json schedules.",
            ),
        ],
        _ => Vec::new(),
    }
}

pub fn built_in_packs() -> Vec<StudioPackSpec> {
    built_in_templates()
        .into_iter()
        .map(|tpl| {
            let id = tpl.id.clone();
            StudioPackSpec {
                id: tpl.id,
                name: tpl.name,
                tagline: tpl.tagline,
                description: tpl.description,
                studio_kind: tpl.studio_kind,
                modules: tpl.modules,
                target_runtime: tpl.target_runtime,
                category: tpl.category,
                source: StudioPackSource::Builtin,
                icon_key: icon_for_template(&id).to_string(),
                asset_roots: tpl.asset_roots,
                constitution_markdown: tpl.constitution_markdown,
                starter_options: default_starters_for(&id),
                starter_prompts: default_prompts_for(&id),
                workbench_panels: default_panels_for(&id),
                roles: default_roles_for(&id),
                skills: Vec::new(),
            }
        })
        .collect()
}

pub fn find_built_in_pack(id: &str) -> Option<StudioPackSpec> {
    let needle = id.trim().to_ascii_lowercase();
    built_in_packs().into_iter().find(|p| p.id == needle)
}
