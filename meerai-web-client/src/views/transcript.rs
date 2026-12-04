use leptos::prelude::*;
use leptos::tachys::view::any_view::AnyView;
use meerai_web_protocol::{
    PromptSourceKindDto, SessionStatus, TranscriptEntryDto, UnifiedLineKindDto,
};

use crate::markdown::render_markdown;
use crate::state::{
    DigestItem, ExpandSet, MentionCategory, SessionTabState, TranscriptBlock, TranscriptScope,
    activity_summary, activity_verb, extract_mentions, group_transcript_blocks, mention_segments,
    open_rewind_modal, set_status_notice, summarize_tool_args, update_completion,
};
use crate::store::StoreHandle;
use crate::text::UiEffect;

pub(crate) fn render_hub_transcript(store: StoreHandle, entries: &[TranscriptEntryDto]) -> AnyView {
    let scope = TranscriptScope::Hub;
    let rows = group_transcript_blocks(entries)
        .into_iter()
        .map(|block| match block {
            TranscriptBlock::User {
                turn_num,
                turn_id,
                text,
                at_ms,
                source,
                ..
            } => render_hub_user(store, turn_num, turn_id, text, at_ms, source),
            TranscriptBlock::ActivityDigest { digest_id, items } => {
                render_digest(store, scope, None, digest_id, items)
            }
            TranscriptBlock::Assistant(entry) => render_assistant(store, entry, true),
            TranscriptBlock::System(entry) => {
                let text = match entry {
                    TranscriptEntryDto::System { text, .. } => text.clone(),
                    _ => String::new(),
                };
                view! { <div class="system-line">{text}</div> }.into_any()
            }
            TranscriptBlock::Error(entry) => {
                let message = match entry {
                    TranscriptEntryDto::Error { message, .. } => message.clone(),
                    _ => String::new(),
                };
                view! {
                    <div class="error-block" role="alert">
                        <span class="error-label">"Error"</span>
                        <span>{message}</span>
                    </div>
                }
                .into_any()
            }
            TranscriptBlock::Question(entry) => render_question(entry),
        })
        .collect::<Vec<_>>();
    AnyView::from(Fragment::new(rows))
}

fn render_hub_user(
    store: StoreHandle,
    turn_num: usize,
    turn_id: Option<&str>,
    text: &str,
    at_ms: u64,
    source: Option<PromptSourceKindDto>,
) -> AnyView {
    let host = store.with(|s| s.host_info.clone());
    let body: Vec<AnyView> = mention_segments(text, &host)
        .into_iter()
        .map(|segment| match segment.category {
            Some(category) => {
                let class = match category {
                    MentionCategory::Agent => "def-chip agent",
                    MentionCategory::Skill => "def-chip skill",
                    MentionCategory::File => "def-chip",
                };
                view! { <span class=class>{segment.text}</span> }.into_any()
            }
            None => view! { <span>{segment.text}</span> }.into_any(),
        })
        .collect();
    let (author_label, author_class) = match source {
        Some(PromptSourceKindDto::Chain) => ("Auto · Chain wakeup", "turn-author auto"),
        Some(PromptSourceKindDto::Schedule) => ("Auto · Schedule", "turn-author auto"),
        Some(PromptSourceKindDto::Webhook) => ("Auto · Webhook", "turn-author auto"),
        None | Some(PromptSourceKindDto::User) => ("You", "turn-author"),
    };
    let clock = crate::state::format_clock(at_ms);
    let rewind_session = store.with(|s| s.hub.session.session_id.clone());
    let turn_rewind = turn_id.map(str::to_owned);
    view! {
        <article class="turn">
            <div class="turn-head">
                <div class="turn-author-group">
                    <span class=author_class>{author_label}</span>
                    <span class="turn-num">{format!("#{turn_num}")}</span>
                    {(!clock.is_empty()).then(|| view! {
                        <time class="msg-time" datetime=format!("{at_ms}")>{clock.clone()}</time>
                    })}
                </div>
                <div class="turn-actions">
                    {rewind_session.zip(turn_rewind).map(|(sid, tid)| {
                        view! {
                            <button
                                type="button"
                                class="btn tiny"
                                title="Rewind the Hub conversation to before this turn"
                                on:click=move |_| {
                                    if let Some(transport) = crate::transport::current() {
                                        transport.hub_rewind_session(
                                            sid.clone(),
                                            meerai_web_protocol::hub::RewindSessionRequest {
                                                turn_id: tid.clone(),
                                                scope: meerai_web_protocol::hub::HubRewindScope::Conversation,
                                            },
                                        );
                                    }
                                }
                            >
                                "Rewind"
                            </button>
                        }
                    })}
                </div>
            </div>
            <div class="user-msg">{AnyView::from(Fragment::new(body))}</div>
        </article>
    }
    .into_any()
}

