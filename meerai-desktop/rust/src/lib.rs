use std::slice;

mod pty;
mod studio;

pub use studio::*;

use meerai_protocol::hub::{
    HubAgentDto, HubMemoriesResponse, HubMemoryDto, HubRunDto, HubSseEvent, HubTriggerDto,
    HubWorkspaceDto, InboxItemDto, WorkerTypesResponse,
};
use meerai_protocol::{
    CommandsResponse, DaemonStatusResponse, HealthResponse, ProvidersResponse, SnapshotResponse,
    ViewEvent,
};

#[repr(C)]
pub struct BridgeBuf {
    pub ptr: *mut u8,
    pub len: usize,
    pub cap: usize,
    pub is_err: bool,
}

impl BridgeBuf {
    fn from_vec(bytes: Vec<u8>, is_err: bool) -> Self {
        let mut boxed = bytes;
        let ptr = boxed.as_mut_ptr();
        let len = boxed.len();
        let cap = boxed.capacity();
        std::mem::forget(boxed);
        Self {
            ptr,
            len,
            cap,
            is_err,
        }
    }

    fn ok_string(s: String) -> Self {
        Self::from_vec(s.into_bytes(), false)
    }

    fn err_string(s: impl Into<String>) -> Self {
        Self::from_vec(s.into().into_bytes(), true)
    }
}

pub(crate) fn read_bytes<'a>(ptr: *const u8, len: usize) -> Result<&'a [u8], String> {
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() {
        return Err("null input pointer".to_string());
    }
    Ok(unsafe { slice::from_raw_parts(ptr, len) })
}

pub(crate) fn read_utf8(ptr: *const u8, len: usize) -> Result<String, String> {
    let bytes = read_bytes(ptr, len)?;
    std::str::from_utf8(bytes)
        .map(ToOwned::to_owned)
        .map_err(|err| format!("invalid UTF-8 input: {err}"))
}

pub(crate) fn from_json<T: serde::de::DeserializeOwned>(raw_json: &str) -> Result<T, String> {
    serde_json::from_str(raw_json).map_err(|err| err.to_string())
}

pub(crate) fn to_json<T: serde::Serialize>(value: &T) -> Result<String, String> {
    serde_json::to_string(value).map_err(|err| err.to_string())
}

fn reserialize<T: serde::de::DeserializeOwned + serde::Serialize>(
    raw_json: &str,
) -> Result<String, String> {
    let value: T = from_json(raw_json)?;
    to_json(&value)
}

