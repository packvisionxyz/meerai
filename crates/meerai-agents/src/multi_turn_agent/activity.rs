use std::sync::Mutex;

use genai::chat::{ChatFrameSink, FrameCtx, RawFrameRef};
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::events::{AgentEvent, StreamProbe, TurnActivity, TurnId, TurnPhase};

const PROVIDER_HEARTBEAT_EMIT_MS: u64 = 5_000;
const WIRE_FRAME_SAMPLE_INTERVAL_MS: u64 = 1_000;

pub(super) struct WireFrameSample {
    pub(super) raw_frames: usize,
    pub(super) elapsed_ms: u64,
    pub(super) event: Option<String>,
}

#[derive(Default)]
struct WireSinkState {
    raw_frames: usize,
    first_frame_ms: Option<u64>,
    first_frame_event: Option<String>,
    last_frame_event: Option<String>,
    last_sent_ms: u64,
    cache_read_reported: bool,
    cache_write_reported: bool,
}

fn json_reports_cache(value: &serde_json::Value, read: &mut bool, write: &mut bool) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, child) in map {
                match key.as_str() {
                    "cached_tokens"
                    | "cache_read_input_tokens"
                    | "cachedContentTokenCount"
                    | "prompt_eval_cached_count"
                    | "cache_read_tokens" => *read = true,
                    "cache_creation_input_tokens" | "cache_write_tokens" => *write = true,
                    _ => json_reports_cache(child, read, write),
                }
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                json_reports_cache(item, read, write);
            }
        }
        _ => {}
    }
}

fn frame_reports_cache(frame: RawFrameRef<'_>) -> (bool, bool) {
    let mut read = false;
    let mut write = false;
    if let Some(value) = frame.json() {
        json_reports_cache(&value, &mut read, &mut write);
    }
    (read, write)
}

pub(super) struct WireFrameSink {
    tx: mpsc::UnboundedSender<WireFrameSample>,
    state: Mutex<WireSinkState>,
}

fn extract_frame_event(frame: RawFrameRef<'_>) -> Option<String> {
    if let Some(ev) = frame.event.map(str::trim).filter(|ev| !ev.is_empty()) {
        return Some(meerai_core::text::truncate_single_line(ev, 32));
    }
    let trimmed = frame.data.trim();
    if trimmed == "[DONE]" {
        return Some("done".to_string());
    }
    frame.json().and_then(|value| {
        value
            .get("type")
            .and_then(|kind| kind.as_str())
            .map(str::trim)
            .filter(|kind| !kind.is_empty())
            .map(|kind| meerai_core::text::truncate_single_line(kind, 32))
    })
}

impl WireFrameSink {
    pub(super) fn new(tx: mpsc::UnboundedSender<WireFrameSample>) -> Self {
        Self {
            tx,
            state: Mutex::new(WireSinkState::default()),
        }
    }

    pub(super) fn snapshot(&self, first_token_ms: Option<u64>) -> StreamProbe {
        let Ok(state) = self.state.lock() else {
            return StreamProbe {
                first_token_ms,
                ..StreamProbe::default()
            };
        };
        StreamProbe {
            raw_frames: state.raw_frames,
            first_frame_ms: state.first_frame_ms,
            first_token_ms,
            first_frame_event: state.first_frame_event.clone(),
            last_frame_event: state.last_frame_event.clone(),
        }
    }

    pub(super) fn cache_reported(&self) -> (bool, bool) {
        self.state
            .lock()
            .map(|state| (state.cache_read_reported, state.cache_write_reported))
            .unwrap_or((false, false))
    }
}

impl ChatFrameSink for WireFrameSink {
    fn on_frame(&self, _ctx: &FrameCtx, frame: RawFrameRef<'_>) {
        let elapsed_ms = frame.elapsed_us / 1_000;
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        state.raw_frames += 1;
        if (!state.cache_read_reported || !state.cache_write_reported)
            && frame.data.contains("cache")
        {
            let (read, write) = frame_reports_cache(frame);
            state.cache_read_reported |= read;
            state.cache_write_reported |= write;
        }
        let is_first = state.raw_frames == 1;
        let should_emit = is_first
            || elapsed_ms.saturating_sub(state.last_sent_ms) >= WIRE_FRAME_SAMPLE_INTERVAL_MS;
        let event = if is_first || frame.event.is_some() || should_emit {
            extract_frame_event(frame)
        } else {
            None
        };
        if is_first {
            state.first_frame_ms = Some(elapsed_ms);
            state.first_frame_event = event.clone();
        }
        if let Some(ev) = event {
            state.last_frame_event = Some(ev);
        }
        if should_emit {
            state.last_sent_ms = elapsed_ms;
            let _ = self.tx.send(WireFrameSample {
                raw_frames: state.raw_frames,
                elapsed_ms,
                event: state.last_frame_event.clone(),
            });
        }
    }
}

pub(super) struct TurnActivityTracker {
    turn_id: TurnId,
    step: usize,
    phase: Option<TurnPhase>,
    detail: Option<String>,
    phase_started: Option<Instant>,
    phase_started_at_ms: u64,
    llm_ms: u64,
    tool_ms: u64,
    llm_requests: usize,
    llm_retries: usize,
    tool_calls: usize,
    last_provider_event_at_ms: Option<u64>,
    last_wire_emit_ms: u64,
    last_retry_error: Option<String>,
    stream: Option<StreamProbe>,
}

impl TurnActivityTracker {
    pub(super) fn new(turn_id: TurnId) -> Self {
        Self {
            turn_id,
            step: 0,
            phase: None,
            detail: None,
            phase_started: None,
            phase_started_at_ms: meerai_core::env::now_millis(),
            llm_ms: 0,
            tool_ms: 0,
            llm_requests: 0,
            llm_retries: 0,
            tool_calls: 0,
            last_provider_event_at_ms: None,
            last_wire_emit_ms: 0,
            last_retry_error: None,
            stream: None,
        }
    }

