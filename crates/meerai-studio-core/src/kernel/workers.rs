use serde::{Deserialize, Serialize};

use crate::kernel::manifest::StudioModuleId;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioWorkerRoleSpec {
    pub role_id: String,
    pub label: String,
    pub discipline_group: String,
    #[serde(default)]
    pub summary: String,
    pub required_module: Option<StudioModuleId>,
    pub default_mcps: Vec<String>,
    pub default_tool_profile: String,
    pub default_approval_mode: String,
    pub default_max_cost_usd: f64,
}

fn role_summary(role_id: &str) -> &'static str {
    match role_id {
        "director" => {
            "Executes builds, updates Constitution, delegates to specialists, and verifies QA."
        }
        "product-manager" => {
            "Scopes MVPs, milestones, Change Requests, and acceptance criteria on the Board."
        }
        "critic-qa" => {
            "Read-only QA gate: inspects renders, shaders, and playtests with review pins."
        }
        "storyteller" => "Designs world lore, character arcs, quests, and branching dialogue.",
        "artist-2d" => {
            "Generates concept art, SVG/Canvas 2D assets, spritesheets, and PBR textures (Aseprite/ComfyUI optional)."
        }
        "artist-3d" => {
            "Creates procedural Three.js/GLTF 3D models, props, characters, and AI-generated meshes (Blender optional)."
        }
        "tech-artist-3d" => {
            "Optimizes Three.js geometry, UVs, rigs, LODs, and GLB pipelines via code or optional Blender MCP."
        }
        "animator" => {
            "Builds procedural Three.js, keyframe, Spine JSON, and animation state machines (Blender optional)."
        }
        "gfx-vfx" => {
            "Creates particle emitters, WGSL/GLSL/TSL shaders, and procedural visual effects."
        }
        "audio-designer" => "Designs game SFX, music cues, ambient loops, and voice lines.",
        "level-designer" => "Authors 2D tilemaps, 3D grayboxes, pacing, and spawn layouts.",
        "ui-designer" => "Designs HUD layouts, menus, and zero-HTML Canvas UI screens.",
        "physics-engineer" => "Configures colliders, joints, and deterministic 60 Hz physics.",
        "gameplay-coder" => "Implements gameplay logic, controls, camera, and engine bindings.",
        "screenwriter" => "Writes scripts, shot lists, beats, and voiceover narration.",
        "storyboard-artist" => "Visualizes key frames, camera framing, and scene transitions.",
        "video-director" => "Generates video shots and manages style consistency across clips.",
        "video-editor" => "Cuts timelines, syncs captions, and exports MP4 or OTIO.",
        "motion-designer" => "Builds kinetic typography, Motion Canvas scenes, and dotLottie.",
        "colorist" => "Applies LUTs, exposure balance, and look-dev grading.",
        "composer" => "Composes original music tracks, stems, and MIDI motifs.",
        "foley-artist" => "Generates Foley, ambient beds, and custom sound effects.",
        "voice-director" => "Produces TTS voiceovers, casting, timing, and lip-sync cues.",
        "mixing-engineer" => "Balances stems, DSP chains, EQ, and -14 LUFS mastering.",
        "podcast-editor" => "Cuts speech by transcript, cleans noise, and formats chapters.",
        "brand-strategist" => "Defines palette, tone, voice rules, and visual identity tokens.",
        "ui-ux-designer" => "Designs artboards, responsive layouts, and component specs.",
        "illustrator" => "Creates bespoke illustrations, hero visuals, and style frames.",
        "icon-smith" => "Produces crisp vector icons and cohesive symbol families.",
        "accessibility-auditor" => "Audits WCAG AA/AAA contrast, focus order, and touch targets.",
        "design-coder" => "Exports tokens and artboards into Flutter, React, SwiftUI, or Compose.",
        "dev" => "Implements fullstack code, integrations, tests, and build tooling.",
        "api-architect" => "Designs system architecture, OpenAPI/shared contracts, database schemas, and migrations.",
        "frontend-engineer" => "Builds responsive web/app UI, state, design-token wiring, and browser E2E tests.",
        "backend-engineer" => "Builds HTTP/RPC APIs, database persistence, auth/RBAC, background jobs, and integration tests.",
        "devops-release" => "Maintains CI/CD, containers, env configs, health checks, and reproducible release builds.",
        "prompt-architect" => "Versions prompt templates, schemas, and multi-model Arena runs.",
        "eval-engineer" => "Builds golden datasets, assertions, and regression benchmarks.",
        "workflow-builder" => "Designs multi-agent graphs, RAG steps, and A2A agent cards.",
        "mcp-engineer" => "Configures, probes, and secures MCP tools and auth flows.",
        "red-teamer" => "Audits apps, APIs, prompts, and tools for auth, injection, leak, and safety issues.",
        "product-stager" => {
            "Stages 3D products, Three.js lighting rigs, colorways, and turntables (Blender optional)."
        }
        "comic-letterer" => "Lays out panels, gutters, speech balloons, and character sheets.",
        "curriculum-designer" => "Structures lessons, quizzes, decks, and narrated course flows.",
        "architect" => "Leads spatial concept, massing, floor plans, egress, and architectural design specs.",
        "bim-coordinator" => "Maintains IFC4 spatial hierarchy, clash checks, drawing layers, and BIM exchange rules.",
        "structural-engineer" => "Authors structural load paths, member sizing, and preliminary .calc.json checks.",
        "civil-site-engineer" => "Develops site grading, GeoJSON parcels, alignments, drainage, and utility plans.",
        "quantity-surveyor" => "Builds Bill of Quantities (.boq.json) takeoffs, division subtotals, and cost rollups.",
        "code-reviewer" => "Read-only AEC gate: audits units, datums, code compliance, and PE review flags.",
        "schematic-engineer" => "Authors KiCad schematics, power rails, net classes, and ERC-clean connectivity.",
        "pcb-layout-engineer" => "Designs PCB stackups, placement, routing, copper zones, and Gerber/BOM exports.",
        "signal-integrity-engineer" => "Checks decoupling, differential pairs, impedance, and SPICE simulations.",
        "drc-reviewer" => "Read-only EDA gate: audits ERC/DRC/DFM clearances, net parity, and EE review flags.",
        "rtl-architect" => "Designs synthesizable Verilog/SystemVerilog architecture, CDC, and reset strategy.",
        "verification-engineer" => "Writes self-checking testbenches, assertions, and inspects VCD waveforms.",
        "physical-design-engineer" => "Authors SDC timing constraints, LEF/DEF floorplans, and RTL-to-GDSII flows.",
        "signoff-reviewer" => "Read-only HDL gate: audits RTL lint, CDC, STA constraints, and tapeout flags.",
        _ => "Executes specialized tasks for this Studio project.",
    }
}

