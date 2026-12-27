use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioMcpCategory {
    Design2d,
    Spatial3d,
    AecCad,
    EdaHardware,
    VideoStt,
    AudioVoice,
    DevWeb,
    Custom,
}

impl StudioMcpCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Design2d => "design_2d",
            Self::Spatial3d => "spatial_3d",
            Self::AecCad => "aec_cad",
            Self::EdaHardware => "eda_hardware",
            Self::VideoStt => "video_stt",
            Self::AudioVoice => "audio_voice",
            Self::DevWeb => "dev_web",
            Self::Custom => "custom",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioMcpKind {
    Generator,
    Editor,
    Utility,
    ReadSync,
}

impl StudioMcpKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Generator => "generator",
            Self::Editor => "editor",
            Self::Utility => "utility",
            Self::ReadSync => "read_sync",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioMcpTransportKind {
    Stdio,
    Http,
}

impl StudioMcpTransportKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stdio => "stdio",
            Self::Http => "http",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioMcpAuthMode {
    None,
    Bearer,
    Env,
    OAuth,
}

impl StudioMcpAuthMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Bearer => "bearer",
            Self::Env => "env",
            Self::OAuth => "oauth",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioMcpPreset {
    pub id: String,
    pub name: String,
    pub category: StudioMcpCategory,
    pub kind: StudioMcpKind,
    pub transports: Vec<StudioMcpTransportKind>,
    pub auth_modes: Vec<StudioMcpAuthMode>,
    pub default_approval_mode: String,
    pub is_open_weights: bool,
    pub estimated_unit_cost_usd: f64,
    pub requires_explicit_approval: bool,
    pub default_enabled: bool,
}

#[allow(clippy::too_many_arguments)]
fn preset(
    id: &str,
    name: &str,
    category: StudioMcpCategory,
    kind: StudioMcpKind,
    transports: &[StudioMcpTransportKind],
    auth_modes: &[StudioMcpAuthMode],
    is_open_weights: bool,
    estimated_unit_cost_usd: f64,
) -> StudioMcpPreset {
    let requires_explicit_approval = kind == StudioMcpKind::Editor;
    StudioMcpPreset {
        id: id.to_string(),
        name: name.to_string(),
        category,
        kind,
        transports: transports.to_vec(),
        auth_modes: auth_modes.to_vec(),
        default_approval_mode: "ask".to_string(),
        is_open_weights,
        estimated_unit_cost_usd,
        requires_explicit_approval,
        default_enabled: false,
    }
}

