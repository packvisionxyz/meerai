use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use meerai_common::definitions::{DefinitionSource, SkillDefinition, token_estimate};
use meerai_store::StudioModule;
use meerai_studio_core::kernel::{STUDIO_MANIFEST_REL_PATH, parse_manifest};

use crate::engine::module_to_id;
use meerai_studio_core::kernel::StudioModuleId;

const BUILTIN_ROOT: &str = "<builtin>";

const WORLD_DIRECTION_SKILL: &str = include_str!("../skills/studio-world-direction/SKILL.md");
const WORLD_DIRECTION_PRESETS: &str = include_str!("../skills/studio-world-direction/presets.md");
const WORLD_DIRECTION_SCORECARD: &str =
    include_str!("../skills/studio-world-direction/visual-scorecard.md");
const WORLD_DIRECTION_VOCABULARY: &str =
    include_str!("../skills/studio-world-direction/visual-vocabulary.md");

const SHADER_CRAFT_SKILL: &str = include_str!("../skills/studio-shader-craft/SKILL.md");
const SHADER_CRAFT_TERMINOLOGY: &str = include_str!("../skills/studio-shader-craft/terminology.md");
const SHADER_CRAFT_BUDGETS: &str = include_str!("../skills/studio-shader-craft/vfx-budgets.md");
const SHADER_CRAFT_RECIPES: &str = include_str!("../skills/studio-shader-craft/vfx-recipes.md");

const CINEMATIC_THREEJS_SKILL: &str = include_str!("../skills/studio-cinematic-threejs/SKILL.md");
const CINEMATIC_THREEJS_POST: &str =
    include_str!("../skills/studio-cinematic-threejs/post-chain-and-shots.md");
const CINEMATIC_THREEJS_BUGS: &str =
    include_str!("../skills/studio-cinematic-threejs/bug-catalogue-and-materials.md");

const PIXEL_LIGHTING_SKILL: &str = include_str!("../skills/studio-pixel-lighting/SKILL.md");
const PIXEL_LIGHTING_DIAGNOSTICS: &str =
    include_str!("../skills/studio-pixel-lighting/diagnostics.md");

const EXPLAINER_VIDEO_SKILL: &str = include_str!("../skills/studio-explainer-video/SKILL.md");
const EXPLAINER_VIDEO_TEMPLATES: &str =
    include_str!("../skills/studio-explainer-video/templates-and-qa.md");

const GAME_DESIGN_SKILL: &str = include_str!("../skills/studio-game-design/SKILL.md");
const GAME_DESIGN_BIBLE: &str =
    include_str!("../skills/studio-game-design/design-bible-and-slice.md");
const GAME_DESIGN_ENCOUNTERS: &str =
    include_str!("../skills/studio-game-design/encounters-loot-onboarding.md");

const GAMEPLAY_SYSTEMS_SKILL: &str = include_str!("../skills/studio-gameplay-systems/SKILL.md");
const GAMEPLAY_SYSTEMS_CONTROLS: &str =
    include_str!("../skills/studio-gameplay-systems/systems-and-controls.md");
const GAMEPLAY_SYSTEMS_RUBRIC: &str =
    include_str!("../skills/studio-gameplay-systems/playtest-rubric.md");

const MODELING_3D_SKILL: &str = include_str!("../skills/studio-3d-modeling/SKILL.md");
const MODELING_3D_DETAIL: &str = include_str!("../skills/studio-3d-modeling/detail-and-props.md");
const MODELING_3D_TOPOLOGY: &str = include_str!("../skills/studio-3d-modeling/topology-and-pbr.md");
const MODELING_3D_BLENDER: &str =
    include_str!("../skills/studio-3d-modeling/blender-bpy-bridge.md");

const SPRITES_2D_SKILL: &str = include_str!("../skills/studio-2d-sprites/SKILL.md");
const SPRITES_2D_KEYING: &str =
    include_str!("../skills/studio-2d-sprites/keying-and-pixel-recovery.md");
const SPRITES_2D_ANIM: &str = include_str!("../skills/studio-2d-sprites/animation-and-timing.md");
const SPRITES_2D_MAPS: &str =
    include_str!("../skills/studio-2d-sprites/maps-tiles-and-parallax.md");

const ASSET_GEN_SKILL: &str = include_str!("../skills/studio-asset-generation/SKILL.md");
const ASSET_GEN_PIPELINES: &str =
    include_str!("../skills/studio-asset-generation/media-post-pipelines.md");

const PHYSICS_SIM_SKILL: &str = include_str!("../skills/studio-physics-sim/SKILL.md");
const PHYSICS_SIM_RAPIER: &str = include_str!("../skills/studio-physics-sim/rapier-patterns.md");

const CHAR_ANIM_SKILL: &str = include_str!("../skills/studio-character-animation/SKILL.md");
const CHAR_ANIM_RIGGING: &str =
    include_str!("../skills/studio-character-animation/rigging-and-blending.md");

const MOTION_GFX_SKILL: &str = include_str!("../skills/studio-motion-graphics/SKILL.md");
const MOTION_GFX_CURVES: &str =
    include_str!("../skills/studio-motion-graphics/choreography-and-curves.md");

const PATH_TRACING_SKILL: &str = include_str!("../skills/studio-path-tracing/SKILL.md");
const PATH_TRACING_SETUP: &str = include_str!("../skills/studio-path-tracing/pathtracer-setup.md");