pub fn validate_protocol_json(kind: &str, raw_json: &str) -> Result<String, String> {
    match kind {
        "snapshot" => reserialize::<SnapshotResponse>(raw_json),
        "view_event" => reserialize::<ViewEvent>(raw_json),
        "commands" => reserialize::<CommandsResponse>(raw_json),
        "health" => reserialize::<HealthResponse>(raw_json),
        "daemon_status" => reserialize::<DaemonStatusResponse>(raw_json),
        "hub_workspace" => reserialize::<HubWorkspaceDto>(raw_json),
        "hub_agent" => reserialize::<HubAgentDto>(raw_json),
        "hub_worker_types" => reserialize::<WorkerTypesResponse>(raw_json),
        "hub_run" => reserialize::<HubRunDto>(raw_json),
        "hub_sse_event" => reserialize::<HubSseEvent>(raw_json),
        "hub_memory" => reserialize::<HubMemoryDto>(raw_json),
        "hub_memories" => reserialize::<HubMemoriesResponse>(raw_json),
        "hub_trigger" => reserialize::<HubTriggerDto>(raw_json),
        "inbox_item" => reserialize::<InboxItemDto>(raw_json),
        "providers_response" => reserialize::<ProvidersResponse>(raw_json),
        other => Err(format!("unknown protocol kind: {other}")),
    }
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> &str {
    if let Some(s) = payload.downcast_ref::<&str>() {
        s
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.as_str()
    } else {
        "unknown panic"
    }
}

pub(crate) fn guard_bridge<F>(f: F) -> BridgeBuf
where
    F: FnOnce() -> Result<String, String>,
{
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(Ok(json)) => BridgeBuf::ok_string(json),
        Ok(Err(err)) => BridgeBuf::err_string(err),
        Err(payload) => {
            BridgeBuf::err_string(format!("bridge panic: {}", panic_message(payload.as_ref())))
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_bridge_alloc(len: usize) -> *mut u8 {
    std::panic::catch_unwind(|| {
        let boxed = vec![0u8; len.max(1)].into_boxed_slice();
        Box::into_raw(boxed) as *mut u8
    })
    .unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `ptr` must have been returned by `meerai_bridge_alloc(len)` and not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn meerai_bridge_free_input(ptr: *mut u8, len: usize) {
    if ptr.is_null() {
        return;
    }
    let _ = std::panic::catch_unwind(|| {
        let size = len.max(1);
        let slice_ptr = std::ptr::slice_from_raw_parts_mut(ptr, size);
        unsafe {
            drop(Box::from_raw(slice_ptr));
        }
    });
}

/// # Safety
/// `buf` must have been returned by a `meerai_*` bridge function and not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn meerai_bridge_free_buf(buf: BridgeBuf) {
    if buf.ptr.is_null() || buf.cap == 0 {
        return;
    }
    let _ = std::panic::catch_unwind(|| unsafe {
        drop(Vec::from_raw_parts(buf.ptr, buf.len, buf.cap));
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_markdown_render_tree(ptr: *const u8, len: usize) -> BridgeBuf {
    guard_bridge(|| {
        let source = read_utf8(ptr, len)?;
        meerai_client_core::markdown_render_tree_json(&source).map_err(|err| err.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_highlight_code(
    lang_ptr: *const u8,
    lang_len: usize,
    code_ptr: *const u8,
    code_len: usize,
) -> BridgeBuf {
    guard_bridge(|| {
        let lang = read_utf8(lang_ptr, lang_len)?;
        let code = read_utf8(code_ptr, code_len)?;
        meerai_client_core::highlight_json(&lang, &code).map_err(|err| err.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_list_commands() -> BridgeBuf {
    guard_bridge(|| meerai_client_core::list_commands_json().map_err(|err| err.to_string()))
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_parse_slash_command(ptr: *const u8, len: usize) -> BridgeBuf {
    guard_bridge(|| {
        let input = read_utf8(ptr, len)?;
        meerai_client_core::parse_slash_command_json(&input).map_err(|err| err.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_complete_command(ptr: *const u8, len: usize) -> BridgeBuf {
    guard_bridge(|| {
        let prefix = read_utf8(ptr, len)?;
        meerai_client_core::complete_command_json(&prefix).map_err(|err| err.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_validate_protocol_json(
    kind_ptr: *const u8,
    kind_len: usize,
    json_ptr: *const u8,
    json_len: usize,
) -> BridgeBuf {
    guard_bridge(|| {
        let kind = read_utf8(kind_ptr, kind_len)?;
        let raw_json = read_utf8(json_ptr, json_len)?;
        validate_protocol_json(&kind, &raw_json)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_pty_spawn(
    cwd_ptr: *const u8,
    cwd_len: usize,
    cols: u16,
    rows: u16,
) -> BridgeBuf {
    guard_bridge(|| {
        let cwd = read_utf8(cwd_ptr, cwd_len)?;
        pty::spawn(&cwd, cols, rows)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_pty_read(id: u64) -> BridgeBuf {
    guard_bridge(|| pty::read(id))
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_pty_write(id: u64, ptr: *const u8, len: usize) -> BridgeBuf {
    guard_bridge(|| {
        let bytes = read_bytes(ptr, len)?;
        pty::write(id, bytes)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_pty_resize(id: u64, cols: u16, rows: u16) -> BridgeBuf {
    guard_bridge(|| pty::resize(id, cols, rows))
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_pty_close(id: u64) -> BridgeBuf {
    guard_bridge(|| pty::close(id))
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_pty_foreground_process(id: u64) -> BridgeBuf {
    guard_bridge(|| pty::foreground_process(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use std::time::{Duration, Instant};

    fn take_buf(buf: BridgeBuf) -> String {
        assert!(!buf.is_err);
        let text = unsafe {
            std::str::from_utf8(slice::from_raw_parts(buf.ptr, buf.len))
                .unwrap()
                .to_string()
        };
        unsafe { meerai_bridge_free_buf(buf) };
        text
    }

    #[test]
    fn renders_markdown_and_highlights_code() {
        let md = meerai_client_core::markdown_render_tree_json("# Hello\n\n- one\n").unwrap();
        assert!(md.contains("Hello"));
        let hl = meerai_client_core::highlight_json("rust", "fn main() {}\n").unwrap();
        assert!(hl.contains("fn"));
    }

    #[test]
    fn lists_parses_and_completes_commands() {
        let list = meerai_client_core::list_commands_json().unwrap();
        assert!(list.contains("help"));
        let parsed = meerai_client_core::parse_slash_command_json("/help").unwrap();
        assert!(parsed.contains("help"));
        let completions = meerai_client_core::complete_command_json("/he").unwrap();
        assert!(completions.contains("help"));
    }

    #[test]
    fn validates_protocol_json_and_rejects_malformed() {
        let health = validate_protocol_json(
            "health",
            r#"{"status":"ok","exposure":"local_only","port":28860,"hubEnabled":true}"#,
        )
        .unwrap();
        assert!(health.contains("\"status\":\"ok\""));
        assert!(validate_protocol_json("health", r#"{"bad":true}"#).is_err());

        let wt = validate_protocol_json("hub_worker_types", r#"{"worker_types":[]}"#).unwrap();
        assert!(wt.contains("\"worker_types\":[]"));
        assert!(validate_protocol_json("unknown_kind", "{}").is_err());
    }

    #[test]
    fn spawns_and_communicates_with_pty() {
        let spawned_raw = pty::spawn(".", 80, 24).unwrap();
        let spawned: serde_json::Value = serde_json::from_str(&spawned_raw).unwrap();
        let id = spawned["id"].as_u64().unwrap();

        pty::write(id, b"echo meerai-pty-ok\n").unwrap();

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut collected = String::new();
        while Instant::now() < deadline {
            let chunk_raw = pty::read(id).unwrap();
            let chunk: serde_json::Value = serde_json::from_str(&chunk_raw).unwrap();
            let b64 = chunk["data"].as_str().unwrap_or("");
            if !b64.is_empty()
                && let Ok(bytes) = STANDARD.decode(b64)
            {
                collected.push_str(&String::from_utf8_lossy(&bytes));
            }
            if collected.contains("meerai-pty-ok") {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        let _ = pty::close(id);
        assert!(
            collected.contains("meerai-pty-ok"),
            "expected PTY output to contain marker, got: {collected:?}"
        );
    }

    #[test]
    fn pty_supports_concurrent_sessions_and_resize() {
        let a: serde_json::Value = serde_json::from_str(&pty::spawn(".", 80, 24).unwrap()).unwrap();
        let b: serde_json::Value = serde_json::from_str(&pty::spawn(".", 80, 24).unwrap()).unwrap();
        let id_a = a["id"].as_u64().unwrap();
        let id_b = b["id"].as_u64().unwrap();
        pty::resize(id_a, 100, 30).unwrap();
        pty::write(id_a, b"echo a\n").unwrap();
        pty::write(id_b, b"echo b\n").unwrap();
        let _ = pty::read(id_a).unwrap();
        let _ = pty::read(id_b).unwrap();
        let _ = pty::close(id_a);
        let _ = pty::close(id_b);
    }

    #[test]
    fn pty_reports_idle_and_foreground_process() {
        let spawned_raw = pty::spawn(".", 80, 24).unwrap();
        let spawned: serde_json::Value = serde_json::from_str(&spawned_raw).unwrap();
        let id = spawned["id"].as_u64().unwrap();

        pty::write(id, b"echo ready-marker\n").unwrap();
        let ready_deadline = Instant::now() + Duration::from_secs(5);
        let mut collected = String::new();
        while Instant::now() < ready_deadline {
            let chunk_raw = pty::read(id).unwrap();
            let chunk: serde_json::Value = serde_json::from_str(&chunk_raw).unwrap();
            let b64 = chunk["data"].as_str().unwrap_or("");
            if !b64.is_empty()
                && let Ok(bytes) = STANDARD.decode(b64)
            {
                collected.push_str(&String::from_utf8_lossy(&bytes));
            }
            if collected.contains("ready-marker") {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        let idle_deadline = Instant::now() + Duration::from_secs(2);
        let mut idle_state = serde_json::json!({ "running": true });
        while Instant::now() < idle_deadline {
            let raw = pty::foreground_process(id).unwrap();
            idle_state = serde_json::from_str(&raw).unwrap();
            if idle_state["running"] == false {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(idle_state["running"], false, "expected idle shell: {idle_state}");

        #[cfg(unix)]
        {
            pty::write(id, b"sleep 5\n").unwrap();
            let fg_deadline = Instant::now() + Duration::from_secs(3);
            let mut fg_state = serde_json::json!({ "running": false });
            while Instant::now() < fg_deadline {
                let raw = pty::foreground_process(id).unwrap();
                fg_state = serde_json::from_str(&raw).unwrap();
                if fg_state["running"] == true {
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            assert_eq!(
                fg_state["running"], true,
                "expected foreground process running: {fg_state}"
            );
            assert!(
                fg_state["pid"].as_u64().is_some(),
                "expected foreground pid: {fg_state}"
            );
            let cmd = fg_state["command"].as_str().unwrap_or("");
            assert!(
                cmd.contains("sleep"),
                "expected command to contain sleep, got: {fg_state}"
            );
        }

        let _ = pty::close(id);
    }

    #[test]
    fn studio_bridge_functions_evaluate_validate_pack_and_slice() {
        let tl = r#"{"id":"t1","fps":30,"duration_ms":2000,"tracks":[]}"#;
        let eval_str = take_buf(meerai_studio_timeline_eval(tl.as_ptr(), tl.len(), 500));
        assert!(eval_str.contains("\"frame\":15"));

        let g = r#"{"id":"g1","kind":"anim_sm","entry_node_id":"a","nodes":[{"id":"a","kind":"state","label":"A","terminal":true}],"edges":[]}"#;
        let g_str = take_buf(meerai_studio_graph_validate(g.as_ptr(), g.len()));
        assert!(g_str.contains("\"valid\":true"));

        let req = r#"{"atlas_name":"ui","sprites":[{"id":"btn","width":32,"height":16}]}"#;
        take_buf(meerai_studio_atlas_pack(req.as_ptr(), req.len()));

        let s_str = take_buf(meerai_studio_sprite_slice(64, 32, 32, 32, 0, 0));
        assert!(s_str.contains("r0_c1"));

        let d = r#"{"id":"d1","artboards":[{"id":"a1","name":"A","width":400,"height":300,"root":{"id":"btn","kind":"button","interactive":true,"width":24,"height":24}}]}"#;
        take_buf(meerai_studio_design_layout(d.as_ptr(), d.len()));

        let dw_str = take_buf(meerai_studio_design_wcag(
            d.as_ptr(),
            d.len(),
            std::ptr::null(),
            0,
        ));
        assert!(dw_str.contains("touch_target"));

        let sc = r#"{"id":"hud","widgets":[{"id":"hp","kind":"label","text":"HP","x":0,"y":0,"width":80,"height":24}]}"#;
        take_buf(meerai_studio_screen_layout(
            sc.as_ptr(),
            sc.len(),
            1280.0,
            800.0,
        ));

        let daw = r#"{"id":"d","sample_rate":16000,"duration_ms":100,"tracks":[{"id":"t","name":"T","dsp_nodes":[{"type":"sine_synth","freq_hz":440.0,"amplitude":0.4}],"clips":[]}]}"#;
        let ab_str = take_buf(meerai_studio_audio_mix_bounce(daw.as_ptr(), daw.len()));
        assert!(ab_str.contains("wavSizeBytes"));

        let ph = r#"{"id":"p","bones":[],"bodies":[{"id":"b","position":[0,2,0],"collider":{"type":"box","half_extents":[0.5,0.5,0.5]}}]}"#;
        take_buf(meerai_studio_physics_world_step(
            ph.as_ptr(),
            ph.len(),
            60,
            1.0 / 60.0,
        ));

        let sc3 =
            r#"{"id":"s","nodes":[{"id":"n1","center":[0,0,0],"radius":1.0,"color":[255,0,0]}]}"#;
        take_buf(meerai_studio_scene3d_render(
            sc3.as_ptr(),
            sc3.len(),
            32,
            32,
        ));
        take_buf(meerai_studio_scene3d_pick(
            sc3.as_ptr(),
            sc3.len(),
            32,
            32,
            16,
            16,
        ));

        let base_rgba = [0u8; 2 * 2 * 4];
        let cand_rgba = [255u8; 2 * 2 * 4];
        let df_str = take_buf(meerai_studio_image_diff(
            2,
            2,
            base_rgba.as_ptr(),
            base_rgba.len(),
            cand_rgba.as_ptr(),
            cand_rgba.len(),
            5,
        ));
        assert!(df_str.contains("\"changed_pixels\":4"));
    }
}