    pub(super) fn set_step(&mut self, step: usize) {
        self.step = step;
    }

    pub(super) fn current_phase(&self) -> Option<TurnPhase> {
        self.phase
    }

    pub(super) fn current_detail(&self) -> Option<String> {
        self.detail.clone()
    }

    pub(super) fn start_llm_request(
        &mut self,
        provider_label: String,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) {
        self.llm_requests += 1;
        self.stream = Some(StreamProbe::default());
        self.last_provider_event_at_ms = None;
        self.last_wire_emit_ms = 0;
        self.enter(TurnPhase::LlmConnecting, Some(provider_label), event_tx);
    }

    pub(super) fn note_raw_frame(
        &mut self,
        sample: WireFrameSample,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) {
        let probe = self.stream.get_or_insert_with(StreamProbe::default);
        probe.raw_frames = sample.raw_frames;
        if probe.first_frame_ms.is_none() {
            probe.first_frame_ms = Some(sample.elapsed_ms);
        }
        if probe.first_frame_event.is_none() {
            probe.first_frame_event = sample.event.clone();
        }
        if sample.event.is_some() {
            probe.last_frame_event = sample.event;
        }
        let now = meerai_core::env::now_millis();
        self.last_provider_event_at_ms = Some(now);
        if self.phase == Some(TurnPhase::LlmConnecting) {
            self.last_wire_emit_ms = now;
            self.enter(TurnPhase::LlmWaiting, self.detail.clone(), event_tx);
        } else if now.saturating_sub(self.last_wire_emit_ms) >= PROVIDER_HEARTBEAT_EMIT_MS {
            self.last_wire_emit_ms = now;
            let _ = event_tx.send(AgentEvent::TurnActivityUpdated {
                activity: self.snapshot(),
            });
        }
    }

    pub(super) fn note_first_token(&mut self, elapsed_ms: u64) {
        let probe = self.stream.get_or_insert_with(StreamProbe::default);
        probe.first_token_ms.get_or_insert(elapsed_ms);
    }

    pub(super) fn sync_stream_probe(&mut self, mut probe: StreamProbe) {
        let first_token_ms = self
            .stream
            .as_ref()
            .and_then(|current| current.first_token_ms);
        probe.first_token_ms = probe.first_token_ms.or(first_token_ms);
        if probe.raw_frames > 0 || probe.first_token_ms.is_some() {
            self.stream = Some(probe);
        }
    }

    pub(super) fn record_llm_retry(&mut self, error: &str) {
        self.llm_retries += 1;
        let single = meerai_core::text::truncate_single_line(error, 160);
        if !single.is_empty() {
            self.last_retry_error = Some(single);
        }
    }

    pub(super) fn record_tool_calls(&mut self, count: usize) {
        self.tool_calls += count;
    }

    fn settle_active_phase(&mut self) {
        let Some(phase) = self.phase else {
            return;
        };
        let Some(started) = self.phase_started.take() else {
            return;
        };
        let elapsed_ms = started.elapsed().as_millis() as u64;
        if phase.is_llm() {
            self.llm_ms = self.llm_ms.saturating_add(elapsed_ms);
        } else if phase.is_tool() {
            self.tool_ms = self.tool_ms.saturating_add(elapsed_ms);
        }
    }

    pub(super) fn enter(
        &mut self,
        phase: TurnPhase,
        detail: Option<String>,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) {
        self.settle_active_phase();
        self.phase = Some(phase);
        self.detail = detail;
        self.phase_started = Some(Instant::now());
        self.phase_started_at_ms = meerai_core::env::now_millis();
        let _ = event_tx.send(AgentEvent::TurnActivityUpdated {
            activity: self.snapshot(),
        });
    }

    pub(super) fn note_provider_event(
        &mut self,
        phase: TurnPhase,
        detail: Option<String>,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) {
        let now = meerai_core::env::now_millis();
        let changed = self.phase != Some(phase) || self.detail != detail;
        let refresh_due = self
            .last_provider_event_at_ms
            .is_none_or(|prev| now.saturating_sub(prev) >= PROVIDER_HEARTBEAT_EMIT_MS);
        self.last_provider_event_at_ms = Some(now);
        if changed {
            self.enter(phase, detail, event_tx);
        } else if refresh_due {
            let _ = event_tx.send(AgentEvent::TurnActivityUpdated {
                activity: self.snapshot(),
            });
        }
    }

    pub(super) fn finish(&mut self, event_tx: &mpsc::UnboundedSender<AgentEvent>) {
        if self.phase.is_none() {
            return;
        }
        self.settle_active_phase();
        self.phase_started_at_ms = meerai_core::env::now_millis();
        let _ = event_tx.send(AgentEvent::TurnActivityUpdated {
            activity: self.snapshot(),
        });
        self.phase = None;
    }

    pub(super) fn snapshot(&self) -> TurnActivity {
        TurnActivity {
            turn_id: self.turn_id.clone(),
            step: self.step,
            phase: self.phase.unwrap_or(TurnPhase::LlmConnecting),
            detail: self.detail.clone(),
            phase_started_at_ms: self.phase_started_at_ms,
            llm_ms: self.llm_ms,
            tool_ms: self.tool_ms,
            llm_requests: self.llm_requests,
            llm_retries: self.llm_retries,
            tool_calls: self.tool_calls,
            last_provider_event_at_ms: self.last_provider_event_at_ms,
            last_retry_error: self.last_retry_error.clone(),
            stream: self.stream.clone(),
        }
    }
}