const VIDEO_EDITING_SKILL: &str = include_str!("../skills/studio-video-editing/SKILL.md");
const VIDEO_EDITING_FFMPEG: &str = include_str!("../skills/studio-video-editing/ffmpeg-recipes.md");

const SOUND_MIXING_SKILL: &str = include_str!("../skills/studio-sound-mixing/SKILL.md");
const SOUND_MIXING_TARGETS: &str =
    include_str!("../skills/studio-sound-mixing/mix-and-dsp-targets.md");

const GAME_UI_SKILL: &str = include_str!("../skills/studio-game-ui/SKILL.md");
const GAME_UI_LAYOUTS: &str = include_str!("../skills/studio-game-ui/hud-and-touch-layouts.md");

const DEBUG_PROFILER_SKILL: &str = include_str!("../skills/studio-3d-debug-profiler/SKILL.md");
const DEBUG_PROFILER_DIAG: &str =
    include_str!("../skills/studio-3d-debug-profiler/diagnostics-and-budgets.md");

const FRONTEND_WEB_SKILL: &str = include_str!("../skills/studio-frontend-web/SKILL.md");
const FRONTEND_WEB_ARCH: &str =
    include_str!("../skills/studio-frontend-web/architecture-and-checks.md");

const BACKEND_API_SKILL: &str = include_str!("../skills/studio-backend-api/SKILL.md");
const BACKEND_API_CONTRACTS: &str =
    include_str!("../skills/studio-backend-api/contracts-and-reliability.md");

const ARCH_BIM_SKILL: &str = include_str!("../skills/studio-architecture-bim/SKILL.md");
const ARCH_BIM_CONV: &str = include_str!("../skills/studio-architecture-bim/ifc-and-drawings.md");

const CIVIL_ENG_SKILL: &str = include_str!("../skills/studio-civil-engineering/SKILL.md");
const CIVIL_ENG_CALCS: &str =
    include_str!("../skills/studio-civil-engineering/site-and-structural-calcs.md");

const HOME_DESIGN_SKILL: &str = include_str!("../skills/studio-home-design/SKILL.md");
const HOME_DESIGN_ERGO: &str =
    include_str!("../skills/studio-home-design/residential-ergonomics.md");

const INTERIOR_DESIGN_SKILL: &str = include_str!("../skills/studio-interior-design/SKILL.md");
const INTERIOR_DESIGN_LIGHTING: &str =
    include_str!("../skills/studio-interior-design/lighting-and-ffe.md");

const PCB_ELEC_SKILL: &str = include_str!("../skills/studio-pcb-electronics/SKILL.md");
const PCB_ELEC_DFM: &str = include_str!("../skills/studio-pcb-electronics/schematic-pcb-dfm.md");

const IC_RTL_SKILL: &str = include_str!("../skills/studio-ic-rtl-design/SKILL.md");
const IC_RTL_SIGNOFF: &str =
    include_str!("../skills/studio-ic-rtl-design/rtl-verification-and-signoff.md");

const SKILL_PACK_SCOPE: &[(&str, &[&str])] = &[
    ("studio-home-design", &["home_design"]),
    ("studio-interior-design", &["interior_design"]),
];

fn skill_matches_pack(skill_id: &str, pack_id: Option<&str>) -> bool {
    let Some((_, allowed_packs)) = SKILL_PACK_SCOPE.iter().find(|(id, _)| *id == skill_id) else {
        return true;
    };
    match pack_id {
        Some(pid) => allowed_packs.contains(&pid),
        None => false,
    }
}

const QA_RELEASE_SKILL: &str = include_str!("../skills/studio-qa-release/SKILL.md");
const QA_RELEASE_AUDIT: &str = include_str!("../skills/studio-qa-release/code-audit-checklist.md");
const QA_RELEASE_METRICS: &str =
    include_str!("../skills/studio-qa-release/release-gates-and-metrics.md");

struct BuiltinStudioSkillSpec {
    id: &'static str,
    description: &'static str,
    modules: &'static [StudioModuleId],
    body: &'static str,
    files: &'static [(&'static str, &'static str)],
}

