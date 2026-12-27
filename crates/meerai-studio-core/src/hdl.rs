use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const HDL_REVIEW_DISCLAIMER: &str = "Preliminary automated HDL check only. Full simulation, formal verification, STA, DRC, and LVS signoff are required before tapeout or deployment.";

#[derive(Debug, Error)]
pub enum HdlError {
    #[error("invalid RTL source: {0}")]
    InvalidRtl(String),
    #[error("invalid SDC timing constraint: {0}")]
    InvalidSdc(String),
    #[error("invalid VCD waveform: {0}")]
    InvalidVcd(String),
    #[error("invalid LEF/DEF layout: {0}")]
    InvalidLayout(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RtlInspection {
    pub timescale: Option<String>,
    pub default_nettype: Option<String>,
    pub modules: Vec<String>,
    pub input_ports: usize,
    pub output_ports: usize,
    pub inout_ports: usize,
    pub parameter_count: usize,
    pub always_ff_count: usize,
    pub always_comb_count: usize,
    pub always_latch_count: usize,
    pub always_legacy_count: usize,
    pub warnings: Vec<String>,
    pub review_disclaimer: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SdcClock {
    pub name: String,
    pub period_ns: f64,
    pub frequency_mhz: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SdcInspection {
    pub clocks: Vec<SdcClock>,
    pub input_delay_count: usize,
    pub output_delay_count: usize,
    pub false_path_count: usize,
    pub multicycle_path_count: usize,
    pub warnings: Vec<String>,
    pub review_disclaimer: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcdSignalInfo {
    pub id: String,
    pub name: String,
    pub width: usize,
    pub transitions: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcdInspection {
    pub timescale: Option<String>,
    pub signal_count: usize,
    pub signals: Vec<VcdSignalInfo>,
    pub end_time: u64,
    pub total_transitions: usize,
    pub unknown_state_count: usize,
    pub warnings: Vec<String>,
    pub review_disclaimer: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IcLayoutInspection {
    pub format: String,
    pub version: Option<String>,
    pub design_name: Option<String>,
    pub units_per_micron: Option<f64>,
    pub die_area_um: Option<[f64; 4]>,
    pub die_area_um2: Option<f64>,
    pub component_count: usize,
    pub pin_count: usize,
    pub net_count: usize,
    pub special_net_count: usize,
    pub layers: Vec<String>,
    pub warnings: Vec<String>,
    pub review_disclaimer: String,
}

fn strip_sv_comments(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    out.push('\n');
                }
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

fn first_word_after(line: &str, keyword: &str) -> Option<String> {
    let idx = line.find(keyword)?;
    let rest = line[idx + keyword.len()..].trim();
    let word: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '$')
        .collect();
    (!word.is_empty()).then_some(word)
}

fn has_word(line: &str, word: &str) -> bool {
    line.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .any(|tok| tok == word)
}

pub fn inspect_rtl(raw: &str) -> Result<RtlInspection, HdlError> {
    if raw.trim().is_empty() {
        return Err(HdlError::InvalidRtl("empty RTL source".to_string()));
    }
    let clean = strip_sv_comments(raw);
    let mut timescale = None;
    let mut default_nettype = None;
    let mut modules = Vec::new();
    let mut input_ports = 0usize;
    let mut output_ports = 0usize;
    let mut inout_ports = 0usize;
    let mut parameter_count = 0usize;
    let mut always_ff_count = 0usize;
    let mut always_comb_count = 0usize;
    let mut always_latch_count = 0usize;
    let mut always_legacy_count = 0usize;
    let mut blocking_in_ff = false;
    let mut in_always_ff = false;
    let mut ff_depth = 0usize;

    for raw_line in clean.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("`timescale") {
            timescale = Some(rest.trim().to_string());
            continue;
        }
        if let Some(rest) = line.strip_prefix("`default_nettype") {
            default_nettype = rest.split_whitespace().next().map(ToOwned::to_owned);
            continue;
        }
        if line.starts_with("module ")
            && let Some(name) = first_word_after(line, "module ")
        {
            modules.push(name);
        }
        if has_word(line, "input") {
            input_ports += 1;
        }
        if has_word(line, "output") {
            output_ports += 1;
        }
        if has_word(line, "inout") {
            inout_ports += 1;
        }
        if has_word(line, "parameter") || has_word(line, "localparam") {
            parameter_count += 1;
        }
        if has_word(line, "always_ff") {
            always_ff_count += 1;
            in_always_ff = true;
            ff_depth = 0;
        } else if has_word(line, "always_comb") {
            always_comb_count += 1;
        } else if has_word(line, "always_latch") {
            always_latch_count += 1;
        } else if has_word(line, "always") {
            always_legacy_count += 1;
        }

        if in_always_ff {
            if has_word(line, "begin") {
                ff_depth += 1;
            }
            if has_word(line, "end") {
                if ff_depth <= 1 {
                    in_always_ff = false;
                    ff_depth = 0;
                } else {
                    ff_depth -= 1;
                }
            } else if line.contains(" = ") && !line.contains("<=") && !line.contains("==") {
                blocking_in_ff = true;
            }
        }
    }

    let mut warnings = Vec::new();
    if modules.is_empty() {
        warnings.push("No Verilog/SystemVerilog module declaration found.".to_string());
    }
    if default_nettype.as_deref() != Some("none") {
        warnings.push("Missing '`default_nettype none' directive.".to_string());
    }
    if always_latch_count > 0 {
        warnings.push("Inferred latch block (always_latch) detected.".to_string());
    }
    if blocking_in_ff {
        warnings.push("Possible blocking assignment '=' inside always_ff block.".to_string());
    }

    Ok(RtlInspection {
        timescale,
        default_nettype,
        modules,
        input_ports,
        output_ports,
        inout_ports,
        parameter_count,
        always_ff_count,
        always_comb_count,
        always_latch_count,
        always_legacy_count,
        warnings,
        review_disclaimer: HDL_REVIEW_DISCLAIMER.to_string(),
    })
}

pub fn inspect_sdc(raw: &str) -> Result<SdcInspection, HdlError> {
    if raw.trim().is_empty() {
        return Err(HdlError::InvalidSdc("empty SDC file".to_string()));
    }
    let mut clocks = Vec::new();
    let mut input_delay_count = 0usize;
    let mut output_delay_count = 0usize;
    let mut false_path_count = 0usize;
    let mut multicycle_path_count = 0usize;
    let mut warnings = Vec::new();

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with("create_clock") {
            let tokens: Vec<&str> = line.split_whitespace().collect();
            let mut name = "clk".to_string();
            let mut period_ns = 0.0f64;
            for pair in tokens.windows(2) {
                if pair[0] == "-name" {
                    name = pair[1].trim_matches(['{', '}', '"']).to_string();
                } else if pair[0] == "-period" {
                    period_ns = pair[1].parse::<f64>().unwrap_or(0.0);
                }
            }
            if period_ns <= 0.0 || !period_ns.is_finite() {
                warnings.push(format!("Clock '{name}' has invalid or missing -period."));
            } else {
                clocks.push(SdcClock {
                    name,
                    period_ns,
                    frequency_mhz: 1000.0 / period_ns,
                });
            }
        } else if line.starts_with("set_input_delay") {
            input_delay_count += 1;
        } else if line.starts_with("set_output_delay") {
            output_delay_count += 1;
        } else if line.starts_with("set_false_path") {
            false_path_count += 1;
        } else if line.starts_with("set_multicycle_path") {
            multicycle_path_count += 1;
        }
    }

    if clocks.is_empty() {
        warnings.push("No valid create_clock constraint found.".to_string());
    }
    if input_delay_count == 0 {
        warnings.push("No set_input_delay constraints found.".to_string());
    }
    if output_delay_count == 0 {
        warnings.push("No set_output_delay constraints found.".to_string());
    }

    Ok(SdcInspection {
        clocks,
        input_delay_count,
        output_delay_count,
        false_path_count,
        multicycle_path_count,
        warnings,
        review_disclaimer: HDL_REVIEW_DISCLAIMER.to_string(),
    })
}

struct ParsedVcd {
    timescale: Option<String>,
    signals: Vec<(String, String, usize)>,
    events: BTreeMap<String, Vec<(u64, String)>>,
    end_time: u64,
    total_transitions: usize,
    unknown_state_count: usize,
}

fn parse_vcd_internal(raw: &str) -> Result<ParsedVcd, HdlError> {
    if !raw.contains("$enddefinitions") {
        return Err(HdlError::InvalidVcd(
            "missing $enddefinitions directive".to_string(),
        ));
    }
    let mut timescale = None;
    let mut in_timescale = false;
    let mut in_dump = false;
    let mut signals = Vec::new();
    let mut seen_ids = BTreeSet::new();
    let mut events: BTreeMap<String, Vec<(u64, String)>> = BTreeMap::new();
    let mut cur_time = 0u64;
    let mut end_time = 0u64;
    let mut total_transitions = 0usize;
    let mut unknown_state_count = 0usize;

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if !in_dump {
            if line.starts_with("$timescale") {
                let inline = line
                    .trim_start_matches("$timescale")
                    .replace("$end", "")
                    .trim()
                    .to_string();
                if !inline.is_empty() {
                    timescale = Some(inline);
                } else {
                    in_timescale = true;
                }
                continue;
            }
            if in_timescale {
                let cleaned = line.replace("$end", "").trim().to_string();
                if !cleaned.is_empty() {
                    timescale = Some(cleaned);
                }
                if line.contains("$end") {
                    in_timescale = false;
                }
                continue;
            }
            if line.starts_with("$var") {
                let toks: Vec<&str> = line.split_whitespace().collect();
                if toks.len() >= 5 {
                    let width = toks[2].parse::<usize>().unwrap_or(1).max(1);
                    let id = toks[3].to_string();
                    let name = toks[4].to_string();
                    if seen_ids.insert(id.clone()) {
                        signals.push((id.clone(), name, width));
                        events.entry(id).or_default();
                    }
                }
                continue;
            }
            if line.starts_with("$enddefinitions") {
                in_dump = true;
            }
            continue;
        }

        if line.starts_with('$') {
            continue;
        }
        if let Some(t_str) = line.strip_prefix('#') {
            if let Ok(t) = t_str.trim().parse::<u64>() {
                cur_time = t;
                end_time = end_time.max(t);
            }
            continue;
        }
        if line.starts_with('b') || line.starts_with('B') {
            let mut parts = line[1..].split_whitespace();
            if let (Some(bits), Some(id)) = (parts.next(), parts.next()) {
                let lower = bits.to_ascii_lowercase();
                if lower.contains('x') || lower.contains('z') {
                    unknown_state_count += 1;
                }
                events
                    .entry(id.to_string())
                    .or_default()
                    .push((cur_time, lower));
                total_transitions += 1;
            }
        } else if let Some(first) = line.chars().next()
            && matches!(first, '0' | '1' | 'x' | 'X' | 'z' | 'Z')
            && line.len() >= 2
        {
            let val = first.to_ascii_lowercase().to_string();
            let id = line[1..].trim().to_string();
            if val == "x" || val == "z" {
                unknown_state_count += 1;
            }
            events.entry(id).or_default().push((cur_time, val));
            total_transitions += 1;
        }
    }

    Ok(ParsedVcd {
        timescale,
        signals,
        events,
        end_time,
        total_transitions,
        unknown_state_count,
    })
}

pub fn inspect_vcd(raw: &str) -> Result<VcdInspection, HdlError> {
    let parsed = parse_vcd_internal(raw)?;
    let signals: Vec<VcdSignalInfo> = parsed
        .signals
        .iter()
        .map(|(id, name, width)| VcdSignalInfo {
            id: id.clone(),
            name: name.clone(),
            width: *width,
            transitions: parsed.events.get(id).map_or(0, Vec::len),
        })
        .collect();
    let mut warnings = Vec::new();
    if signals.is_empty() {
        warnings.push("VCD contains no signal declarations.".to_string());
    }
    if parsed.unknown_state_count > 0 {
        warnings.push(format!(
            "Detected {} unknown/high-Z (x/z) transitions.",
            parsed.unknown_state_count
        ));
    }
    Ok(VcdInspection {
        timescale: parsed.timescale,
        signal_count: signals.len(),
        signals,
        end_time: parsed.end_time,
        total_transitions: parsed.total_transitions,
        unknown_state_count: parsed.unknown_state_count,
        warnings,
        review_disclaimer: HDL_REVIEW_DISCLAIMER.to_string(),
    })
}

pub fn render_vcd_svg(raw: &str) -> Result<String, HdlError> {
    let parsed = parse_vcd_internal(raw)?;
    if parsed.signals.is_empty() {
        return Err(HdlError::InvalidVcd(
            "VCD contains no signals to render".to_string(),
        ));
    }
    let rows = parsed.signals.len().min(16);
    let width = 800.0;
    let label_w = 140.0;
    let plot_w = width - label_w - 24.0;
    let row_h = 38.0;
    let top_pad = 36.0;
    let height = top_pad + (rows as f64) * row_h + 34.0;
    let t_max = (parsed.end_time.max(1)) as f64;
    let x_for = |t: u64| label_w + ((t as f64) / t_max) * plot_w;

    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width:.0} {height:.0}\" width=\"{width:.0}\" height=\"{height:.0}\">\n\
         <rect width=\"{width:.0}\" height=\"{height:.0}\" fill=\"#0b1120\"/>\n\
         <text x=\"16\" y=\"22\" fill=\"#cbd5e1\" font-family=\"monospace\" font-size=\"12\">VCD Waveform ({}) — 0 to {}</text>\n",
        escape_xml(parsed.timescale.as_deref().unwrap_or("unspecified")),
        parsed.end_time
    );

    for (row_idx, (id, name, sig_width)) in parsed.signals.iter().take(rows).enumerate() {
        let y_top = top_pad + (row_idx as f64) * row_h + 6.0;
        let y_mid = y_top + 12.0;
        let y_bot = y_top + 24.0;
        svg.push_str(&format!(
            "<line x1=\"{label_w:.0}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#1e293b\" stroke-width=\"1\"/>\n\
             <text x=\"14\" y=\"{:.1}\" fill=\"#94a3b8\" font-family=\"monospace\" font-size=\"11\">{}</text>\n",
            y_bot + 6.0,
            label_w + plot_w,
            y_bot + 6.0,
            y_mid + 4.0,
            escape_xml(name)
        ));
        let evs = parsed.events.get(id).map(Vec::as_slice).unwrap_or(&[]);
        if evs.is_empty() {
            continue;
        }
        if *sig_width == 1 {
            let mut d = String::new();
            let mut prev_y = y_mid;
            for (idx, (t, val)) in evs.iter().enumerate() {
                let x = x_for(*t);
                let y = match val.as_str() {
                    "1" => y_top,
                    "0" => y_bot,
                    _ => y_mid,
                };
                if idx == 0 {
                    d.push_str(&format!("M {x:.1} {y:.1}"));
                } else {
                    d.push_str(&format!(" L {x:.1} {prev_y:.1} L {x:.1} {y:.1}"));
                }
                prev_y = y;
            }
            d.push_str(&format!(" L {:.1} {prev_y:.1}", label_w + plot_w));
            svg.push_str(&format!(
                "<path d=\"{d}\" fill=\"none\" stroke=\"#34d399\" stroke-width=\"1.8\"/>\n"
            ));
        } else {
            for (idx, (t, val)) in evs.iter().enumerate() {
                let x1 = x_for(*t);
                let x2 = evs
                    .get(idx + 1)
                    .map_or(label_w + plot_w, |(nt, _)| x_for(*nt));
                let stroke = if val.contains('x') || val.contains('z') {
                    "#f87171"
                } else {
                    "#38bdf8"
                };
                let label = format_bin_label(val);
                svg.push_str(&format!(
                    "<polygon points=\"{x1:.1},{y_mid:.1} {:.1},{y_top:.1} {:.1},{y_top:.1} {x2:.1},{y_mid:.1} {:.1},{y_bot:.1} {:.1},{y_bot:.1}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"1.4\"/>\n",
                    (x1 + 3.0).min(x2),
                    (x2 - 3.0).max(x1),
                    (x2 - 3.0).max(x1),
                    (x1 + 3.0).min(x2),
                ));
                if x2 - x1 > 28.0 {
                    svg.push_str(&format!(
                        "<text x=\"{:.1}\" y=\"{:.1}\" fill=\"{stroke}\" font-family=\"monospace\" font-size=\"10\" text-anchor=\"middle\">{}</text>\n",
                        (x1 + x2) * 0.5,
                        y_mid + 3.5,
                        escape_xml(&label)
                    ));
                }
            }
        }
    }
    svg.push_str("</svg>\n");
    Ok(svg)
}

fn format_bin_label(bits: &str) -> String {
    if bits.contains('x') || bits.contains('z') {
        bits.to_ascii_uppercase()
    } else if let Ok(v) = u64::from_str_radix(bits, 2) {
        format!("0x{v:X}")
    } else {
        bits.to_string()
    }
}

pub fn inspect_ic_layout(raw: &str) -> Result<IcLayoutInspection, HdlError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(HdlError::InvalidLayout("empty LEF/DEF file".to_string()));
    }
    let is_def = trimmed.contains("DESIGN ") || trimmed.contains("DIEAREA ");
    let is_lef = trimmed.contains("LAYER ") || trimmed.contains("MACRO ");
    if !is_def && !is_lef {
        return Err(HdlError::InvalidLayout(
            "missing LEF/DEF keywords (DESIGN/DIEAREA/LAYER/MACRO)".to_string(),
        ));
    }
    let format = if is_def { "def" } else { "lef" }.to_string();
    let mut version = None;
    let mut design_name = None;
    let mut units_per_micron = None;
    let mut die_area_raw: Option<[f64; 4]> = None;
    let mut component_count = 0usize;
    let mut pin_count = 0usize;
    let mut net_count = 0usize;
    let mut special_net_count = 0usize;
    let mut layers = BTreeSet::new();

    for raw_line in trimmed.lines() {
        let line = raw_line.trim();
        if line.starts_with("VERSION ") {
            version = line
                .split_whitespace()
                .nth(1)
                .map(|s| s.trim_end_matches(';').to_string());
        } else if line.starts_with("DESIGN ") {
            design_name = line
                .split_whitespace()
                .nth(1)
                .map(|s| s.trim_end_matches(';').to_string());
        } else if line.starts_with("UNITS DISTANCE MICRONS ") {
            units_per_micron = line
                .split_whitespace()
                .nth(3)
                .and_then(|s| s.trim_end_matches(';').parse::<f64>().ok())
                .filter(|v| *v > 0.0 && v.is_finite());
        } else if line.starts_with("DIEAREA ") {
            let nums: Vec<f64> = line
                .split(|c: char| !c.is_ascii_digit() && c != '-' && c != '.')
                .filter(|s| !s.is_empty())
                .filter_map(|s| s.parse::<f64>().ok())
                .collect();
            if nums.len() >= 4 {
                die_area_raw = Some([nums[0], nums[1], nums[2], nums[3]]);
            }
        } else if line.starts_with("COMPONENTS ") {
            component_count = line
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(0);
        } else if line.starts_with("PINS ") {
            pin_count = line
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(0);
        } else if line.starts_with("NETS ") {
            net_count = line
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(0);
        } else if line.starts_with("SPECIALNETS ") {
            special_net_count = line
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(0);
        } else if line.starts_with("LAYER ")
            && let Some(name) = line.split_whitespace().nth(1)
        {
            layers.insert(name.trim_end_matches(';').to_string());
        }
    }

    let scale = units_per_micron.unwrap_or(1000.0);
    let die_area_um = die_area_raw.map(|[x1, y1, x2, y2]| {
        [x1 / scale, y1 / scale, x2 / scale, y2 / scale]
    });
    let die_area_um2 = die_area_um.map(|[x1, y1, x2, y2]| ((x2 - x1) * (y2 - y1)).abs());
    let mut warnings = Vec::new();
    if is_def && die_area_um.is_none() {
        warnings.push("DEF missing DIEAREA bounds.".to_string());
    }
    if is_def && units_per_micron.is_none() {
        warnings.push("DEF missing UNITS DISTANCE MICRONS (assumed 1000).".to_string());
    }

    Ok(IcLayoutInspection {
        format,
        version,
        design_name,
        units_per_micron,
        die_area_um,
        die_area_um2,
        component_count,
        pin_count,
        net_count,
        special_net_count,
        layers: layers.into_iter().collect(),
        warnings,
        review_disclaimer: HDL_REVIEW_DISCLAIMER.to_string(),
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

    const SAMPLE_SV: &str = r#"
`timescale 1ns/1ps
`default_nettype none
module alu8 #(
    parameter WIDTH = 8
) (
    input  logic clk,
    input  logic rst_n,
    input  logic [WIDTH-1:0] a,
    input  logic [WIDTH-1:0] b,
    output logic [WIDTH-1:0] y
);
    always_ff @(posedge clk or negedge rst_n) begin
        if (!rst_n) begin
            y <= '0;
        end else begin
            y <= a + b;
        end
    end
endmodule
"#;

    const SAMPLE_SDC: &str = "\
create_clock -name sys_clk -period 10.0 [get_ports clk]
set_input_delay -clock sys_clk 2.0 [get_ports {a b}]
set_output_delay -clock sys_clk 2.5 [get_ports y]
set_false_path -from [get_ports rst_n]
";

    const SAMPLE_VCD: &str = "\
$timescale 1ns $end
$scope module tb $end
$var wire 1 ! clk $end
$var wire 8 \" data $end
$upscope $end
$enddefinitions $end
#0
0!
b00000000 \"
#5
1!
b00001010 \"
#10
0!
b0000xxxx \"
";

    const SAMPLE_DEF: &str = "\
VERSION 5.8 ;
DESIGN alu8 ;
UNITS DISTANCE MICRONS 1000 ;
DIEAREA ( 0 0 ) ( 100000 50000 ) ;
COMPONENTS 42 ;
END COMPONENTS
PINS 27 ;
END PINS
NETS 64 ;
END NETS
";

    #[test]
    fn inspects_systemverilog_rtl_and_flags_lint_issues() {
        let ok = inspect_rtl(SAMPLE_SV).unwrap();
        assert_eq!(ok.modules, vec!["alu8"]);
        assert_eq!(ok.default_nettype.as_deref(), Some("none"));
        assert_eq!(ok.input_ports, 4);
        assert_eq!(ok.output_ports, 1);
        assert_eq!(ok.parameter_count, 1);
        assert_eq!(ok.always_ff_count, 1);
        assert!(ok.warnings.is_empty());

        let bad = inspect_rtl(
            "module bad(input logic clk, output logic q);\n  always_ff @(posedge clk) begin\n    q = 1'b1;\n  end\n  always_latch q = 1'b0;\nendmodule\n",
        )
        .unwrap();
        assert!(bad.warnings.iter().any(|w| w.contains("default_nettype")));
        assert!(bad.warnings.iter().any(|w| w.contains("always_latch")));
        assert!(bad.warnings.iter().any(|w| w.contains("blocking")));
    }

    #[test]
    fn inspects_sdc_vcd_and_def_layout() {
        let sdc = inspect_sdc(SAMPLE_SDC).unwrap();
        assert_eq!(sdc.clocks.len(), 1);
        assert!((sdc.clocks[0].frequency_mhz - 100.0).abs() < 1e-6);
        assert_eq!(sdc.input_delay_count, 1);
        assert_eq!(sdc.output_delay_count, 1);
        assert_eq!(sdc.false_path_count, 1);
        assert!(sdc.warnings.is_empty());

        let vcd = inspect_vcd(SAMPLE_VCD).unwrap();
        assert_eq!(vcd.signal_count, 2);
        assert_eq!(vcd.end_time, 10);
        assert_eq!(vcd.unknown_state_count, 1);
        let svg = render_vcd_svg(SAMPLE_VCD).unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("0xA"));
        assert!(svg.contains("#f87171"));

        let def = inspect_ic_layout(SAMPLE_DEF).unwrap();
        assert_eq!(def.format, "def");
        assert_eq!(def.design_name.as_deref(), Some("alu8"));
        assert_eq!(def.die_area_um, Some([0.0, 0.0, 100.0, 50.0]));
        assert_eq!(def.die_area_um2, Some(5000.0));
        assert_eq!(def.component_count, 42);
        assert_eq!(def.pin_count, 27);
        assert_eq!(def.net_count, 64);
        assert!(def.warnings.is_empty());
    }
}
