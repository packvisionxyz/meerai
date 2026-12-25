use serde::{Deserialize, Serialize};

use crate::kernel::manifest::StudioModuleId;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioWorkerRoleSpec {
    pub role_id: String,
    pub label: String,
    pub discipline_group: String,
    pub required_module: Option<StudioModuleId>,
    pub default_mcps: Vec<String>,
    pub default_tool_profile: String,
    pub default_approval_mode: String,
    pub default_max_cost_usd: f64,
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
        required_module,
        default_mcps: default_mcps.iter().map(|s| (*s).to_string()).collect(),
        default_tool_profile: default_tool_profile.to_string(),
        default_approval_mode: "ask".to_string(),
        default_max_cost_usd,
    }
}

pub fn built_in_worker_roles() -> Vec<StudioWorkerRoleSpec> {
    use StudioModuleId::*;
    vec![
        role("director", "Director", "shared", None, &[], "full", 2.0),
        role(
            "critic-qa",
            "Critic QA",
            "shared",
            None,
            &[],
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
            &["comfyui", "image-gen", "pixellab", "aseprite"],
            "creative",
            3.0,
        ),
        role(
            "artist-3d",
            "3D Artist",
            "game",
            Some(Game),
            &["trellis", "hunyuan3d", "tripo3d", "meshy", "rodin"],
            "creative",
            5.0,
        ),
        role(
            "tech-artist-3d",
            "Tech Artist 3D",
            "game",
            Some(Game),
            &["blender"],
            "creative",
            2.0,
        ),
        role(
            "animator",
            "Animator",
            "game",
            Some(Game),
            &["blender"],
            "creative",
            2.0,
        ),
        role(
            "gfx-vfx",
            "GFX & VFX",
            "game",
            Some(Game),
            &["comfyui"],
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
            "prompt-architect",
            "Prompt Architect",
            "ai_dev",
            Some(AiDev),
            &["context7"],
            "creative",
            2.0,
        ),
        role(
            "eval-engineer",
            "Eval Engineer",
            "ai_dev",
            Some(AiDev),
            &["context7"],
            "full",
            4.0,
        ),
        role(
            "workflow-builder",
            "Workflow Builder",
            "ai_dev",
            Some(AiDev),
            &["context7"],
            "full",
            2.5,
        ),
        role(
            "mcp-engineer",
            "MCP Engineer",
            "ai_dev",
            Some(AiDev),
            &["context7"],
            "full",
            2.0,
        ),
        role(
            "red-teamer",
            "Red Teamer",
            "ai_dev",
            Some(AiDev),
            &[],
            "readonly",
            2.0,
        ),
        role(
            "product-stager",
            "Product Stager",
            "extended",
            Some(Spatial3d),
            &["blender", "trellis", "hunyuan3d"],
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
    ]
}

pub fn roles_for_modules(modules: &[StudioModuleId]) -> Vec<StudioWorkerRoleSpec> {
    built_in_worker_roles()
        .into_iter()
        .filter(|spec| match spec.required_module {
            None => true,
            Some(required) => modules.contains(&required),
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
        assert!(game.iter().any(|r| r.role_id == "artist-2d"));
        assert!(!game.iter().any(|r| r.role_id == "eval-engineer"));

        let hybrid = roles_for_modules(&[StudioModuleId::Game, StudioModuleId::AiDev]);
        assert!(hybrid.iter().any(|r| r.role_id == "artist-2d"));
        assert!(hybrid.iter().any(|r| r.role_id == "eval-engineer"));
        assert_eq!(
            find_worker_role("critic-qa").unwrap().default_tool_profile,
            "readonly"
        );
    }
}