fn role(
    role_id: &str,
    label: &str,
    discipline_group: &str,
    required_module: Option<StudioModuleId>,
    default_mcps: &[&str],
    default_tool_profile: &str,
    default_max_cost_usd: f64,
) -> StudioWorkerRoleSpec {
    StudioWorkerRoleSpec {
        role_id: role_id.to_string(),
        label: label.to_string(),
        discipline_group: discipline_group.to_string(),
        summary: role_summary(role_id).to_string(),
        required_module,
        default_mcps: default_mcps.iter().map(|s| (*s).to_string()).collect(),
        default_tool_profile: default_tool_profile.to_string(),
        default_approval_mode: "auto".to_string(),
        default_max_cost_usd,
    }
}

pub fn built_in_worker_roles() -> Vec<StudioWorkerRoleSpec> {
    use StudioModuleId::*;
    vec![
        role("director", "Director", "shared", None, &[], "full", 2.0),
        role(
            "product-manager",
            "Product Manager",
            "shared",
            None,
            &[],
            "full",
            2.0,
        ),
        role(
            "critic-qa",
            "Critic QA",
            "shared",
            None,
            &["playwright"],
            "readonly",
            1.5,
        ),
        role(
            "storyteller",
            "Storyteller",
            "game",
            Some(Game),
            &[],
            "creative",
            1.5,
        ),
        role(
            "artist-2d",
            "2D Artist",
            "game",
            Some(Game),
            &["image-gen", "comfyui", "pixellab"],
            "creative",
            3.0,
        ),
        role(
            "artist-3d",
            "3D Artist",
            "game",
            Some(Game),
            &[],
            "creative",
            5.0,
        ),
        role(
            "tech-artist-3d",
            "Tech Artist 3D",
            "game",
            Some(Game),
            &[],
            "creative",
            2.0,
        ),
        role(
            "animator",
            "Animator",
            "game",
            Some(Game),
            &[],
            "creative",
            2.0,
        ),
        role(
            "gfx-vfx",
            "GFX & VFX",
            "game",
            Some(Game),
            &[],
            "creative",
            2.0,
        ),
        role(
            "audio-designer",
            "Audio Designer",
            "game",
            Some(Game),
            &["kokoro", "elevenlabs", "stable-audio"],
            "creative",
            2.0,
        ),
        role(
            "level-designer",
            "Level Designer",
            "game",
            Some(Game),
            &[],
            "creative",
            1.5,
        ),
        role(
            "ui-designer",
            "HUD Designer",
            "game",
            Some(Game),
            &["image-gen"],
            "creative",
            1.5,
        ),
        role(
            "physics-engineer",
            "Physics Engineer",
            "game",
            Some(Game),
            &[],
            "full",
            1.5,
        ),
        role(
            "gameplay-coder",
            "Gameplay Coder",
            "game",
            Some(Game),
            &[],
            "full",
            2.5,
        ),
        role(
            "screenwriter",
            "Screenwriter",
            "video",
            Some(Video),
            &[],
            "creative",
            1.5,
        ),
        role(
            "storyboard-artist",
            "Storyboard Artist",
            "video",
            Some(Video),
            &["image-gen", "comfyui"],
            "creative",
            3.0,
        ),
        role(
            "video-director",
            "Video Director",
            "video",
            Some(Video),
            &["wan", "ltx-video", "veo", "runway", "kling", "luma"],
            "creative",
            10.0,
        ),
        role(
            "video-editor",
            "Video Editor",
            "video",
            Some(Video),
            &["whisper"],
            "creative",
            2.0,
        ),
        role(
            "motion-designer",
            "Motion Designer",
            "motion",
            Some(Motion),
            &["image-gen"],
            "creative",
            2.5,
        ),
        role(
            "colorist",
            "Colorist",
            "video",
            Some(Video),
            &[],
            "creative",
            1.5,
        ),
        role(
            "composer",
            "Composer",
            "audio",
            Some(Audio),
            &["ace-step", "stable-audio", "suno"],
            "creative",
            3.0,
        ),
        role(
            "foley-artist",
            "Foley Artist",
            "audio",
            Some(Audio),
            &["elevenlabs", "stable-audio"],
            "creative",
            2.0,
        ),
        role(
            "voice-director",
            "Voice Director",
            "audio",
            Some(Audio),
            &["kokoro", "chatterbox", "elevenlabs", "cartesia"],
            "creative",
            3.0,
        ),
        role(
            "mixing-engineer",
            "Mixing Engineer",
            "audio",
            Some(Audio),
            &[],
            "creative",
            1.5,
        ),
        role(
            "podcast-editor",
            "Podcast Editor",
            "audio",
            Some(Audio),
            &["whisper"],
            "creative",
            1.5,
        ),
        role(
            "brand-strategist",
            "Brand Strategist",
            "design",
            Some(Design),
            &[],
            "creative",
            1.5,
        ),
        role(
            "ui-ux-designer",
            "UI/UX Designer",
            "design",
            Some(Design),
            &["penpot", "figma"],
            "creative",
            2.0,
        ),
        role(
            "illustrator",
            "Illustrator",
            "design",
            Some(Design),
            &["image-gen", "comfyui"],
            "creative",
            3.0,
        ),
        role(
            "icon-smith",
            "Icon Smith",
            "design",
            Some(Design),
            &["image-gen"],
            "creative",
            1.5,
        ),
        role(
            "accessibility-auditor",
            "A11y Auditor",
            "design",
            Some(Design),
            &["playwright"],
            "readonly",
            1.0,
        ),
        role(
            "design-coder",
            "Design Coder",
            "design",
            Some(Design),
            &["playwright"],
            "full",
            2.5,
        ),
        role(
            "dev",
            "Dev",
            "dev",
            Some(Dev),
            &["context7", "playwright"],
            "full",
            4.0,
        ),
        role(
            "api-architect",
            "API & Data Architect",
            "dev",
            Some(Dev),
            &["context7"],
            "full",
            2.5,
        ),
        role(
            "frontend-engineer",
            "Frontend Engineer",
            "dev",
            Some(Dev),
            &["context7", "playwright"],
            "full",
            3.5,
        ),
        role(
            "backend-engineer",
            "Backend Engineer",
            "dev",
            Some(Dev),
            &["context7"],
            "full",
            3.5,
        ),
        role(
            "devops-release",
            "DevOps & Release",
            "dev",
            Some(Dev),
            &["context7"],
            "full",
            2.0,
        ),
        role(
            "prompt-architect",
            "Prompt Architect",
            "dev",
            Some(Dev),
            &["context7"],
            "creative",
            2.0,
        ),
        role(
            "eval-engineer",
            "Eval Engineer",
            "dev",
            Some(Dev),
            &["context7"],
            "full",
            4.0,
        ),
        role(
            "workflow-builder",
            "Workflow Builder",
            "dev",
            Some(Dev),
            &["context7"],
            "full",
            2.5,
        ),
        role(
            "mcp-engineer",
            "MCP Engineer",
            "dev",
            Some(Dev),
            &["context7"],
            "full",
            2.0,
        ),
        role(
            "red-teamer",
            "Red Teamer",
            "dev",
            Some(Dev),
            &[],
            "readonly",
            2.0,
        ),
        role(
            "product-stager",
            "Product Stager",
            "extended",
            Some(Spatial3d),
            &[],
            "creative",
            4.0,
        ),
        role(
            "comic-letterer",
            "Comic Letterer",
            "extended",
            Some(ComicStory),
            &["image-gen", "comfyui"],
            "creative",
            3.0,
        ),
        role(
            "curriculum-designer",
            "Curriculum Designer",
            "extended",
            Some(CourseDocs),
            &["kokoro", "elevenlabs"],
            "creative",
            2.5,
        ),
        role(
            "architect",
            "Architect",
            "aec",
            Some(Architecture),
            &["bonsai", "freecad", "speckle"],
            "creative",
            3.0,
        ),
        role(
            "bim-coordinator",
            "BIM Coordinator",
            "aec",
            Some(Architecture),
            &["bonsai", "speckle"],
            "full",
            2.5,
        ),
        role(
            "structural-engineer",
            "Structural Engineer",
            "aec",
            Some(Civil),
            &["freecad", "speckle"],
            "full",
            3.0,
        ),
        role(
            "civil-site-engineer",
            "Civil & Site Engineer",
            "aec",
            Some(Civil),
            &["qgis", "freecad"],
            "full",
            3.0,
        ),
        role(
            "quantity-surveyor",
            "Quantity Surveyor",
            "aec",
            Some(Architecture),
            &["speckle"],
            "creative",
            2.0,
        ),
        role(
            "code-reviewer",
            "Code & Compliance Reviewer",
            "aec",
            Some(Architecture),
            &[],
            "readonly",
            2.0,
        ),
        role(
            "schematic-engineer",
            "Schematic Engineer",
            "eda",
            Some(Eda),
            &["kicad", "ngspice"],
            "creative",
            2.5,
        ),
        role(
            "pcb-layout-engineer",
            "PCB Layout Engineer",
            "eda",
            Some(Eda),
            &["kicad", "freerouting"],
            "full",
            3.0,
        ),
        role(
            "signal-integrity-engineer",
            "Signal Integrity Engineer",
            "eda",
            Some(Eda),
            &["ngspice"],
            "full",
            2.5,
        ),
        role(
            "drc-reviewer",
            "DRC & DFM Reviewer",
            "eda",
            Some(Eda),
            &[],
            "readonly",
            2.0,
        ),
        role(
            "rtl-architect",
            "RTL Architect",
            "hdl",
            Some(Hdl),
            &["verilator", "yosys"],
            "full",
            3.0,
        ),
        role(
            "verification-engineer",
            "Verification Engineer",
            "hdl",
            Some(Hdl),
            &["verilator"],
            "full",
            2.5,
        ),
        role(
            "physical-design-engineer",
            "Physical Design Engineer",
            "hdl",
            Some(Hdl),
            &["openlane", "klayout", "yosys"],
            "full",
            3.0,
        ),
        role(
            "signoff-reviewer",
            "Signoff Reviewer",
            "hdl",
            Some(Hdl),
            &[],
            "readonly",
            2.0,
        ),
    ]
}