const STUDIO_SKILL_SPECS: &[BuiltinStudioSkillSpec] = &[
    BuiltinStudioSkillSpec {
        id: "studio-world-direction",
        description: "Four-phase 3D world direction, lighting presets, 10-point scorecard, LOD/instancing, and visual QA.",
        modules: &[StudioModuleId::Game, StudioModuleId::Spatial3d],
        body: WORLD_DIRECTION_SKILL,
        files: &[
            ("presets.md", WORLD_DIRECTION_PRESETS),
            ("visual-scorecard.md", WORLD_DIRECTION_SCORECARD),
            ("visual-vocabulary.md", WORLD_DIRECTION_VOCABULARY),
        ],
    },
    BuiltinStudioSkillSpec {
        id: "studio-shader-craft",
        description: "WebGPU TSL/WGSL/GLSL shader craft, procedural VFX recipes, budgets, water, and terminology atlas.",
        modules: &[
            StudioModuleId::Game,
            StudioModuleId::Spatial3d,
            StudioModuleId::Video,
            StudioModuleId::Motion,
        ],
        body: SHADER_CRAFT_SKILL,
        files: &[
            ("terminology.md", SHADER_CRAFT_TERMINOLOGY),
            ("vfx-budgets.md", SHADER_CRAFT_BUDGETS),
            ("vfx-recipes.md", SHADER_CRAFT_RECIPES),
        ],
    },
    BuiltinStudioSkillSpec {
        id: "studio-cinematic-threejs",
        description: "Look briefs, film post-chain, weathered PBR, volumetric clouds, shot lists, and WebGL bug catalogue.",
        modules: &[
            StudioModuleId::Game,
            StudioModuleId::Video,
            StudioModuleId::Motion,
            StudioModuleId::Spatial3d,
        ],
        body: CINEMATIC_THREEJS_SKILL,
        files: &[
            ("post-chain-and-shots.md", CINEMATIC_THREEJS_POST),
            ("bug-catalogue-and-materials.md", CINEMATIC_THREEJS_BUGS),
        ],
    },
    BuiltinStudioSkillSpec {
        id: "studio-pixel-lighting",
        description: "Procedural lit 2D pixel art with depth planes, deferred lighting, palette snapping, and loop checks.",
        modules: &[StudioModuleId::Game, StudioModuleId::Design],
        body: PIXEL_LIGHTING_SKILL,
        files: &[("diagnostics.md", PIXEL_LIGHTING_DIAGNOSTICS)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-explainer-video",
        description: "Code-driven explainer videos with audio-first timing, deterministic scenes, captions, and QA gates.",
        modules: &[
            StudioModuleId::Video,
            StudioModuleId::Motion,
            StudioModuleId::CourseDocs,
        ],
        body: EXPLAINER_VIDEO_SKILL,
        files: &[("templates-and-qa.md", EXPLAINER_VIDEO_TEMPLATES)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-game-design",
        description: "Game concepts, design bibles, vertical slices, readable levels, encounters, loot, and onboarding.",
        modules: &[StudioModuleId::Game],
        body: GAME_DESIGN_SKILL,
        files: &[
            ("design-bible-and-slice.md", GAME_DESIGN_BIBLE),
            ("encounters-loot-onboarding.md", GAME_DESIGN_ENCOUNTERS),
        ],
    },
    BuiltinStudioSkillSpec {
        id: "studio-gameplay-systems",
        description: "Fixed-step loops, clocks, controls, movement, game feel, saves, co-op, and playtest hooks.",
        modules: &[StudioModuleId::Game],
        body: GAMEPLAY_SYSTEMS_SKILL,
        files: &[
            ("systems-and-controls.md", GAMEPLAY_SYSTEMS_CONTROLS),
            ("playtest-rubric.md", GAMEPLAY_SYSTEMS_RUBRIC),
        ],
    },
    BuiltinStudioSkillSpec {
        id: "studio-3d-modeling",
        description: "Procedural Three.js/GLTF modeling, topology, LOD/UV budgets, PBR ranges, and optional Blender bpy.",
        modules: &[StudioModuleId::Game, StudioModuleId::Spatial3d],
        body: MODELING_3D_SKILL,
        files: &[
            ("detail-and-props.md", MODELING_3D_DETAIL),
            ("topology-and-pbr.md", MODELING_3D_TOPOLOGY),
            ("blender-bpy-bridge.md", MODELING_3D_BLENDER),
        ],
    },
    BuiltinStudioSkillSpec {
        id: "studio-2d-sprites",
        description: "2D sprite sheets, video-to-sprite sets, chroma keying, pixel recovery, tilemaps, parallax, and atlas packing.",
        modules: &[
            StudioModuleId::Game,
            StudioModuleId::Design,
            StudioModuleId::Motion,
        ],
        body: SPRITES_2D_SKILL,
        files: &[
            ("keying-and-pixel-recovery.md", SPRITES_2D_KEYING),
            ("animation-and-timing.md", SPRITES_2D_ANIM),
            ("maps-tiles-and-parallax.md", SPRITES_2D_MAPS),
        ],
    },
    BuiltinStudioSkillSpec {
        id: "studio-asset-generation",
        description: "Generate and post-process images, themeable SVG icons, SFX/BGM, TTS, video plates, and 3D meshes.",
        modules: &[
            StudioModuleId::Game,
            StudioModuleId::Spatial3d,
            StudioModuleId::Design,
            StudioModuleId::Video,
            StudioModuleId::Audio,
        ],
        body: ASSET_GEN_SKILL,
        files: &[("media-post-pipelines.md", ASSET_GEN_PIPELINES)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-physics-sim",
        description: "Deterministic Rapier 3D/2D and .physics.json rigid bodies, CCD, collision masks, joints, and raycasts.",
        modules: &[StudioModuleId::Game, StudioModuleId::Spatial3d],
        body: PHYSICS_SIM_SKILL,
        files: &[("rapier-patterns.md", PHYSICS_SIM_RAPIER)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-character-animation",
        description: "GLTF skeletal AnimationMixer blending, morph targets, IK, root motion, and clean-room Spine 4.2.",
        modules: &[
            StudioModuleId::Game,
            StudioModuleId::Spatial3d,
            StudioModuleId::Video,
        ],
        body: CHAR_ANIM_SKILL,
        files: &[("rigging-and-blending.md", CHAR_ANIM_RIGGING)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-motion-graphics",
        description: "Spring and bezier motion design, Motion Canvas/Remotion scenes, dotLottie v2, and aspect reframing.",
        modules: &[
            StudioModuleId::Motion,
            StudioModuleId::Video,
            StudioModuleId::Design,
        ],
        body: MOTION_GFX_SKILL,
        files: &[("choreography-and-curves.md", MOTION_GFX_CURVES)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-path-tracing",
        description: "Progressive WebGPU/WebGL2 path tracing, three-gpu-pathtracer BVH workers, denoising, and Cycles MCP.",
        modules: &[
            StudioModuleId::Spatial3d,
            StudioModuleId::Game,
            StudioModuleId::Video,
        ],
        body: PATH_TRACING_SKILL,
        files: &[("pathtracer-setup.md", PATH_TRACING_SETUP)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-video-editing",
        description: "Timeline/.otio assembly, .cube LUT grading, captions, silence cuts, and opt-in ffmpeg mastering.",
        modules: &[
            StudioModuleId::Video,
            StudioModuleId::Motion,
            StudioModuleId::CourseDocs,
        ],
        body: VIDEO_EDITING_SKILL,
        files: &[("ffmpeg-recipes.md", VIDEO_EDITING_FFMPEG)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-sound-mixing",
        description: "Measurement-first .daw.json mixing, K-weighted LUFS, 3-band EQ, limiter, stems, and Foley recipes.",
        modules: &[
            StudioModuleId::Audio,
            StudioModuleId::Video,
            StudioModuleId::Game,
        ],
        body: SOUND_MIXING_SKILL,
        files: &[("mix-and-dsp-targets.md", SOUND_MIXING_TARGETS)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-game-ui",
        description: "Responsive game HUDs, overlays, mobile touch ergonomics, text-fit rules, and zero-HTML Canvas UI.",
        modules: &[StudioModuleId::Game, StudioModuleId::Design],
        body: GAME_UI_SKILL,
        files: &[("hud-and-touch-layouts.md", GAME_UI_LAYOUTS)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-frontend-web",
        description: "Stack-agnostic web UI craft, DTCG tokens, states, a11y, XSS guards, and browser probe E2E checks.",
        modules: &[StudioModuleId::Dev, StudioModuleId::Design],
        body: FRONTEND_WEB_SKILL,
        files: &[("architecture-and-checks.md", FRONTEND_WEB_ARCH)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-backend-api",
        description: "Contract-first APIs, migrations, auth/RBAC, idempotency, error envelopes, and integration tests.",
        modules: &[StudioModuleId::Dev],
        body: BACKEND_API_SKILL,
        files: &[("contracts-and-reliability.md", BACKEND_API_CONTRACTS)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-3d-debug-profiler",
        description: "Three.js blank-canvas triage, HDR NaN guards, DPR resize fixes, memory audits, and draw-call budgets.",
        modules: &[StudioModuleId::Game, StudioModuleId::Spatial3d],
        body: DEBUG_PROFILER_SKILL,
        files: &[("diagnostics-and-budgets.md", DEBUG_PROFILER_DIAG)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-architecture-bim",
        description: "IFC4 hierarchy, DXF layers, units, BOQ takeoffs, and architect review gates.",
        modules: &[StudioModuleId::Architecture],
        body: ARCH_BIM_SKILL,
        files: &[("ifc-and-drawings.md", ARCH_BIM_CONV)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-civil-engineering",
        description: "GeoJSON site data, structural .calc.json checks, BOQ takeoffs, and PE gates.",
        modules: &[StudioModuleId::Civil],
        body: CIVIL_ENG_SKILL,
        files: &[("site-and-structural-calcs.md", CIVIL_ENG_CALCS)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-home-design",
        description: "Residential plans, Neufert/NKBA clearances, massing, and renovation BOQ checks.",
        modules: &[StudioModuleId::Architecture],
        body: HOME_DESIGN_SKILL,
        files: &[("residential-ergonomics.md", HOME_DESIGN_ERGO)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-interior-design",
        description: "Room ergonomics, DTCG palettes, CCT/CRI lighting, and FF&E schedule craft.",
        modules: &[StudioModuleId::Architecture, StudioModuleId::Design],
        body: INTERIOR_DESIGN_SKILL,
        files: &[("lighting-and-ffe.md", INTERIOR_DESIGN_LIGHTING)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-pcb-electronics",
        description: "KiCad ERC/DRC gates, differential pairs, decoupling, DFM, Gerber, and BOM checks.",
        modules: &[StudioModuleId::Eda],
        body: PCB_ELEC_SKILL,
        files: &[("schematic-pcb-dfm.md", PCB_ELEC_DFM)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-ic-rtl-design",
        description: "Synthesizable SV/Verilog, CDC safety, Verilator/Yosys lint, SDC, VCD, and signoff.",
        modules: &[StudioModuleId::Hdl],
        body: IC_RTL_SKILL,
        files: &[("rtl-verification-and-signoff.md", IC_RTL_SIGNOFF)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-qa-release",
        description: "Code audits, startup budgets, pixel entropy checks, bot playtests, and release verification gates.",
        modules: &[
            StudioModuleId::Game,
            StudioModuleId::Spatial3d,
            StudioModuleId::Dev,
        ],
        body: QA_RELEASE_SKILL,
        files: &[
            ("code-audit-checklist.md", QA_RELEASE_AUDIT),
            ("release-gates-and-metrics.md", QA_RELEASE_METRICS),
        ],
    },
];

fn build_skill(spec: &BuiltinStudioSkillSpec) -> SkillDefinition {
    let mut supporting_files = Vec::with_capacity(spec.files.len());
    let mut embedded_files = BTreeMap::new();
    for (name, content) in spec.files {
        supporting_files.push((*name).to_string());
        embedded_files.insert((*name).to_string(), (*content).to_string());
    }
    SkillDefinition {
        id: spec.id.to_string(),
        source: DefinitionSource::Builtin,
        description: Some(spec.description.to_string()),
        model_invocable: true,
        body: spec.body.to_string(),
        path: PathBuf::from(BUILTIN_ROOT).join(spec.id).join("SKILL.md"),
        directory: PathBuf::from(BUILTIN_ROOT).join(spec.id),
        token_estimate: token_estimate(spec.body),
        warnings: Vec::new(),
        supporting_files,
        embedded_files,
    }
}

pub fn builtin_studio_skills() -> Vec<SkillDefinition> {
    STUDIO_SKILL_SPECS.iter().map(build_skill).collect()
}

pub fn builtin_studio_skills_for_modules(modules: &[StudioModule]) -> Vec<SkillDefinition> {
    let active: Vec<StudioModuleId> = modules.iter().copied().map(module_to_id).collect();
    builtin_studio_skills_for_module_ids(&active)
}

pub(crate) fn builtin_studio_skills_for_module_ids(
    modules: &[StudioModuleId],
) -> Vec<SkillDefinition> {
    builtin_studio_skills_for_pack_and_modules(None, modules)
}

pub(crate) fn builtin_studio_skills_for_pack_and_modules(
    pack_id: Option<&str>,
    modules: &[StudioModuleId],
) -> Vec<SkillDefinition> {
    STUDIO_SKILL_SPECS
        .iter()
        .filter(|spec| {
            let module_ok =
                modules.is_empty() || spec.modules.iter().any(|m| modules.contains(m));
            let pack_ok = modules.is_empty() || skill_matches_pack(spec.id, pack_id);
            module_ok && pack_ok
        })
        .map(build_skill)
        .collect()
}

pub fn merge_builtin_studio_skills(skills: &mut Vec<SkillDefinition>, modules: &[StudioModule]) {
    let active: Vec<StudioModuleId> = modules.iter().copied().map(module_to_id).collect();
    merge_builtin_studio_skills_by_pack_and_ids(skills, None, &active);
}

pub fn merge_builtin_studio_skills_for_pack(
    skills: &mut Vec<SkillDefinition>,
    pack_id: Option<&str>,
    modules: &[StudioModule],
) {
    let active: Vec<StudioModuleId> = modules.iter().copied().map(module_to_id).collect();
    merge_builtin_studio_skills_by_pack_and_ids(skills, pack_id, &active);
}

fn merge_builtin_studio_skills_by_pack_and_ids(
    skills: &mut Vec<SkillDefinition>,
    pack_id: Option<&str>,
    modules: &[StudioModuleId],
) {
    for skill in builtin_studio_skills_for_pack_and_modules(pack_id, modules) {
        if !skills.iter().any(|existing| existing.id == skill.id) {
            skills.push(skill);
        }
    }
    skills.sort_by(|a, b| a.id.cmp(&b.id));
}

pub fn merge_builtin_studio_skills_for_root(
    skills: &mut Vec<SkillDefinition>,
    project_root: &Path,
) {
    let manifest_path = project_root.join(STUDIO_MANIFEST_REL_PATH);
    let parsed = fs::read_to_string(&manifest_path)
        .ok()
        .and_then(|raw| parse_manifest(&raw).ok());
    let (pack_id, modules): (Option<String>, Vec<StudioModuleId>) = match parsed {
        Some(manifest) => (manifest.pack_id, manifest.modules),
        None => (None, Vec::new()),
    };
    merge_builtin_studio_skills_by_pack_and_ids(skills, pack_id.as_deref(), &modules);
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAX_EMBEDDED_BYTES: usize = 16 * 1024;
    const MAX_BODY_LINES: usize = 500;

    fn strip_code_spans(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut in_fence = false;
        for line in text.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                in_fence = !in_fence;
                continue;
            }
            if in_fence {
                continue;
            }
            let mut in_tick = false;
            for ch in line.chars() {
                if ch == '`' {
                    in_tick = !in_tick;
                } else if !in_tick {
                    out.push(ch);
                }
            }
            out.push('\n');
        }
        out
    }

    fn extract_local_md_links(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut rest = text;
        while let Some(idx) = rest.find("](") {
            let after = &rest[idx + 2..];
            let Some(end) = after.find(')') else {
                break;
            };
            let target = after[..end].trim();
            let path_part = target.split('#').next().unwrap_or("").trim();
            if path_part.ends_with(".md")
                && !path_part.contains("://")
                && !path_part.starts_with("http:")
                && !path_part.starts_with("https:")
            {
                let normalized = path_part.rsplit('/').next().unwrap_or(path_part);
                out.push(normalized.to_string());
            }
            rest = &after[end + 1..];
        }
        out
    }

    fn has_allcaps_emphasis(text: &str) -> Option<&'static str> {
        let keywords = [
            "CRITICAL",
            "IMPORTANT",
            "MANDATORY",
            "WARNING",
            "NEVER",
            "ALWAYS",
            "MUST",
            "DO NOT",
        ];
        for line in text.lines() {
            for kw in keywords {
                let mut search_from = 0;
                while let Some(rel) = line[search_from..].find(kw) {
                    let start = search_from + rel;
                    let end = start + kw.len();
                    let before_ok = start == 0
                        || !line.as_bytes()[start - 1].is_ascii_alphanumeric()
                            && line.as_bytes()[start - 1] != b'_';
                    let after_ok = end == line.len()
                        || !line.as_bytes()[end].is_ascii_alphanumeric()
                            && line.as_bytes()[end] != b'_';
                    if before_ok && after_ok {
                        let tail = &line[end..];
                        let mut scanned = 0usize;
                        for ch in tail.chars() {
                            if scanned > 30 || ch.is_ascii_lowercase() {
                                break;
                            }
                            if ch == ':' || ch == '!' {
                                return Some(kw);
                            }
                            scanned += ch.len_utf8();
                        }
                    }
                    search_from = end;
                }
            }
        }
        None
    }

    fn has_hardcoded_home_path(text: &str) -> bool {
        for prefix in ["/Users/", "/home/"] {
            let mut rest = text;
            while let Some(idx) = rest.find(prefix) {
                let after = &rest[idx + prefix.len()..];
                if let Some(slash) = after.find('/') {
                    let seg = &after[..slash];
                    if !seg.is_empty()
                        && seg
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
                    {
                        return true;
                    }
                }
                rest = after;
            }
        }
        false
    }

    fn has_unguarded_approval_gate(lower: &str) -> Option<&'static str> {
        let phrases = [
            "confirm before",
            "confirm with the user before",
            "offer to",
            "ask the user",
            "wait for approval",
            "wait for confirmation",
            "keep or edit?",
        ];
        let negations = [
            "not ",
            "never ",
            "don't ",
            "do not ",
            "no need to ",
            "without ",
            "instead of ",
            "rather than ",
        ];
        for phrase in phrases {
            let mut search_from = 0;
            while let Some(rel) = lower[search_from..].find(phrase) {
                let start = search_from + rel;
                let prefix_start = start.saturating_sub(32);
                let before = &lower[prefix_start..start];
                let clause = before
                    .rsplit(['.', '!', '?', ';', '\n'])
                    .next()
                    .unwrap_or(before);
                let negated = negations.iter().any(|neg| clause.contains(neg));
                if !negated {
                    return Some(phrase);
                }
                search_from = start + phrase.len();
            }
        }
        None
    }

    fn has_unguarded_parallel_fanout(text: &str) -> bool {
        let lower = text.to_ascii_lowercase();
        if lower.contains("model") && lower.contains("cost") {
            return false;
        }
        for line in lower.lines() {
            if !(line.contains("parallel") && (line.contains("agent") || line.contains("subagent")))
            {
                continue;
            }
            for token in line.split(|c: char| !c.is_ascii_digit()) {
                if let Ok(n) = token.parse::<u32>()
                    && n >= 4
                {
                    return true;
                }
            }
        }
        false
    }

    fn find_prompt_antipattern(text: &str) -> Option<&'static str> {
        let cleaned = strip_code_spans(text);
        if let Some(kw) = has_allcaps_emphasis(&cleaned) {
            return Some(kw);
        }
        if has_hardcoded_home_path(&cleaned) {
            return Some("hardcoded-home-path");
        }
        if has_unguarded_parallel_fanout(&cleaned) {
            return Some("unguarded-parallel-fanout");
        }
        let lower = cleaned.to_ascii_lowercase();
        if let Some(phrase) = [
            "be maximally thorough",
            "be extremely thorough",
            "be very thorough",
            "be extra thorough",
            "be extra careful",
            "exhaustively",
            "leave no stone",
            "under no circumstances",
            "at all costs",
            "double-check",
            "double check",
            "triple-check",
            "triple check",
            "check your work",
            "re-verify",
            "reverify",
            "verify twice",
            "verify again",
            "think step-by-step",
            "think step by step",
            "chain-of-thought",
            "chain of thought",
            "ultrathink",
            "think harder",
            "think hard",
            "think carefully",
            "think deeply",
            "show your reasoning",
            "write out your reasoning",
            "explain your reasoning",
            "<scratchpad>",
            "<thinking>",
            "<brainstorm>",
            "in order to",
            "due to the fact that",
            "for the purpose of",
            "with respect to",
            "with regard to",
            "prior to",
            "subsequent to",
            "utilize",
            "methodology",
        ]
        .into_iter()
        .find(|&phrase| lower.contains(phrase))
        {
            return Some(phrase);
        }
        has_unguarded_approval_gate(&lower)
    }

    #[test]
    fn prompt_antipattern_scanner_catches_new_rules_and_allows_negated_guards() {
        assert_eq!(find_prompt_antipattern("CRITICAL! Do this."), Some("CRITICAL"));
        assert_eq!(find_prompt_antipattern("NEVER: skip checks."), Some("NEVER"));
        assert_eq!(
            find_prompt_antipattern("CRITICAL RULE: keep calm."),
            Some("CRITICAL")
        );
        assert_eq!(
            find_prompt_antipattern("See /Users/alice/project/foo.rs"),
            Some("hardcoded-home-path")
        );
        assert_eq!(
            find_prompt_antipattern("Spawn 4 parallel subagents for review."),
            Some("unguarded-parallel-fanout")
        );
        assert!(
            find_prompt_antipattern("Spawn 4 parallel subagents with explicit model and cost caps.")
                .is_none()
        );
        assert!(find_prompt_antipattern("Never ask the user to guess.").is_none());
        assert_eq!(
            find_prompt_antipattern("Please ask the user which color to pick."),
            Some("ask the user")
        );
        assert!(
            extract_local_md_links(&strip_code_spans("```md\n[ghost](ghost.md)\n```\n[real](real.md)"))
                == vec!["real.md"]
        );
    }

    #[test]
    fn all_builtin_studio_skills_fit_budget_and_embed_supporting_files() {
        let skills = builtin_studio_skills();
        assert_eq!(skills.len(), 27);
        for skill in &skills {
            assert_eq!(skill.source, DefinitionSource::Builtin);
            assert!(skill.model_invocable);
            let desc = skill.description.as_deref().unwrap();
            assert!(
                desc.len() <= 115,
                "{} description len {} > 115",
                skill.id,
                desc.len()
            );
            let sec_findings =
                meerai_studio_core::kernel::screen_skill_security(&skill.body);
            assert!(
                sec_findings.is_empty(),
                "{} tripped security screener: {sec_findings:?}",
                skill.id
            );
            for (name, content) in &skill.embedded_files {
                let file_sec = meerai_studio_core::kernel::screen_skill_security(content);
                assert!(
                    file_sec.is_empty(),
                    "{}/{} tripped security screener: {file_sec:?}",
                    skill.id,
                    name
                );
            }
            assert!(skill.body.len() <= MAX_EMBEDDED_BYTES);
            assert!(
                skill.body.starts_with("# Studio "),
                "{} must start with '# Studio '",
                skill.id
            );
            assert!(
                skill.body.ends_with('\n'),
                "{} SKILL.md must end with a trailing newline",
                skill.id
            );
            assert!(
                skill.body.contains("## Verification"),
                "{} missing '## Verification' section",
                skill.id
            );
            assert!(
                skill.body.contains("## References"),
                "{} missing '## References' section",
                skill.id
            );
            assert!(
                skill.body.lines().count() <= MAX_BODY_LINES,
                "{} body exceeds {MAX_BODY_LINES} lines",
                skill.id
            );
            assert!(
                find_prompt_antipattern(&skill.body).is_none(),
                "{} contains prompt anti-pattern {:?}",
                skill.id,
                find_prompt_antipattern(&skill.body)
            );
            for banned in ["npm ", "npx ", "pip ", "yarn ", "pnpm "] {
                assert!(
                    !skill.body.contains(banned),
                    "{} references '{banned}'; prefer Studio curated binaries (bun/uv/ffmpeg/rg/just)",
                    skill.id
                );
            }
            assert!(!skill.supporting_files.is_empty());
            let mut reachable = std::collections::BTreeSet::new();
            let mut queue = Vec::new();
            for link in extract_local_md_links(&strip_code_spans(&skill.body)) {
                assert!(
                    skill.embedded_files.contains_key(&link),
                    "{} has broken markdown link to '{link}'",
                    skill.id
                );
                if reachable.insert(link.clone()) {
                    queue.push(link);
                }
            }
            for name in &skill.supporting_files {
                let text = skill
                    .embedded_files
                    .get(name)
                    .unwrap_or_else(|| panic!("missing embedded file {name} in {}", skill.id));
                assert!(!text.trim().is_empty());
                assert!(text.len() <= MAX_EMBEDDED_BYTES);
                assert!(
                    text.ends_with('\n'),
                    "{}/{name} must end with a trailing newline",
                    skill.id
                );
                assert!(
                    find_prompt_antipattern(text).is_none(),
                    "{}/{name} contains prompt anti-pattern {:?}",
                    skill.id,
                    find_prompt_antipattern(text)
                );
                for banned in ["npm ", "npx ", "pip ", "yarn ", "pnpm "] {
                    assert!(
                        !text.contains(banned),
                        "{}/{name} references '{banned}'; prefer Studio curated binaries (bun/uv/ffmpeg/rg/just)",
                        skill.id
                    );
                }
            }
            while let Some(current) = queue.pop() {
                let text = &skill.embedded_files[&current];
                for link in extract_local_md_links(&strip_code_spans(text)) {
                    assert!(
                        skill.embedded_files.contains_key(&link),
                        "{}/{current} has broken markdown link to '{link}'",
                        skill.id
                    );
                    if reachable.insert(link.clone()) {
                        queue.push(link);
                    }
                }
            }
            for name in &skill.supporting_files {
                assert!(
                    reachable.contains(name),
                    "{} has unreachable supporting file '{name}' (must be linked via Markdown link)",
                    skill.id
                );
            }
        }
        for pack in meerai_studio_core::kernel::built_in_packs() {
            let active =
                builtin_studio_skills_for_pack_and_modules(Some(&pack.id), &pack.modules);
            let pack_index_bytes: usize = active
                .iter()
                .map(|s| {
                    format!(
                        "- {}: {}\n",
                        s.id,
                        s.description.as_deref().unwrap_or("")
                    )
                    .len()
                })
                .sum();
            assert!(
                pack_index_bytes < 4096,
                "pack '{}' active skill index {} bytes exceeds 4096 budget",
                pack.id,
                pack_index_bytes
            );
        }
    }

    #[test]
    fn filters_builtin_skills_by_module_and_respects_workspace_shadowing() {
        let game_ids: Vec<String> = builtin_studio_skills_for_modules(&[StudioModule::Game])
            .into_iter()
            .map(|s| s.id)
            .collect();
        assert_eq!(
            game_ids,
            vec![
                "studio-world-direction",
                "studio-shader-craft",
                "studio-cinematic-threejs",
                "studio-pixel-lighting",
                "studio-game-design",
                "studio-gameplay-systems",
                "studio-3d-modeling",
                "studio-2d-sprites",
                "studio-asset-generation",
                "studio-physics-sim",
                "studio-character-animation",
                "studio-path-tracing",
                "studio-sound-mixing",
                "studio-game-ui",
                "studio-3d-debug-profiler",
                "studio-qa-release",
            ]
        );

        let video_ids: Vec<String> = builtin_studio_skills_for_modules(&[StudioModule::Video])
            .into_iter()
            .map(|s| s.id)
            .collect();
        assert_eq!(
            video_ids,
            vec![
                "studio-shader-craft",
                "studio-cinematic-threejs",
                "studio-explainer-video",
                "studio-asset-generation",
                "studio-character-animation",
                "studio-motion-graphics",
                "studio-path-tracing",
                "studio-video-editing",
                "studio-sound-mixing",
            ]
        );

        let audio_ids: Vec<String> = builtin_studio_skills_for_modules(&[StudioModule::Audio])
            .into_iter()
            .map(|s| s.id)
            .collect();
        assert_eq!(
            audio_ids,
            vec!["studio-asset-generation", "studio-sound-mixing"]
        );

        let design_ids: Vec<String> = builtin_studio_skills_for_modules(&[StudioModule::Design])
            .into_iter()
            .map(|s| s.id)
            .collect();
        assert_eq!(
            design_ids,
            vec![
                "studio-pixel-lighting",
                "studio-2d-sprites",
                "studio-asset-generation",
                "studio-motion-graphics",
                "studio-game-ui",
                "studio-frontend-web",
            ]
        );

        let dev_ids: Vec<String> = builtin_studio_skills_for_modules(&[StudioModule::Dev])
            .into_iter()
            .map(|s| s.id)
            .collect();
        assert_eq!(
            dev_ids,
            vec![
                "studio-frontend-web",
                "studio-backend-api",
                "studio-qa-release",
            ]
        );

        let motion_ids: Vec<String> = builtin_studio_skills_for_modules(&[StudioModule::Motion])
            .into_iter()
            .map(|s| s.id)
            .collect();
        assert_eq!(
            motion_ids,
            vec![
                "studio-shader-craft",
                "studio-cinematic-threejs",
                "studio-explainer-video",
                "studio-2d-sprites",
                "studio-motion-graphics",
                "studio-video-editing",
            ]
        );

        let spatial_ids: Vec<String> =
            builtin_studio_skills_for_modules(&[StudioModule::Spatial3d])
                .into_iter()
                .map(|s| s.id)
                .collect();
        assert_eq!(
            spatial_ids,
            vec![
                "studio-world-direction",
                "studio-shader-craft",
                "studio-cinematic-threejs",
                "studio-3d-modeling",
                "studio-asset-generation",
                "studio-physics-sim",
                "studio-character-animation",
                "studio-path-tracing",
                "studio-3d-debug-profiler",
                "studio-qa-release",
            ]
        );

        let arch_ids: Vec<String> =
            builtin_studio_skills_for_modules(&[StudioModule::Architecture])
                .into_iter()
                .map(|s| s.id)
                .collect();
        assert_eq!(arch_ids, vec!["studio-architecture-bim"]);

        let civil_ids: Vec<String> = builtin_studio_skills_for_modules(&[StudioModule::Civil])
            .into_iter()
            .map(|s| s.id)
            .collect();
        assert_eq!(civil_ids, vec!["studio-civil-engineering"]);

        let eda_ids: Vec<String> = builtin_studio_skills_for_modules(&[StudioModule::Eda])
            .into_iter()
            .map(|s| s.id)
            .collect();
        assert_eq!(eda_ids, vec!["studio-pcb-electronics"]);

        let hdl_ids: Vec<String> = builtin_studio_skills_for_modules(&[StudioModule::Hdl])
            .into_iter()
            .map(|s| s.id)
            .collect();
        assert_eq!(hdl_ids, vec!["studio-ic-rtl-design"]);

        let home_ids: Vec<String> = builtin_studio_skills_for_pack_and_modules(
            Some("home_design"),
            &[StudioModuleId::Architecture],
        )
        .into_iter()
        .map(|s| s.id)
        .collect();
        assert!(home_ids.contains(&"studio-home-design".to_string()));
        assert!(!home_ids.contains(&"studio-interior-design".to_string()));

        let all_ids = builtin_studio_skills_for_modules(&[]);
        assert_eq!(all_ids.len(), 27);

        let mut skills = vec![SkillDefinition {
            id: "studio-shader-craft".to_string(),
            source: DefinitionSource::Meerai,
            description: Some("Project override".to_string()),
            model_invocable: true,
            body: "Custom shader rules.".to_string(),
            path: PathBuf::from(".meerai/skills/studio-shader-craft/SKILL.md"),
            directory: PathBuf::from(".meerai/skills/studio-shader-craft"),
            token_estimate: 4,
            warnings: Vec::new(),
            supporting_files: Vec::new(),
            embedded_files: BTreeMap::new(),
        }];
        merge_builtin_studio_skills(&mut skills, &[StudioModule::Game]);
        assert_eq!(skills.len(), 16);
        let overridden = skills
            .iter()
            .find(|s| s.id == "studio-shader-craft")
            .unwrap();
        assert_eq!(overridden.source, DefinitionSource::Meerai);
        assert_eq!(overridden.body, "Custom shader rules.");
    }
}
