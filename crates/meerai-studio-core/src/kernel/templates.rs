use serde::{Deserialize, Serialize};

use crate::kernel::manifest::{
    CURRENT_STUDIO_SCHEMA_VERSION, STUDIO_CONSTITUTION_REL_PATH, StudioBudgets,
    StudioCodegenConfig, StudioKindId, StudioManifest, StudioModuleId, default_issue_key_prefix,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioTemplateCategory {
    Flagship,
    Extended,
    Hybrid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioTemplate {
    pub id: String,
    pub name: String,
    pub tagline: String,
    pub description: String,
    pub studio_kind: StudioKindId,
    pub modules: Vec<StudioModuleId>,
    pub target_runtime: Option<String>,
    pub category: StudioTemplateCategory,
    pub asset_roots: Vec<String>,
    pub constitution_markdown: String,
}

pub fn built_in_templates() -> Vec<StudioTemplate> {
    vec![
        StudioTemplate {
            id: "game".to_string(),
            name: "Game Studio".to_string(),
            tagline: "2D/3D gameplay, fullstack code, audio/SFX, HUD & trailers".to_string(),
            description: "Build 2D, 2.5D, and 3D games end-to-end with gameplay code, Three.js WebGPU, Rapier physics, Spine rigs, soundtracks/SFX, HUD & store art, and launch trailers.".to_string(),
            studio_kind: StudioKindId::Game,
            modules: vec![
                StudioModuleId::Game,
                StudioModuleId::Dev,
                StudioModuleId::Audio,
                StudioModuleId::Design,
                StudioModuleId::Video,
            ],
            target_runtime: Some("ts_threejs".to_string()),
            category: StudioTemplateCategory::Flagship,
            asset_roots: vec![
                "assets/concepts".to_string(),
                "assets/models".to_string(),
                "assets/spine".to_string(),
                "assets/sprites".to_string(),
                "assets/animations".to_string(),
                "assets/vfx".to_string(),
                "assets/audio".to_string(),
                "assets/maps".to_string(),
                "assets/ui".to_string(),
                "assets/physics".to_string(),
                "assets/narrative".to_string(),
                "assets/design".to_string(),
                "assets/video".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Game Studio\n\n- Target runtime: Three.js WebGPU with automatic WebGL2 fallback.\n- Physics: deterministic 60 Hz Rapier parity.\n- HUD: MSDF Canvas UI (zero HTML/CSS).\n".to_string(),
        },
        StudioTemplate {
            id: "video".to_string(),
            name: "Video & Motion Studio".to_string(),
            tagline: "Storyboards, NLE timeline, audio mix, motion & thumbnails".to_string(),
            description: "Script, storyboard, generate shots, edit multi-track timelines with synced audio/VO, kinetic motion graphics, captions, thumbnails, and OTIO/MP4 exports.".to_string(),
            studio_kind: StudioKindId::Video,
            modules: vec![
                StudioModuleId::Video,
                StudioModuleId::Audio,
                StudioModuleId::Motion,
                StudioModuleId::Design,
            ],
            target_runtime: Some("otio_mp4".to_string()),
            category: StudioTemplateCategory::Flagship,
            asset_roots: vec![
                "assets/scripts".to_string(),
                "assets/concepts".to_string(),
                "assets/video".to_string(),
                "assets/audio".to_string(),
                "assets/subtitles".to_string(),
                "assets/motion".to_string(),
                "assets/design".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Video Studio\n\n- Keep original source clips immutable on disk.\n- Author non-destructive .timeline.json and .otio interchange.\n".to_string(),
        },
        StudioTemplate {
            id: "audio".to_string(),
            name: "Audio & Podcast Studio".to_string(),
            tagline: "DAW mixes, music stems, SFX banks, TTS & LUFS mastering".to_string(),
            description: "Compose music stems, generate Foley/SFX and voiceovers, run lock-free firewheel DSP mixes, cut by transcript, and bounce lossless WAV stems offline.".to_string(),
            studio_kind: StudioKindId::Audio,
            modules: vec![StudioModuleId::Audio],
            target_runtime: Some("wav_stems".to_string()),
            category: StudioTemplateCategory::Flagship,
            asset_roots: vec![
                "assets/audio".to_string(),
                "assets/stems".to_string(),
                "assets/sfx".to_string(),
                "assets/midi".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Audio Studio\n\n- Master target: -14 LUFS integrated, -1.0 dBTP true peak.\n- Preserve dry stems alongside mastered mixes.\n".to_string(),
        },
        StudioTemplate {
            id: "design".to_string(),
            name: "Design & Tokens Studio".to_string(),
            tagline: "Artboards, DTCG 2025.10 tokens, WCAG, codegen & motion".to_string(),
            description: "Author GPU-accelerated artboards, W3C DTCG 2025.10 OKLCH tokens, WCAG AA/AAA checks, interactive dotLottie v2 motion, and multi-target UI codegen.".to_string(),
            studio_kind: StudioKindId::Design,
            modules: vec![StudioModuleId::Design, StudioModuleId::Motion],
            target_runtime: Some("flutter".to_string()),
            category: StudioTemplateCategory::Flagship,
            asset_roots: vec![
                "assets/design".to_string(),
                "assets/icons".to_string(),
                "assets/illustrations".to_string(),
                "assets/motion".to_string(),
                "assets/lottie".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Design Studio\n\n- Enforce WCAG AA contrast and >= 44px touch targets.\n- Store semantic tokens in W3C DTCG 2025.10 format.\n".to_string(),
        },
        StudioTemplate {
            id: "dev".to_string(),
            name: "Dev Studio".to_string(),
            tagline: "Frontend, backend, APIs, UI tokens & optional AI tooling".to_string(),
            description: "Build frontend, backend, APIs, databases, and fullstack software together with UI design tokens, automated tests, and optional AI tools (Prompt Arena, golden evals, OTel traces, A2A flows, MCP Lab).".to_string(),
            studio_kind: StudioKindId::Dev,
            modules: vec![StudioModuleId::Dev, StudioModuleId::Design],
            target_runtime: None,
            category: StudioTemplateCategory::Flagship,
            asset_roots: vec![
                "assets/design".to_string(),
                "assets/contracts".to_string(),
                "assets/ai/prompts".to_string(),
                "assets/ai/evals".to_string(),
                "assets/ai/flows".to_string(),
                "assets/ai/traces".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Dev Studio\n\n- Keep shared API/data contracts, frontend, and backend cleanly separated with automated tests.\n- Enforce auth, input validation, WCAG accessibility, and cost budgets.\n- When AI features are present, gate prompt changes on golden eval suites and OTel GenAI traces.\n".to_string(),
        },
        StudioTemplate {
            id: "motion".to_string(),
            name: "Motion Graphics Studio".to_string(),
            tagline: "Motion Canvas, Remotion, dotLottie v2, sound & design".to_string(),
            description: "Build programmatic motion demos, kinetic typography, spring transitions, synced audio cues, and interactive dotLottie v2 vector animations.".to_string(),
            studio_kind: StudioKindId::Motion,
            modules: vec![
                StudioModuleId::Motion,
                StudioModuleId::Audio,
                StudioModuleId::Design,
            ],
            target_runtime: Some("motion_canvas".to_string()),
            category: StudioTemplateCategory::Extended,
            asset_roots: vec![
                "assets/motion".to_string(),
                "assets/lottie".to_string(),
                "assets/audio".to_string(),
                "assets/design".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Motion Studio\n\n- Prefer deterministic timing curves and responsive 16:9 / 9:16 safe areas.\n".to_string(),
        },
        StudioTemplate {
            id: "spatial_3d".to_string(),
            name: "3D Product & Spatial Studio".to_string(),
            tagline: "PBR glTF, Gaussian Splats (.spz), colorways & turntables".to_string(),
            description: "Stage photorealistic products and scanned spaces with colorway matrices, IBL lighting rigs, design tokens, and spline camera turntable renders.".to_string(),
            studio_kind: StudioKindId::Spatial3d,
            modules: vec![
                StudioModuleId::Spatial3d,
                StudioModuleId::Design,
                StudioModuleId::Video,
            ],
            target_runtime: Some("ts_threejs".to_string()),
            category: StudioTemplateCategory::Extended,
            asset_roots: vec![
                "assets/models".to_string(),
                "assets/splats".to_string(),
                "assets/lighting".to_string(),
                "assets/design".to_string(),
                "assets/video".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Spatial 3D Studio\n\n- Keep colorways data-driven and preserve canonical PBR textures.\n".to_string(),
        },
        StudioTemplate {
            id: "comic_story".to_string(),
            name: "Comic, Manga & Story Studio".to_string(),
            tagline: "Character locker, panels, lettering & narrated audio".to_string(),
            description: "Design panel grids, speech balloons, character reference sheets, typography tokens, and narrated audiobook or visual-novel exports.".to_string(),
            studio_kind: StudioKindId::ComicStory,
            modules: vec![
                StudioModuleId::ComicStory,
                StudioModuleId::Design,
                StudioModuleId::Audio,
            ],
            target_runtime: Some("pdf_epub".to_string()),
            category: StudioTemplateCategory::Extended,
            asset_roots: vec![
                "assets/characters".to_string(),
                "assets/pages".to_string(),
                "assets/narrative".to_string(),
                "assets/design".to_string(),
                "assets/audio".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Comic & Story Studio\n\n- Lock character traits, palettes, and seed references before panel generation.\n".to_string(),
        },
        StudioTemplate {
            id: "course_docs".to_string(),
            name: "Interactive Course Studio".to_string(),
            tagline: "Explorable docs, code labs, narration & lesson videos".to_string(),
            description: "Combine Markdown lessons with interactive code widgets, narrated audio/video timelines, slide decks, and branching quizzes.".to_string(),
            studio_kind: StudioKindId::CourseDocs,
            modules: vec![
                StudioModuleId::CourseDocs,
                StudioModuleId::Dev,
                StudioModuleId::Audio,
                StudioModuleId::Video,
            ],
            target_runtime: Some("static_bundle".to_string()),
            category: StudioTemplateCategory::Extended,
            asset_roots: vec![
                "assets/lessons".to_string(),
                "assets/decks".to_string(),
                "assets/quizzes".to_string(),
                "assets/audio".to_string(),
                "assets/video".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Interactive Course Studio\n\n- Pair every concept lesson with a verifiable interactive check.\n".to_string(),
        },
        StudioTemplate {
            id: "architecture".to_string(),
            name: "Architecture Studio".to_string(),
            tagline: "BIM (.ifc), CAD drawings (.dxf), 3D massing & BOQ schedules".to_string(),
            description: "Design architectural massing, open-standard IFC models, 2D DXF drawings, design specs, and Bill of Quantities schedules. Works with existing BIM/CAD folders or an optional Python AEC starter.".to_string(),
            studio_kind: StudioKindId::Architecture,
            modules: vec![
                StudioModuleId::Architecture,
                StudioModuleId::Spatial3d,
                StudioModuleId::Design,
                StudioModuleId::Dev,
            ],
            target_runtime: None,
            category: StudioTemplateCategory::Extended,
            asset_roots: vec![
                "models".to_string(),
                "drawings".to_string(),
                "specs".to_string(),
                "schedules".to_string(),
                "renders".to_string(),
                "assets/design".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Architecture Studio\n\n- Declare unit system (SI mm/m or Imperial) and project datum/north angle explicitly.\n- Keep open-standard deliverables (.ifc, .dxf, .glb, .boq.json) reproducible.\n- Mark all code, egress, and sizing checks as preliminary drafts requiring licensed architect / Professional Engineer (PE) review before construction.\n".to_string(),
        },
        StudioTemplate {
            id: "civil".to_string(),
            name: "Civil Engineering Studio".to_string(),
            tagline: "Site GIS (.geojson), structural calcs, CAD plans & BOQ".to_string(),
            description: "Author site parcels, grading and alignments in GeoJSON, CAD plans in DXF, structural calculation sheets, and quantity takeoffs. Works with existing GIS/CAD folders or an optional Python AEC starter.".to_string(),
            studio_kind: StudioKindId::Civil,
            modules: vec![
                StudioModuleId::Civil,
                StudioModuleId::Spatial3d,
                StudioModuleId::Dev,
                StudioModuleId::Design,
            ],
            target_runtime: None,
            category: StudioTemplateCategory::Extended,
            asset_roots: vec![
                "site".to_string(),
                "models".to_string(),
                "drawings".to_string(),
                "calcs".to_string(),
                "specs".to_string(),
                "schedules".to_string(),
                "renders".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Civil Engineering Studio\n\n- Declare CRS/datum and SI/Imperial units explicitly.\n- Keep calculation sheets (.calc.json), site GIS (.geojson), CAD plans (.dxf), and BOQ schedules (.boq.json) reproducible.\n- Mark all engineering calculations as preliminary drafts requiring licensed PE sign-off before construction.\n".to_string(),
        },
        StudioTemplate {
            id: "home_design".to_string(),
            name: "Home Design Studio".to_string(),
            tagline: "Residential plans, ergonomics, massing, 3D & BOQ".to_string(),
            description: "Design single-family and multi-room homes with Neufert/NKBA metric clearances, DXF floor plans, IFC massing, 3D walkthroughs, and residential BOQ estimates.".to_string(),
            studio_kind: StudioKindId::Architecture,
            modules: vec![
                StudioModuleId::Architecture,
                StudioModuleId::Spatial3d,
                StudioModuleId::Design,
            ],
            target_runtime: None,
            category: StudioTemplateCategory::Extended,
            asset_roots: vec![
                "plans".to_string(),
                "models".to_string(),
                "drawings".to_string(),
                "schedules".to_string(),
                "specs".to_string(),
                "renders".to_string(),
                "assets/design".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Home Design Studio\n\n- Declare unit system (SI mm/m or Imperial) and north angle explicitly.\n- Follow residential ergonomics (900-1200 mm corridors, 1070-1220 mm kitchen aisles, 600-900 mm bed clearance).\n- Mark all structural, egress, MEP, and code outputs as preliminary drafts requiring licensed architect / PE review before construction.\n".to_string(),
        },
        StudioTemplate {
            id: "interior_design".to_string(),
            name: "Interior Design Studio".to_string(),
            tagline: "Room layouts, palettes, lighting (CCT/CRI) & FF&E".to_string(),
            description: "Design residential and commercial interiors with ergonomic zoning, DTCG material/color palettes, 3-layer lighting specs, 3D staging, and FF&E procurement schedules.".to_string(),
            studio_kind: StudioKindId::Architecture,
            modules: vec![
                StudioModuleId::Architecture,
                StudioModuleId::Spatial3d,
                StudioModuleId::Design,
            ],
            target_runtime: None,
            category: StudioTemplateCategory::Extended,
            asset_roots: vec![
                "rooms".to_string(),
                "models".to_string(),
                "drawings".to_string(),
                "ffe".to_string(),
                "lighting".to_string(),
                "renders".to_string(),
                "assets/design".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Interior Design Studio\n\n- Specify ergonomic clearances (900-1200 mm walkways, 400-450 mm coffee table gap, 600-750 mm dining spacing).\n- Layer ambient, task, and accent lighting with explicit CCT (2200K-3000K) and CRI >= 90 targets.\n- Maintain structured FF&E schedules (.boq.json) with finish codes and lead times.\n".to_string(),
        },
        StudioTemplate {
            id: "pcb_electronics".to_string(),
            name: "PCB & Electronics Studio".to_string(),
            tagline: "KiCad schematics, PCB layout, Gerbers, SPICE & BOM".to_string(),
            description: "Design circuit boards and embedded hardware with KiCad S-expression schematics/PCBs, RS-274X Gerbers, SPICE simulations, BOM cost rollups, and firmware code.".to_string(),
            studio_kind: StudioKindId::Eda,
            modules: vec![
                StudioModuleId::Eda,
                StudioModuleId::Spatial3d,
                StudioModuleId::Dev,
            ],
            target_runtime: None,
            category: StudioTemplateCategory::Extended,
            asset_roots: vec![
                "schematics".to_string(),
                "pcb".to_string(),
                "gerbers".to_string(),
                "sim".to_string(),
                "bom".to_string(),
                "firmware".to_string(),
                "renders".to_string(),
            ],
            constitution_markdown: "# Project Constitution — PCB & Electronics Studio\n\n- Enforce KiCad 1.27 mm schematic grid, consistent `_P`/`_N` differential pairs, and local decoupling capacitors.\n- Check DFM limits (trace/clearance >= 0.1 mm, via drill >= 0.3 mm, edge clearance >= 0.3 mm) and refill zones before Gerber export.\n- Mark all layouts and netlists as preliminary drafts requiring full ERC, DRC, DFM, and qualified electrical engineer review before fabrication.\n".to_string(),
        },
        StudioTemplate {
            id: "ic_design".to_string(),
            name: "IC, ASIC & FPGA Studio".to_string(),
            tagline: "SystemVerilog RTL, SDC timing, VCD waves & LEF/DEF".to_string(),
            description: "Design digital ICs, ASICs, and FPGAs with synthesizable Verilog/SystemVerilog RTL, SDC timing constraints, VCD waveforms, LEF/DEF floorplans, and verification suites.".to_string(),
            studio_kind: StudioKindId::Hdl,
            modules: vec![StudioModuleId::Hdl, StudioModuleId::Dev],
            target_runtime: None,
            category: StudioTemplateCategory::Extended,
            asset_roots: vec![
                "rtl".to_string(),
                "tb".to_string(),
                "constraints".to_string(),
                "waves".to_string(),
                "layout".to_string(),
                "calcs".to_string(),
                "docs".to_string(),
            ],
            constitution_markdown: "# Project Constitution — IC, ASIC & FPGA Studio\n\n- Use `` `default_nettype none ``, `always_ff` non-blocking `<=`, and latch-free `always_comb` blocks with default assignments.\n- Synchronize all asynchronous clock domain crossings with 2-flop synchronizers or handshakes.\n- Mark all RTL, constraints, and layouts as preliminary drafts requiring simulation, formal verification, STA, DRC, and LVS signoff before tapeout.\n".to_string(),
        },
        StudioTemplate {
            id: "custom".to_string(),
            name: "Custom Composable Studio".to_string(),
            tagline: "Pick any mix of modules and blueprints".to_string(),
            description: "Start with a blank composable Studio workspace and toggle only the modules your project needs.".to_string(),
            studio_kind: StudioKindId::Custom,
            modules: vec![],
            target_runtime: None,
            category: StudioTemplateCategory::Extended,
            asset_roots: vec!["assets".to_string()],
            constitution_markdown: "# Project Constitution — Custom Studio\n\n- Document style rules, quality gates, and target outputs here.\n".to_string(),
        },
    ]
}

pub fn find_template(id: &str) -> Option<StudioTemplate> {
    let needle = id.trim().to_ascii_lowercase();
    built_in_templates()
        .into_iter()
        .find(|template| template.id == needle)
}

pub fn default_manifest_for_template(
    template: &StudioTemplate,
    project_name: &str,
    modules_override: Option<Vec<StudioModuleId>>,
) -> StudioManifest {
    let modules = match modules_override {
        Some(items) => {
            let mut deduped = Vec::with_capacity(items.len());
            for item in items {
                if !deduped.contains(&item) {
                    deduped.push(item);
                }
            }
            deduped
        }
        None => template.modules.clone(),
    };
    StudioManifest {
        project_name: project_name.trim().to_string(),
        issue_key_prefix: default_issue_key_prefix(project_name),
        studio_schema_version: CURRENT_STUDIO_SCHEMA_VERSION,
        studio_kind: template.studio_kind,
        modules,
        target_runtime: template.target_runtime.clone(),
        pack_id: Some(template.id.clone()),
        default_provider: None,
        default_model: None,
        default_effort: None,
        constitution: STUDIO_CONSTITUTION_REL_PATH.to_string(),
        asset_roots: template.asset_roots.clone(),
        ignore_globs: vec![
            "**/node_modules/**".to_string(),
            "**/dist/**".to_string(),
            "**/target/**".to_string(),
            "**/Library/**".to_string(),
        ],
        budgets: StudioBudgets::default(),
        codegen: StudioCodegenConfig::default(),
        preview: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn includes_flagship_and_extended_templates() {
        let templates = built_in_templates();
        assert_eq!(templates.len(), 16);
        assert_eq!(
            templates
                .iter()
                .filter(|t| t.category == StudioTemplateCategory::Flagship)
                .count(),
            5
        );
        assert_eq!(
            templates
                .iter()
                .filter(|t| t.category == StudioTemplateCategory::Extended)
                .count(),
            11
        );

        let expected_defaults = [
            (
                "game",
                vec![
                    StudioModuleId::Game,
                    StudioModuleId::Dev,
                    StudioModuleId::Audio,
                    StudioModuleId::Design,
                    StudioModuleId::Video,
                ],
            ),
            (
                "video",
                vec![
                    StudioModuleId::Video,
                    StudioModuleId::Audio,
                    StudioModuleId::Motion,
                    StudioModuleId::Design,
                ],
            ),
            ("audio", vec![StudioModuleId::Audio]),
            (
                "design",
                vec![StudioModuleId::Design, StudioModuleId::Motion],
            ),
            ("dev", vec![StudioModuleId::Dev, StudioModuleId::Design]),
            (
                "motion",
                vec![
                    StudioModuleId::Motion,
                    StudioModuleId::Audio,
                    StudioModuleId::Design,
                ],
            ),
            (
                "spatial_3d",
                vec![
                    StudioModuleId::Spatial3d,
                    StudioModuleId::Design,
                    StudioModuleId::Video,
                ],
            ),
            (
                "comic_story",
                vec![
                    StudioModuleId::ComicStory,
                    StudioModuleId::Design,
                    StudioModuleId::Audio,
                ],
            ),
            (
                "course_docs",
                vec![
                    StudioModuleId::CourseDocs,
                    StudioModuleId::Dev,
                    StudioModuleId::Audio,
                    StudioModuleId::Video,
                ],
            ),
            (
                "architecture",
                vec![
                    StudioModuleId::Architecture,
                    StudioModuleId::Spatial3d,
                    StudioModuleId::Design,
                    StudioModuleId::Dev,
                ],
            ),
            (
                "civil",
                vec![
                    StudioModuleId::Civil,
                    StudioModuleId::Spatial3d,
                    StudioModuleId::Dev,
                    StudioModuleId::Design,
                ],
            ),
            (
                "home_design",
                vec![
                    StudioModuleId::Architecture,
                    StudioModuleId::Spatial3d,
                    StudioModuleId::Design,
                ],
            ),
            (
                "interior_design",
                vec![
                    StudioModuleId::Architecture,
                    StudioModuleId::Spatial3d,
                    StudioModuleId::Design,
                ],
            ),
            (
                "pcb_electronics",
                vec![
                    StudioModuleId::Eda,
                    StudioModuleId::Spatial3d,
                    StudioModuleId::Dev,
                ],
            ),
            (
                "ic_design",
                vec![StudioModuleId::Hdl, StudioModuleId::Dev],
            ),
            ("custom", vec![]),
        ];

        for (id, expected_modules) in expected_defaults {
            let template = find_template(id).unwrap_or_else(|| panic!("missing template {id}"));
            let manifest = default_manifest_for_template(&template, "Nebula", None);
            assert_eq!(
                manifest.modules, expected_modules,
                "unexpected default modules for {id}"
            );
        }
    }
}
