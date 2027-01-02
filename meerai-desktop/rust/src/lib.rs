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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtocolKind {
    Snapshot,
    ViewEvent,
    Commands,
    Health,
    DaemonStatus,
    HubWorkspace,
    HubAgent,
    HubWorkerTypes,
    HubRun,
    HubSseEvent,
    HubMemory,
    HubMemories,
    HubTrigger,
    InboxItem,
    ProvidersResponse,
}

impl std::str::FromStr for ProtocolKind {
    type Err = String;

    fn from_str(kind: &str) -> Result<Self, Self::Err> {
        match kind {
            "snapshot" => Ok(Self::Snapshot),
            "view_event" => Ok(Self::ViewEvent),
            "commands" => Ok(Self::Commands),
            "health" => Ok(Self::Health),
            "daemon_status" => Ok(Self::DaemonStatus),
            "hub_workspace" => Ok(Self::HubWorkspace),
            "hub_agent" => Ok(Self::HubAgent),
            "hub_worker_types" => Ok(Self::HubWorkerTypes),
            "hub_run" => Ok(Self::HubRun),
            "hub_sse_event" => Ok(Self::HubSseEvent),
            "hub_memory" => Ok(Self::HubMemory),
            "hub_memories" => Ok(Self::HubMemories),
            "hub_trigger" => Ok(Self::HubTrigger),
            "inbox_item" => Ok(Self::InboxItem),
            "providers_response" => Ok(Self::ProvidersResponse),
            other => Err(format!("unknown protocol kind: {other}")),
        }
    }
}

impl ProtocolKind {
    pub fn validate_json(self, raw_json: &str) -> Result<String, String> {
        match self {
            Self::Snapshot => reserialize::<SnapshotResponse>(raw_json),
            Self::ViewEvent => reserialize::<ViewEvent>(raw_json),
            Self::Commands => reserialize::<CommandsResponse>(raw_json),
            Self::Health => reserialize::<HealthResponse>(raw_json),
            Self::DaemonStatus => reserialize::<DaemonStatusResponse>(raw_json),
            Self::HubWorkspace => reserialize::<HubWorkspaceDto>(raw_json),
            Self::HubAgent => reserialize::<HubAgentDto>(raw_json),
            Self::HubWorkerTypes => reserialize::<WorkerTypesResponse>(raw_json),
            Self::HubRun => reserialize::<HubRunDto>(raw_json),
            Self::HubSseEvent => reserialize::<HubSseEvent>(raw_json),
            Self::HubMemory => reserialize::<HubMemoryDto>(raw_json),
            Self::HubMemories => reserialize::<HubMemoriesResponse>(raw_json),
            Self::HubTrigger => reserialize::<HubTriggerDto>(raw_json),
            Self::InboxItem => reserialize::<InboxItemDto>(raw_json),
            Self::ProvidersResponse => reserialize::<ProvidersResponse>(raw_json),
        }
    }
}

pub fn validate_protocol_json(kind: &str, raw_json: &str) -> Result<String, String> {
    kind.parse::<ProtocolKind>()?.validate_json(raw_json)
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
    #[test]
    fn renders_markdown_highlights_code_and_completes_commands() {
        let md = meerai_client_core::markdown_render_tree_json("# Hello\n\n- one\n").unwrap();
        assert!(md.contains("Hello"));
        let hl = meerai_client_core::highlight_json("rust", "fn main() {}\n").unwrap();
        assert!(hl.contains("fn"));
        assert!(
            meerai_client_core::list_commands_json()
                .unwrap()
                .contains("help")
        );
        assert!(
            meerai_client_core::parse_slash_command_json("/help")
                .unwrap()
                .contains("help")
        );
        assert!(
            meerai_client_core::complete_command_json("/he")
                .unwrap()
                .contains("help")
        );
    }
}
