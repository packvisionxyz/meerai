use super::statusline::{
    display_model, format_compact_ms, format_compact_tokens, key_status_style,
};
use super::*;

pub(super) fn render_sidebar_overview(frame: &mut Frame<'_>, app: &mut AppState, area: Rect) {
    app.update_hit = None;
    frame.render_widget(
        Block::default().style(Style::default().bg(theme::p().surface)),
        area,
    );
    let inner = pad_rect(area, 2, 1);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    let width = inner.width as usize;

    let key_status = app.active_key_status();
    let (key_badge, key_color) = key_status_style(&key_status);
    let field =
        |name: &str| Span::styled(format!("{name:<10}"), Style::default().fg(theme::p().muted));
    let workspace = meerai_core::env::display_path(&app.workspace_root);
    let section_style = Style::default()
        .fg(theme::p().text)
        .add_modifier(Modifier::BOLD);

    let mut lines = Vec::new();
    if let Some(latest) = app.update_available.clone() {
        lines.push(Line::from(Span::styled(
            format!("UPDATE  v{latest} · /update"),
            Style::default()
                .fg(theme::p().warning)
                .add_modifier(Modifier::BOLD),
        )));
        app.update_hit = Some(Rect::new(inner.x, inner.y, inner.width, 1));
        lines.push(Line::default());
    }
    let tab = app.tab();
    lines.extend([
        Line::from(Span::styled("SESSION", section_style)),
        Line::from(vec![
            field("session"),
            Span::styled(
                truncate_single_line(tab.session_id.as_str(), width.saturating_sub(10)),
                theme::text(),
            ),
        ]),
        Line::from(vec![
            field("provider"),
            Span::styled(
                truncate_single_line(&tab.active_provider, width.saturating_sub(10)),
                theme::text(),
            ),
        ]),
        Line::from(vec![
            field("model"),
            Span::styled(
                truncate_single_line(display_model(app), width.saturating_sub(10)),
                theme::text(),
            ),
        ]),
        Line::from(vec![
            field("auth"),
            Span::styled(format!("[{key_badge}]"), Style::default().fg(key_color)),
        ]),
        Line::from(vec![
            field("dir"),
            Span::styled(
                truncate_single_line(&workspace, width.saturating_sub(10)),
                Style::default().fg(theme::p().muted),
            ),
        ]),
        Line::default(),
    ]);

    if app.mcp_servers.is_empty() {
        lines.push(Line::from(vec![
            Span::styled(format!("{:<10}", "MCP"), section_style),
            Span::styled("none", Style::default().fg(theme::p().faint)),
        ]));
    } else {
        let failed = app
            .mcp_servers
            .iter()
            .filter(|srv| srv.is_failed() || srv.is_undeclared())
            .count();
        let untrusted = app
            .mcp_servers
            .iter()
            .filter(|srv| srv.needs_trust())
            .count();
        let needs_auth = app
            .mcp_servers
            .iter()
            .filter(|srv| srv.needs_auth())
            .count();
        lines.push(Line::from(vec![
            Span::styled("MCP ", section_style),
            Span::styled(
                format!("({})", app.mcp_servers.len()),
                Style::default().fg(theme::p().faint),
            ),
            if failed > 0 {
                Span::styled(
                    format!(" {failed} failed"),
                    Style::default().fg(theme::p().error),
                )
            } else if untrusted > 0 {
                Span::styled(
                    format!(" {untrusted} need trust"),
                    Style::default().fg(theme::p().warning),
                )
            } else if needs_auth > 0 {
                Span::styled(
                    format!(" {needs_auth} needs auth"),
                    Style::default().fg(theme::p().warning),
                )
            } else {
                Span::raw("")
            },
        ]));
        let mut ordered: Vec<&crate::app::McpServerView> = app
            .mcp_servers
            .iter()
            .filter(|srv| srv.is_failed())
            .chain(app.mcp_servers.iter().filter(|srv| srv.is_undeclared()))
            .chain(app.mcp_servers.iter().filter(|srv| srv.needs_trust()))
            .chain(app.mcp_servers.iter().filter(|srv| srv.needs_auth()))
            .chain(
                app.mcp_servers
                    .iter()
                    .filter(|srv| !srv.is_failed() && srv.is_connected()),
            )
            .chain(app.mcp_servers.iter().filter(|srv| {
                !srv.is_failed()
                    && !srv.is_connected()
                    && !srv.needs_trust()
                    && !srv.needs_auth()
                    && !srv.is_undeclared()
            }))
            .collect();
        const MAX_MCP_ROWS: usize = 4;
        let hidden = ordered.len().saturating_sub(MAX_MCP_ROWS);
        ordered.truncate(MAX_MCP_ROWS);
        for srv in ordered {
            let color = if srv.is_failed() {
                theme::p().error
            } else if srv.needs_trust() || srv.needs_auth() {
                theme::p().warning
            } else if srv.is_connected() {
                theme::p().success
            } else {
                theme::p().muted
            };
            lines.push(Line::from(Span::styled(
                format!(
                    "  • {} [{}]",
                    truncate_single_line(&srv.name, width.saturating_sub(10)),
                    srv.badge()
                ),
                Style::default().fg(color),
            )));
        }
        if hidden > 0 {
            lines.push(Line::from(Span::styled(
                format!("    +{hidden} more"),
                Style::default().fg(theme::p().faint),
            )));
        }
    }

    lines.push(Line::default());
    lines.push(Line::from(vec![
        Span::styled(format!("{:<10}", "AGENTS"), section_style),
        Span::styled("main ", theme::text()),
        if app.tab().is_running {
            Span::styled("[active]", Style::default().fg(theme::p().warning))
        } else {
            Span::styled("[ready]", Style::default().fg(theme::p().faint))
        },
    ]));

    let mut subagents: Vec<_> = app
        .tab()
        .transcript
        .iter()
        .filter_map(|entry| match entry {
            TranscriptEntry::Subagent(subagent) => Some((
                match subagent.named() {
                    Some(name) => format!("{name} ({})", subagent.agent),
                    None => subagent.agent.clone(),
                },
                subagent.status,
                subagent.steps_used,
                subagent.max_steps,
            )),
            _ => None,
        })
        .collect();
    subagents.sort_by_key(|(_, status, _, _)| {
        !matches!(status, ToolCallStatus::Proposed | ToolCallStatus::Running)
    });
    const MAX_SUBAGENT_ROWS: usize = 4;
    for (agent, status, steps_used, max_steps) in subagents.iter().take(MAX_SUBAGENT_ROWS) {
        let (badge, color) = status_label(*status);
        let steps = if *max_steps > 0 {
            format!(" {steps_used}/{max_steps}")
        } else {
            String::new()
        };
        let name_width = width.saturating_sub(4 + badge.len() + 2 + steps.len());
        lines.push(Line::from(vec![
            Span::styled(
                format!("  • {} ", truncate_single_line(agent, name_width)),
                theme::muted(),
            ),
            Span::styled(format!("[{badge}]"), Style::default().fg(color)),
            Span::styled(steps, Style::default().fg(theme::p().faint)),
        ]));
    }
    if subagents.len() > MAX_SUBAGENT_ROWS {
        lines.push(Line::from(Span::styled(
            format!("  … {} more", subagents.len() - MAX_SUBAGENT_ROWS),
            Style::default().fg(theme::p().faint),
        )));
    }

    let recent_tools: Vec<_> = app
        .tab()
        .transcript
        .iter()
        .filter_map(|e| match e {
            TranscriptEntry::ToolCall(tc) if !is_delegation_tool(&tc.name) => Some(tc),
            _ => None,
        })
        .rev()
        .take(5)
        .collect();

    if recent_tools.is_empty() {
        lines.push(Line::from(vec![
            Span::styled(format!("{:<10}", "TOOLS"), section_style),
            Span::styled("(0 calls) idle", Style::default().fg(theme::p().faint)),
        ]));
    } else {
        lines.push(Line::from(vec![
            Span::styled("TOOLS ", section_style),
            Span::styled(
                if recent_tools.len() == 1 {
                    "(1 call)".to_string()
                } else {
                    format!("({} calls)", recent_tools.len())
                },
                Style::default().fg(theme::p().faint),
            ),
        ]));
        for tc in recent_tools.into_iter().rev() {
            let (badge, color) = match tc.status {
                ToolCallStatus::Proposed | ToolCallStatus::Running => ("run", theme::p().warning),
                ToolCallStatus::Succeeded => ("ok", theme::p().success),
                ToolCallStatus::Failed => ("fail", theme::p().error),
                ToolCallStatus::Stopped => ("stop", theme::p().muted),
                ToolCallStatus::Cancelled => ("cancel", theme::p().muted),
            };
            let max_name = width.saturating_sub(10);
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  {} ", truncate_single_line(&tc.name, max_name)),
                    theme::muted(),
                ),
                Span::styled(format!("[{badge}]"), Style::default().fg(color)),
            ]));
        }
    }

    frame.render_widget(Paragraph::new(lines), inner);
}

