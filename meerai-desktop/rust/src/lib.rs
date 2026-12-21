use std::slice;

mod pty;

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

fn read_bytes<'a>(ptr: *const u8, len: usize) -> Result<&'a [u8], String> {
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() {
        return Err("null input pointer".to_string());
    }
    Ok(unsafe { slice::from_raw_parts(ptr, len) })
}

fn read_utf8(ptr: *const u8, len: usize) -> Result<String, String> {
    let bytes = read_bytes(ptr, len)?;
    std::str::from_utf8(bytes)
        .map(ToOwned::to_owned)
        .map_err(|err| format!("invalid UTF-8 input: {err}"))
}

fn reserialize<T: serde::de::DeserializeOwned + serde::Serialize>(
    raw_json: &str,
) -> Result<String, String> {
    let value: T = serde_json::from_str(raw_json).map_err(|err| err.to_string())?;
    serde_json::to_string(&value).map_err(|err| err.to_string())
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

fn guard_bridge<F>(f: F) -> BridgeBuf
where
    F: FnOnce() -> Result<String, String> + std::panic::UnwindSafe,
{
    match std::panic::catch_unwind(f) {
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
    guard_bridge(std::panic::AssertUnwindSafe(|| {
        let source = read_utf8(ptr, len)?;
        meerai_client_core::markdown_render_tree_json(&source).map_err(|err| err.to_string())
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_highlight_code(
    lang_ptr: *const u8,
    lang_len: usize,
    code_ptr: *const u8,
    code_len: usize,
) -> BridgeBuf {
    guard_bridge(std::panic::AssertUnwindSafe(|| {
        let lang = read_utf8(lang_ptr, lang_len)?;
        let code = read_utf8(code_ptr, code_len)?;
        meerai_client_core::highlight_json(&lang, &code).map_err(|err| err.to_string())
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_list_commands() -> BridgeBuf {
    guard_bridge(|| meerai_client_core::list_commands_json().map_err(|err| err.to_string()))
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_parse_slash_command(ptr: *const u8, len: usize) -> BridgeBuf {
    guard_bridge(std::panic::AssertUnwindSafe(|| {
        let input = read_utf8(ptr, len)?;
        meerai_client_core::parse_slash_command_json(&input).map_err(|err| err.to_string())
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_complete_command(ptr: *const u8, len: usize) -> BridgeBuf {
    guard_bridge(std::panic::AssertUnwindSafe(|| {
        let prefix = read_utf8(ptr, len)?;
        meerai_client_core::complete_command_json(&prefix).map_err(|err| err.to_string())
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_validate_protocol_json(
    kind_ptr: *const u8,
    kind_len: usize,
    json_ptr: *const u8,
    json_len: usize,
) -> BridgeBuf {
    guard_bridge(std::panic::AssertUnwindSafe(|| {
        let kind = read_utf8(kind_ptr, kind_len)?;
        let raw_json = read_utf8(json_ptr, json_len)?;
        validate_protocol_json(&kind, &raw_json)
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_pty_spawn(
    cwd_ptr: *const u8,
    cwd_len: usize,
    cols: u16,
    rows: u16,
) -> BridgeBuf {
    guard_bridge(std::panic::AssertUnwindSafe(|| {
        let cwd = read_utf8(cwd_ptr, cwd_len)?;
        pty::spawn(&cwd, cols, rows)
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_pty_read(id: u64) -> BridgeBuf {
    guard_bridge(|| pty::read(id))
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_pty_write(id: u64, ptr: *const u8, len: usize) -> BridgeBuf {
    guard_bridge(std::panic::AssertUnwindSafe(|| {
        let bytes = read_bytes(ptr, len)?;
        pty::write(id, bytes)
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_pty_resize(id: u64, cols: u16, rows: u16) -> BridgeBuf {
    guard_bridge(|| pty::resize(id, cols, rows))
}

#[unsafe(no_mangle)]
pub extern "C" fn meerai_pty_close(id: u64) -> BridgeBuf {
    guard_bridge(|| pty::close(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use std::time::{Duration, Instant};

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
            if !b64.is_empty() {
                if let Ok(bytes) = STANDARD.decode(b64) {
                    collected.push_str(&String::from_utf8_lossy(&bytes));
                }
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
}
