use serde::{Deserialize, Serialize};

use crate::kernel::KernelError;
use crate::video::motion::MotionComposition;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AspectRatio {
    Landscape16x9,
    Portrait9x16,
    Square1x1,
}

impl AspectRatio {
    pub fn parse(raw: &str) -> Result<Self, KernelError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "16:9" | "landscape" | "landscape_16x9" => Ok(Self::Landscape16x9),
            "9:16" | "portrait" | "portrait_9x16" => Ok(Self::Portrait9x16),
            "1:1" | "square" | "square_1x1" => Ok(Self::Square1x1),
            other => Err(KernelError::Validation(format!(
                "unsupported aspect ratio: {other}"
            ))),
        }
    }

    pub fn dimensions(self) -> (f64, f64) {
        match self {
            Self::Landscape16x9 => (1920.0, 1080.0),
            Self::Portrait9x16 => (1080.0, 1920.0),
            Self::Square1x1 => (1080.0, 1080.0),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReframedElement {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub clipped: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReframeReport {
    pub comp_id: String,
    pub target_width: f64,
    pub target_height: f64,
    pub elements: Vec<ReframedElement>,
    pub clipped_ids: Vec<String>,
}

pub fn reframe_motion_comp(comp: &MotionComposition, aspect: AspectRatio) -> ReframeReport {
    let (target_w, target_h) = aspect.dimensions();
    let sx = target_w / comp.width.max(1.0);
    let sy = target_h / comp.height.max(1.0);
    let margin_x = target_w * 0.05;
    let margin_y = target_h * 0.05;
    let mut elements = Vec::with_capacity(comp.layers.len());
    let mut clipped_ids = Vec::new();
    for layer in &comp.layers {
        let x = layer.x * sx;
        let y = layer.y * sy;
        let width = layer.width;
        let height = layer.height;
        let clipped = x < margin_x
            || y < margin_y
            || x + width > target_w - margin_x
            || y + height > target_h - margin_y;
        if clipped {
            clipped_ids.push(layer.id.clone());
        }
        elements.push(ReframedElement {
            id: layer.id.clone(),
            x,
            y,
            width,
            height,
            clipped,
        });
    }
    ReframeReport {
        comp_id: comp.id.clone(),
        target_width: target_w,
        target_height: target_h,
        elements,
        clipped_ids,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::motion::{
        parse_dotlottie_sm, parse_motion_comp, scaffold_motion_canvas_ts, step_dotlottie_sm,
    };

    #[test]
    fn reframes_motion_and_steps_dotlottie_v2_sm() {
        let comp = parse_motion_comp(
            r#"{
                "id": "promo",
                "width": 1920,
                "height": 1080,
                "fps": 60,
                "layers": [
                    { "id": "headline", "label": "Title", "x": 1400, "y": 200, "width": 600, "height": 120 }
                ]
            }"#,
        )
        .unwrap();
        let report = reframe_motion_comp(&comp, AspectRatio::Portrait9x16);
        assert_eq!(report.clipped_ids, vec!["headline"]);
        assert!(scaffold_motion_canvas_ts(&comp).contains("Motion Canvas"));

        let sm = parse_dotlottie_sm(
            r#"{
                "id": "btn_sm",
                "initial_state": "idle",
                "states": [{ "name": "idle" }, { "name": "hover" }],
                "transitions": [{ "from": "idle", "to": "hover", "event": "pointer_enter" }]
            }"#,
        )
        .unwrap();
        assert_eq!(
            step_dotlottie_sm(&sm, "idle", "pointer_enter").unwrap(),
            "hover"
        );
    }
}