pub(super) fn diagnose_rows(app: &AppState) -> u16 {
    let Some(act) = app.tab().live_turn_activity.as_ref() else {
        return 8;
    };
    8 + 3 + u16::from(act.stream.is_some()) + u16::from(act.last_retry_error.is_some())
}

pub(super) fn render_sidebar_diagnose(frame: &mut Frame<'_>, app: &mut AppState, area: Rect) {
    frame.render_widget(
        Block::default().style(Style::default().bg(theme::p().surface)),
        area,
    );
    let inner = pad_rect(area, 2, 1);
    if inner.width == 0 || inner.height == 0 {
        app.sidebar_diagnose_head_area = Rect::default();
        return;
    }
    let width = inner.width as usize;
    let header_area = Rect::new(inner.x, inner.y, inner.width, 1);
    app.sidebar_diagnose_head_area = header_area;
    let head_hovered = app.hovered_sidebar == Some(SidebarHitKind::DiagnoseHead);
    if head_hovered {
        frame.render_widget(
            Block::default().style(Style::default().bg(theme::p().surface_high)),
            Rect::new(area.x, header_area.y, area.width, 1),
        );
    }
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                "DIAGNOSE ",
                Style::default()
                    .fg(theme::p().text)
                    .bg(if head_hovered {
                        theme::p().surface_high
                    } else {
                        theme::p().surface
                    })
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                if app.sidebar_diagnose_open {
                    "[hide]"
                } else {
                    "[show]"
                },
                Style::default()
                    .fg(if head_hovered {
                        theme::p().text
                    } else {
                        theme::p().faint
                    })
                    .bg(if head_hovered {
                        theme::p().surface_high
                    } else {
                        theme::p().surface
                    }),
            ),
        ])),
        header_area,
    );
    if !app.sidebar_diagnose_open || inner.height < 2 {
        return;
    }
    let rows_area = Rect::new(
        inner.x,
        inner.y.saturating_add(1),
        inner.width,
        inner.height.saturating_sub(1),
    );
    frame.render_widget(Paragraph::new(diagnose_lines(app, width)), rows_area);
}

