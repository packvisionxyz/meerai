use std::collections::BTreeMap;

use crate::{BridgeBuf, from_json, guard_bridge, read_bytes, read_utf8, to_json};

#[unsafe(no_mangle)]
pub extern "C" fn meerai_studio_timeline_eval(
    doc_ptr: *const u8,
    doc_len: usize,
    time_ms: u64,
) -> BridgeBuf {
    guard_bridge(|| {
        let raw = read_utf8(doc_ptr, doc_len)?;
        let doc = meerai_studio_core::timeline::parse_timeline(&raw).map_err(|e| e.to_string())?;
        let eval = meerai_studio_core::timeline::evaluate_timeline(&doc, time_ms);
        to_json(&eval)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_studio_graph_validate(doc_ptr: *const u8, doc_len: usize) -> BridgeBuf {
    guard_bridge(|| {
        let raw = read_utf8(doc_ptr, doc_len)?;
        let graph = meerai_studio_core::graph::parse_graph(&raw).map_err(|e| e.to_string())?;
        let report = meerai_studio_core::graph::validate_graph(&graph);
        to_json(&report)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_studio_atlas_pack(req_ptr: *const u8, req_len: usize) -> BridgeBuf {
    guard_bridge(|| {
        let raw = read_utf8(req_ptr, req_len)?;
        let req: meerai_studio_core::sprite::AtlasPackRequest = from_json(&raw)?;
        let out = meerai_studio_core::sprite::pack_atlas(&req).map_err(|e| e.to_string())?;
        to_json(&out)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_studio_sprite_slice(
    sheet_w: u32,
    sheet_h: u32,
    cell_w: u32,
    cell_h: u32,
    margin: u32,
    spacing: u32,
) -> BridgeBuf {
    guard_bridge(|| {
        let rects = meerai_studio_core::sprite::slice_uniform_grid(
            sheet_w, sheet_h, cell_w, cell_h, margin, spacing,
        )
        .map_err(|e| e.to_string())?;
        to_json(&rects)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_studio_design_layout(doc_ptr: *const u8, doc_len: usize) -> BridgeBuf {
    guard_bridge(|| {
        let raw = read_utf8(doc_ptr, doc_len)?;
        let doc = meerai_studio_core::design::parse_design_doc(&raw).map_err(|e| e.to_string())?;
        let layouts = meerai_studio_core::design::compute_design_layout(&doc, None);
        to_json(&layouts)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_studio_design_wcag(
    doc_ptr: *const u8,
    doc_len: usize,
    tokens_ptr: *const u8,
    tokens_len: usize,
) -> BridgeBuf {
    guard_bridge(|| {
        let raw_doc = read_utf8(doc_ptr, doc_len)?;
        let doc =
            meerai_studio_core::design::parse_design_doc(&raw_doc).map_err(|e| e.to_string())?;
        let tokens = if tokens_len > 0 {
            let raw_tokens = read_utf8(tokens_ptr, tokens_len)?;
            Some(
                meerai_studio_core::design::parse_design_tokens(&raw_tokens)
                    .map_err(|e| e.to_string())?,
            )
        } else {
            None
        };
        let report = meerai_studio_core::design::audit_design(
            &doc,
            tokens.as_ref(),
            meerai_studio_core::design::WcagTarget::Aa,
        );
        to_json(&report)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_studio_screen_layout(
    doc_ptr: *const u8,
    doc_len: usize,
    viewport_w: f64,
    viewport_h: f64,
) -> BridgeBuf {
    guard_bridge(|| {
        let raw = read_utf8(doc_ptr, doc_len)?;
        let doc = meerai_studio_core::screen::parse_screen_doc(&raw).map_err(|e| e.to_string())?;
        let layout = meerai_studio_core::screen::layout_screen(
            &doc,
            viewport_w,
            viewport_h,
            &BTreeMap::new(),
        );
        to_json(&layout)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_studio_audio_waveform(wav_ptr: *const u8, wav_len: usize) -> BridgeBuf {
    guard_bridge(|| {
        let bytes = read_bytes(wav_ptr, wav_len)?;
        let wav = meerai_studio_core::audio::decode_wav(bytes).map_err(|e| e.to_string())?;
        let analysis = meerai_studio_core::audio::analyze_audio(&wav);
        to_json(&analysis)
    })
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AudioMixBounceOutput {
    wav_size_bytes: usize,
    analysis: meerai_studio_core::audio::AudioAnalysisReport,
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_studio_audio_mix_bounce(daw_ptr: *const u8, daw_len: usize) -> BridgeBuf {
    guard_bridge(|| {
        let raw = read_utf8(daw_ptr, daw_len)?;
        let daw = meerai_studio_core::audio::parse_daw_project(&raw).map_err(|e| e.to_string())?;
        let res = meerai_studio_core::audio::bounce_daw_to_wav(&daw, &BTreeMap::new())
            .map_err(|e| e.to_string())?;
        to_json(&AudioMixBounceOutput {
            wav_size_bytes: res.wav_bytes.len(),
            analysis: res.analysis,
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_studio_spine_pose(
    skel_ptr: *const u8,
    skel_len: usize,
    time_s: f64,
) -> BridgeBuf {
    guard_bridge(|| {
        let raw = read_utf8(skel_ptr, skel_len)?;
        let skel =
            meerai_studio_core::game::parse_spine_skeleton(&raw).map_err(|e| e.to_string())?;
        let pose = meerai_studio_core::game::evaluate_spine_pose(&skel, None, time_s);
        to_json(&pose)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_studio_physics_world_step(
    spec_ptr: *const u8,
    spec_len: usize,
    ticks: u32,
    dt: f32,
) -> BridgeBuf {
    guard_bridge(|| {
        let raw = read_utf8(spec_ptr, spec_len)?;
        let spec = meerai_studio_physics::parse_physics_world(&raw).map_err(|e| e.to_string())?;
        let res = meerai_studio_physics::simulate_physics_ticks(&spec, ticks, dt);
        to_json(&res)
    })
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Scene3dRenderOutput {
    width: u32,
    height: u32,
    byte_len: usize,
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_studio_scene3d_render(
    spec_ptr: *const u8,
    spec_len: usize,
    width: u32,
    height: u32,
) -> BridgeBuf {
    guard_bridge(|| {
        let raw = read_utf8(spec_ptr, spec_len)?;
        let spec: meerai_studio_render::Scene3dSpec = from_json(&raw)?;
        let frame = meerai_studio_render::render_scene3d_rgba8(
            &spec,
            meerai_studio_render::CameraOrbit::default(),
            width,
            height,
        );
        to_json(&Scene3dRenderOutput {
            width: frame.width,
            height: frame.height,
            byte_len: frame.rgba8.len(),
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_studio_scene3d_pick(
    spec_ptr: *const u8,
    spec_len: usize,
    width: u32,
    height: u32,
    x: u32,
    y: u32,
) -> BridgeBuf {
    guard_bridge(|| {
        let raw = read_utf8(spec_ptr, spec_len)?;
        let spec: meerai_studio_render::Scene3dSpec = from_json(&raw)?;
        let hit = meerai_studio_render::pick_scene3d_node(
            &spec,
            meerai_studio_render::CameraOrbit::default(),
            width,
            height,
            x,
            y,
        );
        to_json(&hit)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_studio_image_diff(
    width: u32,
    height: u32,
    base_ptr: *const u8,
    base_len: usize,
    cand_ptr: *const u8,
    cand_len: usize,
    threshold: u8,
) -> BridgeBuf {
    guard_bridge(|| {
        let base = read_bytes(base_ptr, base_len)?;
        let cand = read_bytes(cand_ptr, cand_len)?;
        let report = meerai_studio_core::extended::compute_rgba8_pixel_diff(
            width, height, base, cand, threshold,
        )
        .map_err(|e| e.to_string())?;
        to_json(&report)
    })
}