pub fn built_in_mcp_presets() -> Vec<StudioMcpPreset> {
    use StudioMcpAuthMode::*;
    use StudioMcpCategory::*;
    use StudioMcpKind::*;
    use StudioMcpTransportKind::*;
    vec![
        preset(
            "comfyui",
            "ComfyUI",
            Design2d,
            Generator,
            &[Http, Stdio],
            &[None, Bearer, Env],
            true,
            0.0,
        ),
        preset(
            "image-gen",
            "Image Gen",
            Design2d,
            Generator,
            &[Http, Stdio],
            &[Bearer, Env],
            false,
            0.04,
        ),
        preset(
            "pixellab",
            "PixelLab",
            Design2d,
            Generator,
            &[Http, Stdio],
            &[Bearer, Env],
            false,
            0.05,
        ),
        preset(
            "aseprite",
            "Aseprite",
            Design2d,
            Editor,
            &[Stdio],
            &[None, Env],
            true,
            0.0,
        ),
        preset(
            "penpot",
            "Penpot",
            Design2d,
            ReadSync,
            &[Http, Stdio],
            &[None, Bearer, OAuth],
            true,
            0.0,
        ),
        preset(
            "figma",
            "Figma",
            Design2d,
            ReadSync,
            &[Http, Stdio],
            &[Bearer, OAuth],
            false,
            0.0,
        ),
        preset(
            "opengame-gui",
            "OpenGame GUI",
            Design2d,
            ReadSync,
            &[Http],
            &[None],
            true,
            0.0,
        ),
        preset(
            "trellis",
            "TRELLIS.2",
            Spatial3d,
            Generator,
            &[Http, Stdio],
            &[None, Bearer, Env],
            true,
            0.0,
        ),
        preset(
            "hunyuan3d",
            "Hunyuan3D-2.1",
            Spatial3d,
            Generator,
            &[Http, Stdio],
            &[None, Bearer, Env],
            true,
            0.0,
        ),
        preset(
            "tripo3d",
            "Tripo3D",
            Spatial3d,
            Generator,
            &[Http, Stdio],
            &[Bearer, Env],
            false,
            0.30,
        ),
        preset(
            "meshy",
            "Meshy",
            Spatial3d,
            Generator,
            &[Http, Stdio],
            &[Bearer, Env],
            false,
            0.25,
        ),
        preset(
            "rodin",
            "Rodin",
            Spatial3d,
            Generator,
            &[Http, Stdio],
            &[Bearer, Env],
            false,
            0.35,
        ),
        preset(
            "blender",
            "Blender",
            Spatial3d,
            Editor,
            &[Stdio],
            &[None, Env],
            true,
            0.0,
        ),
        preset(
            "wan",
            "Wan 2.2/3.0",
            VideoStt,
            Generator,
            &[Http, Stdio],
            &[None, Bearer, Env],
            true,
            0.0,
        ),
        preset(
            "ltx-video",
            "LTX-2.3/2.5",
            VideoStt,
            Generator,
            &[Http, Stdio],
            &[None, Bearer, Env],
            true,
            0.0,
        ),
        preset(
            "veo",
            "Google Veo",
            VideoStt,
            Generator,
            &[Http, Stdio],
            &[Bearer, Env],
            false,
            0.50,
        ),
        preset(
            "runway",
            "Runway",
            VideoStt,
            Generator,
            &[Http, Stdio],
            &[Bearer, Env],
            false,
            0.50,
        ),
        preset(
            "kling",
            "Kling",
            VideoStt,
            Generator,
            &[Http, Stdio],
            &[Bearer, Env],
            false,
            0.40,
        ),
        preset(
            "luma",
            "Luma",
            VideoStt,
            Generator,
            &[Http, Stdio],
            &[Bearer, Env],
            false,
            0.40,
        ),
        preset(
            "whisper",
            "Whisper STT",
            VideoStt,
            Utility,
            &[Http, Stdio],
            &[None, Bearer, Env],
            true,
            0.0,
        ),
        preset(
            "ace-step",
            "ACE-Step 1.5",
            AudioVoice,
            Generator,
            &[Http, Stdio],
            &[None, Bearer, Env],
            true,
            0.0,
        ),
        preset(
            "kokoro",
            "Kokoro-82M",
            AudioVoice,
            Generator,
            &[Http, Stdio],
            &[None, Env],
            true,
            0.0,
        ),
        preset(
            "chatterbox",
            "Chatterbox",
            AudioVoice,
            Generator,
            &[Http, Stdio],
            &[None, Bearer, Env],
            true,
            0.0,
        ),
        preset(
            "elevenlabs",
            "ElevenLabs",
            AudioVoice,
            Generator,
            &[Http, Stdio],
            &[Bearer, Env],
            false,
            0.15,
        ),
        preset(
            "stable-audio",
            "Stable Audio",
            AudioVoice,
            Generator,
            &[Http, Stdio],
            &[None, Bearer, Env],
            true,
            0.10,
        ),
        preset(
            "suno",
            "Suno",
            AudioVoice,
            Generator,
            &[Http, Stdio],
            &[Bearer, Env],
            false,
            0.20,
        ),
        preset(
            "cartesia",
            "Cartesia",
            AudioVoice,
            Generator,
            &[Http, Stdio],
            &[Bearer, Env],
            false,
            0.10,
        ),
        preset(
            "playwright",
            "Playwright",
            DevWeb,
            Editor,
            &[Stdio],
            &[None, Env],
            true,
            0.0,
        ),
        preset(
            "context7",
            "Context7",
            DevWeb,
            ReadSync,
            &[Http, Stdio],
            &[None, Bearer],
            false,
            0.0,
        ),
        preset(
            "freecad",
            "FreeCAD",
            AecCad,
            Editor,
            &[Stdio],
            &[None],
            true,
            0.0,
        ),
        preset(
            "bonsai",
            "Bonsai (BlenderBIM)",
            AecCad,
            Editor,
            &[Stdio],
            &[None],
            true,
            0.0,
        ),
        preset(
            "qgis",
            "QGIS",
            AecCad,
            Editor,
            &[Stdio],
            &[None],
            true,
            0.0,
        ),
        preset(
            "speckle",
            "Speckle",
            AecCad,
            ReadSync,
            &[Http, Stdio],
            &[Bearer, Env],
            true,
            0.0,
        ),
        preset(
            "kicad",
            "KiCad",
            EdaHardware,
            Editor,
            &[Stdio],
            &[None],
            true,
            0.0,
        ),
        preset(
            "ngspice",
            "ngspice",
            EdaHardware,
            Utility,
            &[Stdio],
            &[None],
            true,
            0.0,
        ),
        preset(
            "freerouting",
            "Freerouting",
            EdaHardware,
            Utility,
            &[Stdio],
            &[None],
            true,
            0.0,
        ),
        preset(
            "verilator",
            "Verilator",
            EdaHardware,
            Utility,
            &[Stdio],
            &[None],
            true,
            0.0,
        ),
        preset(
            "yosys",
            "Yosys",
            EdaHardware,
            Utility,
            &[Stdio],
            &[None],
            true,
            0.0,
        ),
        preset(
            "openlane",
            "OpenLane / OpenROAD",
            EdaHardware,
            Utility,
            &[Stdio],
            &[None],
            true,
            0.0,
        ),
        preset(
            "klayout",
            "KLayout",
            EdaHardware,
            Editor,
            &[Stdio],
            &[None],
            true,
            0.0,
        ),
        preset(
            "custom",
            "Custom MCP",
            Custom,
            Generator,
            &[Stdio, Http],
            &[None, Bearer, Env, OAuth],
            false,
            0.0,
        ),
    ]
}

