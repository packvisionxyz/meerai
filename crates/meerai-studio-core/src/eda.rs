use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const EDA_REVIEW_DISCLAIMER: &str = "Preliminary automated EDA check only. Full ERC, DRC, DFM, and qualified electrical engineer review are required before fabrication.";

#[derive(Debug, Error)]
pub enum EdaError {
    #[error("invalid KiCad schematic: {0}")]
    InvalidSchematic(String),
    #[error("invalid KiCad PCB: {0}")]
    InvalidPcb(String),
    #[error("invalid Gerber file: {0}")]
    InvalidGerber(String),
    #[error("invalid SPICE netlist: {0}")]
    InvalidSpice(String),
    #[error("invalid BOM JSON: {0}")]
    InvalidBom(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchematicInspection {
    pub version: Option<String>,
    pub generator: Option<String>,
    pub paper: Option<String>,
    pub symbol_count: usize,
    pub designators: Vec<String>,
    pub power_symbol_count: usize,
    pub label_count: usize,
    pub global_label_count: usize,
    pub unannotated_refs: Vec<String>,
    pub duplicate_refs: Vec<String>,
    pub warnings: Vec<String>,
    pub review_disclaimer: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PcbInspection {
    pub version: Option<String>,
    pub copper_layers: Vec<String>,
    pub net_count: usize,
    pub footprint_count: usize,
    pub segment_count: usize,
    pub via_count: usize,
    pub outline_bbox_mm: Option<[f64; 4]>,
    pub width_mm: Option<f64>,
    pub height_mm: Option<f64>,
    pub min_track_width_mm: Option<f64>,
    pub min_via_drill_mm: Option<f64>,
    pub warnings: Vec<String>,
    pub review_disclaimer: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GerberInspection {
    pub format_spec: Option<String>,
    pub units: String,
    pub aperture_count: usize,
    pub draw_count: usize,
    pub flash_count: usize,
    pub bbox: Option<[f64; 4]>,
    pub warnings: Vec<String>,
    pub review_disclaimer: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpiceInspection {
    pub title: Option<String>,
    pub component_counts: BTreeMap<String, usize>,
    pub total_components: usize,
    pub model_count: usize,
    pub subckt_count: usize,
    pub analyses: Vec<String>,
    pub has_ground_node: bool,
    pub has_end_directive: bool,
    pub warnings: Vec<String>,
    pub review_disclaimer: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BomDocument {
    pub project: String,
    pub currency: String,
    #[serde(default = "default_build_qty")]
    pub build_quantity: u32,
    pub items: Vec<BomItem>,
}

fn default_build_qty() -> u32 {
    1
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BomItem {
    pub designator: String,
    #[serde(default)]
    pub mpn: String,
    #[serde(default)]
    pub footprint: String,
    #[serde(default)]
    pub value: String,
    pub quantity: u32,
    pub unit_price: f64,
    #[serde(default)]
    pub dnp: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BomReport {
    pub project: String,
    pub currency: String,
    pub build_quantity: u32,
    pub populated_count: usize,
    pub dnp_count: usize,
    pub unique_mpn_count: usize,
    pub unit_board_cost: f64,
    pub batch_total_cost: f64,
    pub valid: bool,
    pub warnings: Vec<String>,
    pub review_disclaimer: String,
}

#[derive(Clone, Debug)]
enum Sexp {
    Atom(String),
    List(Vec<Sexp>),
}

impl Sexp {
    fn as_atom(&self) -> Option<&str> {
        match self {
            Self::Atom(s) => Some(s.as_str()),
            Self::List(_) => None,
        }
    }

    fn as_list(&self) -> Option<&[Sexp]> {
        match self {
            Self::List(items) => Some(items.as_slice()),
            Self::Atom(_) => None,
        }
    }

    fn head(&self) -> Option<&str> {
        self.as_list()?.first()?.as_atom()
    }

    fn children(&self) -> &[Sexp] {
        match self {
            Self::List(items) => &items[..],
            Self::Atom(_) => &[],
        }
    }
}

fn parse_sexp(input: &str) -> Result<Sexp, String> {
    let mut chars = input.char_indices().peekable();
    let mut stack: Vec<Vec<Sexp>> = Vec::new();
    let mut root: Option<Sexp> = None;

    while let Some((_, ch)) = chars.next() {
        match ch {
            '(' => stack.push(Vec::new()),
            ')' => {
                let list = stack.pop().ok_or_else(|| "unmatched ')'".to_string())?;
                let node = Sexp::List(list);
                if let Some(parent) = stack.last_mut() {
                    parent.push(node);
                } else {
                    root = Some(node);
                    break;
                }
            }
            '"' => {
                let mut val = String::new();
                let mut escaped = false;
                for (_, c) in chars.by_ref() {
                    if escaped {
                        val.push(c);
                        escaped = false;
                    } else if c == '\\' {
                        escaped = true;
                    } else if c == '"' {
                        break;
                    } else {
                        val.push(c);
                    }
                }
                if let Some(parent) = stack.last_mut() {
                    parent.push(Sexp::Atom(val));
                }
            }
            c if c.is_whitespace() => {}
            first => {
                let mut atom = String::new();
                atom.push(first);
                while let Some(&(_, next_c)) = chars.peek() {
                    if next_c.is_whitespace() || next_c == '(' || next_c == ')' || next_c == '"' {
                        break;
                    }
                    atom.push(next_c);
                    chars.next();
                }
                if let Some(parent) = stack.last_mut() {
                    parent.push(Sexp::Atom(atom));
                }
            }
        }
    }

    if !stack.is_empty() {
        return Err("unclosed '('".to_string());
    }
    root.ok_or_else(|| "empty S-expression".to_string())
}

fn child_atom(node: &Sexp, key: &str) -> Option<String> {
    node.children().iter().find_map(|c| {
        if c.head() == Some(key) {
            c.as_list()?.get(1)?.as_atom().map(ToOwned::to_owned)
        } else {
            None
        }
    })
}

fn child_f64_pair(node: &Sexp, key: &str) -> Option<(f64, f64)> {
    node.children().iter().find_map(|c| {
        if c.head() == Some(key) {
            let items = c.as_list()?;
            let x = items.get(1)?.as_atom()?.parse::<f64>().ok()?;
            let y = items.get(2)?.as_atom()?.parse::<f64>().ok()?;
            if x.is_finite() && y.is_finite() {
                Some((x, y))
            } else {
                None
            }
        } else {
            None
        }
    })
}

pub fn inspect_kicad_sch(raw: &str) -> Result<SchematicInspection, EdaError> {
    let root = parse_sexp(raw).map_err(EdaError::InvalidSchematic)?;
    if root.head() != Some("kicad_sch") {
        return Err(EdaError::InvalidSchematic(
            "root expression is not (kicad_sch ...)".to_string(),
        ));
    }
    let version = child_atom(&root, "version");
    let generator = child_atom(&root, "generator");
    let paper = child_atom(&root, "paper");

    let mut symbol_count = 0usize;
    let mut power_symbol_count = 0usize;
    let mut label_count = 0usize;
    let mut global_label_count = 0usize;
    let mut designators = Vec::new();
    let mut seen = BTreeSet::new();
    let mut duplicates = BTreeSet::new();
    let mut unannotated = BTreeSet::new();
    let mut has_pwr_flag = false;

    for child in root.children() {
        match child.head() {
            Some("symbol") => {
                symbol_count += 1;
                let lib_id = child_atom(child, "lib_id").unwrap_or_default();
                if lib_id.contains("PWR_FLAG") {
                    has_pwr_flag = true;
                }
                if lib_id.starts_with("power:") {
                    power_symbol_count += 1;
                }
                let mut ref_des = None;
                for prop in child.children() {
                    if prop.head() == Some("property")
                        && prop.as_list().and_then(|l| l.get(1)).and_then(Sexp::as_atom)
                            == Some("Reference")
                    {
                        ref_des = prop
                            .as_list()
                            .and_then(|l| l.get(2))
                            .and_then(Sexp::as_atom)
                            .map(ToOwned::to_owned);
                        break;
                    }
                }
                if let Some(r) = ref_des {
                    if r.starts_with('#') {
                        if !lib_id.starts_with("power:") {
                            power_symbol_count += 1;
                        }
                    } else {
                        if r.contains('?') {
                            unannotated.insert(r.clone());
                        }
                        if !seen.insert(r.clone()) {
                            duplicates.insert(r.clone());
                        }
                        designators.push(r);
                    }
                }
            }
            Some("label") => label_count += 1,
            Some("global_label") | Some("hierarchical_label") => global_label_count += 1,
            _ => {}
        }
    }

    let mut warnings = Vec::new();
    if symbol_count == 0 {
        warnings.push("Schematic contains zero placed symbols.".to_string());
    }
    if !unannotated.is_empty() {
        warnings.push(format!(
            "Unannotated reference designators: {}.",
            unannotated.iter().cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    if !duplicates.is_empty() {
        warnings.push(format!(
            "Duplicate reference designators: {}.",
            duplicates.iter().cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    if power_symbol_count > 0 && !has_pwr_flag {
        warnings.push("Power symbols found without PWR_FLAG; verify ERC power-pin rules.".to_string());
    }

    Ok(SchematicInspection {
        version,
        generator,
        paper,
        symbol_count,
        designators,
        power_symbol_count,
        label_count,
        global_label_count,
        unannotated_refs: unannotated.into_iter().collect(),
        duplicate_refs: duplicates.into_iter().collect(),
        warnings,
        review_disclaimer: EDA_REVIEW_DISCLAIMER.to_string(),
    })
}

struct PcbSeg {
    layer: String,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    width: f64,
}

struct PcbVia {
    x: f64,
    y: f64,
    size: f64,
    drill: f64,
}

struct PcbOutlineLine {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
}

struct PcbOutlineRect {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
}

struct PcbFootprint {
    x: f64,
    y: f64,
    ref_des: Option<String>,
}

struct ParsedPcb {
    version: Option<String>,
    copper_layers: Vec<String>,
    net_count: usize,
    footprints: Vec<PcbFootprint>,
    segments: Vec<PcbSeg>,
    vias: Vec<PcbVia>,
    outline_lines: Vec<PcbOutlineLine>,
    outline_rects: Vec<PcbOutlineRect>,
    bbox: Bbox2d,
    outline_bbox: Bbox2d,
    min_track_width: Option<f64>,
    min_via_drill: Option<f64>,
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
        self.any
            .then_some([self.min_x, self.min_y, self.max_x, self.max_y])
    }
}

fn parse_pcb_internal(raw: &str) -> Result<ParsedPcb, EdaError> {
    let root = parse_sexp(raw).map_err(EdaError::InvalidPcb)?;
    if root.head() != Some("kicad_pcb") {
        return Err(EdaError::InvalidPcb(
            "root expression is not (kicad_pcb ...)".to_string(),
        ));
    }
    let version = child_atom(&root, "version");
    let mut copper_layers = Vec::new();
    let mut net_count = 0usize;
    let mut footprints = Vec::new();
    let mut segments = Vec::new();
    let mut vias = Vec::new();
    let mut outline_lines = Vec::new();
    let mut outline_rects = Vec::new();
    let mut bbox = Bbox2d::new();
    let mut outline_bbox = Bbox2d::new();
    let mut min_track_width: Option<f64> = None;
    let mut min_via_drill: Option<f64> = None;

    for child in root.children() {
        match child.head() {
            Some("layers") => {
                for layer in child.children().iter().skip(1) {
                    if let Some(items) = layer.as_list() {
                        let name = items.get(1).and_then(Sexp::as_atom);
                        let ltype = items.get(2).and_then(Sexp::as_atom);
                        if let (Some(n), Some("signal" | "power")) = (name, ltype) {
                            copper_layers.push(n.to_string());
                        }
                    }
                }
            }
            Some("net") => net_count += 1,
            Some("footprint") => {
                if let Some((x, y)) = child_f64_pair(child, "at") {
                    bbox.expand(x, y);
                    let ref_des = child.children().iter().find_map(|c| {
                        if c.head() == Some("fp_text")
                            && c.as_list().and_then(|l| l.get(1)).and_then(Sexp::as_atom)
                                == Some("reference")
                        {
                            c.as_list()
                                .and_then(|l| l.get(2))
                                .and_then(Sexp::as_atom)
                                .map(ToOwned::to_owned)
                        } else {
                            None
                        }
                    });
                    footprints.push(PcbFootprint { x, y, ref_des });
                }
            }
            Some("segment") => {
                if let (Some((x1, y1)), Some((x2, y2))) =
                    (child_f64_pair(child, "start"), child_f64_pair(child, "end"))
                {
                    let width = child_atom(child, "width")
                        .and_then(|s| s.parse::<f64>().ok())
                        .unwrap_or(0.25);
                    let layer = child_atom(child, "layer").unwrap_or_else(|| "F.Cu".to_string());
                    bbox.expand(x1, y1);
                    bbox.expand(x2, y2);
                    min_track_width = Some(min_track_width.map_or(width, |m| m.min(width)));
                    segments.push(PcbSeg {
                        layer,
                        x1,
                        y1,
                        x2,
                        y2,
                        width,
                    });
                }
            }
            Some("via") => {
                if let Some((x, y)) = child_f64_pair(child, "at") {
                    let size = child_atom(child, "size")
                        .and_then(|s| s.parse::<f64>().ok())
                        .unwrap_or(0.6);
                    let drill = child_atom(child, "drill")
                        .and_then(|s| s.parse::<f64>().ok())
                        .unwrap_or(0.3);
                    bbox.expand(x - size * 0.5, y - size * 0.5);
                    bbox.expand(x + size * 0.5, y + size * 0.5);
                    min_via_drill = Some(min_via_drill.map_or(drill, |m| m.min(drill)));
                    vias.push(PcbVia { x, y, size, drill });
                }
            }
            Some("gr_line") => {
                if child_atom(child, "layer").as_deref() == Some("Edge.Cuts")
                    && let (Some((x1, y1)), Some((x2, y2))) =
                        (child_f64_pair(child, "start"), child_f64_pair(child, "end"))
                {
                    outline_bbox.expand(x1, y1);
                    outline_bbox.expand(x2, y2);
                    bbox.expand(x1, y1);
                    bbox.expand(x2, y2);
                    outline_lines.push(PcbOutlineLine { x1, y1, x2, y2 });
                }
            }
            Some("gr_rect") => {
                if child_atom(child, "layer").as_deref() == Some("Edge.Cuts")
                    && let (Some((x1, y1)), Some((x2, y2))) =
                        (child_f64_pair(child, "start"), child_f64_pair(child, "end"))
                {
                    outline_bbox.expand(x1, y1);
                    outline_bbox.expand(x2, y2);
                    bbox.expand(x1, y1);
                    bbox.expand(x2, y2);
                    outline_rects.push(PcbOutlineRect { x1, y1, x2, y2 });
                }
            }
            _ => {}
        }
    }

    Ok(ParsedPcb {
        version,
        copper_layers,
        net_count,
        footprints,
        segments,
        vias,
        outline_lines,
        outline_rects,
        bbox,
        outline_bbox,
        min_track_width,
        min_via_drill,
    })
}

pub fn inspect_kicad_pcb(raw: &str) -> Result<PcbInspection, EdaError> {
    let parsed = parse_pcb_internal(raw)?;
    let outline_bbox_mm = parsed.outline_bbox.finish();
    let (width_mm, height_mm) = match outline_bbox_mm {
        Some([x1, y1, x2, y2]) => (Some(x2 - x1), Some(y2 - y1)),
        None => (None, None),
    };
    let mut warnings = Vec::new();
    if outline_bbox_mm.is_none() {
        warnings.push("Missing Edge.Cuts board outline.".to_string());
    }
    if let Some(w) = parsed.min_track_width
        && w < 0.1
    {
        warnings.push(format!(
            "Minimum track width {w:.3} mm is below standard 0.100 mm DFM floor."
        ));
    }
    if let Some(d) = parsed.min_via_drill
        && d < 0.3
    {
        warnings.push(format!(
            "Minimum via drill {d:.3} mm is below standard 0.300 mm DFM floor."
        ));
    }
    if parsed.copper_layers.is_empty() {
        warnings.push("No copper layers declared in PCB header.".to_string());
    }

    Ok(PcbInspection {
        version: parsed.version,
        copper_layers: parsed.copper_layers,
        net_count: parsed.net_count,
        footprint_count: parsed.footprints.len(),
        segment_count: parsed.segments.len(),
        via_count: parsed.vias.len(),
        outline_bbox_mm,
        width_mm,
        height_mm,
        min_track_width_mm: parsed.min_track_width,
        min_via_drill_mm: parsed.min_via_drill,
        warnings,
        review_disclaimer: EDA_REVIEW_DISCLAIMER.to_string(),
    })
}

pub fn render_kicad_pcb_svg(raw: &str) -> Result<String, EdaError> {
    let parsed = parse_pcb_internal(raw)?;
    let Some(bounds) = parsed.bbox.finish() else {
        return Err(EdaError::InvalidPcb(
            "PCB contains no drawable geometry".to_string(),
        ));
    };
    let proj = SvgProjector::new(bounds, 800.0, 600.0, 44.0);
    let mut svg = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 800 600\" width=\"800\" height=\"600\">\n\
         <rect width=\"800\" height=\"600\" fill=\"#06231a\"/>\n",
    );
    for r in &parsed.outline_rects {
        let (x1, y1) = proj.map(r.x1.min(r.x2), r.y1.min(r.y2));
        let (x2, y2) = proj.map(r.x1.max(r.x2), r.y1.max(r.y2));
        svg.push_str(&format!(
            "<rect x=\"{x1:.2}\" y=\"{y1:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"#0b3d2e\" stroke=\"#facc15\" stroke-width=\"2\"/>\n",
            (x2 - x1).abs(),
            (y2 - y1).abs()
        ));
    }
    for l in &parsed.outline_lines {
        let (x1, y1) = proj.map(l.x1, l.y1);
        let (x2, y2) = proj.map(l.x2, l.y2);
        svg.push_str(&format!(
            "<line x1=\"{x1:.2}\" y1=\"{y1:.2}\" x2=\"{x2:.2}\" y2=\"{y2:.2}\" stroke=\"#facc15\" stroke-width=\"2\"/>\n"
        ));
    }
    for seg in &parsed.segments {
        let color = if seg.layer.starts_with("B.") {
            "#60a5fa"
        } else {
            "#f87171"
        };
        let (x1, y1) = proj.map(seg.x1, seg.y1);
        let (x2, y2) = proj.map(seg.x2, seg.y2);
        let sw = (seg.width * proj.scale).clamp(1.2, 10.0);
        svg.push_str(&format!(
            "<line x1=\"{x1:.2}\" y1=\"{y1:.2}\" x2=\"{x2:.2}\" y2=\"{y2:.2}\" stroke=\"{color}\" stroke-width=\"{sw:.2}\" stroke-linecap=\"round\"/>\n"
        ));
    }
    for via in &parsed.vias {
        let (x, y) = proj.map(via.x, via.y);
        let ro = (via.size * 0.5 * proj.scale).max(3.0);
        let ri = (via.drill * 0.5 * proj.scale).max(1.2);
        svg.push_str(&format!(
            "<circle cx=\"{x:.2}\" cy=\"{y:.2}\" r=\"{ro:.2}\" fill=\"#eab308\"/>\n\
             <circle cx=\"{x:.2}\" cy=\"{y:.2}\" r=\"{ri:.2}\" fill=\"#06231a\"/>\n"
        ));
    }
    for fp in &parsed.footprints {
        let (x, y) = proj.map(fp.x, fp.y);
        svg.push_str(&format!(
            "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"12\" height=\"8\" rx=\"1\" fill=\"none\" stroke=\"#e2e8f0\" stroke-width=\"1.2\"/>\n",
            x - 6.0,
            y - 4.0
        ));
        if let Some(ref_des) = &fp.ref_des {
            svg.push_str(&format!(
                "<text x=\"{:.2}\" y=\"{:.2}\" fill=\"#f8fafc\" font-family=\"monospace\" font-size=\"10\">{}</text>\n",
                x + 8.0,
                y + 3.0,
                escape_xml(ref_des)
            ));
        }
    }
    svg.push_str(&format!(
        "<text x=\"16\" y=\"584\" fill=\"#94a3b8\" font-family=\"monospace\" font-size=\"12\">PCB: {} footprints, {} segments, {} vias</text>\n</svg>\n",
        parsed.footprints.len(),
        parsed.segments.len(),
        parsed.vias.len()
    ));
    Ok(svg)
}

struct GerberDraw {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
}

struct ParsedGerber {
    format_spec: Option<String>,
    units: String,
    dec_places: i32,
    aperture_count: usize,
    draws: Vec<GerberDraw>,
    flashes: Vec<(f64, f64)>,
    bbox: Bbox2d,
}

fn parse_gerber_coord(token: &str, dec_places: i32) -> Option<f64> {
    let raw = token.parse::<f64>().ok()?;
    let scale = 10f64.powi(dec_places.max(0));
    Some(raw / scale)
}

fn parse_gerber_axis(line: &str, axis: char, dec_places: i32) -> Option<f64> {
    let idx = line.find(axis)?;
    let rest = &line[idx + 1..];
    let mut digits = String::new();
    for (i, ch) in rest.char_indices() {
        if ch.is_ascii_digit() || (i == 0 && (ch == '-' || ch == '+')) {
            digits.push(ch);
        } else {
            break;
        }
    }
    if digits.is_empty() {
        None
    } else {
        parse_gerber_coord(&digits, dec_places)
    }
}

fn parse_gerber_internal(raw: &str) -> Result<ParsedGerber, EdaError> {
    if !raw.contains("M02*") && !raw.contains("%FS") && !raw.contains("D01*") && !raw.contains("D03*")
    {
        return Err(EdaError::InvalidGerber(
            "missing RS-274X Gerber directives".to_string(),
        ));
    }
    let mut format_spec = None;
    let mut units = "unspecified".to_string();
    let mut dec_places = 4i32;
    let mut aperture_count = 0usize;
    let mut cur_x = 0.0f64;
    let mut cur_y = 0.0f64;
    let mut draws = Vec::new();
    let mut flashes = Vec::new();
    let mut bbox = Bbox2d::new();

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if let Some(fs_idx) = line.find("%FS") {
            let spec = line[fs_idx..].trim_matches('%').trim_end_matches('*');
            format_spec = Some(spec.to_string());
            if let Some(y_idx) = spec.find('Y')
                && spec.len() >= y_idx + 3
                && let Ok(dec) = spec[y_idx + 2..y_idx + 3].parse::<i32>()
            {
                dec_places = dec;
            }
            continue;
        }
        if line.contains("%MOMM*%") {
            units = "mm".to_string();
            continue;
        }
        if line.contains("%MOIN*%") {
            units = "in".to_string();
            continue;
        }
        if line.starts_with("%ADD") {
            aperture_count += 1;
            continue;
        }
        if line.ends_with("D01*") || line.ends_with("D02*") || line.ends_with("D03*") {
            let nx = parse_gerber_axis(line, 'X', dec_places).unwrap_or(cur_x);
            let ny = parse_gerber_axis(line, 'Y', dec_places).unwrap_or(cur_y);
            if line.ends_with("D01*") {
                bbox.expand(cur_x, cur_y);
                bbox.expand(nx, ny);
                draws.push(GerberDraw {
                    x1: cur_x,
                    y1: cur_y,
                    x2: nx,
                    y2: ny,
                });
            } else if line.ends_with("D03*") {
                bbox.expand(nx, ny);
                flashes.push((nx, ny));
            }
            cur_x = nx;
            cur_y = ny;
        }
    }

    Ok(ParsedGerber {
        format_spec,
        units,
        dec_places,
        aperture_count,
        draws,
        flashes,
        bbox,
    })
}

pub fn inspect_gerber(raw: &str) -> Result<GerberInspection, EdaError> {
    let parsed = parse_gerber_internal(raw)?;
    let _ = parsed.dec_places;
    let mut warnings = Vec::new();
    if parsed.units == "unspecified" {
        warnings.push("Missing %MOMM*% or %MOIN*% unit directive.".to_string());
    }
    if parsed.format_spec.is_none() {
        warnings.push("Missing %FSLAX...% format specification.".to_string());
    }
    if parsed.draws.is_empty() && parsed.flashes.is_empty() {
        warnings.push("Gerber layer contains no draw or flash commands.".to_string());
    }
    Ok(GerberInspection {
        format_spec: parsed.format_spec,
        units: parsed.units,
        aperture_count: parsed.aperture_count,
        draw_count: parsed.draws.len(),
        flash_count: parsed.flashes.len(),
        bbox: parsed.bbox.finish(),
        warnings,
        review_disclaimer: EDA_REVIEW_DISCLAIMER.to_string(),
    })
}

pub fn render_gerber_svg(raw: &str) -> Result<String, EdaError> {
    let parsed = parse_gerber_internal(raw)?;
    let Some(bounds) = parsed.bbox.finish() else {
        return Err(EdaError::InvalidGerber(
            "Gerber contains no drawable coordinates".to_string(),
        ));
    };
    let proj = SvgProjector::new(bounds, 800.0, 600.0, 44.0);
    let mut svg = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 800 600\" width=\"800\" height=\"600\">\n\
         <rect width=\"800\" height=\"600\" fill=\"#0f172a\"/>\n",
    );
    for d in &parsed.draws {
        let (x1, y1) = proj.map(d.x1, d.y1);
        let (x2, y2) = proj.map(d.x2, d.y2);
        svg.push_str(&format!(
            "<line x1=\"{x1:.2}\" y1=\"{y1:.2}\" x2=\"{x2:.2}\" y2=\"{y2:.2}\" stroke=\"#38bdf8\" stroke-width=\"2\" stroke-linecap=\"round\"/>\n"
        ));
    }
    for (fx, fy) in &parsed.flashes {
        let (x, y) = proj.map(*fx, *fy);
        svg.push_str(&format!(
            "<circle cx=\"{x:.2}\" cy=\"{y:.2}\" r=\"4.5\" fill=\"#fbbf24\"/>\n"
        ));
    }
    svg.push_str(&format!(
        "<text x=\"16\" y=\"584\" fill=\"#94a3b8\" font-family=\"monospace\" font-size=\"12\">Gerber ({}) — {} draws, {} flashes</text>\n</svg>\n",
        escape_xml(&parsed.units),
        parsed.draws.len(),
        parsed.flashes.len()
    ));
    Ok(svg)
}

pub fn inspect_spice(raw: &str) -> Result<SpiceInspection, EdaError> {
    let lines: Vec<&str> = raw.lines().collect();
    if lines.is_empty() {
        return Err(EdaError::InvalidSpice("empty SPICE netlist".to_string()));
    }
    let title = lines
        .first()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.starts_with('.'));
    let mut component_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut model_count = 0usize;
    let mut subckt_count = 0usize;
    let mut analyses = Vec::new();
    let mut has_ground_node = false;
    let mut has_end_directive = false;

    for (idx, raw_line) in lines.iter().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('*') || (idx == 0 && title.is_some()) {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with(".end") && !lower.starts_with(".ends") {
            has_end_directive = true;
            continue;
        }
        if lower.starts_with(".model") {
            model_count += 1;
            continue;
        }
        if lower.starts_with(".subckt") {
            subckt_count += 1;
            continue;
        }
        if lower.starts_with(".tran")
            || lower.starts_with(".ac")
            || lower.starts_with(".dc")
            || lower.starts_with(".op")
        {
            if let Some(cmd) = lower.split_whitespace().next() {
                analyses.push(cmd.to_string());
            }
            continue;
        }
        if line.starts_with('.') {
            continue;
        }
        let prefix = line
            .chars()
            .next()
            .map(|c| c.to_ascii_uppercase())
            .unwrap_or('?');
        if matches!(prefix, 'R' | 'C' | 'L' | 'D' | 'Q' | 'M' | 'V' | 'I' | 'X') {
            *component_counts.entry(prefix.to_string()).or_insert(0) += 1;
            if line.split_whitespace().skip(1).take(3).any(|tok| tok == "0") {
                has_ground_node = true;
            }
        }
    }

    let total_components: usize = component_counts.values().sum();
    if total_components == 0 && !has_end_directive {
        return Err(EdaError::InvalidSpice(
            "no SPICE components or .end directive found".to_string(),
        ));
    }

    let mut warnings = Vec::new();
    if !has_ground_node {
        warnings.push("No reference ground node '0' detected.".to_string());
    }
    if !has_end_directive {
        warnings.push("Missing .end directive.".to_string());
    }
    if analyses.is_empty() {
        warnings.push("No simulation analysis directive (.tran/.ac/.dc/.op) found.".to_string());
    }

    Ok(SpiceInspection {
        title,
        component_counts,
        total_components,
        model_count,
        subckt_count,
        analyses,
        has_ground_node,
        has_end_directive,
        warnings,
        review_disclaimer: EDA_REVIEW_DISCLAIMER.to_string(),
    })
}

pub fn evaluate_bom(raw: &str) -> Result<BomReport, EdaError> {
    let doc: BomDocument =
        serde_json::from_str(raw).map_err(|e| EdaError::InvalidBom(e.to_string()))?;
    let mut warnings = Vec::new();
    if doc.project.trim().is_empty() {
        warnings.push("BOM project name is empty.".to_string());
    }
    if doc.items.is_empty() {
        warnings.push("BOM contains no line items.".to_string());
    }
    if doc.build_quantity == 0 {
        warnings.push("BOM build_quantity must be >= 1.".to_string());
    }

    let mut populated_count = 0usize;
    let mut dnp_count = 0usize;
    let mut mpns = BTreeSet::new();
    let mut unit_board_cost = 0.0f64;

    for item in &doc.items {
        if item.dnp {
            dnp_count += 1;
            continue;
        }
        populated_count += 1;
        if item.mpn.trim().is_empty() {
            warnings.push(format!("BOM item '{}' is missing MPN.", item.designator));
        } else {
            mpns.insert(item.mpn.trim().to_string());
        }
        if item.footprint.trim().is_empty() {
            warnings.push(format!(
                "BOM item '{}' is missing footprint.",
                item.designator
            ));
        }
        if !item.unit_price.is_finite() || item.unit_price < 0.0 {
            warnings.push(format!(
                "BOM item '{}' has invalid unit_price.",
                item.designator
            ));
            continue;
        }
        unit_board_cost += item.unit_price * f64::from(item.quantity);
    }

    let batch_total_cost = unit_board_cost * f64::from(doc.build_quantity);
    let valid = warnings.is_empty();

    Ok(BomReport {
        project: doc.project,
        currency: doc.currency,
        build_quantity: doc.build_quantity,
        populated_count,
        dnp_count,
        unique_mpn_count: mpns.len(),
        unit_board_cost,
        batch_total_cost,
        valid,
        warnings,
        review_disclaimer: EDA_REVIEW_DISCLAIMER.to_string(),
    })
}

struct SvgProjector {
    min_x: f64,
    min_y: f64,
    scale: f64,
    offset_x: f64,
    offset_y: f64,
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
        }
    }

    fn map(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.offset_x + (x - self.min_x) * self.scale,
            self.offset_y + (y - self.min_y) * self.scale,
        )
    }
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

    const SAMPLE_SCH: &str = r##"(kicad_sch (version 20231120) (generator "eeschema") (paper "A4")
      (symbol (lib_id "Device:R") (property "Reference" "R1"))
      (symbol (lib_id "Device:C") (property "Reference" "C1"))
      (symbol (lib_id "power:GND") (property "Reference" "#PWR01"))
      (symbol (lib_id "power:PWR_FLAG") (property "Reference" "#FLG01"))
      (label "VCC")
      (global_label "USB_D_P")
    )"##;

    const SAMPLE_PCB: &str = r#"(kicad_pcb (version 20240108)
      (layers (0 "F.Cu" signal) (31 "B.Cu" signal) (44 "Edge.Cuts" user))
      (net 0 "")
      (net 1 "GND")
      (net 2 "VCC")
      (gr_rect (start 0 0) (end 50 30) (layer "Edge.Cuts"))
      (footprint "Resistor_SMD:R_0603" (at 10 15) (fp_text reference "R1"))
      (footprint "Capacitor_SMD:C_0603" (at 20 15) (fp_text reference "C1"))
      (segment (start 10 15) (end 20 15) (width 0.25) (layer "F.Cu"))
      (segment (start 20 15) (end 30 20) (width 0.2) (layer "B.Cu"))
      (via (at 20 15) (size 0.6) (drill 0.3))
    )"#;

    const SAMPLE_GERBER: &str = "\
%FSLAX46Y46*%
%MOMM*%
%ADD10C,0.2500*%
X0Y0D02*
X250000Y0D01*
X250000Y150000D01*
X125000Y75000D03*
M02*
";

    const SAMPLE_SPICE: &str = "\
* RC low-pass filter
V1 in 0 AC 1
R1 in out 1k
C1 out 0 1u
.ac dec 10 10 100k
.end
";

    #[test]
    fn inspects_kicad_schematic_and_flags_issues() {
        let ok = inspect_kicad_sch(SAMPLE_SCH).unwrap();
        assert_eq!(ok.version.as_deref(), Some("20231120"));
        assert_eq!(ok.designators, vec!["R1", "C1"]);
        assert_eq!(ok.label_count, 1);
        assert_eq!(ok.global_label_count, 1);
        assert!(ok.warnings.is_empty());

        let bad = inspect_kicad_sch(
            r##"(kicad_sch (symbol (lib_id "Device:R") (property "Reference" "R?")) (symbol (lib_id "Device:R") (property "Reference" "R?")) (symbol (lib_id "power:GND") (property "Reference" "#PWR01")))"##,
        )
        .unwrap();
        assert!(!bad.unannotated_refs.is_empty());
        assert!(!bad.duplicate_refs.is_empty());
        assert!(bad.warnings.iter().any(|w| w.contains("PWR_FLAG")));
        assert!(inspect_kicad_sch("(not_a_sch)").is_err());
    }

    #[test]
    fn inspects_and_renders_kicad_pcb() {
        let ok = inspect_kicad_pcb(SAMPLE_PCB).unwrap();
        assert_eq!(ok.copper_layers, vec!["F.Cu", "B.Cu"]);
        assert_eq!(ok.net_count, 3);
        assert_eq!(ok.footprint_count, 2);
        assert_eq!(ok.segment_count, 2);
        assert_eq!(ok.via_count, 1);
        assert_eq!(ok.width_mm, Some(50.0));
        assert_eq!(ok.height_mm, Some(30.0));
        assert!(ok.warnings.is_empty());

        let svg = render_kicad_pcb_svg(SAMPLE_PCB).unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("#facc15"));
        assert!(svg.contains("R1"));

        let dfm_bad = SAMPLE_PCB.replace("(width 0.25)", "(width 0.05)").replace("(drill 0.3)", "(drill 0.15)");
        let bad = inspect_kicad_pcb(&dfm_bad).unwrap();
        assert!(bad.warnings.iter().any(|w| w.contains("track width")));
        assert!(bad.warnings.iter().any(|w| w.contains("via drill")));
    }

    #[test]
    fn inspects_and_renders_gerber_and_spice_and_bom() {
        let g = inspect_gerber(SAMPLE_GERBER).unwrap();
        assert_eq!(g.units, "mm");
        assert_eq!(g.aperture_count, 1);
        assert_eq!(g.draw_count, 2);
        assert_eq!(g.flash_count, 1);
        assert!(g.warnings.is_empty());
        let g_svg = render_gerber_svg(SAMPLE_GERBER).unwrap();
        assert!(g_svg.contains("<svg"));

        let sp = inspect_spice(SAMPLE_SPICE).unwrap();
        assert_eq!(sp.total_components, 3);
        assert!(sp.has_ground_node);
        assert!(sp.has_end_directive);
        assert_eq!(sp.analyses, vec![".ac"]);
        assert!(sp.warnings.is_empty());

        let bom = r#"{
          "project": "Sensor Node",
          "currency": "USD",
          "buildQuantity": 10,
          "items": [
            { "designator": "U1", "mpn": "ESP32-S3", "footprint": "QFN-56", "value": "MCU", "quantity": 1, "unitPrice": 3.5, "dnp": false },
            { "designator": "R1", "mpn": "RC0603FR-0710KL", "footprint": "R_0603", "value": "10k", "quantity": 4, "unitPrice": 0.05, "dnp": false },
            { "designator": "J2", "mpn": "", "footprint": "", "value": "Debug", "quantity": 1, "unitPrice": 1.0, "dnp": true }
          ]
        }"#;
        let report = evaluate_bom(bom).unwrap();
        assert!(report.valid);
        assert_eq!(report.populated_count, 2);
        assert_eq!(report.dnp_count, 1);
        assert_eq!(report.unique_mpn_count, 2);
        assert!((report.unit_board_cost - 3.7).abs() < 1e-6);
        assert!((report.batch_total_cost - 37.0).abs() < 1e-6);
    }
}