pub fn roles_for_modules(modules: &[StudioModuleId]) -> Vec<StudioWorkerRoleSpec> {
    let has_aec = modules.contains(&StudioModuleId::Architecture)
        || modules.contains(&StudioModuleId::Civil);
    built_in_worker_roles()
        .into_iter()
        .filter(|spec| {
            if matches!(spec.role_id.as_str(), "quantity-surveyor" | "code-reviewer") {
                return has_aec;
            }
            match spec.required_module {
                None => true,
                Some(required) => modules.contains(&required),
            }
        })
        .collect()
}

pub fn find_worker_role(role_id: &str) -> Option<StudioWorkerRoleSpec> {
    let needle = role_id.trim().to_ascii_lowercase();
    built_in_worker_roles()
        .into_iter()
        .find(|spec| spec.role_id == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_specialist_roles_by_enabled_modules() {
        let game = roles_for_modules(&[StudioModuleId::Game]);
        assert!(game.iter().any(|r| r.role_id == "director"));
        assert!(game.iter().any(|r| r.role_id == "product-manager"));
        assert!(game.iter().any(|r| r.role_id == "artist-2d"));
        assert!(!game.iter().any(|r| r.role_id == "eval-engineer"));
        for dev_role in [
            "api-architect",
            "frontend-engineer",
            "backend-engineer",
            "devops-release",
        ] {
            assert!(
                !game.iter().any(|r| r.role_id == dev_role),
                "{dev_role} should not appear in Game-only projects"
            );
        }

        let dev_only = roles_for_modules(&[StudioModuleId::Dev]);
        for dev_role in [
            "dev",
            "api-architect",
            "frontend-engineer",
            "backend-engineer",
            "devops-release",
        ] {
            assert!(
                dev_only.iter().any(|r| r.role_id == dev_role),
                "missing {dev_role} in Dev projects"
            );
        }

        let hybrid = roles_for_modules(&[StudioModuleId::Game, StudioModuleId::Dev]);
        assert!(hybrid.iter().any(|r| r.role_id == "artist-2d"));
        assert!(hybrid.iter().any(|r| r.role_id == "dev"));
        assert!(hybrid.iter().any(|r| r.role_id == "eval-engineer"));
        assert_eq!(
            find_worker_role("critic-qa").unwrap().default_tool_profile,
            "readonly"
        );
        assert_eq!(
            find_worker_role("critic-qa").unwrap().default_mcps,
            vec!["playwright"]
        );
        for id in [
            "director",
            "product-manager",
            "artist-2d",
            "dev",
            "critic-qa",
        ] {
            assert_eq!(
                find_worker_role(id).unwrap().default_approval_mode,
                "auto",
                "expected auto default for {id}"
            );
        }
        for spec in built_in_worker_roles() {
            assert!(
                !spec.summary.trim().is_empty(),
                "missing summary for role {}",
                spec.role_id
            );
        }

        let arch_only = roles_for_modules(&[StudioModuleId::Architecture]);
        for id in [
            "architect",
            "bim-coordinator",
            "quantity-surveyor",
            "code-reviewer",
        ] {
            assert!(
                arch_only.iter().any(|r| r.role_id == id),
                "missing {id} in Architecture-only project"
            );
        }
        assert!(
            !arch_only
                .iter()
                .any(|r| r.role_id == "structural-engineer")
        );

        let civil_only = roles_for_modules(&[StudioModuleId::Civil]);
        for id in [
            "structural-engineer",
            "civil-site-engineer",
            "quantity-surveyor",
            "code-reviewer",
        ] {
            assert!(
                civil_only.iter().any(|r| r.role_id == id),
                "missing {id} in Civil-only project"
            );
        }
        assert!(!civil_only.iter().any(|r| r.role_id == "architect"));

        let aec_both = roles_for_modules(&[StudioModuleId::Architecture, StudioModuleId::Civil]);
        assert_eq!(
            aec_both
                .iter()
                .filter(|r| r.role_id == "quantity-surveyor")
                .count(),
            1
        );
        assert_eq!(
            aec_both
                .iter()
                .filter(|r| r.role_id == "code-reviewer")
                .count(),
            1
        );
        assert_eq!(
            find_worker_role("code-reviewer").unwrap().default_tool_profile,
            "readonly"
        );

        let eda_only = roles_for_modules(&[StudioModuleId::Eda]);
        for id in [
            "schematic-engineer",
            "pcb-layout-engineer",
            "signal-integrity-engineer",
            "drc-reviewer",
        ] {
            assert!(eda_only.iter().any(|r| r.role_id == id), "missing {id}");
        }
        assert_eq!(
            find_worker_role("drc-reviewer").unwrap().default_tool_profile,
            "readonly"
        );

        let hdl_only = roles_for_modules(&[StudioModuleId::Hdl]);
        for id in [
            "rtl-architect",
            "verification-engineer",
            "physical-design-engineer",
            "signoff-reviewer",
        ] {
            assert!(hdl_only.iter().any(|r| r.role_id == id), "missing {id}");
        }
        assert_eq!(
            find_worker_role("signoff-reviewer")
                .unwrap()
                .default_tool_profile,
            "readonly"
        );
    }
}