pub fn find_mcp_preset(id: &str) -> Option<StudioMcpPreset> {
    let needle = id.trim().to_ascii_lowercase();
    built_in_mcp_presets()
        .into_iter()
        .find(|item| item.id == needle)
}

pub fn is_editor_mcp(id: &str) -> bool {
    let needle = id.trim().to_ascii_lowercase();
    matches!(needle.as_str(), "blender" | "aseprite" | "playwright")
        || find_mcp_preset(&needle).is_some_and(|item| item.kind == StudioMcpKind::Editor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogs_all_41_presets_disabled_with_editor_gates() {
        let presets = built_in_mcp_presets();
        assert_eq!(presets.len(), 41);
        for item in &presets {
            assert!(!item.default_enabled, "{} must default disabled", item.id);
            assert_eq!(item.default_approval_mode, "ask");
        }
        assert!(is_editor_mcp("blender"));
        assert!(is_editor_mcp("aseprite"));
        assert!(is_editor_mcp("playwright"));
        assert!(is_editor_mcp("freecad"));
        assert!(is_editor_mcp("bonsai"));
        assert!(is_editor_mcp("qgis"));
        assert!(is_editor_mcp("kicad"));
        assert!(is_editor_mcp("klayout"));
        assert!(!is_editor_mcp("speckle"));
        assert!(!is_editor_mcp("verilator"));
        assert!(!is_editor_mcp("yosys"));
        assert!(!is_editor_mcp("ngspice"));
        assert!(find_mcp_preset("opengame-gui").is_some());
        assert!(!is_editor_mcp("opengame-gui"));
        assert!(!is_editor_mcp("comfyui"));
        assert!(!is_editor_mcp("image-gen"));
    }
}