fn diagnose_lines(app: &AppState, width: usize) -> Vec<Line<'static>> {
    use meerai_agents::TurnPhase;

    let tab = app.tab();
    let field =
        |name: &str| Span::styled(format!("{name:<10}"), Style::default().fg(theme::p().muted));
    let value = |text: String| {
        Span::styled(
            truncate_single_line(&text, width.saturating_sub(10)),
            theme::text(),
        )
    };
    let ratio = |part: u64, whole: u64| {
        if whole == 0 {
            return "n/a".to_string();
        }
        let percent = format!("{:.1}%", part as f64 * 100.0 / whole as f64);
        let raw = format!(
            " {}/{}",
            format_compact_tokens(part),
            format_compact_tokens(whole)
        );
        if percent.chars().count() + raw.chars().count() <= width.saturating_sub(10) {
            format!("{percent}{raw}")
        } else {
            percent
        }
    };

    let now = meerai_core::env::now_millis();
    let val_width = width.saturating_sub(10);
    let fit_or = |full: String, compact: String| -> String {
        if full.chars().count() <= val_width {
            full
        } else {
            compact
        }
    };
    let short_phase_tag = |act: &meerai_agents::TurnActivity| -> String {
        match (act.phase, act.detail.as_deref()) {
            (TurnPhase::RoutingWait, _) => "llm: queue".to_string(),
            (TurnPhase::LlmConnecting, _) => "llm: req".to_string(),
            (TurnPhase::LlmWaiting, _) => "llm: wait".to_string(),
            (TurnPhase::LlmStreaming, _) => "llm: stream".to_string(),
            (TurnPhase::LlmToolArgs, _) => "llm: args".to_string(),
            (TurnPhase::LlmRetrying, _) => "llm: retry".to_string(),
            (TurnPhase::Compacting, _) => "llm: compact".to_string(),
            (TurnPhase::WaitingApproval, _) => "approval".to_string(),
            (TurnPhase::WaitingQuestion, _) => "question".to_string(),
            (TurnPhase::RunningTools, Some(detail)) => format!("tool: {detail}"),
            (TurnPhase::RunningTools, None) => "tool".to_string(),
            (TurnPhase::RunningHook, Some(detail)) => format!("hook: {detail}"),
            (TurnPhase::RunningHook, None) => "hook".to_string(),
        }
    };
    let activity_rows = tab.live_turn_activity.as_ref().map(|act| {
        let phase_ms = now.saturating_sub(act.phase_started_at_ms);
        let phase_str = format_compact_ms(phase_ms);
        let live_llm_ms = act
            .llm_ms
            .saturating_add(if tab.is_running && act.phase.is_llm() {
                phase_ms
            } else {
                0
            });
        let live_tool_ms = act
            .tool_ms
            .saturating_add(if tab.is_running && act.phase.is_tool() {
                phase_ms
            } else {
                0
            });
        let llm_str = format_compact_ms(live_llm_ms);
        let tool_str = format_compact_ms(live_tool_ms);
        let idle_ms = if tab.is_running
            && matches!(
                act.phase,
                TurnPhase::LlmWaiting | TurnPhase::LlmStreaming | TurnPhase::LlmToolArgs
            ) {
            act.last_provider_event_at_ms
                .map(|last_ev| now.saturating_sub(last_ev))
                .filter(|ms| *ms >= 5_000)
        } else {
            None
        };
        let phase_text = if tab.is_running {
            let full = match idle_ms {
                Some(idle) => format!(
                    "{} {phase_str} (idle {})",
                    statusline::format_turn_phase_label(act),
                    format_compact_ms(idle)
                ),
                None => format!("{} {phase_str}", statusline::format_turn_phase_label(act)),
            };
            let compact = match idle_ms {
                Some(idle) => {
                    let idle_str = format_compact_ms(idle);
                    let with_tag = format!("{} idle {idle_str}", short_phase_tag(act));
                    if with_tag.chars().count() <= val_width {
                        with_tag
                    } else {
                        format!("stall {idle_str}")
                    }
                }
                None => format!("{} {phase_str}", short_phase_tag(act)),
            };
            fit_or(full, compact)
        } else if act.step > 0 {
            format!("idle · step {}", act.step)
        } else {
            "idle".to_string()
        };
        let llm_text = if act.llm_retries > 0 {
            let full = format!(
                "{llm_str} · {} req · {} retry",
                act.llm_requests, act.llm_retries
            );
            let mid = format!("{llm_str} · {}q/{}r", act.llm_requests, act.llm_retries);
            let short = format!("{llm_str} {}q/{}r", act.llm_requests, act.llm_retries);
            if full.chars().count() <= val_width {
                full
            } else if mid.chars().count() <= val_width {
                mid
            } else {
                short
            }
        } else {
            let full = format!("{llm_str} · {} req", act.llm_requests);
            let mid = format!("{llm_str} · {}q", act.llm_requests);
            let short = format!("{llm_str} {}q", act.llm_requests);
            if full.chars().count() <= val_width {
                full
            } else if mid.chars().count() <= val_width {
                mid
            } else {
                short
            }
        };
        let tool_run_text = {
            let full = format!("{tool_str} · {} calls · s{}", act.tool_calls, act.step);
            let mid = format!("{tool_str} · {}c · s{}", act.tool_calls, act.step);
            let short = format!("{tool_str} {}c s{}", act.tool_calls, act.step);
            if full.chars().count() <= val_width {
                full
            } else if mid.chars().count() <= val_width {
                mid
            } else {
                short
            }
        };
        let wire_text = act.stream.as_ref().map(|stream| {
            let n = stream.raw_frames;
            if n == 0 && stream.first_token_ms.is_none() {
                return "0f (connecting)".to_string();
            }
            match (stream.first_frame_ms, stream.first_token_ms) {
                (Some(ff), Some(ft)) => {
                    let ff_s = format_compact_ms(ff);
                    let ft_s = format_compact_ms(ft);
                    let full = match stream.first_frame_event.as_deref() {
                        Some(ev) => format!("1st {ff_s} ({ev}) · TTFT {ft_s} · {n}f"),
                        None => format!("1st {ff_s} · TTFT {ft_s} · {n}f"),
                    };
                    let mid = format!("1st {ff_s} · TTFT {ft_s} · {n}f");
                    let short = format!("{ff_s}/{ft_s} · {n}f");
                    let compact = format!("{ff_s}/{ft_s} {n}f");
                    if full.chars().count() <= val_width {
                        full
                    } else if mid.chars().count() <= val_width {
                        mid
                    } else if short.chars().count() <= val_width {
                        short
                    } else {
                        compact
                    }
                }
                (Some(ff), None) => {
                    let ff_s = format_compact_ms(ff);
                    let full = match stream.first_frame_event.as_deref() {
                        Some(ev) => format!("1st {ff_s} ({ev}) · TTFT - · {n}f"),
                        None => format!("1st {ff_s} · TTFT - · {n}f"),
                    };
                    let mid = match stream.first_frame_event.as_deref() {
                        Some(ev) => format!("1st {ff_s} · {n}f ({ev})"),
                        None => format!("1st {ff_s} · {n}f"),
                    };
                    let short = format!("1st {ff_s} · {n}f");
                    if full.chars().count() <= val_width {
                        full
                    } else if mid.chars().count() <= val_width {
                        mid
                    } else {
                        short
                    }
                }
                (None, Some(ft)) => format!("TTFT {}", format_compact_ms(ft)),
                (None, None) => format!("{n}f"),
            }
        });
        (
            phase_text,
            llm_text,
            wire_text,
            tool_run_text,
            act.last_retry_error.clone(),
        )
    });

    let prompt = tab.usage.prompt_tokens.unwrap_or(0).max(0) as u64;
    let completion = tab.usage.completion_tokens.unwrap_or(0).max(0) as u64;
    let hit = match tab.usage.cached_tokens {
        Some(cached) => ratio(cached.max(0) as u64, prompt),
        None => "n/a".to_string(),
    };
    let write = match tab.usage.cache_creation_tokens {
        Some(written) => format_compact_tokens(written.max(0) as u64),
        None => "n/a".to_string(),
    };
    let cost = match tab.usage.est_cost_usd {
        Some(cost) if cost.is_finite() && cost >= 0.0 => format!("${cost:.4}"),
        _ => "n/a".to_string(),
    };
    let speed = match (
        tab.metrics
            .last_tokens_per_sec
            .filter(|s| s.is_finite() && *s >= 0.0),
        tab.metrics.last_turn_ms,
    ) {
        (Some(speed), Some(ms)) => format!("{speed:.1} tok/s · {}", format_compact_ms(ms)),
        (Some(speed), None) => format!("{speed:.1} tok/s"),
        (None, Some(ms)) => format!("n/a · {}", format_compact_ms(ms)),
        (None, None) => "n/a".to_string(),
    };
    let (context, memory, tools) = match tab.context.as_ref() {
        Some(context) => (
            ratio(
                context.estimated_total_tokens,
                context.context_window_tokens,
            ),
            format!("{} tokens", format_compact_tokens(context.memory_tokens)),
            format!(
                "{} tokens",
                format_compact_tokens(context.tool_schemas_tokens)
            ),
        ),
        None => ("n/a".to_string(), "n/a".to_string(), "n/a".to_string()),
    };

    let mut lines = Vec::new();
    if let Some((phase_text, llm_text, wire_text, tool_run_text, retry_error)) = activity_rows {
        lines.push(Line::from(vec![field("phase"), value(phase_text)]));
        lines.push(Line::from(vec![field("llm"), value(llm_text)]));
        if let Some(wire_text) = wire_text {
            lines.push(Line::from(vec![field("wire"), value(wire_text)]));
        }
        lines.push(Line::from(vec![field("tool run"), value(tool_run_text)]));
        if let Some(err) = retry_error {
            lines.push(Line::from(vec![
                field("last err"),
                Span::styled(
                    truncate_single_line(&err, val_width),
                    Style::default().fg(theme::p().warning),
                ),
            ]));
        }
    }
    lines.extend([
        Line::from(vec![
            field("tokens"),
            value(format!(
                "↑{} ↓{}",
                format_compact_tokens(prompt),
                format_compact_tokens(completion)
            )),
        ]),
        Line::from(vec![field("hit"), value(hit)]),
        Line::from(vec![field("write"), value(write)]),
        Line::from(vec![field("cost"), value(cost)]),
        Line::from(vec![field("speed"), value(speed)]),
        Line::from(vec![field("context"), value(context)]),
        Line::from(vec![field("memory"), value(memory)]),
        Line::from(vec![field("tools"), value(tools)]),
    ]);
    lines
}

