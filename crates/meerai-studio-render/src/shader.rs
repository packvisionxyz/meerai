use naga::valid::{Capabilities, ValidationFlags, Validator};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShaderLanguage {
    Wgsl,
    Glsl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShaderStageKind {
    Vertex,
    Fragment,
    Compute,
}

impl ShaderStageKind {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "vertex" | "vert" | "vs" => Some(Self::Vertex),
            "fragment" | "frag" | "fs" | "pixel" => Some(Self::Fragment),
            "compute" | "comp" | "cs" => Some(Self::Compute),
            _ => None,
        }
    }

    fn to_naga(self) -> naga::ShaderStage {
        match self {
            Self::Vertex => naga::ShaderStage::Vertex,
            Self::Fragment => naga::ShaderStage::Fragment,
            Self::Compute => naga::ShaderStage::Compute,
        }
    }

    fn from_naga(stage: naga::ShaderStage) -> Option<Self> {
        match stage {
            naga::ShaderStage::Vertex => Some(Self::Vertex),
            naga::ShaderStage::Fragment => Some(Self::Fragment),
            naga::ShaderStage::Compute => Some(Self::Compute),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShaderEntryPointInfo {
    pub name: String,
    pub stage: ShaderStageKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShaderDiagnostic {
    pub message: String,
    pub line: Option<u32>,
    pub column: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShaderValidationReport {
    pub language: ShaderLanguage,
    pub valid: bool,
    pub entry_points: Vec<ShaderEntryPointInfo>,
    pub diagnostics: Vec<ShaderDiagnostic>,
}

pub fn validate_shader(
    language: ShaderLanguage,
    stage: Option<ShaderStageKind>,
    source: &str,
) -> ShaderValidationReport {
    match language {
        ShaderLanguage::Wgsl => validate_wgsl(source),
        ShaderLanguage::Glsl => validate_glsl(source, stage.unwrap_or(ShaderStageKind::Fragment)),
    }
}

pub fn validate_wgsl(source: &str) -> ShaderValidationReport {
    if source.trim().is_empty() {
        return empty_report(ShaderLanguage::Wgsl);
    }
    let module = match naga::front::wgsl::parse_str(source) {
        Ok(module) => module,
        Err(err) => {
            let loc = err.location(source);
            return ShaderValidationReport {
                language: ShaderLanguage::Wgsl,
                valid: false,
                entry_points: Vec::new(),
                diagnostics: vec![ShaderDiagnostic {
                    message: err.message().to_string(),
                    line: loc.map(|l| l.line_number),
                    column: loc.map(|l| l.line_position),
                }],
            };
        }
    };
    validate_module(ShaderLanguage::Wgsl, source, &module)
}

pub fn validate_glsl(source: &str, stage: ShaderStageKind) -> ShaderValidationReport {
    if source.trim().is_empty() {
        return empty_report(ShaderLanguage::Glsl);
    }
    let mut frontend = naga::front::glsl::Frontend::default();
    let options = naga::front::glsl::Options::from(stage.to_naga());
    let module = match frontend.parse(&options, source) {
        Ok(module) => module,
        Err(parse_errors) => {
            let diagnostics = parse_errors
                .errors
                .into_iter()
                .map(|err| {
                    let loc = err.location(source);
                    ShaderDiagnostic {
                        message: err.to_string(),
                        line: loc.map(|l| l.line_number),
                        column: loc.map(|l| l.line_position),
                    }
                })
                .collect();
            return ShaderValidationReport {
                language: ShaderLanguage::Glsl,
                valid: false,
                entry_points: Vec::new(),
                diagnostics,
            };
        }
    };
    validate_module(ShaderLanguage::Glsl, source, &module)
}

fn validate_module(
    language: ShaderLanguage,
    source: &str,
    module: &naga::Module,
) -> ShaderValidationReport {
    let entry_points = module
        .entry_points
        .iter()
        .filter_map(|ep| {
            ShaderStageKind::from_naga(ep.stage).map(|stage| ShaderEntryPointInfo {
                name: ep.name.clone(),
                stage,
            })
        })
        .collect();
    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::all());
    match validator.validate(module) {
        Ok(_) => ShaderValidationReport {
            language,
            valid: true,
            entry_points,
            diagnostics: Vec::new(),
        },
        Err(err) => {
            let loc = err.location(source);
            ShaderValidationReport {
                language,
                valid: false,
                entry_points,
                diagnostics: vec![ShaderDiagnostic {
                    message: err.as_inner().to_string(),
                    line: loc.map(|l| l.line_number),
                    column: loc.map(|l| l.line_position),
                }],
            }
        }
    }
}

fn empty_report(language: ShaderLanguage) -> ShaderValidationReport {
    ShaderValidationReport {
        language,
        valid: false,
        entry_points: Vec::new(),
        diagnostics: vec![ShaderDiagnostic {
            message: "shader source must not be empty".to_string(),
            line: None,
            column: None,
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_good_and_broken_wgsl() {
        let good = r#"
@fragment
fn fs_main() -> @location(0) vec4<f32> {
    return vec4<f32>(0.2, 0.5, 0.9, 1.0);
}
"#;
        let report = validate_wgsl(good);
        assert!(report.valid, "{:?}", report.diagnostics);
        assert_eq!(report.entry_points.len(), 1);
        assert_eq!(report.entry_points[0].name, "fs_main");
        assert_eq!(report.entry_points[0].stage, ShaderStageKind::Fragment);

        let syntax_bad =
            "@fragment\nfn fs_main() -> @location(0) vec4<f32> {\n    return vec4<f32>(1.0\n}\n";
        let syntax_report = validate_wgsl(syntax_bad);
        assert!(!syntax_report.valid);
        assert!(!syntax_report.diagnostics.is_empty());
        assert!(syntax_report.diagnostics[0].line.is_some());

        let type_bad = r#"
@fragment
fn fs_main() -> @location(0) vec4<f32> {
    return 1.0;
}
"#;
        let type_report = validate_wgsl(type_bad);
        assert!(!type_report.valid);
        assert!(!type_report.diagnostics.is_empty());
    }

    #[test]
    fn validates_good_and_broken_glsl() {
        let good = r#"#version 450
layout(location = 0) out vec4 fragColor;
void main() {
    fragColor = vec4(0.1, 0.7, 0.4, 1.0);
}
"#;
        let report = validate_glsl(good, ShaderStageKind::Fragment);
        assert!(report.valid, "{:?}", report.diagnostics);
        assert_eq!(report.entry_points.len(), 1);
        assert_eq!(report.entry_points[0].stage, ShaderStageKind::Fragment);

        let bad = "#version 450\nvoid main() {\n    missing_var = 1.0;\n}\n";
        let bad_report = validate_glsl(bad, ShaderStageKind::Fragment);
        assert!(!bad_report.valid);
        assert!(!bad_report.diagnostics.is_empty());
    }
}
