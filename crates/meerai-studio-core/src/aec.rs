use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const AEC_REVIEW_DISCLAIMER: &str = "Preliminary automated check only. Licensed architect or Professional Engineer (PE) review is required before construction.";

const IFC_ELEMENT_CLASSES: &[&str] = &[
    "IFCWALL",
    "IFCWALLSTANDARDCASE",
    "IFCSLAB",
    "IFCBEAM",
    "IFCCOLUMN",
    "IFCDOOR",
    "IFCWINDOW",
    "IFCROOF",
    "IFCSTAIR",
    "IFCFOOTING",
    "IFCPILE",
    "IFCBRIDGE",
    "IFCROAD",
    "IFCALIGNMENT",
    "IFCFURNISHINGELEMENT",
];

const EARTH_RADIUS_M: f64 = 6_371_000.0;

#[derive(Debug, Error)]
pub enum AecError {
    #[error("invalid IFC file: {0}")]
    InvalidIfc(String),
    #[error("invalid DXF file: {0}")]
    InvalidDxf(String),
    #[error("invalid GeoJSON file: {0}")]
    InvalidGeoJson(String),
    #[error("invalid BOQ JSON: {0}")]
    InvalidBoq(String),
    #[error("invalid calculation sheet JSON: {0}")]
    InvalidCalcSheet(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IfcInspection {
    pub schema: Option<String>,
    pub project_name: Option<String>,
    pub site_count: usize,
    pub building_count: usize,
    pub storey_count: usize,
    pub space_count: usize,
    pub total_entities: usize,
    pub element_counts: BTreeMap<String, usize>,
    pub units_declared: bool,
    pub unit_hints: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DxfInspection {
    pub acad_version: Option<String>,
    pub units_code: Option<i64>,
    pub units: String,
    pub layers: Vec<String>,
    pub entity_counts: BTreeMap<String, usize>,
    pub total_entities: usize,
    pub bbox: Option<[f64; 4]>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GeoJsonCrsHint {
    Wgs84LonLat,
    ProjectedPlanar,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeoJsonInspection {
    pub feature_count: usize,
    pub geometry_counts: BTreeMap<String, usize>,
    pub bbox: Option<[f64; 4]>,
    pub elevation_range: Option<[f64; 2]>,
    pub coordinate_system_hint: GeoJsonCrsHint,
    pub total_line_length_m: f64,
    pub total_polygon_area_m2: f64,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoqDocument {
    pub project: String,
    pub currency: String,
    #[serde(default)]
    pub contingency_pct: f64,
    pub items: Vec<BoqItem>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoqItem {
    pub code: String,
    pub division: String,
    pub description: String,
    pub unit: String,
    pub quantity: f64,
    pub unit_rate: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoqReport {
    pub project: String,
    pub currency: String,
    pub item_count: usize,
    pub division_subtotals: BTreeMap<String, f64>,
    pub direct_subtotal: f64,
    pub contingency_pct: f64,
    pub contingency_amount: f64,
    pub grand_total: f64,
    pub valid: bool,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalcSheetDocument {
    pub id: String,
    pub title: String,
    pub discipline: String,
    pub design_code: String,
    pub units: String,
    #[serde(default)]
    pub datum: Option<String>,
    pub checks: Vec<CalcCheckInput>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalcCheckInput {
    pub id: String,
    pub label: String,
    pub demand: f64,
    pub capacity: f64,
    pub unit: String,
    #[serde(default)]
    pub equation: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalcCheckResult {
    pub id: String,
    pub label: String,
    pub demand: f64,
    pub capacity: f64,
    pub unit: String,
    pub utilization: f64,
    pub passed: bool,
    #[serde(default)]
    pub equation: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalcSheetReport {
    pub id: String,
    pub title: String,
    pub discipline: String,
    pub design_code: String,
    pub units: String,
    #[serde(default)]
    pub datum: Option<String>,
    pub checks: Vec<CalcCheckResult>,
    pub all_passed: bool,
    pub failed_check_ids: Vec<String>,
    pub max_utilization: f64,
    pub warnings: Vec<String>,
    pub review_disclaimer: String,
}

pub fn inspect_ifc(raw: &str) -> Result<IfcInspection, AecError> {
    let trimmed = raw.trim();
    if !trimmed.contains("ISO-10303-21") {
        return Err(AecError::InvalidIfc(
            "missing ISO-10303-21 header".to_string(),
        ));
    }
    let Some(data_pos) = trimmed.find("DATA;") else {
        return Err(AecError::InvalidIfc("missing DATA; section".to_string()));
    };
    let header = &trimmed[..data_pos];
    let data = &trimmed[data_pos + "DATA;".len()..];
    let schema = extract_first_quoted_after(header, "FILE_SCHEMA");

    let mut project_name = None;
    let mut has_project = false;
    let mut has_unit_assignment = false;
    let mut site_count = 0usize;
    let mut building_count = 0usize;
    let mut storey_count = 0usize;
    let mut space_count = 0usize;
    let mut total_entities = 0usize;
    let mut element_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut unit_hints_set: BTreeSet<String> = BTreeSet::new();

    for stmt in data.split(';') {
        let s = stmt.trim();
        if s == "ENDSEC" {
            break;
        }
        if !s.starts_with('#') {
            continue;
        }
        let Some(eq_idx) = s.find('=') else {
            continue;
        };
        let rhs = s[eq_idx + 1..].trim();
        let Some(paren_idx) = rhs.find('(') else {
            continue;
        };
        let class_name = rhs[..paren_idx].trim().to_ascii_uppercase();
        if class_name.is_empty() || !class_name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        total_entities += 1;
        let args = &rhs[paren_idx..];
        match class_name.as_str() {
            "IFCPROJECT" => {
                has_project = true;
                if project_name.is_none() {
                    project_name = extract_ifc_name_arg(args);
                }
            }
            "IFCSITE" => site_count += 1,
            "IFCBUILDING" => building_count += 1,
            "IFCBUILDINGSTOREY" => storey_count += 1,
            "IFCSPACE" => space_count += 1,
            "IFCUNITASSIGNMENT" => has_unit_assignment = true,
            "IFCSIUNIT" => {
                for token in extract_ifc_enums(args) {
                    if matches!(
                        token.as_str(),
                        "METRE" | "MILLI" | "CENTI" | "SQUARE_METRE" | "CUBIC_METRE" | "DEGREE"
                    ) {
                        unit_hints_set.insert(token);
                    }
                }
            }
            "IFCCONVERSIONBASEDUNIT" => {
                if let Some(name) = extract_first_quoted(args) {
                    unit_hints_set.insert(name);
                }
            }
            _ => {}
        }
        if IFC_ELEMENT_CLASSES.contains(&class_name.as_str()) {
            *element_counts.entry(class_name).or_insert(0) += 1;
        }
    }

    let units_declared = has_unit_assignment || !unit_hints_set.is_empty();
    let mut warnings = Vec::new();
    if !has_project {
        warnings.push("Missing IFCPROJECT entity.".to_string());
    }
    if !units_declared {
        warnings.push("Missing IFCUNITASSIGNMENT or unit declarations.".to_string());
    }
    if storey_count == 0 {
        warnings.push("No IFCBUILDINGSTOREY entities found.".to_string());
    }
    if element_counts.is_empty() {
        warnings.push("No physical building or civil elements found.".to_string());
    }

    Ok(IfcInspection {
        schema,
        project_name,
        site_count,
        building_count,
        storey_count,
        space_count,
        total_entities,
        element_counts,
        units_declared,
        unit_hints: unit_hints_set.into_iter().collect(),
        warnings,
    })
}

fn extract_first_quoted_after(text: &str, marker: &str) -> Option<String> {
    let idx = text.find(marker)?;
    extract_first_quoted(&text[idx + marker.len()..])
}

fn extract_first_quoted(text: &str) -> Option<String> {
    let start = text.find('\'')?;
    let rest = &text[start + 1..];
    let end = rest.find('\'')?;
    let value = rest[..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

fn extract_ifc_name_arg(args: &str) -> Option<String> {
    let inner = args.strip_prefix('(')?.rsplit_once(')')?.0;
    let mut parts = split_step_args(inner);
    let name_raw = parts.nth(2)?.trim();
    extract_first_quoted(name_raw)
}

fn split_step_args(inner: &str) -> impl Iterator<Item = &str> {
    let mut in_str = false;
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut out = Vec::new();
    let chars: Vec<(usize, char)> = inner.char_indices().collect();
    for (idx, ch) in chars {
        match ch {
            '\'' => in_str = !in_str,
            '(' if !in_str => depth += 1,
            ')' if !in_str => depth = depth.saturating_sub(1),
            ',' if !in_str && depth == 0 => {
                out.push(&inner[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    out.push(&inner[start..]);
    out.into_iter()
}

fn extract_ifc_enums(args: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = args;
    while let Some(start) = rest.find('.') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('.') else {
            break;
        };
        let token = after[..end].trim();
        if !token.is_empty() && token.chars().all(|c| c.is_ascii_uppercase() || c == '_') {
            out.push(token.to_string());
        }
        rest = &after[end + 1..];
    }
    out
}

enum DxfGeom {
    Line {
        layer: String,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
    },
    LwPolyline {
        layer: String,
        points: Vec<(f64, f64)>,
        closed: bool,
    },
    Circle {
        layer: String,
        cx: f64,
        cy: f64,
        radius: f64,
    },
    Arc {
        layer: String,
        cx: f64,
        cy: f64,
        radius: f64,
        start_deg: f64,
        end_deg: f64,
    },
}

struct ParsedDxf {
    acad_version: Option<String>,
    units_code: Option<i64>,
    layers: BTreeSet<String>,
    entity_counts: BTreeMap<String, usize>,
    bbox: Bbox2d,
    geoms: Vec<DxfGeom>,
}

fn dxf_units_label(code: Option<i64>) -> &'static str {
    match code {
        Some(0) => "unitless",
        Some(1) => "inches",
        Some(2) => "feet",
        Some(4) => "mm",
        Some(5) => "cm",
        Some(6) => "m",
        Some(other) => match other {
            3 => "miles",
            7 => "km",
            8 => "microinches",
            9 => "mils",
            10 => "yards",
            _ => "other",
        },
        None => "unspecified",
    }
}

fn parse_dxf_pairs(raw: &str) -> Result<Vec<(i32, String)>, AecError> {
    let lines: Vec<&str> = raw.lines().collect();
    if lines.len() < 4 || !lines.iter().any(|l| l.trim() == "SECTION") {
        return Err(AecError::InvalidDxf("missing SECTION header".to_string()));
    }
    let mut pairs = Vec::with_capacity(lines.len() / 2);
    let mut idx = 0usize;
    while idx + 1 < lines.len() {
        let code_raw = lines[idx].trim();
        let val = lines[idx + 1].trim().to_string();
        if code_raw.is_empty() && val.is_empty() {
            idx += 2;
            continue;
        }
        let code = code_raw
            .parse::<i32>()
            .map_err(|_| AecError::InvalidDxf(format!("invalid group code '{code_raw}'")))?;
        pairs.push((code, val));
        idx += 2;
    }
    Ok(pairs)
}

fn parse_dxf_internal(raw: &str) -> Result<ParsedDxf, AecError> {
    let pairs = parse_dxf_pairs(raw)?;
    let mut section = String::new();
    let mut acad_version = None;
    let mut units_code = None;
    let mut layers = BTreeSet::new();
    let mut entity_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut bbox = Bbox2d::new();
    let mut geoms = Vec::new();

    let mut i = 0usize;
    while i < pairs.len() {
        let (code, ref val) = pairs[i];
        if code == 0 && val == "SECTION" {
            if i + 1 < pairs.len() && pairs[i + 1].0 == 2 {
                section = pairs[i + 1].1.to_ascii_uppercase();
                i += 2;
                continue;
            }
        } else if code == 0 && val == "ENDSEC" {
            section.clear();
            i += 1;
            continue;
        }

        match section.as_str() {
            "HEADER" => {
                if code == 9 && val == "$ACADVER" && i + 1 < pairs.len() {
                    acad_version = Some(pairs[i + 1].1.clone());
                    i += 2;
                    continue;
                }
                if code == 9 && val == "$INSUNITS" && i + 1 < pairs.len() {
                    units_code = pairs[i + 1].1.parse::<i64>().ok();
                    i += 2;
                    continue;
                }
                i += 1;
            }
            "TABLES" => {
                if code == 0 && val == "LAYER" {
                    i += 1;
                    while i < pairs.len() && pairs[i].0 != 0 {
                        if pairs[i].0 == 2 && !pairs[i].1.is_empty() {
                            layers.insert(pairs[i].1.clone());
                        }
                        i += 1;
                    }
                    continue;
                }
                i += 1;
            }
            "ENTITIES" => {
                if code == 0 {
                    let kind = val.to_ascii_uppercase();
                    if kind == "ENDSEC" || kind == "EOF" {
                        i += 1;
                        continue;
                    }
                    i += 1;
                    let start = i;
                    while i < pairs.len() && pairs[i].0 != 0 {
                        i += 1;
                    }
                    let fields = &pairs[start..i];
                    if matches!(
                        kind.as_str(),
                        "LINE"
                            | "LWPOLYLINE"
                            | "POLYLINE"
                            | "CIRCLE"
                            | "ARC"
                            | "TEXT"
                            | "MTEXT"
                            | "INSERT"
                    ) {
                        *entity_counts.entry(kind.clone()).or_insert(0) += 1;
                    }
                    let layer = fields
                        .iter()
                        .find(|(c, _)| *c == 8)
                        .map(|(_, v)| v.clone())
                        .filter(|v| !v.is_empty())
                        .unwrap_or_else(|| "0".to_string());
                    layers.insert(layer.clone());
                    match kind.as_str() {
                        "LINE" => {
                            let x1 = find_f64(fields, 10);
                            let y1 = find_f64(fields, 20);
                            let x2 = find_f64(fields, 11);
                            let y2 = find_f64(fields, 21);
                            if let (Some(x1), Some(y1), Some(x2), Some(y2)) = (x1, y1, x2, y2) {
                                bbox.expand(x1, y1);
                                bbox.expand(x2, y2);
                                geoms.push(DxfGeom::Line {
                                    layer,
                                    x1,
                                    y1,
                                    x2,
                                    y2,
                                });
                            }
                        }
                        "LWPOLYLINE" => {
                            let closed = find_i64(fields, 70).unwrap_or(0) & 1 != 0;
                            let mut points = Vec::new();
                            let mut cur_x: Option<f64> = None;
                            for (c, v) in fields {
                                if *c == 10 {
                                    cur_x = v.parse::<f64>().ok();
                                } else if *c == 20
                                    && let (Some(x), Ok(y)) = (cur_x.take(), v.parse::<f64>())
                                {
                                    bbox.expand(x, y);
                                    points.push((x, y));
                                }
                            }
                            if !points.is_empty() {
                                geoms.push(DxfGeom::LwPolyline {
                                    layer,
                                    points,
                                    closed,
                                });
                            }
                        }
                        "CIRCLE" => {
                            if let (Some(cx), Some(cy), Some(radius)) = (
                                find_f64(fields, 10),
                                find_f64(fields, 20),
                                find_f64(fields, 40),
                            ) && radius > 0.0
                            {
                                bbox.expand(cx - radius, cy - radius);
                                bbox.expand(cx + radius, cy + radius);
                                geoms.push(DxfGeom::Circle {
                                    layer,
                                    cx,
                                    cy,
                                    radius,
                                });
                            }
                        }
                        "ARC" => {
                            if let (Some(cx), Some(cy), Some(radius), Some(s), Some(e)) = (
                                find_f64(fields, 10),
                                find_f64(fields, 20),
                                find_f64(fields, 40),
                                find_f64(fields, 50),
                                find_f64(fields, 51),
                            ) && radius > 0.0
                            {
                                bbox.expand(cx - radius, cy - radius);
                                bbox.expand(cx + radius, cy + radius);
                                geoms.push(DxfGeom::Arc {
                                    layer,
                                    cx,
                                    cy,
                                    radius,
                                    start_deg: s,
                                    end_deg: e,
                                });
                            }
                        }
                        "TEXT" | "MTEXT" | "INSERT" => {
                            if let (Some(x), Some(y)) = (find_f64(fields, 10), find_f64(fields, 20))
                            {
                                bbox.expand(x, y);
                            }
                        }
                        _ => {}
                    }
                    continue;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }

    Ok(ParsedDxf {
        acad_version,
        units_code,
        layers,
        entity_counts,
        bbox,
        geoms,
    })
}

fn find_f64(fields: &[(i32, String)], code: i32) -> Option<f64> {
    fields
        .iter()
        .find(|(c, _)| *c == code)
        .and_then(|(_, v)| v.parse::<f64>().ok())
        .filter(|v| v.is_finite())
}

fn find_i64(fields: &[(i32, String)], code: i32) -> Option<i64> {
    fields
        .iter()
        .find(|(c, _)| *c == code)
        .and_then(|(_, v)| v.parse::<i64>().ok())
}

pub fn inspect_dxf(raw: &str) -> Result<DxfInspection, AecError> {
    let parsed = parse_dxf_internal(raw)?;
    let total_entities: usize = parsed.entity_counts.values().sum();
    let mut warnings = Vec::new();
    match parsed.units_code {
        Some(0) => warnings.push("DXF $INSUNITS is 0 (unitless). Declare explicit drawing units.".to_string()),
        None => warnings.push("DXF $INSUNITS header is missing.".to_string()),
        _ => {}
    }
    if total_entities == 0 {
        warnings.push("No supported entities found in DXF ENTITIES section.".to_string());
    }
    Ok(DxfInspection {
        acad_version: parsed.acad_version,
        units_code: parsed.units_code,
        units: dxf_units_label(parsed.units_code).to_string(),
        layers: parsed.layers.into_iter().collect(),
        entity_counts: parsed.entity_counts,
        total_entities,
        bbox: parsed.bbox.finish(),
        warnings,
    })
}

pub fn render_dxf_svg(raw: &str) -> Result<String, AecError> {
    let parsed = parse_dxf_internal(raw)?;
    let Some(bounds) = parsed.bbox.finish() else {
        return Err(AecError::InvalidDxf(
            "DXF contains no drawable geometry".to_string(),
        ));
    };
    if parsed.geoms.is_empty() {
        return Err(AecError::InvalidDxf(
            "DXF contains no drawable geometry".to_string(),
        ));
    }
    let proj = SvgProjector::new(bounds, 800.0, 600.0, 40.0);
    let palette = ["#5eead4", "#93c5fd", "#fcd34d", "#fda4af", "#c4b5fd", "#86efac"];
    let mut layer_colors: BTreeMap<String, &'static str> = BTreeMap::new();
    for (idx, layer) in parsed.layers.iter().enumerate() {
        layer_colors.insert(layer.clone(), palette[idx % palette.len()]);
    }

    let mut svg = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 800 600\" width=\"800\" height=\"600\">\n\
         <rect width=\"800\" height=\"600\" fill=\"#0f172a\"/>\n",
    );
    for geom in &parsed.geoms {
        match geom {
            DxfGeom::Line {
                layer,
                x1,
                y1,
                x2,
                y2,
            } => {
                let color = layer_colors.get(layer).copied().unwrap_or("#e2e8f0");
                let (sx1, sy1) = proj.map(*x1, *y1);
                let (sx2, sy2) = proj.map(*x2, *y2);
                svg.push_str(&format!(
                    "<line x1=\"{sx1:.2}\" y1=\"{sy1:.2}\" x2=\"{sx2:.2}\" y2=\"{sy2:.2}\" stroke=\"{color}\" stroke-width=\"1.6\"/>\n"
                ));
            }
            DxfGeom::LwPolyline {
                layer,
                points,
                closed,
            } => {
                if points.len() < 2 {
                    continue;
                }
                let color = layer_colors.get(layer).copied().unwrap_or("#e2e8f0");
                let mut d = String::new();
                for (idx, (x, y)) in points.iter().enumerate() {
                    let (sx, sy) = proj.map(*x, *y);
                    if idx == 0 {
                        d.push_str(&format!("M {sx:.2} {sy:.2}"));
                    } else {
                        d.push_str(&format!(" L {sx:.2} {sy:.2}"));
                    }
                }
                if *closed {
                    d.push_str(" Z");
                }
                svg.push_str(&format!(
                    "<path d=\"{d}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"1.6\"/>\n"
                ));
            }
            DxfGeom::Circle {
                layer,
                cx,
                cy,
                radius,
            } => {
                let color = layer_colors.get(layer).copied().unwrap_or("#e2e8f0");
                let (sx, sy) = proj.map(*cx, *cy);
                let sr = radius * proj.scale;
                svg.push_str(&format!(
                    "<circle cx=\"{sx:.2}\" cy=\"{sy:.2}\" r=\"{sr:.2}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"1.6\"/>\n"
                ));
            }
            DxfGeom::Arc {
                layer,
                cx,
                cy,
                radius,
                start_deg,
                end_deg,
            } => {
                let color = layer_colors.get(layer).copied().unwrap_or("#e2e8f0");
                let sr = radius * proj.scale;
                let s_rad = start_deg.to_radians();
                let e_rad = end_deg.to_radians();
                let (sx, sy) = proj.map(cx + radius * s_rad.cos(), cy + radius * s_rad.sin());
                let (ex, ey) = proj.map(cx + radius * e_rad.cos(), cy + radius * e_rad.sin());
                let mut sweep = end_deg - start_deg;
                while sweep < 0.0 {
                    sweep += 360.0;
                }
                let large = if sweep > 180.0 { 1 } else { 0 };
                svg.push_str(&format!(
                    "<path d=\"M {sx:.2} {sy:.2} A {sr:.2} {sr:.2} 0 {large} 0 {ex:.2} {ey:.2}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"1.6\"/>\n"
                ));
            }
        }
    }
    svg.push_str(&format!(
        "<text x=\"16\" y=\"584\" fill=\"#94a3b8\" font-family=\"monospace\" font-size=\"12\">DXF bounds [{:.2}, {:.2}] to [{:.2}, {:.2}] ({})</text>\n</svg>\n",
        bounds[0],
        bounds[1],
        bounds[2],
        bounds[3],
        escape_xml(dxf_units_label(parsed.units_code))
    ));
    Ok(svg)
}

#[derive(Clone, Copy)]
struct Bbox2d {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
    any: bool,
}

impl Bbox2d {
    fn new() -> Self {
        Self {
            min_x: f64::INFINITY,
            min_y: f64::INFINITY,
            max_x: f64::NEG_INFINITY,
            max_y: f64::NEG_INFINITY,
            any: false,
        }
    }

    fn expand(&mut self, x: f64, y: f64) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        self.any = true;
        self.min_x = self.min_x.min(x);
        self.min_y = self.min_y.min(y);
        self.max_x = self.max_x.max(x);
        self.max_y = self.max_y.max(y);
    }

    fn finish(self) -> Option<[f64; 4]> {
        if self.any {
            Some([self.min_x, self.min_y, self.max_x, self.max_y])
        } else {
            None
        }
    }
}

struct SvgProjector {
    min_x: f64,
    min_y: f64,
    scale: f64,
    offset_x: f64,
    offset_y: f64,
    height: f64,
}

impl SvgProjector {
    fn new(bounds: [f64; 4], width: f64, height: f64, padding: f64) -> Self {
        let span_x = (bounds[2] - bounds[0]).max(1e-6);
        let span_y = (bounds[3] - bounds[1]).max(1e-6);
        let avail_w = (width - padding * 2.0).max(1.0);
        let avail_h = (height - padding * 2.0).max(1.0);
        let scale = (avail_w / span_x).min(avail_h / span_y);
        let offset_x = (width - span_x * scale) * 0.5;
        let offset_y = (height - span_y * scale) * 0.5;
        Self {
            min_x: bounds[0],
            min_y: bounds[1],
            scale,
            offset_x,
            offset_y,
            height,
        }
    }

    fn map(&self, x: f64, y: f64) -> (f64, f64) {
        let sx = self.offset_x + (x - self.min_x) * self.scale;
        let sy = self.height - (self.offset_y + (y - self.min_y) * self.scale);
        (sx, sy)
    }
}

struct GeoCoord {
    x: f64,
    y: f64,
    z: Option<f64>,
}

enum GeoShape {
    Point(GeoCoord),
    Line(Vec<GeoCoord>),
    Polygon(Vec<Vec<GeoCoord>>),
}

struct GeoStats {
    feature_count: usize,
    geometry_counts: BTreeMap<String, usize>,
    bbox: Bbox2d,
    min_z: f64,
    max_z: f64,
    has_z: bool,
    all_wgs84: bool,
    warnings: Vec<String>,
    shapes: Vec<GeoShape>,
}

fn parse_coord(val: &serde_json::Value) -> Option<GeoCoord> {
    let arr = val.as_array()?;
    if arr.len() < 2 {
        return None;
    }
    let x = arr[0].as_f64()?;
    let y = arr[1].as_f64()?;
    let z = arr.get(2).and_then(serde_json::Value::as_f64);
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    Some(GeoCoord { x, y, z })
}

fn parse_coord_seq(val: &serde_json::Value) -> Vec<GeoCoord> {
    val.as_array()
        .map(|arr| arr.iter().filter_map(parse_coord).collect())
        .unwrap_or_default()
}

fn collect_geometry(geom: &serde_json::Value, stats: &mut GeoStats) -> Result<(), AecError> {
    let Some(gtype) = geom.get("type").and_then(serde_json::Value::as_str) else {
        return Err(AecError::InvalidGeoJson(
            "geometry missing 'type' string".to_string(),
        ));
    };
    let coords = geom
        .get("coordinates")
        .ok_or_else(|| AecError::InvalidGeoJson(format!("geometry '{gtype}' missing coordinates")))?;
    *stats.geometry_counts.entry(gtype.to_string()).or_insert(0) += 1;

    let record_pt = |c: &GeoCoord, stats: &mut GeoStats| {
        stats.bbox.expand(c.x, c.y);
        if c.x < -180.0 || c.x > 180.0 || c.y < -90.0 || c.y > 90.0 {
            stats.all_wgs84 = false;
        }
        if let Some(z) = c.z
            && z.is_finite()
        {
            stats.has_z = true;
            stats.min_z = stats.min_z.min(z);
            stats.max_z = stats.max_z.max(z);
        }
    };

    match gtype {
        "Point" => {
            if let Some(pt) = parse_coord(coords) {
                record_pt(&pt, stats);
                stats.shapes.push(GeoShape::Point(pt));
            }
        }
        "MultiPoint" => {
            for pt in parse_coord_seq(coords) {
                record_pt(&pt, stats);
                stats.shapes.push(GeoShape::Point(pt));
            }
        }
        "LineString" => {
            let seq = parse_coord_seq(coords);
            for pt in &seq {
                record_pt(pt, stats);
            }
            if seq.len() >= 2 {
                stats.shapes.push(GeoShape::Line(seq));
            }
        }
        "MultiLineString" => {
            if let Some(lines) = coords.as_array() {
                for line in lines {
                    let seq = parse_coord_seq(line);
                    for pt in &seq {
                        record_pt(pt, stats);
                    }
                    if seq.len() >= 2 {
                        stats.shapes.push(GeoShape::Line(seq));
                    }
                }
            }
        }
        "Polygon" => {
            let rings = parse_polygon_rings(coords, stats, &record_pt);
            if !rings.is_empty() {
                stats.shapes.push(GeoShape::Polygon(rings));
            }
        }
        "MultiPolygon" => {
            if let Some(polys) = coords.as_array() {
                for poly in polys {
                    let rings = parse_polygon_rings(poly, stats, &record_pt);
                    if !rings.is_empty() {
                        stats.shapes.push(GeoShape::Polygon(rings));
                    }
                }
            }
        }
        other => {
            stats
                .warnings
                .push(format!("Unsupported GeoJSON geometry type '{other}'."));
        }
    }
    Ok(())
}

fn parse_polygon_rings(
    val: &serde_json::Value,
    stats: &mut GeoStats,
    record_pt: &dyn Fn(&GeoCoord, &mut GeoStats),
) -> Vec<Vec<GeoCoord>> {
    let mut rings = Vec::new();
    let Some(raw_rings) = val.as_array() else {
        return rings;
    };
    for ring_val in raw_rings {
        let seq = parse_coord_seq(ring_val);
        for pt in &seq {
            record_pt(pt, stats);
        }
        if seq.len() >= 3 {
            let first = &seq[0];
            let last = &seq[seq.len() - 1];
            if (first.x - last.x).abs() > 1e-9 || (first.y - last.y).abs() > 1e-9 {
                stats
                    .warnings
                    .push("Polygon ring is not explicitly closed.".to_string());
            }
            rings.push(seq);
        }
    }
    rings
}

fn parse_geojson_internal(raw: &str) -> Result<GeoStats, AecError> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| AecError::InvalidGeoJson(e.to_string()))?;
    let Some(kind) = val.get("type").and_then(serde_json::Value::as_str) else {
        return Err(AecError::InvalidGeoJson(
            "missing top-level 'type' field".to_string(),
        ));
    };
    let mut stats = GeoStats {
        feature_count: 0,
        geometry_counts: BTreeMap::new(),
        bbox: Bbox2d::new(),
        min_z: f64::INFINITY,
        max_z: f64::NEG_INFINITY,
        has_z: false,
        all_wgs84: true,
        warnings: Vec::new(),
        shapes: Vec::new(),
    };
    match kind {
        "FeatureCollection" => {
            let features = val
                .get("features")
                .and_then(serde_json::Value::as_array)
                .ok_or_else(|| {
                    AecError::InvalidGeoJson("FeatureCollection missing 'features' array".to_string())
                })?;
            stats.feature_count = features.len();
            for feature in features {
                if feature.get("properties").is_none_or(serde_json::Value::is_null) {
                    stats
                        .warnings
                        .push("Feature is missing 'properties' object.".to_string());
                }
                if let Some(geom) = feature.get("geometry")
                    && !geom.is_null()
                {
                    collect_geometry(geom, &mut stats)?;
                }
            }
        }
        "Feature" => {
            stats.feature_count = 1;
            if val.get("properties").is_none_or(serde_json::Value::is_null) {
                stats
                    .warnings
                    .push("Feature is missing 'properties' object.".to_string());
            }
            if let Some(geom) = val.get("geometry")
                && !geom.is_null()
            {
                collect_geometry(geom, &mut stats)?;
            }
        }
        _ => {
            stats.feature_count = 1;
            collect_geometry(&val, &mut stats)?;
        }
    }
    Ok(stats)
}

fn haversine_m(a: &GeoCoord, b: &GeoCoord) -> f64 {
    let lat1 = a.y.to_radians();
    let lat2 = b.y.to_radians();
    let dlat = (b.y - a.y).to_radians();
    let dlon = (b.x - a.x).to_radians();
    let h = (dlat * 0.5).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon * 0.5).sin().powi(2);
    2.0 * EARTH_RADIUS_M * h.clamp(0.0, 1.0).sqrt().asin()
}

fn polyline_length(coords: &[GeoCoord], crs: GeoJsonCrsHint) -> f64 {
    coords
        .windows(2)
        .map(|w| match crs {
            GeoJsonCrsHint::Wgs84LonLat => haversine_m(&w[0], &w[1]),
            _ => (w[1].x - w[0].x).hypot(w[1].y - w[0].y),
        })
        .sum()
}

fn ring_area(coords: &[GeoCoord], crs: GeoJsonCrsHint) -> f64 {
    if coords.len() < 3 {
        return 0.0;
    }
    match crs {
        GeoJsonCrsHint::Wgs84LonLat => {
            let ref_lat = coords.iter().map(|c| c.y).sum::<f64>() / coords.len() as f64;
            let lat_scale = EARTH_RADIUS_M * PI / 180.0;
            let lon_scale = lat_scale * ref_lat.to_radians().cos();
            let mut sum = 0.0;
            for i in 0..coords.len() {
                let a = &coords[i];
                let b = &coords[(i + 1) % coords.len()];
                sum += (a.x * lon_scale) * (b.y * lat_scale) - (b.x * lon_scale) * (a.y * lat_scale);
            }
            (sum * 0.5).abs()
        }
        _ => {
            let mut sum = 0.0;
            for i in 0..coords.len() {
                let a = &coords[i];
                let b = &coords[(i + 1) % coords.len()];
                sum += a.x * b.y - b.x * a.y;
            }
            (sum * 0.5).abs()
        }
    }
}

pub fn inspect_geojson(raw: &str) -> Result<GeoJsonInspection, AecError> {
    let mut stats = parse_geojson_internal(raw)?;
    let bbox = stats.bbox.finish();
    let crs = if bbox.is_none() {
        GeoJsonCrsHint::Unknown
    } else if stats.all_wgs84 {
        GeoJsonCrsHint::Wgs84LonLat
    } else {
        GeoJsonCrsHint::ProjectedPlanar
    };
    let mut total_line_length_m = 0.0;
    let mut total_polygon_area_m2 = 0.0;
    for shape in &stats.shapes {
        match shape {
            GeoShape::Line(seq) => total_line_length_m += polyline_length(seq, crs),
            GeoShape::Polygon(rings) => {
                if let Some(outer) = rings.first() {
                    total_polygon_area_m2 += ring_area(outer, crs);
                }
                for hole in rings.iter().skip(1) {
                    total_polygon_area_m2 = (total_polygon_area_m2 - ring_area(hole, crs)).max(0.0);
                }
            }
            GeoShape::Point(_) => {}
        }
    }
    if stats.feature_count == 0 {
        stats.warnings.push("GeoJSON contains zero features.".to_string());
    }
    let elevation_range = if stats.has_z {
        Some([stats.min_z, stats.max_z])
    } else {
        None
    };
    Ok(GeoJsonInspection {
        feature_count: stats.feature_count,
        geometry_counts: stats.geometry_counts,
        bbox,
        elevation_range,
        coordinate_system_hint: crs,
        total_line_length_m,
        total_polygon_area_m2,
        warnings: stats.warnings,
    })
}

pub fn render_geojson_svg(raw: &str) -> Result<String, AecError> {
    let stats = parse_geojson_internal(raw)?;
    let Some(bounds) = stats.bbox.finish() else {
        return Err(AecError::InvalidGeoJson(
            "GeoJSON contains no drawable coordinates".to_string(),
        ));
    };
    let proj = SvgProjector::new(bounds, 800.0, 600.0, 40.0);
    let mut svg = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 800 600\" width=\"800\" height=\"600\">\n\
         <rect width=\"800\" height=\"600\" fill=\"#0c1821\"/>\n",
    );
    for shape in &stats.shapes {
        match shape {
            GeoShape::Polygon(rings) => {
                let mut d = String::new();
                for ring in rings {
                    for (idx, pt) in ring.iter().enumerate() {
                        let (sx, sy) = proj.map(pt.x, pt.y);
                        if idx == 0 {
                            d.push_str(&format!("M {sx:.2} {sy:.2}"));
                        } else {
                            d.push_str(&format!(" L {sx:.2} {sy:.2}"));
                        }
                    }
                    d.push_str(" Z ");
                }
                svg.push_str(&format!(
                    "<path d=\"{}\" fill=\"#38bdf8\" fill-opacity=\"0.22\" stroke=\"#38bdf8\" stroke-width=\"1.8\" fill-rule=\"evenodd\"/>\n",
                    d.trim()
                ));
            }
            GeoShape::Line(seq) => {
                let mut d = String::new();
                for (idx, pt) in seq.iter().enumerate() {
                    let (sx, sy) = proj.map(pt.x, pt.y);
                    if idx == 0 {
                        d.push_str(&format!("M {sx:.2} {sy:.2}"));
                    } else {
                        d.push_str(&format!(" L {sx:.2} {sy:.2}"));
                    }
                }
                svg.push_str(&format!(
                    "<path d=\"{d}\" fill=\"none\" stroke=\"#fbbf24\" stroke-width=\"2.0\"/>\n"
                ));
            }
            GeoShape::Point(pt) => {
                let (sx, sy) = proj.map(pt.x, pt.y);
                svg.push_str(&format!(
                    "<circle cx=\"{sx:.2}\" cy=\"{sy:.2}\" r=\"4.5\" fill=\"#34d399\" stroke=\"#064e3b\" stroke-width=\"1.2\"/>\n"
                ));
            }
        }
    }
    svg.push_str(&format!(
        "<text x=\"16\" y=\"584\" fill=\"#94a3b8\" font-family=\"monospace\" font-size=\"12\">GeoJSON bounds [{:.4}, {:.4}] to [{:.4}, {:.4}] ({} features)</text>\n</svg>\n",
        bounds[0], bounds[1], bounds[2], bounds[3], stats.feature_count
    ));
    Ok(svg)
}

pub fn evaluate_boq(raw: &str) -> Result<BoqReport, AecError> {
    let doc: BoqDocument =
        serde_json::from_str(raw).map_err(|e| AecError::InvalidBoq(e.to_string()))?;
    let mut warnings = Vec::new();
    let mut division_subtotals: BTreeMap<String, f64> = BTreeMap::new();
    let mut direct_subtotal = 0.0;

    if doc.project.trim().is_empty() {
        warnings.push("BOQ project name is empty.".to_string());
    }
    if doc.currency.trim().is_empty() {
        warnings.push("BOQ currency is empty.".to_string());
    }
    if doc.contingency_pct < 0.0 || !doc.contingency_pct.is_finite() {
        warnings.push("BOQ contingency_pct must be a finite non-negative number.".to_string());
    }
    if doc.items.is_empty() {
        warnings.push("BOQ contains no line items.".to_string());
    }

    for item in &doc.items {
        if item.description.trim().is_empty() {
            warnings.push(format!("BOQ item '{}' has empty description.", item.code));
        }
        if item.unit.trim().is_empty() {
            warnings.push(format!("BOQ item '{}' has empty unit.", item.code));
        }
        if item.quantity < 0.0 || !item.quantity.is_finite() {
            warnings.push(format!("BOQ item '{}' has invalid quantity.", item.code));
            continue;
        }
        if item.unit_rate < 0.0 || !item.unit_rate.is_finite() {
            warnings.push(format!("BOQ item '{}' has invalid unit_rate.", item.code));
            continue;
        }
        let line_total = item.quantity * item.unit_rate;
        direct_subtotal += line_total;
        let div = if item.division.trim().is_empty() {
            "Unassigned".to_string()
        } else {
            item.division.trim().to_string()
        };
        *division_subtotals.entry(div).or_insert(0.0) += line_total;
    }

    let pct = if doc.contingency_pct.is_finite() && doc.contingency_pct >= 0.0 {
        doc.contingency_pct
    } else {
        0.0
    };
    let contingency_amount = direct_subtotal * (pct / 100.0);
    let grand_total = direct_subtotal + contingency_amount;
    let valid = warnings.is_empty();

    Ok(BoqReport {
        project: doc.project,
        currency: doc.currency,
        item_count: doc.items.len(),
        division_subtotals,
        direct_subtotal,
        contingency_pct: pct,
        contingency_amount,
        grand_total,
        valid,
        warnings,
    })
}

pub fn evaluate_calc_sheet(raw: &str) -> Result<CalcSheetReport, AecError> {
    let doc: CalcSheetDocument =
        serde_json::from_str(raw).map_err(|e| AecError::InvalidCalcSheet(e.to_string()))?;
    let mut warnings = Vec::new();
    if doc.design_code.trim().is_empty() {
        warnings.push("Calculation sheet missing design_code.".to_string());
    }
    if doc.units.trim().is_empty() {
        warnings.push("Calculation sheet missing units declaration.".to_string());
    }
    if doc.checks.is_empty() {
        warnings.push("Calculation sheet contains no checks.".to_string());
    }

    let mut checks = Vec::with_capacity(doc.checks.len());
    let mut failed_check_ids = Vec::new();
    let mut max_utilization = 0.0f64;

    for input in doc.checks {
        if !input.demand.is_finite() || !input.capacity.is_finite() || input.capacity <= 0.0 {
            warnings.push(format!(
                "Check '{}' has non-positive or invalid capacity.",
                input.id
            ));
            failed_check_ids.push(input.id.clone());
            checks.push(CalcCheckResult {
                id: input.id,
                label: input.label,
                demand: input.demand,
                capacity: input.capacity,
                unit: input.unit,
                utilization: f64::INFINITY,
                passed: false,
                equation: input.equation,
                notes: input.notes,
            });
            continue;
        }
        let utilization = input.demand / input.capacity;
        let passed = utilization <= 1.0;
        if utilization > max_utilization {
            max_utilization = utilization;
        }
        if !passed {
            failed_check_ids.push(input.id.clone());
        }
        checks.push(CalcCheckResult {
            id: input.id,
            label: input.label,
            demand: input.demand,
            capacity: input.capacity,
            unit: input.unit,
            utilization,
            passed,
            equation: input.equation,
            notes: input.notes,
        });
    }

    let all_passed = failed_check_ids.is_empty() && !checks.is_empty();
    Ok(CalcSheetReport {
        id: doc.id,
        title: doc.title,
        discipline: doc.discipline,
        design_code: doc.design_code,
        units: doc.units,
        datum: doc.datum,
        checks,
        all_passed,
        failed_check_ids,
        max_utilization,
        warnings,
        review_disclaimer: AEC_REVIEW_DISCLAIMER.to_string(),
    })
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_IFC: &str = "\
ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');
FILE_NAME('massing.ifc','2026-01-01T00:00:00',('Meerai'),('Studio'),'','','');
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCPROJECT('0001',$,'Pavilion Study',$,$,$,$,$,#2);
#2=IFCUNITASSIGNMENT((#3,#4));
#3=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);
#4=IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.);
#5=IFCSITE('0002',$,'Main Parcel',$,$,$,$,$,.ELEMENT.,$,$,$,$,$);
#6=IFCBUILDING('0003',$,'Main Building',$,$,$,$,$,.ELEMENT.,$,$,$);
#7=IFCBUILDINGSTOREY('0004',$,'Level 01',$,$,$,$,$,.ELEMENT.,0.0);
#8=IFCSPACE('0005',$,'Lobby',$,$,$,$,$,.ELEMENT.,$,$);
#9=IFCWALL('0006',$,'North Wall',$,$,$,$,$);
#10=IFCWALL('0007',$,'South Wall',$,$,$,$,$);
#11=IFCSLAB('0008',$,'Ground Slab',$,$,$,$,$);
#12=IFCBEAM('0009',$,'Roof Beam',$,$,$,$,$);
ENDSEC;
END-ISO-10303-21;
";

    const SAMPLE_DXF: &str = "\
0
SECTION
2
HEADER
9
$ACADVER
1
AC1027
9
$INSUNITS
70
4
0
ENDSEC
0
SECTION
2
TABLES
0
TABLE
2
LAYER
0
LAYER
2
A-WALL
0
LAYER
2
A-DOOR
0
ENDTAB
0
ENDSEC
0
SECTION
2
ENTITIES
0
LINE
8
A-WALL
10
0.0
20
0.0
11
6000.0
21
0.0
0
LWPOLYLINE
8
A-WALL
70
1
10
0.0
20
0.0
10
6000.0
20
0.0
10
6000.0
20
4000.0
10
0.0
20
4000.0
0
CIRCLE
8
A-DOOR
10
1000.0
20
0.0
40
900.0
0
ARC
8
A-DOOR
10
1000.0
20
0.0
40
900.0
50
0.0
51
90.0
0
ENDSEC
0
EOF
";

    const SAMPLE_GEOJSON: &str = r#"{
  "type": "FeatureCollection",
  "features": [
    {
      "type": "Feature",
      "properties": { "name": "Parcel A" },
      "geometry": {
        "type": "Polygon",
        "coordinates": [[
          [-122.4000, 37.7800, 10.0],
          [-122.3990, 37.7800, 11.0],
          [-122.3990, 37.7810, 12.5],
          [-122.4000, 37.7810, 10.5],
          [-122.4000, 37.7800, 10.0]
        ]]
      }
    },
    {
      "type": "Feature",
      "properties": { "name": "Access Road" },
      "geometry": {
        "type": "LineString",
        "coordinates": [
          [-122.4005, 37.7805, 9.5],
          [-122.3995, 37.7805, 11.2]
        ]
      }
    },
    {
      "type": "Feature",
      "properties": { "name": "Benchmark" },
      "geometry": {
        "type": "Point",
        "coordinates": [-122.4000, 37.7800, 10.0]
      }
    }
  ]
}"#;

    #[test]
    fn inspects_valid_and_invalid_ifc() {
        let report = inspect_ifc(SAMPLE_IFC).unwrap();
        assert_eq!(report.schema.as_deref(), Some("IFC4"));
        assert_eq!(report.project_name.as_deref(), Some("Pavilion Study"));
        assert_eq!(report.site_count, 1);
        assert_eq!(report.building_count, 1);
        assert_eq!(report.storey_count, 1);
        assert_eq!(report.space_count, 1);
        assert_eq!(report.total_entities, 12);
        assert_eq!(report.element_counts.get("IFCWALL"), Some(&2));
        assert_eq!(report.element_counts.get("IFCSLAB"), Some(&1));
        assert_eq!(report.element_counts.get("IFCBEAM"), Some(&1));
        assert!(report.units_declared);
        assert!(report.warnings.is_empty());

        let warn_report = inspect_ifc(
            "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\nENDSEC;\n",
        )
        .unwrap();
        assert!(!warn_report.warnings.is_empty());

        assert!(inspect_ifc("not an ifc file").is_err());
    }

    #[test]
    fn inspects_and_renders_dxf() {
        let report = inspect_dxf(SAMPLE_DXF).unwrap();
        assert_eq!(report.acad_version.as_deref(), Some("AC1027"));
        assert_eq!(report.units, "mm");
        assert!(report.layers.contains(&"A-WALL".to_string()));
        assert!(report.layers.contains(&"A-DOOR".to_string()));
        assert_eq!(report.entity_counts.get("LINE"), Some(&1));
        assert_eq!(report.entity_counts.get("LWPOLYLINE"), Some(&1));
        assert_eq!(report.entity_counts.get("CIRCLE"), Some(&1));
        assert_eq!(report.entity_counts.get("ARC"), Some(&1));
        assert_eq!(report.total_entities, 4);
        assert!(report.bbox.is_some());
        assert!(report.warnings.is_empty());

        let svg = render_dxf_svg(SAMPLE_DXF).unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("<line"));
        assert!(svg.contains("<path"));
        assert!(svg.contains("<circle"));

        let unitless = SAMPLE_DXF.replace("70\n4", "70\n0");
        let unitless_report = inspect_dxf(&unitless).unwrap();
        assert_eq!(unitless_report.units, "unitless");
        assert!(
            unitless_report
                .warnings
                .iter()
                .any(|w| w.contains("unitless"))
        );

        assert!(inspect_dxf("broken").is_err());
        assert!(render_dxf_svg("0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n").is_err());
    }

    #[test]
    fn inspects_and_renders_geojson() {
        let report = inspect_geojson(SAMPLE_GEOJSON).unwrap();
        assert_eq!(report.feature_count, 3);
        assert_eq!(report.coordinate_system_hint, GeoJsonCrsHint::Wgs84LonLat);
        assert_eq!(report.elevation_range, Some([9.5, 12.5]));
        assert!(report.total_polygon_area_m2 > 5_000.0);
        assert!(report.total_line_length_m > 50.0);
        assert!(report.warnings.is_empty());

        let svg = render_geojson_svg(SAMPLE_GEOJSON).unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("fill-opacity"));
        assert!(svg.contains("<circle"));

        let planar = r#"{
          "type": "FeatureCollection",
          "features": [{
            "type": "Feature",
            "properties": {},
            "geometry": {
              "type": "Polygon",
              "coordinates": [[[0,0],[10,0],[10,5],[0,5],[0,0]]]
            }
          }]
        }"#;
        let planar_report = inspect_geojson(planar).unwrap();
        assert_eq!(
            planar_report.coordinate_system_hint,
            GeoJsonCrsHint::Wgs84LonLat
        );
        assert!(planar_report.warnings.is_empty());

        let large_projected = r#"{
          "type": "Polygon",
          "coordinates": [[[1000,2000],[1010,2000],[1010,2005],[1000,2005],[1000,2000]]]
        }"#;
        let proj_report = inspect_geojson(large_projected).unwrap();
        assert_eq!(
            proj_report.coordinate_system_hint,
            GeoJsonCrsHint::ProjectedPlanar
        );
        assert!((proj_report.total_polygon_area_m2 - 50.0).abs() < 1e-6);

        let unclosed = r#"{
          "type": "FeatureCollection",
          "features": [{
            "type": "Feature",
            "geometry": { "type": "Polygon", "coordinates": [[[0,0],[10,0],[10,10]]] }
          }]
        }"#;
        let warn_report = inspect_geojson(unclosed).unwrap();
        assert!(warn_report.warnings.iter().any(|w| w.contains("closed")));
        assert!(warn_report.warnings.iter().any(|w| w.contains("properties")));
    }

    #[test]
    fn evaluates_boq_and_calc_sheets() {
        let boq = r#"{
          "project": "Pavilion",
          "currency": "USD",
          "contingencyPct": 10,
          "items": [
            { "code": "03-100", "division": "03 Concrete", "description": "Slab", "unit": "m3", "quantity": 10, "unitRate": 150 },
            { "code": "05-100", "division": "05 Metals", "description": "Beam", "unit": "kg", "quantity": 500, "unitRate": 3 }
          ]
        }"#;
        let boq_report = evaluate_boq(boq).unwrap();
        assert!(boq_report.valid);
        assert!((boq_report.direct_subtotal - 3000.0).abs() < 1e-6);
        assert!((boq_report.contingency_amount - 300.0).abs() < 1e-6);
        assert!((boq_report.grand_total - 3300.0).abs() < 1e-6);

        let calc_fail = r#"{
          "id": "beam-01",
          "title": "Main Girder Check",
          "discipline": "structural",
          "designCode": "AISC 360",
          "units": "kN-m",
          "datum": "EL +0.000",
          "checks": [
            { "id": "flex", "label": "Flexure", "demand": 180.0, "capacity": 200.0, "unit": "kN-m" },
            { "id": "shear", "label": "Shear", "demand": 120.0, "capacity": 100.0, "unit": "kN" }
          ]
        }"#;
        let calc_report = evaluate_calc_sheet(calc_fail).unwrap();
        assert!(!calc_report.all_passed);
        assert_eq!(calc_report.failed_check_ids, vec!["shear".to_string()]);
        assert!((calc_report.max_utilization - 1.2).abs() < 1e-6);
        assert!(calc_report.review_disclaimer.contains("PE"));
    }
}