pub(super) fn render_sidebar_changes(frame: &mut Frame<'_>, app: &mut AppState, area: Rect) {
    frame.render_widget(
        Block::default().style(Style::default().bg(theme::p().surface)),
        area,
    );
    let inner = pad_rect(area, 2, 1);
    if inner.width == 0 || inner.height == 0 {
        app.sidebar_changes_inner_area = Rect::default();
        app.sidebar_changes_head_area = Rect::default();
        app.visible_file_change_rows = 0;
        return;
    }

    let width = inner.width as usize;
    let action = if app.sidebar_changes_open {
        "[hide]"
    } else {
        "[show]"
    };
    let title = format!("File Changes ({})", app.file_changes.len());
    let title = truncate_single_line(&title, width.saturating_sub(action.chars().count() + 1));
    let header_area = Rect::new(inner.x, inner.y, inner.width, 1);
    app.sidebar_changes_head_area = header_area;
    let head_hovered = app.hovered_sidebar == Some(SidebarHitKind::ChangesHead);
    let head_bg = if head_hovered {
        theme::p().surface_high
    } else {
        theme::p().surface
    };
    if head_hovered {
        frame.render_widget(
            Block::default().style(Style::default().bg(head_bg)),
            Rect::new(area.x, header_area.y, area.width, 1),
        );
    }
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                format!("{title} "),
                Style::default()
                    .fg(theme::p().text)
                    .bg(head_bg)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                action,
                Style::default()
                    .fg(if head_hovered {
                        theme::p().text
                    } else {
                        theme::p().faint
                    })
                    .bg(head_bg),
            ),
        ])),
        header_area,
    );
    if !app.sidebar_changes_open || inner.height < 2 {
        app.sidebar_changes_inner_area = Rect::default();
        app.visible_file_change_rows = 0;
        app.file_change_more_hit = None;
        app.hovered_file_change = None;
        return;
    }

    let top_gap = if inner.height >= 4 { 2 } else { 1 };
    let rows_area = Rect {
        x: inner.x,
        y: inner.y.saturating_add(top_gap),
        width: inner.width,
        height: inner.height.saturating_sub(top_gap),
    };
    app.sidebar_changes_inner_area = rows_area;

    if rows_area.height == 0 {
        app.visible_file_change_rows = 0;
        return;
    }

    if app.file_changes.is_empty() {
        app.visible_file_change_rows = 0;
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "Clean working tree",
                Style::default().fg(theme::p().faint),
            ))),
            rows_area,
        );
        return;
    }

    let max_rows = rows_area.height as usize;
    let total = app.file_changes.len();
    let overflow = total > max_rows && max_rows > 1;
    let shown_count = if overflow {
        max_rows - 1
    } else {
        total.min(max_rows)
    };
    let max_start = total.saturating_sub(shown_count);
    app.file_change_scroll = app.file_change_scroll.min(max_start);
    let start = app.file_change_scroll;
    app.visible_file_change_rows = shown_count;
    app.file_change_more_hit = None;

    for (offset, entry) in app
        .file_changes
        .iter()
        .skip(start)
        .take(shown_count)
        .enumerate()
    {
        let idx = start + offset;
        let row_y = rows_area.y + offset as u16;
        let hovered = app.hovered_file_change == Some(idx);
        let row_bg = if hovered {
            theme::p().surface_high
        } else {
            theme::p().surface
        };
        if hovered {
            frame.render_widget(
                Block::default().style(Style::default().bg(row_bg)),
                Rect::new(area.x, row_y, area.width, 1),
            );
        }
        let status_color = match entry.status.as_str() {
            "??" | "A" => theme::p().success,
            "D" => theme::p().error,
            _ => theme::p().warning,
        };
        let badge = format!("{:<2} ", entry.status);
        let max_path = width.saturating_sub(badge.chars().count());
        let path_style = if hovered {
            Style::default()
                .fg(theme::p().text)
                .bg(row_bg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme::p().muted).bg(row_bg)
        };
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(badge, Style::default().fg(status_color).bg(row_bg)),
                Span::styled(truncate_single_line(&entry.path, max_path), path_style),
            ])),
            Rect::new(rows_area.x, row_y, rows_area.width, 1),
        );
    }

    if overflow {
        let remaining = total.saturating_sub(start + shown_count);
        let label = if remaining > 0 {
            format!("… and {remaining} more")
        } else {
            "… back to top".to_string()
        };
        let footer_y = rows_area.y + shown_count as u16;
        let footer_rect = Rect::new(rows_area.x, footer_y, rows_area.width, 1);
        app.file_change_more_hit = Some(footer_rect);
        let footer_hovered = app.hovered_sidebar == Some(SidebarHitKind::ChangesMore);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                label,
                Style::default()
                    .fg(if footer_hovered {
                        theme::p().text
                    } else {
                        theme::p().faint
                    })
                    .bg(if footer_hovered {
                        theme::p().surface_high
                    } else {
                        theme::p().surface
                    }),
            ))),
            footer_rect,
        );
    }
}
