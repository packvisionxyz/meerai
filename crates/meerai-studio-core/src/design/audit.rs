use serde::{Deserialize, Serialize};

use crate::design::layout::{DesignDocument, DesignNode, compute_design_layout};
use crate::design::tokens::{DesignTokenFile, contrast_ratio};
use crate::kernel::KernelError;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WcagTarget {
    #[default]
    Aa,
    Aaa,
}

impl WcagTarget {
    pub fn parse(raw: &str) -> Result<Self, KernelError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "aa" => Ok(Self::Aa),
            "aaa" => Ok(Self::Aaa),
            other => Err(KernelError::Validation(format!(
                "invalid wcag_target: {other}"
            ))),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignAuditRule {
    LayoutOverflow,
    TouchTarget,
    WcagContrast,
}

impl DesignAuditRule {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LayoutOverflow => "layout_overflow",
            Self::TouchTarget => "touch_target",
            Self::WcagContrast => "wcag_contrast",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignAuditSeverity {
    Warning,
    Error,
}

impl DesignAuditSeverity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesignAuditIssue {
    pub artboard_id: String,
    pub node_id: String,
    pub rule: DesignAuditRule,
    pub severity: DesignAuditSeverity,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesignAuditReport {
    pub design_id: String,
    pub wcag_target: WcagTarget,
    pub passed: bool,
    pub issues: Vec<DesignAuditIssue>,
}

pub fn audit_design(
    doc: &DesignDocument,
    tokens: Option<&DesignTokenFile>,
    target: WcagTarget,
) -> DesignAuditReport {
    let mut issues = Vec::new();
    let layouts = compute_design_layout(doc, None);
    for layout in &layouts {
        for rect in &layout.rects {
            if rect.overflows {
                issues.push(DesignAuditIssue {
                    artboard_id: layout.artboard_id.clone(),
                    node_id: rect.id.clone(),
                    rule: DesignAuditRule::LayoutOverflow,
                    severity: DesignAuditSeverity::Warning,
                    message: format!("node '{}' overflows its parent bounds", rect.id),
                });
            }
        }
    }
    for board in &doc.artboards {
        if let Some(root) = &board.root {
            let board_bg = board.background.as_deref();
            audit_node(root, &board.id, board_bg, tokens, target, &mut issues);
        }
    }
    DesignAuditReport {
        design_id: doc.id.clone(),
        wcag_target: target,
        passed: !issues
            .iter()
            .any(|i| i.severity == DesignAuditSeverity::Error),
        issues,
    }
}

fn audit_node(
    node: &DesignNode,
    artboard_id: &str,
    inherited_bg: Option<&str>,
    tokens: Option<&DesignTokenFile>,
    target: WcagTarget,
    issues: &mut Vec<DesignAuditIssue>,
) {
    if node.interactive {
        let w = node.width.unwrap_or(44.0);
        let h = node.height.unwrap_or(44.0);
        if w < 44.0 || h < 44.0 {
            issues.push(DesignAuditIssue {
                artboard_id: artboard_id.to_string(),
                node_id: node.id.clone(),
                rule: DesignAuditRule::TouchTarget,
                severity: DesignAuditSeverity::Error,
                message: format!(
                    "interactive node '{}' target {:.0}x{:.0} is smaller than 44x44",
                    node.id, w, h
                ),
            });
        }
    }

    let bg_ref = node.background.as_deref().or(inherited_bg);
    if let (Some(fg_ref), Some(bg_ref)) = (node.foreground.as_deref(), bg_ref) {
        let resolve = |raw: &str| {
            tokens
                .and_then(|t| t.resolve_color(raw))
                .or_else(|| crate::design::tokens::parse_color(raw).ok())
        };
        if let (Some(fg), Some(bg)) = (resolve(fg_ref), resolve(bg_ref)) {
            let ratio = contrast_ratio(fg, bg);
            let is_large = node.font_size.unwrap_or(14.0) >= 18.0;
            let min_ratio = match (target, is_large) {
                (WcagTarget::Aa, false) => 4.5,
                (WcagTarget::Aa, true) => 3.0,
                (WcagTarget::Aaa, false) => 7.0,
                (WcagTarget::Aaa, true) => 4.5,
            };
            if ratio < min_ratio {
                issues.push(DesignAuditIssue {
                    artboard_id: artboard_id.to_string(),
                    node_id: node.id.clone(),
                    rule: DesignAuditRule::WcagContrast,
                    severity: DesignAuditSeverity::Error,
                    message: format!(
                        "contrast ratio {ratio:.2}:1 is below {min_ratio:.1}:1 target"
                    ),
                });
            }
        }
    }

    for child in &node.children {
        audit_node(child, artboard_id, bg_ref, tokens, target, issues);
    }
}
