use serde::{Deserialize, Serialize};

use crate::kernel::manifest::{
    CURRENT_STUDIO_SCHEMA_VERSION, STUDIO_CONSTITUTION_REL_PATH, StudioBudgets,
    StudioCodegenConfig, StudioKindId, StudioManifest, StudioModuleId,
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
            tagline: "Fullstack dev, UI tokens, Prompt Arena, evals & MCP".to_string(),
            description: "Orchestrate fullstack software engineering together with UI design tokens, Prompt Arena, golden evals, OTel GenAI traces, A2A flows, and MCP Lab.".to_string(),
            studio_kind: StudioKindId::Dev,
            modules: vec![StudioModuleId::Dev, StudioModuleId::Design],
            target_runtime: Some("ai_ts_sdk".to_string()),
            category: StudioTemplateCategory::Flagship,
            asset_roots: vec![
                "assets/ai/prompts".to_string(),
                "assets/ai/evals".to_string(),
                "assets/ai/flows".to_string(),
                "assets/ai/traces".to_string(),
                "assets/design".to_string(),
            ],
            constitution_markdown: "# Project Constitution — Dev Studio\n\n- Gate prompt changes on golden eval suites and cost budgets.\n- Follow OpenTelemetry GenAI semantic conventions.\n".to_string(),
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
            target_runtime: Some("threejs_webgpu".to_string()),
            category: StudioTemplateCategory::Extended,
            asset_roots: vec![
                "assets/models".to_string(),
                "assets/splats".to_string(),
                "assets/lighting".to_string(),
                "assets/renders".to_string(),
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
    let normalized = match needle.as_str() {
        "ai_dev" | "ai_product_launch" => "dev",
        "indie_game_launch" => "game",
        "youtube_podcast" => "video",
        other => other,
    };
    built_in_templates()
        .into_iter()
        .find(|template| template.id == normalized)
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
        studio_schema_version: CURRENT_STUDIO_SCHEMA_VERSION,
        studio_kind: template.studio_kind,
        modules,
        target_runtime: template.target_runtime.clone(),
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
    fn includes_flagship_extended_templates_and_legacy_aliases() {
        let templates = built_in_templates();
        assert_eq!(templates.len(), 10);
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
            5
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

        for (alias, canonical) in [
            ("ai_dev", "dev"),
            ("ai_product_launch", "dev"),
            ("indie_game_launch", "game"),
            ("youtube_podcast", "video"),
        ] {
            let resolved = find_template(alias).unwrap_or_else(|| panic!("missing alias {alias}"));
            assert_eq!(resolved.id, canonical, "unexpected target for {alias}");
        }
    }
}
