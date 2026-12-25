use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use meerai_common::definitions::{DefinitionSource, SkillDefinition, token_estimate};
use meerai_store::StudioModule;
use meerai_studio_core::kernel::{STUDIO_MANIFEST_REL_PATH, StudioManifest, parse_manifest};

use crate::engine::module_to_id;
use meerai_studio_core::kernel::StudioModuleId;

const BUILTIN_ROOT: &str = "<builtin>";

const WORLD_DIRECTION_SKILL: &str = include_str!("../skills/studio-world-direction/SKILL.md");
const WORLD_DIRECTION_PRESETS: &str = include_str!("../skills/studio-world-direction/presets.md");

const SHADER_CRAFT_SKILL: &str = include_str!("../skills/studio-shader-craft/SKILL.md");
const SHADER_CRAFT_TERMINOLOGY: &str = include_str!("../skills/studio-shader-craft/terminology.md");
const SHADER_CRAFT_BUDGETS: &str = include_str!("../skills/studio-shader-craft/vfx-budgets.md");

const CINEMATIC_THREEJS_SKILL: &str = include_str!("../skills/studio-cinematic-threejs/SKILL.md");
const CINEMATIC_THREEJS_POST: &str =
    include_str!("../skills/studio-cinematic-threejs/post-chain-and-shots.md");

const PIXEL_LIGHTING_SKILL: &str = include_str!("../skills/studio-pixel-lighting/SKILL.md");
const PIXEL_LIGHTING_DIAGNOSTICS: &str =
    include_str!("../skills/studio-pixel-lighting/diagnostics.md");

const EXPLAINER_VIDEO_SKILL: &str = include_str!("../skills/studio-explainer-video/SKILL.md");
const EXPLAINER_VIDEO_TEMPLATES: &str =
    include_str!("../skills/studio-explainer-video/templates-and-qa.md");

const GAMEPLAY_SYSTEMS_SKILL: &str = include_str!("../skills/studio-gameplay-systems/SKILL.md");
const GAMEPLAY_SYSTEMS_RUBRIC: &str =
    include_str!("../skills/studio-gameplay-systems/playtest-rubric.md");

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
        description: "Four-phase 3D world direction, lighting presets, layered build order, and multi-camera visual QA.",
        modules: &[StudioModuleId::Game, StudioModuleId::Spatial3d],
        body: WORLD_DIRECTION_SKILL,
        files: &[("presets.md", WORLD_DIRECTION_PRESETS)],
    },
    BuiltinStudioSkillSpec {
        id: "studio-shader-craft",
        description: "WebGPU TSL/WGSL/GLSL shader craft, procedural VFX budgets, stylized water, and terminology atlas.",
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
        ],
    },
    BuiltinStudioSkillSpec {
        id: "studio-cinematic-threejs",
        description: "Reference-to-3D look briefs, film-lens post-processing, shot schedules, and trailer mix targets.",
        modules: &[
            StudioModuleId::Game,
            StudioModuleId::Video,
            StudioModuleId::Motion,
            StudioModuleId::Spatial3d,
        ],
        body: CINEMATIC_THREEJS_SKILL,
        files: &[("post-chain-and-shots.md", CINEMATIC_THREEJS_POST)],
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
        id: "studio-gameplay-systems",
        description: "Fixed-timestep Three.js game loops, seeded RNG, Rapier physics, Canvas HUD states, and bot playtest hooks.",
        modules: &[StudioModuleId::Game],
        body: GAMEPLAY_SYSTEMS_SKILL,
        files: &[("playtest-rubric.md", GAMEPLAY_SYSTEMS_RUBRIC)],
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
    STUDIO_SKILL_SPECS
        .iter()
        .filter(|spec| modules.is_empty() || spec.modules.iter().any(|m| modules.contains(m)))
        .map(build_skill)
        .collect()
}

pub fn merge_builtin_studio_skills(skills: &mut Vec<SkillDefinition>, modules: &[StudioModule]) {
    let active: Vec<StudioModuleId> = modules.iter().copied().map(module_to_id).collect();
    merge_builtin_studio_skills_by_ids(skills, &active);
}

fn merge_builtin_studio_skills_by_ids(
    skills: &mut Vec<SkillDefinition>,
    modules: &[StudioModuleId],
) {
    for skill in builtin_studio_skills_for_module_ids(modules) {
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
    let modules = fs::read_to_string(&manifest_path)
        .ok()
        .and_then(|raw| parse_manifest(&raw).ok())
        .map(|manifest: StudioManifest| manifest.modules)
        .unwrap_or_default();
    merge_builtin_studio_skills_by_ids(skills, &modules);
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAX_EMBEDDED_BYTES: usize = 16 * 1024;

    #[test]
    fn all_builtin_studio_skills_fit_budget_and_embed_supporting_files() {
        let skills = builtin_studio_skills();
        assert_eq!(skills.len(), 6);
        for skill in &skills {
            assert_eq!(skill.source, DefinitionSource::Builtin);
            assert!(skill.model_invocable);
            assert!(skill.description.as_deref().unwrap().len() <= 115);
            assert!(skill.body.len() <= MAX_EMBEDDED_BYTES);
            assert!(!skill.supporting_files.is_empty());
            for name in &skill.supporting_files {
                let text = skill
                    .embedded_files
                    .get(name)
                    .unwrap_or_else(|| panic!("missing embedded file {name} in {}", skill.id));
                assert!(!text.trim().is_empty());
                assert!(text.len() <= MAX_EMBEDDED_BYTES);
            }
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
                "studio-gameplay-systems",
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
            ]
        );

        let all_ids = builtin_studio_skills_for_modules(&[]);
        assert_eq!(all_ids.len(), 6);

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
        assert_eq!(skills.len(), 5);
        let overridden = skills
            .iter()
            .find(|s| s.id == "studio-shader-craft")
            .unwrap();
        assert_eq!(overridden.source, DefinitionSource::Meerai);
        assert_eq!(overridden.body, "Custom shader rules.");
    }
}