#[component]
pub(super) fn TranscriptScroll(
    store: StoreHandle,
    id: &'static str,
    #[prop(optional)] on_scroll: Option<Callback<()>>,
    children: Children,
) -> impl IntoView {
    let show_jump_latest = RwSignal::new(false);
    Effect::new(move |_| {
        store.effect(UiEffect::ScrollToBottom(id.to_owned()));
    });
    view! {
        <div class="transcript-shell">
            <section id=id class="transcript" role="log" aria-live="polite" on:scroll=move |ev| {
                let el: web_sys::HtmlElement = event_target(&ev);
                show_jump_latest.set(el.scroll_height() - el.scroll_top() - el.client_height() > 80);
                if let Some(handler) = on_scroll { handler.run(()); }
            }>
                <div class="transcript-inner conversation-column">{children()}</div>
            </section>
            <Show when=move || show_jump_latest.get()>
                <button class="jump-latest" title="Jump to latest output" on:click=move |_| {
                    show_jump_latest.set(false);
                    store.effect(UiEffect::ScrollToBottom(id.to_owned()));
                }>"↓ Latest"</button>
            </Show>
        </div>
    }
}

#[component]
pub fn Transcript(store: StoreHandle) -> impl IntoView {
    let active_turn_num = RwSignal::new(1usize);

    let committed_key = Memo::new(move |_| {
        store.with(|s| {
            (
                s.active_session_id.clone(),
                s.active_tab().map(|t| t.entries_version).unwrap_or(0),
            )
        })
    });

    let streaming_state = Memo::new(move |_| {
        store.with(|s| {
            let active_tool = s.active_session().and_then(|x| x.active_tool.clone());
            let is_running = s
                .active_session()
                .is_some_and(|x| x.status == SessionStatus::Running);
            s.active_tab().map(|t| {
                (
                    t.streaming_item_id.clone(),
                    t.streaming_text.clone(),
                    t.streaming_reasoning.clone(),
                    active_tool,
                    is_running,
                )
            })
        })
    });

    let pending_inputs =
        Memo::new(move |_| store.with(|s| s.active_tab().and_then(|t| t.pending_submit.clone())));

    let rail_turns = Memo::new(move |_| {
        let _ = committed_key.get();
        store.with(|s| {
            let Some(tab) = s.active_tab() else {
                return Vec::new();
            };
            let mut n = 0usize;
            tab.entries
                .iter()
                .filter_map(|entry| match entry {
                    TranscriptEntryDto::User { id, text, .. } => {
                        n += 1;
                        Some((n, id.clone(), truncate_inline(text, 48)))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
    });

    let on_scroll = Callback::new(move |()| {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(document) = window.document() else {
            return;
        };
        let Some(container) = document.get_element_by_id("messages") else {
            return;
        };
        let turns = rail_turns.get_untracked();
        if turns.len() < 2 {
            return;
        }
        let container_top = container.get_bounding_client_rect().top();
        let mut current = turns[0].0;
        for (num, id, _) in &turns {
            if let Some(el) = document.get_element_by_id(&format!("turn-{id}")) {
                let top = el.get_bounding_client_rect().top() - container_top;
                if top <= 96.0 {
                    current = *num;
                } else {
                    break;
                }
            }
        }
        if active_turn_num.get_untracked() != current {
            active_turn_num.set(current);
        }
    });

    view! {
        <div class="transcript-shell">
            <TranscriptScroll store=store id="messages" on_scroll=on_scroll>
                    {move || {
                        let _ = committed_key.get();
                        render_committed_transcript(store)
                    }}
                    {move || match streaming_state.get() {
                        Some((_, text, reasoning, active_tool, is_running))
                            if !text.is_empty() || !reasoning.is_empty() || is_running =>
                        {
                            render_streaming(&text, &reasoning, active_tool.as_deref(), is_running)
                        }
                        _ => view! { <span></span> }.into_any(),
                    }}
                    {move || render_pending_inputs(pending_inputs.get())}
            </TranscriptScroll>
            <Show when=move || { rail_turns.get().len() >= 2 }>
                <nav class="turn-rail" aria-label="Turn navigation">
                    {move || {
                        let turns = rail_turns.get();
                        let current = active_turn_num.get();
                        AnyView::from(Fragment::new(
                            turns
                                .into_iter()
                                .map(|(num, id, preview)| {
                                    let anchor = format!("turn-{id}");
                                    let is_active = num == current;
                                    view! {
                                        <button
                                            class="turn-rail-btn"
                                            class:active=is_active
                                            title=format!("#{num}: {preview}")
                                            on:click=move |_| {
                                                active_turn_num.set(num);
                                                store.effect(UiEffect::ScrollIntoView(anchor.clone()));
                                            }
                                        >
                                            {num}
                                        </button>
                                    }
                                    .into_any()
                                })
                                .collect(),
                        ))
                    }}
                </nav>
            </Show>
        </div>
    }
}

fn render_committed_transcript(store: StoreHandle) -> AnyView {
    let tab = store.with(|s| s.active_tab().cloned());
    let Some(tab) = tab else {
        return render_empty_state(
            store,
            "No session open",
            "Start a new session or open one from Sessions.",
        );
    };

    let blocks = group_transcript_blocks(&tab.entries);
    if blocks.is_empty()
        && tab.streaming_text.is_empty()
        && tab.streaming_reasoning.is_empty()
        && tab.pending_submit.is_none()
        && tab.pending_queue.is_empty()
        && !store.with(|s| {
            s.active_session()
                .is_some_and(|x| x.status == SessionStatus::Running)
        })
    {
        return render_empty_state(
            store,
            "What should we build?",
            "meerai works in this workspace. Ask for a change, a review, or a fix.",
        );
    }

    let block_count = blocks.len();
    let turn_final: Vec<bool> = {
        let mut out = vec![false; block_count];
        let mut pending: Option<usize> = None;
        for (idx, block) in blocks.iter().enumerate() {
            match block {
                TranscriptBlock::User { .. } => {
                    if let Some(prev) = pending.take() {
                        out[prev] = true;
                    }
                }
                TranscriptBlock::Assistant(_) => pending = Some(idx),
                _ => {}
            }
        }
        if let Some(last) = pending {
            out[last] = true;
        }
        out
    };
    let views = blocks
        .into_iter()
        .zip(turn_final)
        .map(|(block, is_turn_final)| render_block(store, &tab, block, is_turn_final))
        .collect::<Vec<_>>();
    AnyView::from(Fragment::new(views))
}

fn render_block(
    store: StoreHandle,
    tab: &SessionTabState,
    block: TranscriptBlock<'_>,
    is_turn_final: bool,
) -> AnyView {
    match block {
        TranscriptBlock::User {
            turn_num,
            id,
            turn_id,
            text,
            at_ms,
            ..
        } => {
            let anchor = format!("turn-{id}");
            let clock = crate::state::format_clock(at_ms);
            let clock_full = crate::state::format_clock_full(at_ms);
            let host = store.with(|s| s.host_info.clone());
            let copy_text = extract_mentions(text, &host).cleaned;
            let body: Vec<AnyView> = mention_segments(text, &host)
                .into_iter()
                .map(|segment| match segment.category {
                    Some(category) => {
                        let class = match category {
                            MentionCategory::Agent => "def-chip agent",
                            MentionCategory::Skill => "def-chip skill",
                            MentionCategory::File => "def-chip",
                        };
                        view! { <span class=class>{segment.text}</span> }.into_any()
                    }
                    None => view! { <span>{segment.text}</span> }.into_any(),
                })
                .collect();
            let has_turn = turn_id.is_some();
            let turn_rewind = turn_id.map(str::to_owned);
            let turn_fork = turn_id.map(str::to_owned);
            let session_id = store.with(|s| s.active_session_id.clone());
            view! {
                <article class="turn" id=anchor>
                    <div class="turn-head">
                        <div class="turn-author-group">
                            <span class="turn-author">"You"</span>
                            <span class="turn-num">{format!("#{turn_num}")}</span>
                            {(!clock.is_empty()).then(|| view! {
                                <time class="msg-time" datetime=format!("{at_ms}") title=clock_full.clone()>{clock.clone()}</time>
                            })}
                        </div>
                        <div class="turn-actions">
                            <button class="btn tiny" title="Copy message" on:click=move |_| {
                                crate::store::copy_text(copy_text.clone());
                                store.update(|s| set_status_notice(s, "Copied message"));
                            }>"Copy"</button>
                            <button
                                class="btn tiny"
                                disabled=!has_turn
                                title=if has_turn { "Rewind this turn" } else { "Rewind is available for completed turns" }
                                on:click=move |_| {
                                    if let Some(hint) = turn_rewind.as_deref() {
                                        store.update(|s| open_rewind_modal(s, Some(hint)));
                                    }
                                }
                            >"Rewind"</button>
                            <button
                                class="btn tiny"
                                disabled=!has_turn
                                title=if has_turn { "Fork before this message" } else { "Fork is available for completed turns" }
                                on:click=move |_| {
                                    if let (Some(session), Some(turn)) = (session_id.clone(), turn_fork.clone())
                                        && let Some(t) = crate::transport::current()
                                    {
                                        t.fork_session(session, Some(turn));
                                    }
                                }
                            >"Fork"</button>
                        </div>
                    </div>
                    <div class="user-msg">
                        {AnyView::from(Fragment::new(body))}
                    </div>
                </article>
            }
            .into_any()
        }
        TranscriptBlock::ActivityDigest { digest_id, items } => {
            render_digest(store, TranscriptScope::Agent, Some(tab), digest_id, items)
        }
        TranscriptBlock::Assistant(entry) => render_assistant(store, entry, is_turn_final),
        TranscriptBlock::System(entry) => {
            let text = match entry {
                TranscriptEntryDto::System { text, .. } => text.clone(),
                _ => String::new(),
            };
            view! { <div class="system-line">{text}</div> }.into_any()
        }
        TranscriptBlock::Error(entry) => {
            let message = match entry {
                TranscriptEntryDto::Error { message, .. } => message.clone(),
                _ => String::new(),
            };
            view! {
                <div class="error-block" role="alert">
                    <span class="error-label">"Error"</span>
                    <span>{message}</span>
                </div>
            }
            .into_any()
        }
        TranscriptBlock::Question(entry) => render_question(entry),
    }
}

fn render_digest(
    store: StoreHandle,
    scope: TranscriptScope,
    tab: Option<&SessionTabState>,
    digest_id: String,
    items: Vec<DigestItem<'_>>,
) -> AnyView {
    let expanded = store.with(|s| scope.expanded(s, ExpandSet::Digest, &digest_id));
    let toggle_id = digest_id.clone();
    let mut pairs: Vec<(&str, bool)> = Vec::new();
    let mut thoughts = 0usize;
    for item in &items {
        match item {
            DigestItem::ToolCall(TranscriptEntryDto::ToolCall { name, status, .. }) => {
                pairs.push((name.as_str(), status == "running"));
            }
            DigestItem::Subagent(TranscriptEntryDto::Subagent { status, .. }) => {
                pairs.push(("subagent-run", status == "running"));
            }
            DigestItem::Reasoning(_) => thoughts += 1,
            _ => {}
        }
    }
    let has_running = pairs.iter().any(|(_, running)| *running);
    let summary = activity_summary(&pairs, thoughts);
    let summary = if summary.is_empty() {
        "Activity".to_owned()
    } else {
        summary
    };
    let body = if expanded {
        let rows = items
            .iter()
            .map(|item| match item {
                DigestItem::ToolCall(entry) => render_tool_row(store, scope, entry),
                DigestItem::Subagent(entry) => render_subagent(store, scope, tab, entry),
                DigestItem::Reasoning(entry) => render_reasoning(store, scope, entry, "Thought"),
            })
            .collect::<Vec<_>>();
        view! { <div class="digest-body">{AnyView::from(Fragment::new(rows))}</div> }.into_any()
    } else {
        view! { <div></div> }.into_any()
    };
    view! {
        <div class="digest" class:running=has_running class:expanded=expanded>
            <button class="digest-head" aria-expanded=expanded on:click=move |_| {
                let key = toggle_id.clone();
                store.update(|s| scope.set(s, ExpandSet::Digest, &key));
            }>
                <span class="disclosure-caret" class:expanded=expanded>
                    <super::icons::IconChevronRight />
                </span>
                {has_running.then(|| view! {
                    <span class="working-dots" aria-hidden="true"><span></span><span></span><span></span></span>
                })}
                <span class="digest-summary">{summary}</span>
            </button>
            {body}
        </div>
    }
    .into_any()
}

fn render_tool_row(
    store: StoreHandle,
    scope: TranscriptScope,
    entry: &TranscriptEntryDto,
) -> AnyView {
    let TranscriptEntryDto::ToolCall {
        id,
        name,
        args,
        status,
        output,
        edit_diff,
    } = entry
    else {
        return view! { <div></div> }.into_any();
    };
    let expanded = store.with(|s| scope.expanded(s, ExpandSet::Tool, id));
    let toggle_id = id.clone();
    let output_copy = output.clone();
    let output = output.clone();
    let edit_diff = edit_diff.clone();
    let summarized = summarize_tool_args(name, args);
    let args_text = if summarized.is_empty() {
        String::new()
    } else {
        truncate_inline(&summarized, 140)
    };
    let target_text = if args_text.is_empty() {
        name.clone()
    } else {
        args_text
    };
    let verb = activity_verb(name);
    let tone = tool_status_class(status);
    let details = if expanded {
        let mut parts = Vec::new();
        if !args.is_empty() {
            parts.push(
                view! {
                    <div class="tool-section">
                        <div class="tool-section-head">
                            <span class="tool-section-label">"Arguments"</span>
                        </div>
                        <pre class="tool-pre">{args.clone()}</pre>
                    </div>
                }
                .into_any(),
            );
        }
        if let Some(output) = output {
            let copy_val = output_copy.unwrap_or_default();
            parts.push(
                view! {
                    <div class="tool-section">
                        <div class="tool-section-head">
                            <span class="tool-section-label">"Output"</span>
                            <button class="btn tiny subtle" on:click=move |_| {
                                crate::store::copy_text(copy_val.clone());
                                store.update(|s| set_status_notice(s, "Copied tool output"));
                            }>
                                <super::icons::IconCopy />
                            </button>
                        </div>
                        <pre class="tool-pre">{output}</pre>
                    </div>
                }
                .into_any(),
            );
        }
        if let Some(lines) = edit_diff {
            parts.push(render_edit_diff(&lines));
        }
        view! { <div class="tool-details">{AnyView::from(Fragment::new(parts))}</div> }.into_any()
    } else {
        view! { <div></div> }.into_any()
    };
    view! {
        <div class="tool-row" class:expanded=expanded class:failed=(tone == "error") class:cancelled=(tone == "cancelled")>
            <button class="tool-head" aria-expanded=expanded title=format!("{verb} {name}") on:click=move |_| {
                let key = toggle_id.clone();
                store.update(|s| scope.set(s, ExpandSet::Tool, &key));
            }>
                <span class="tool-status {tone}"></span>
                <span class="tool-verb">{verb}</span>
                <span class="tool-target">{target_text}</span>
                {(tone != "done").then(|| view! {
                    <span class=format!("tool-state {tone}")>{status.clone()}</span>
                })}
                <span class="disclosure-caret tool-caret" class:expanded=expanded>
                    <super::icons::IconChevronRight />
                </span>
            </button>
            {details}
        </div>
    }
    .into_any()
}

fn render_edit_diff(lines: &[meerai_web_protocol::UnifiedLineDto]) -> AnyView {
    let rows = lines
        .iter()
        .map(|line| {
            let class = match line.kind {
                UnifiedLineKindDto::FileHeader => "diff-file",
                UnifiedLineKindDto::HunkHeader => "diff-hunk",
                UnifiedLineKindDto::Context => "diff-context",
                UnifiedLineKindDto::Added => "diff-added",
                UnifiedLineKindDto::Removed => "diff-removed",
            };
            view! { <div class=format!("diff-line {class}")>{line.text.clone()}</div> }.into_any()
        })
        .collect::<Vec<_>>();
    view! {
        <div class="tool-section">
            <div class="tool-section-head">
                <span class="tool-section-label">"Edit"</span>
            </div>
            <div class="diff-inline">{AnyView::from(Fragment::new(rows))}</div>
        </div>
    }
    .into_any()
}

fn render_assistant(
    store: StoreHandle,
    entry: &TranscriptEntryDto,
    is_turn_final: bool,
) -> AnyView {
    let TranscriptEntryDto::Assistant { text, at_ms, .. } = entry else {
        return view! { <div></div> }.into_any();
    };
    if text.trim().is_empty() {
        return view! { <div></div> }.into_any();
    }
    let copy_text = text.clone();
    let body = render_markdown(text);
    let clock = if is_turn_final {
        crate::state::format_clock(*at_ms)
    } else {
        String::new()
    };
    let clock_full = crate::state::format_clock_full(*at_ms);
    let at_ms = *at_ms;
    view! {
        <div class="assistant">
            <div class="assistant-head">
                <div class="msg-label assistant-label"><span class="assistant-dot"></span>"meerai"</div>
                {(!clock.is_empty()).then(|| view! {
                    <time class="msg-time" datetime=format!("{at_ms}") title=clock_full.clone()>{clock.clone()}</time>
                })}
                <button
                    class="btn tiny assistant-copy"
                    title="Copy reply markdown"
                    on:click=move |_| {
                        crate::store::copy_text(copy_text.clone());
                        store.update(|s| set_status_notice(s, "Copied reply"));
                    }
                >
                    <super::icons::IconCopy />
                    <span>"Copy"</span>
                </button>
            </div>
            {body}
        </div>
    }
    .into_any()
}

fn render_reasoning(
    store: StoreHandle,
    scope: TranscriptScope,
    entry: &TranscriptEntryDto,
    label: &str,
) -> AnyView {
    let TranscriptEntryDto::Assistant { id, reasoning, .. } = entry else {
        return view! { <div></div> }.into_any();
    };
    if reasoning.trim().is_empty() {
        return view! { <div></div> }.into_any();
    }
    let is_open = store.with(|s| scope.expanded(s, ExpandSet::Reasoning, id));
    let key = id.clone();
    let meta = line_count_label(reasoning);
    let body = if is_open {
        view! { <pre class="reasoning-body">{reasoning.clone()}</pre> }.into_any()
    } else {
        view! { <span></span> }.into_any()
    };
    view! {
        <div class="reasoning" class:expanded=is_open>
            <button class="reasoning-head" aria-expanded=is_open on:click=move |_| {
                let key = key.clone();
                store.update(|s| scope.set(s, ExpandSet::Reasoning, &key));
            }>
                <span class="disclosure-caret" class:expanded=is_open>
                    <super::icons::IconChevronRight />
                </span>
                <span class="reasoning-label">{label.to_owned()}</span>
                <span class="reasoning-meta">{meta}</span>
            </button>
            {body}
        </div>
    }
    .into_any()
}

fn line_count_label(text: &str) -> String {
    let count = text.lines().count().max(1);
    if count == 1 {
        "1 line".to_owned()
    } else {
        format!("{count} lines")
    }
}

pub(super) fn render_streaming(
    streaming_text: &str,
    streaming_reasoning: &str,
    active_tool: Option<&str>,
    is_running: bool,
) -> AnyView {
    let reasoning = if streaming_reasoning.trim().is_empty() {
        view! { <div></div> }.into_any()
    } else {
        let meta = line_count_label(streaming_reasoning);
        view! {
            <div class="reasoning reasoning-live expanded">
                <div class="reasoning-head">
                    <span class="disclosure-caret expanded">
                        <super::icons::IconChevronRight />
                    </span>
                    <span class="reasoning-label">"Reasoning"</span>
                    <span class="reasoning-meta">{meta}</span>
                    <span class="working-dots" aria-hidden="true"><span></span><span></span><span></span></span>
                </div>
                <pre class="reasoning-body">{streaming_reasoning.to_owned()}</pre>
            </div>
        }
        .into_any()
    };
    let body = if streaming_text.is_empty() {
        let label = match active_tool {
            Some(tool) => format!("{} {tool}…", activity_verb(tool)),
            None if is_running => "Thinking…".to_owned(),
            None => "…".to_owned(),
        };
        view! {
            <div class="streaming-placeholder">
                <span class="working-dots" aria-hidden="true"><span></span><span></span><span></span></span>
                <span>{label}</span>
            </div>
        }
        .into_any()
    } else {
        render_markdown(streaming_text)
    };
    view! {
        <div class="assistant streaming">
            <div class="assistant-head">
                <div class="msg-label assistant-label">
                    <span class="assistant-dot"></span>
                    "meerai"
                    <span class="streaming-tag">
                        <span class="live-dot" aria-hidden="true"></span>
                        "live"
                    </span>
                </div>
            </div>
            {reasoning}
            {body}
            <span class="cursor"></span>
        </div>
    }
    .into_any()
}

fn render_pending_inputs(sending: Option<String>) -> AnyView {
    let Some(text) = sending else {
        return view! { <span></span> }.into_any();
    };
    view! {
        <article class="turn pending">
            <div class="turn-head">
                <span class="pending-badge">
                    <span class="working-dots" aria-hidden="true"><span></span><span></span><span></span></span>
                    "Sending"
                </span>
            </div>
            <div class="msg-label">"You"</div>
            <div class="user-msg pending-msg">{text}</div>
        </article>
    }
    .into_any()
}

fn render_subagent(
    store: StoreHandle,
    scope: TranscriptScope,
    tab: Option<&SessionTabState>,
    entry: &TranscriptEntryDto,
) -> AnyView {
    let TranscriptEntryDto::Subagent {
        id,
        name,
        agent,
        status,
        report,
        child_session_id,
        model,
        approval_mode,
        steps_used,
        max_steps,
        usage,
        est_cost_usd,
        active_tool,
    } = entry
    else {
        return view! { <div></div> }.into_any();
    };
    let cost = est_cost_usd.or(usage.est_cost_usd);
    let telemetry = format!(
        "{} · {} · {}/{} steps · ↑{} ↓{} · {} · {}",
        model.as_deref().unwrap_or("parent model"),
        approval_mode,
        steps_used,
        max_steps,
        usage.prompt_tokens.unwrap_or(0),
        usage.completion_tokens.unwrap_or(0),
        cost.map_or_else(|| "cost n/a".to_string(), |cost| format!("${cost:.4}")),
        active_tool.as_deref().unwrap_or("idle")
    );
    let child = tab.and_then(|tab| {
        child_session_id
            .as_ref()
            .and_then(|child| tab.child_sessions.get(child))
    });
    let child_key = format!("child:{id}");
    let child_open = store.with(|s| scope.expanded(s, ExpandSet::Subagent, &child_key));
    let child_toggle_id = child_key.clone();
    let child_view = child
        .map(|entries| {
            let count = entries.len();
            if count == 0 {
                return view! { <span></span> }.into_any();
            }
            let transcript = render_child_transcript(store, scope, entries);
            let body = if child_open {
                view! { <div class="child-transcript">{transcript}</div> }.into_any()
            } else {
                view! { <span></span> }.into_any()
            };
            view! {
                <div class="subagent-fold" class:expanded=child_open>
                    <button class="fold-head" aria-expanded=child_open on:click=move |_| {
                        let key = child_toggle_id.clone();
                        store.update(|s| scope.set(s, ExpandSet::Subagent, &key));
                    }>
                        <span class="disclosure-caret" class:expanded=child_open>
                            <super::icons::IconChevronRight />
                        </span>
                        <span>"Messages"</span>
                        <span class="fold-count">{count}</span>
                    </button>
                    {body}
                </div>
            }
            .into_any()
        })
        .unwrap_or_else(|| view! { <span></span> }.into_any());
    let report_open = store.with(|s| scope.expanded(s, ExpandSet::Subagent, id));
    let report_id = id.clone();
    let report = report.clone().map(|report| {
        let body = if report_open {
            view! { <div class="subagent-report-body">{render_markdown(&report)}</div> }.into_any()
        } else {
            view! { <span></span> }.into_any()
        };
        view! {
            <div class="subagent-fold" class:expanded=report_open>
                <button class="fold-head" aria-expanded=report_open on:click=move |_| {
                    let id = report_id.clone();
                    store.update(|s| scope.set(s, ExpandSet::Subagent, &id));
                }>
                    <span class="disclosure-caret" class:expanded=report_open>
                        <super::icons::IconChevronRight />
                    </span>
                    <span>"Report"</span>
                </button>
                {body}
            </div>
        }
        .into_any()
    });
    let report = report.unwrap_or_else(|| view! { <span></span> }.into_any());
    let entry_id = id.clone();
    let agent_name = agent.clone();
    let entry_name = name.clone();
    let status_text = status.clone();
    let child_id = child_session_id.clone();
    let display_name = name.clone().unwrap_or_else(|| agent.clone());
    view! {
        <div class="subagent">
            <div class="subagent-head">
                <span class=format!("tab-dot {}", if status == "running" { "running" } else { "idle" })></span>
                <span class="subagent-name">{display_name}</span>
                {name.clone().map(|_| view! { <span class="subagent-preset">{format!("({agent})")}</span> })}
                <span class="subagent-status">{status.clone()}</span>
                <span class="subagent-telemetry">{telemetry.clone()}</span>
                <button class="btn tiny" on:click=move |_| {
                    let child = child_id.clone();
                    store.update(|s| {
                        s.modal = Some(crate::state::ActiveModal::SubagentOverlay {
                            entry_id: entry_id.clone(),
                            name: entry_name.clone(),
                            agent: agent_name.clone(),
                            status: status_text.clone(),
                            child_session_id: child.clone(),
                            entries: Vec::new(),
                            usage: None,
                            loading: child.is_some(),
                            error: None,
                            from_runs: None,
                        });
                        if let Some(child) = child
                            && let Some(t) = crate::transport::current()
                        {
                            t.fetch_session_events(child, true);
                        }
                    });
                }>"Inspect"</button>
            </div>
            {report}
            {child_view}
        </div>
    }
    .into_any()
}

pub(crate) fn render_child_transcript(
    store: StoreHandle,
    scope: TranscriptScope,
    entries: &[TranscriptEntryDto],
) -> AnyView {
    let tab = match scope {
        TranscriptScope::Agent => store.with(|s| s.active_tab().cloned()),
        TranscriptScope::Hub => None,
    };
    if scope == TranscriptScope::Agent && tab.is_none() {
        return view! { <div class="subagent-conversation"></div> }.into_any();
    }
    let views = entries
        .iter()
        .map(|entry| match entry {
            TranscriptEntryDto::User { text, .. } => view! {
                <article class="turn child-turn">
                    <div class="msg-label">"You"</div>
                    <div class="user-msg">{text.clone()}</div>
                </article>
            }
            .into_any(),
            TranscriptEntryDto::Assistant { .. } => view! {
                <div class="child-entry">
                    {render_reasoning(store, scope, entry, "Thought")}
                    {render_assistant(store, entry, false)}
                </div>
            }
            .into_any(),
            TranscriptEntryDto::ToolCall { .. } => render_tool_row(store, scope, entry),
            TranscriptEntryDto::Subagent { .. } => {
                render_subagent(store, scope, tab.as_ref(), entry)
            }
            TranscriptEntryDto::System { text, .. } => {
                view! { <div class="system-line">{text.clone()}</div> }.into_any()
            }
            TranscriptEntryDto::Error { message, .. } => view! {
                <div class="error-block" role="alert">
                    <span class="error-label">"Error"</span>
                    <span>{message.clone()}</span>
                </div>
            }
            .into_any(),
            TranscriptEntryDto::Question { .. } => render_question(entry),
        })
        .collect::<Vec<_>>();
    view! {
        <div class="subagent-conversation conversation-column">
            {AnyView::from(Fragment::new(views))}
        </div>
    }
    .into_any()
}

fn render_question(entry: &TranscriptEntryDto) -> AnyView {
    let TranscriptEntryDto::Question {
        questions,
        answers,
        resolved,
        ..
    } = entry
    else {
        return view! { <div></div> }.into_any();
    };
    let answer_text = answers.as_ref().map(|answers| {
        answers
            .iter()
            .map(|answer| format!("{}: {}", answer.header, answer.selected.join(", ")))
            .collect::<Vec<_>>()
            .join(" · ")
    });
    let rows = questions
        .iter()
        .map(|question| {
            view! {
                <div class="question-line">
                    <div class="question-head">{question.header.clone()}</div>
                    <div class="question-text">{question.question.clone()}</div>
                </div>
            }
            .into_any()
        })
        .collect::<Vec<_>>();
    view! {
        <div class="question-card">
            <div class="question-title">
                {if *resolved { "Question" } else { "Waiting for an answer" }}
            </div>
            {AnyView::from(Fragment::new(rows))}
            {answer_text.map(|text| view! { <div class="question-answer">{text}</div> }.into_any())}
        </div>
    }
    .into_any()
}

fn render_empty_state(store: StoreHandle, title: &str, description: &str) -> AnyView {
    let suggestions = [
        (
            "map",
            "Explain this repository",
            "Summarize the architecture, crates, and main flows.",
            "Explain this repository: the crates, the main flows, and where to start.",
        ),
        (
            "wrench",
            "Fix a failing test",
            "Find the failing test, fix it, and verify the result.",
            "Find the failing test, fix it, and verify the result.",
        ),
        (
            "diff",
            "Review my changes",
            "Review the working-tree diff for bugs, risks, and missing tests.",
            "Review the working-tree diff for bugs, risks, and missing tests.",
        ),
    ];
    let rows = suggestions
        .into_iter()
        .map(|(icon, title, description, prompt)| {
            let prompt = prompt.to_owned();
            let icon_view = match icon {
                "map" => view! { <super::icons::IconMap /> }.into_any(),
                "wrench" => view! { <super::icons::IconWrench /> }.into_any(),
                _ => view! { <super::icons::IconFileDiff /> }.into_any(),
            };
            view! {
                <button class="suggestion" on:click=move |_| {
                    let prompt = prompt.clone();
                    store.update(|s| {
                        s.draft.replace_text(prompt);
                        update_completion(s);
                    });
                    store.effect(UiEffect::Focus("composer".to_owned()));
                }>
                    <span class="suggestion-icon">{icon_view}</span>
                    <span class="suggestion-title">{title}</span>
                    <span class="suggestion-desc">{description}</span>
                </button>
            }
            .into_any()
        })
        .collect::<Vec<_>>();
    view! {
        <div class="empty-state">
            <div class="empty-mark"><crate::views::BrandMark /></div>
            <h2>{title.to_owned()}</h2>
            <p>{description.to_owned()}</p>
            <div class="suggestions">{AnyView::from(Fragment::new(rows))}</div>
        </div>
    }
    .into_any()
}

fn tool_status_class(status: &str) -> &'static str {
    match status {
        "proposed" => "queued",
        "running" => "running",
        "failed" | "error" => "error",
        "stopped" | "cancelled" => "cancelled",
        _ => "done",
    }
}

fn truncate_inline(text: &str, max: usize) -> String {
    let mut chars = text.chars();
    let mut out = String::new();
    for _ in 0..max {
        let Some(ch) = chars.next() else {
            return out;
        };
        out.push(ch);
    }
    if chars.next().is_some() {
        out.push('…');
    }
    out
}

pub fn session_status_is_waiting(status: SessionStatus) -> bool {
    matches!(
        status,
        SessionStatus::WaitingApproval | SessionStatus::WaitingQuestion
    )
}
