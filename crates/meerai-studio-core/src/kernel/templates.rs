use serde::{Deserialize, Serialize};

use crate::kernel::manifest::{
    STUDIO_CONSTITUTION_REL_PATH, StudioBudgets, StudioCodegenConfig, StudioKindId, StudioManifest,
    StudioModuleId,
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
            tagline: "Three.js WebGPU, Rapier physics, Spine 4.2 & 3DGS".to_string(),
            description: "Build 2D, 2.5D, and 3D games with declarative sidecars, deterministic physics, Spine/AnimSM rigs, MSDF Canvas UI, and Vite HMR playtest.".to_string(),
            studio_kind: StudioKindId::Game,
            modules: vec![StudioModuleId::Game],
            target_runtime: Some("threejs_webgpu".to_string()),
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
            ],
            constitution_markdown: "# Project Constitution — Game Studio\n\n- Target runtime: Three.js WebGPU with automatic WebGL2 fallback.\n- Physics: deterministic 60 Hz Rapier parity.\n- HUD: MSDF Canvas UI (zero HTML/CSS).\n".to_string(),
        },
        StudioTemplate {
            id: "video".to_string(),
            name: "Video Generator & NLE Studio".to_string(),
            tagline: "Storyboards, Wan/LTX/Veo shots, NLE timeline & OTIO".to_string(),
            description: "Script, storyboard, generate shots, edit multi-track timelines with captions and LUTs, and export MP4 or OpenTimelineIO.".to_string(),
            studio_kind: StudioKindId::Video,
            modules: vec![StudioModuleId::Video],
            target_runtime: Some("otio_mp4".to_string()),
            category: StudioTemplateCategory::Flagship,
            asset_roots: vec![
                "assets/scripts".to_string(),
                "assets/concepts".to_string(),
                "assets/video".to_string(),
                "assets/audio".to_string(),
                "assets/subtitles".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Video Studio\n\n- Keep original source clips immutable on disk.\n- Author non-destructive .timeline.json and .otio interchange.\n".to_string(),
        },
        StudioTemplate {
            id: "audio".to_string(),
            name: "Audio Generator & DAW Studio".to_string(),
            tagline: "firewheel DSP, fundsp synth, stems, TTS & LUFS".to_string(),
            description: "Compose music stems, generate Foley/SFX and voiceovers, run lock-free DSP mixes, cut by transcript, and bounce lossless WAV stems offline.".to_string(),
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
            tagline: "taffy/parley/vello artboards, DTCG 2025.10 & codegen".to_string(),
            description: "Author GPU-accelerated artboards, W3C DTCG 2025.10 OKLCH tokens, WCAG AA/AAA checks, Penpot/Figma sync, and multi-target UI codegen.".to_string(),
            studio_kind: StudioKindId::Design,
            modules: vec![StudioModuleId::Design],
            target_runtime: Some("flutter".to_string()),
            category: StudioTemplateCategory::Flagship,
            asset_roots: vec![
                "assets/design".to_string(),
                "assets/icons".to_string(),
                "assets/illustrations".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Design Studio\n\n- Enforce WCAG AA contrast and >= 44px touch targets.\n- Store semantic tokens in W3C DTCG 2025.10 format.\n".to_string(),
        },
        StudioTemplate {
            id: "ai_dev".to_string(),
            name: "AI Developer & Eval Studio".to_string(),
            tagline: "Prompt Arena, Promptfoo evals, OTel traces & A2A/MCP".to_string(),
            description: "Compare models side-by-side, run Promptfoo-compatible golden evals, inspect OTel GenAI traces, author A2A cards, and test MCP Apps.".to_string(),
            studio_kind: StudioKindId::AiDev,
            modules: vec![StudioModuleId::AiDev],
            target_runtime: Some("ai_ts_sdk".to_string()),
            category: StudioTemplateCategory::Flagship,
            asset_roots: vec![
                "assets/ai/prompts".to_string(),
                "assets/ai/evals".to_string(),
                "assets/ai/flows".to_string(),
                "assets/ai/traces".to_string(),
            ],
            constitution_markdown: "# Project Constitution — AI Developer Studio\n\n- Gate prompt changes on golden eval suites and cost budgets.\n- Follow OpenTelemetry GenAI semantic conventions.\n".to_string(),
        },
        StudioTemplate {
            id: "motion".to_string(),
            name: "Motion Graphics Studio".to_string(),
            tagline: "Motion Canvas, Remotion & dotLottie v2 state machines".to_string(),
            description: "Build programmatic motion demos, kinetic typography, spring transitions, and interactive dotLottie v2 vector animations.".to_string(),
            studio_kind: StudioKindId::Motion,
            modules: vec![StudioModuleId::Motion],
            target_runtime: Some("motion_canvas".to_string()),
            category: StudioTemplateCategory::Extended,
            asset_roots: vec![
                "assets/motion".to_string(),
                "assets/lottie".to_string(),
                "assets/audio".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Motion Studio\n\n- Prefer deterministic timing curves and responsive 16:9 / 9:16 safe areas.\n".to_string(),
        },
        StudioTemplate {
            id: "spatial_3d".to_string(),
            name: "3D Product & Spatial Studio".to_string(),
            tagline: "PBR glTF, Gaussian Splats (.spz) & turntable staging".to_string(),
            description: "Stage photorealistic products and scanned spaces with colorway matrices, IBL lighting rigs, and spline camera paths.".to_string(),
            studio_kind: StudioKindId::Spatial3d,
            modules: vec![StudioModuleId::Spatial3d],
            target_runtime: Some("threejs_webgpu".to_string()),
            category: StudioTemplateCategory::Extended,
            asset_roots: vec![
                "assets/models".to_string(),
                "assets/splats".to_string(),
                "assets/lighting".to_string(),
                "assets/renders".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Spatial 3D Studio\n\n- Keep colorways data-driven and preserve canonical PBR textures.\n".to_string(),
        },
        StudioTemplate {
            id: "comic_story".to_string(),
            name: "Comic, Manga & Story Studio".to_string(),
            tagline: "Character consistency locker, panels & narrated VN".to_string(),
            description: "Design panel grids, speech balloons, character reference sheets, and narrated audiobook/visual-novel exports.".to_string(),
            studio_kind: StudioKindId::ComicStory,
            modules: vec![StudioModuleId::ComicStory],
            target_runtime: Some("pdf_epub".to_string()),
            category: StudioTemplateCategory::Extended,
            asset_roots: vec![
                "assets/characters".to_string(),
                "assets/pages".to_string(),
                "assets/narrative".to_string(),
                "assets/audio".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Comic & Story Studio\n\n- Lock character traits, palettes, and seed references before panel generation.\n".to_string(),
        },
        StudioTemplate {
            id: "course_docs".to_string(),
            name: "Interactive Course Studio".to_string(),
            tagline: "Explorable docs, slide decks, quizzes & narration".to_string(),
            description: "Combine Markdown lessons with interactive visual widgets, narrated timelines, slide decks, and branching quizzes.".to_string(),
            studio_kind: StudioKindId::CourseDocs,
            modules: vec![StudioModuleId::CourseDocs],
            target_runtime: Some("static_bundle".to_string()),
            category: StudioTemplateCategory::Extended,
            asset_roots: vec![
                "assets/lessons".to_string(),
                "assets/decks".to_string(),
                "assets/quizzes".to_string(),
                "assets/audio".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Interactive Course Studio\n\n- Pair every concept lesson with a verifiable interactive check.\n".to_string(),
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
        StudioTemplate {
            id: "indie_game_launch".to_string(),
            name: "Indie Game Launch".to_string(),
            tagline: "Hybrid: game + video + audio + design".to_string(),
            description: "Ship a game alongside its launch trailer, soundtrack stems, HUD tokens, and store art from one shared Constitution.".to_string(),
            studio_kind: StudioKindId::Game,
            modules: vec![
                StudioModuleId::Game,
                StudioModuleId::Video,
                StudioModuleId::Audio,
                StudioModuleId::Design,
            ],
            target_runtime: Some("threejs_webgpu".to_string()),
            category: StudioTemplateCategory::Hybrid,
            asset_roots: vec![
                "assets/concepts".to_string(),
                "assets/models".to_string(),
                "assets/sprites".to_string(),
                "assets/audio".to_string(),
                "assets/video".to_string(),
                "assets/design".to_string(),
                "assets/ui".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Indie Game Launch\n\n- Share visual palette, audio loudness, and character lineage across game, trailer, and store art.\n".to_string(),
        },
        StudioTemplate {
            id: "ai_product_launch".to_string(),
            name: "AI Product Launch".to_string(),
            tagline: "Hybrid: ai_dev + design + motion + video".to_string(),
            description: "Develop prompts and eval suites together with product UI tokens, Motion Canvas demos, and launch videos.".to_string(),
            studio_kind: StudioKindId::AiDev,
            modules: vec![
                StudioModuleId::AiDev,
                StudioModuleId::Design,
                StudioModuleId::Motion,
                StudioModuleId::Video,
            ],
            target_runtime: Some("ai_ts_sdk".to_string()),
            category: StudioTemplateCategory::Hybrid,
            asset_roots: vec![
                "assets/ai/prompts".to_string(),
                "assets/ai/evals".to_string(),
                "assets/design".to_string(),
                "assets/motion".to_string(),
                "assets/video".to_string(),
            ],
            constitution_markdown: "# Project Constitution — AI Product Launch\n\n- Keep demo footage, UI tokens, and eval metrics aligned with production behavior.\n".to_string(),
        },
        StudioTemplate {
            id: "youtube_podcast".to_string(),
            name: "YouTube & Podcast Studio".to_string(),
            tagline: "Hybrid: video + audio + design".to_string(),
            description: "Produce episodes with transcript-synced audio editing, kinetic captions, thumbnails, and multi-aspect exports.".to_string(),
            studio_kind: StudioKindId::Video,
            modules: vec![
                StudioModuleId::Video,
                StudioModuleId::Audio,
                StudioModuleId::Design,
            ],
            target_runtime: Some("otio_mp4".to_string()),
            category: StudioTemplateCategory::Hybrid,
            asset_roots: vec![
                "assets/video".to_string(),
                "assets/audio".to_string(),
                "assets/subtitles".to_string(),
                "assets/design".to_string(),
            ],
            constitution_markdown: "# Project Constitution — YouTube & Podcast Studio\n\n- Normalize speech to -16 LUFS and design 16:9 / 9:16 safe thumbnails.\n".to_string(),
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
        studio_kind: template.studio_kind,
        modules,
        target_runtime: template.target_runtime.clone(),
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
    fn includes_all_flagship_extended_and_hybrid_templates() {
        let templates = built_in_templates();
        for id in [
            "game",
            "video",
            "audio",
            "design",
            "ai_dev",
            "motion",
            "spatial_3d",
            "comic_story",
            "course_docs",
            "custom",
            "indie_game_launch",
            "ai_product_launch",
            "youtube_podcast",
        ] {
            assert!(find_template(id).is_some(), "missing template {id}");
        }
        let hybrid = find_template("indie_game_launch").unwrap();
        let manifest = default_manifest_for_template(&hybrid, "Nebula", None);
        assert_eq!(manifest.studio_kind, StudioKindId::Game);
        assert_eq!(manifest.modules.len(), 4);
        assert!(templates.len() >= 13);
    }
}
