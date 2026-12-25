use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::kernel::{KernelError, parse_jsonc};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterConsistencyEntry {
    pub id: String,
    pub name: String,
    pub traits: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_asset_rel_path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComicPanel {
    pub id: String,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub character_ids: Vec<String>,
    #[serde(default)]
    pub dialogue: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComicPage {
    pub index: u32,
    #[serde(default)]
    pub panels: Vec<ComicPanel>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComicBookDocument {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub characters: Vec<CharacterConsistencyEntry>,
    #[serde(default)]
    pub pages: Vec<ComicPage>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtendedValidationReport {
    pub valid: bool,
    pub errors: Vec<String>,
}

pub fn parse_comic_book(raw: &str) -> Result<ComicBookDocument, KernelError> {
    let doc: ComicBookDocument = parse_jsonc(raw)?;
    if doc.id.trim().is_empty() {
        return Err(KernelError::Validation(
            "comic book id must not be empty".to_string(),
        ));
    }
    Ok(doc)
}

pub fn validate_comic_book(doc: &ComicBookDocument) -> ExtendedValidationReport {
    let mut errors = Vec::new();
    let known: BTreeSet<&str> = doc.characters.iter().map(|c| c.id.as_str()).collect();
    for page in &doc.pages {
        for panel in &page.panels {
            for cid in &panel.character_ids {
                if !known.contains(cid.as_str()) {
                    errors.push(format!(
                        "page {} panel '{}' references unknown character '{cid}'",
                        page.index, panel.id
                    ));
                }
            }
        }
    }
    ExtendedValidationReport {
        valid: errors.is_empty(),
        errors,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CourseQuizQuestion {
    pub id: String,
    pub prompt: String,
    pub options: Vec<String>,
    pub correct_index: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CourseLesson {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub markdown: String,
    #[serde(default)]
    pub quiz: Vec<CourseQuizQuestion>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CourseDocument {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub lessons: Vec<CourseLesson>,
}

pub fn parse_course_doc(raw: &str) -> Result<CourseDocument, KernelError> {
    let doc: CourseDocument = parse_jsonc(raw)?;
    if doc.id.trim().is_empty() {
        return Err(KernelError::Validation(
            "course id must not be empty".to_string(),
        ));
    }
    Ok(doc)
}

pub fn validate_course_doc(doc: &CourseDocument) -> ExtendedValidationReport {
    let mut errors = Vec::new();
    let mut seen = BTreeSet::new();
    for lesson in &doc.lessons {
        if lesson.id.trim().is_empty() || !seen.insert(lesson.id.as_str()) {
            errors.push(format!("duplicate or empty lesson id '{}'", lesson.id));
        }
        for q in &lesson.quiz {
            if q.options.is_empty() || q.correct_index >= q.options.len() {
                errors.push(format!(
                    "lesson '{}' question '{}' has invalid correct_index {}",
                    lesson.id, q.id, q.correct_index
                ));
            }
        }
    }
    ExtendedValidationReport {
        valid: errors.is_empty(),
        errors,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PixelDiffBox {
    pub min_x: u32,
    pub min_y: u32,
    pub max_x: u32,
    pub max_y: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PixelDiffReport {
    pub width: u32,
    pub height: u32,
    pub total_pixels: u64,
    pub changed_pixels: u64,
    pub changed_pixel_pct: f64,
    pub bounding_box: Option<PixelDiffBox>,
}

pub fn compute_rgba8_pixel_diff(
    width: u32,
    height: u32,
    baseline_rgba: &[u8],
    candidate_rgba: &[u8],
    threshold: u8,
) -> Result<PixelDiffReport, KernelError> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|p| p.checked_mul(4))
        .ok_or_else(|| KernelError::Validation("image dimensions overflow".to_string()))?;
    if baseline_rgba.len() != expected || candidate_rgba.len() != expected {
        return Err(KernelError::Validation(format!(
            "RGBA8 buffers must each be {expected} bytes"
        )));
    }
    let mut changed = 0u64;
    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0u32;
    let mut max_y = 0u32;

    for y in 0..height {
        for x in 0..width {
            let i = ((y as usize * width as usize) + x as usize) * 4;
            let dr = baseline_rgba[i].abs_diff(candidate_rgba[i]);
            let dg = baseline_rgba[i + 1].abs_diff(candidate_rgba[i + 1]);
            let db = baseline_rgba[i + 2].abs_diff(candidate_rgba[i + 2]);
            let da = baseline_rgba[i + 3].abs_diff(candidate_rgba[i + 3]);
            if dr.max(dg).max(db).max(da) > threshold {
                changed += 1;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }

    let total_pixels = (width as u64) * (height as u64);
    let changed_pixel_pct = if total_pixels > 0 {
        ((changed as f64 / total_pixels as f64) * 10000.0).round() / 100.0
    } else {
        0.0
    };
    let bounding_box = if changed > 0 {
        Some(PixelDiffBox {
            min_x,
            min_y,
            max_x,
            max_y,
        })
    } else {
        None
    };

    Ok(PixelDiffReport {
        width,
        height,
        total_pixels,
        changed_pixels: changed,
        changed_pixel_pct,
        bounding_box,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::decode_wav;
    use crate::game::parse_spine_skeleton;
    use crate::kernel::{MAX_BONES, MAX_TEXTURE_PX, parse_jsonc};
    use crate::sprite::inspect_png_header;

    #[test]
    fn validates_comic_course_and_pixel_diff_heatmap() {
        let comic = parse_comic_book(
            r#"{"id":"c1","characters":[{"id":"kai","name":"Kai","traits":"red scarf"}],"pages":[{"index":0,"panels":[{"id":"p1","character_ids":["kai","missing"]}]}]}"#,
        )
        .unwrap();
        assert!(!validate_comic_book(&comic).valid);

        let course = parse_course_doc(
            r#"{"id":"cs1","lessons":[{"id":"l1","title":"Intro","quiz":[{"id":"q1","prompt":"2+2?","options":["3","4"],"correct_index":5}]}]}"#,
        )
        .unwrap();
        assert!(!validate_course_doc(&course).valid);

        let base = vec![0u8; 4 * 4 * 4];
        let mut cand = base.clone();
        cand[(1 * 4 + 2) * 4] = 255;
        let diff = compute_rgba8_pixel_diff(4, 4, &base, &cand, 10).unwrap();
        assert_eq!(diff.changed_pixels, 1);
        assert_eq!(
            diff.bounding_box,
            Some(PixelDiffBox {
                min_x: 2,
                min_y: 1,
                max_x: 2,
                max_y: 1
            })
        );
    }

    #[test]
    fn parser_bomb_resistance_fails_closed_without_panic() {
        let mut bomb_png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        bomb_png.extend_from_slice(&13u32.to_be_bytes());
        bomb_png.extend_from_slice(b"IHDR");
        bomb_png.extend_from_slice(&(MAX_TEXTURE_PX + 10).to_be_bytes());
        bomb_png.extend_from_slice(&(MAX_TEXTURE_PX + 10).to_be_bytes());
        bomb_png.push(8);
        bomb_png.push(6);
        assert!(inspect_png_header(&bomb_png).is_err());

        let nested = format!("{}{}", "[".repeat(1000), "]".repeat(1000));
        assert!(parse_jsonc::<serde_json::Value>(&nested).is_err());

        assert!(decode_wav(b"NOT_A_WAV").is_err());

        let bones: Vec<String> = (0..(MAX_BONES + 10))
            .map(|i| format!(r#"{{"name":"b{i}"}}"#))
            .collect();
        let huge_spine = format!(r#"{{"version":"4.2","bones":[{}]}}"#, bones.join(","));
        assert!(parse_spine_skeleton(&huge_spine).is_err());
    }
}
