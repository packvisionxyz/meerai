use serde::{Deserialize, Serialize};

use crate::kernel::{KernelError, parse_jsonc};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutDirection {
    Row,
    #[default]
    Column,
    Stack,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesignNode {
    pub id: String,
    pub kind: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub direction: LayoutDirection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default)]
    pub padding: f64,
    #[serde(default)]
    pub gap: f64,
    #[serde(default)]
    pub interactive: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreground: Option<String>,
    #[serde(default)]
    pub children: Vec<DesignNode>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesignArtboard {
    pub id: String,
    pub name: String,
    pub width: f64,
    pub height: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default)]
    pub root: Option<DesignNode>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesignDocument {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub artboards: Vec<DesignArtboard>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComputedRect {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub overflows: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComputedDesignLayout {
    pub design_id: String,
    pub artboard_id: String,
    pub width: f64,
    pub height: f64,
    pub rects: Vec<ComputedRect>,
    pub overflow_ids: Vec<String>,
}

pub fn parse_design_doc(raw: &str) -> Result<DesignDocument, KernelError> {
    let doc: DesignDocument = parse_jsonc(raw)?;
    if doc.id.trim().is_empty() {
        return Err(KernelError::Validation(
            "design doc id must not be empty".to_string(),
        ));
    }
    Ok(doc)
}

pub fn compute_design_layout(
    doc: &DesignDocument,
    artboard_id: Option<&str>,
) -> Vec<ComputedDesignLayout> {
    let mut out = Vec::new();
    for board in &doc.artboards {
        if let Some(target) = artboard_id
            && board.id != target
        {
            continue;
        }
        let mut rects = Vec::new();
        let mut overflow_ids = Vec::new();
        if let Some(root) = &board.root {
            layout_node(
                root,
                0.0,
                0.0,
                board.width,
                board.height,
                board.width,
                board.height,
                &mut rects,
                &mut overflow_ids,
            );
        }
        out.push(ComputedDesignLayout {
            design_id: doc.id.clone(),
            artboard_id: board.id.clone(),
            width: board.width,
            height: board.height,
            rects,
            overflow_ids,
        });
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn layout_node(
    node: &DesignNode,
    x: f64,
    y: f64,
    avail_w: f64,
    avail_h: f64,
    parent_right: f64,
    parent_bottom: f64,
    out: &mut Vec<ComputedRect>,
    overflow_ids: &mut Vec<String>,
) {
    let w = node.width.unwrap_or(avail_w.max(0.0));
    let h = node.height.unwrap_or(if node.children.is_empty() {
        44.0_f64.min(avail_h.max(0.0))
    } else {
        avail_h.max(0.0)
    });
    let overflows = x + w > parent_right + 0.01 || y + h > parent_bottom + 0.01;
    if overflows {
        overflow_ids.push(node.id.clone());
    }
    out.push(ComputedRect {
        id: node.id.clone(),
        kind: node.kind.clone(),
        label: node.label.clone(),
        x,
        y,
        width: w,
        height: h,
        overflows,
    });
    if node.children.is_empty() {
        return;
    }

    let inner_x = x + node.padding;
    let inner_y = y + node.padding;
    let inner_w = (w - node.padding * 2.0).max(0.0);
    let inner_h = (h - node.padding * 2.0).max(0.0);
    let right = x + w;
    let bottom = y + h;
    let mut cx = inner_x;
    let mut cy = inner_y;

    match node.direction {
        LayoutDirection::Row => {
            let count = node.children.len() as f64;
            let total_gap = node.gap * (count - 1.0).max(0.0);
            let default_w = ((inner_w - total_gap) / count.max(1.0)).max(0.0);
            for child in &node.children {
                let cw = child.width.unwrap_or(default_w);
                layout_node(
                    child,
                    cx,
                    inner_y,
                    cw,
                    inner_h,
                    right,
                    bottom,
                    out,
                    overflow_ids,
                );
                cx += cw + node.gap;
            }
        }
        LayoutDirection::Column => {
            for child in &node.children {
                let ch = child.height.unwrap_or(44.0);
                layout_node(
                    child,
                    inner_x,
                    cy,
                    inner_w,
                    ch,
                    right,
                    bottom,
                    out,
                    overflow_ids,
                );
                cy += ch + node.gap;
            }
        }
        LayoutDirection::Stack => {
            for child in &node.children {
                layout_node(
                    child,
                    inner_x,
                    inner_y,
                    inner_w,
                    inner_h,
                    right,
                    bottom,
                    out,
                    overflow_ids,
                );
            }
        }
    }
}
