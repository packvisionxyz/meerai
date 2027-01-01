use super::*;
use crate::app::HfModalTab;

pub(super) fn render_provider_modal(
    app: &mut AppState,
    frame: &mut Frame<'_>,
    area: Rect,
    modal: ActiveModal,
) {
    match modal {
        ActiveModal::ProviderSelect { filter, selected } => {
            let popup = cap_width(centered_rect(area, 68, 72, 46, 12), 68);
            dim_backdrop(frame, area, popup);
            let inner = dialog_frame(frame, app, popup, "Connect provider (/connect)", true);

            let rows = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Min(3),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .split(inner);

            let filter_cols = Layout::horizontal([
                Constraint::Min(10),
                Constraint::Length(1),
                Constraint::Length(12),
            ])
            .split(rows[0]);
            let filter_area = input_band(frame, filter_cols[0], true);
            let filter_line = Line::from(vec![
                Span::styled(
                    "Filter  ",
                    Style::default()
                        .fg(theme::p().muted)
                        .add_modifier(Modifier::BOLD),
                ),
                if filter.is_empty() {
                    Span::styled("(type to filter)", Style::default().fg(theme::p().faint))
                } else {
                    Span::styled(filter.clone(), Style::default().fg(theme::p().text))
                },
            ]);
            frame.render_widget(Paragraph::new(filter_line), filter_area);
            place_input_cursor(frame, filter_area, 8 + filter.cursor_col());

            let add_hovered = app.hovered_modal_hit == Some(ModalHitKind::OpenCustomProvider);
            let add_style = if add_hovered {
                Style::default()
                    .fg(theme::p().accent)
                    .bg(theme::p().surface_high)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
                    .fg(theme::p().interactive)
                    .add_modifier(Modifier::BOLD)
            };
            frame.render_widget(
                Paragraph::new(Span::styled(" [+ Custom] ", add_style)),
                filter_cols[2],
            );
            app.modal_hit_zones.push(ModalHitZone {
                rect: filter_cols[2],
                kind: ModalHitKind::OpenCustomProvider,
            });

            let providers = app.filtered_providers(&filter);
            let active_provider = app.tab().active_provider.clone();
            let selected_idx = if providers.is_empty() {
                0
            } else {
                selected.min(providers.len() - 1)
            };
            let list_width = rows[2].width as usize;
            let list_items: Vec<ListItem<'_>> = providers
                .iter()
                .enumerate()
                .map(|(idx, (p, status))| {
                    let (badge, color) = key_status_style(status);
                    let badge_text = format!("[{badge}]");
                    let is_active = p.id == active_provider;
                    let is_selected = idx == selected_idx;
                    let is_hovered = app.hovered_modal_hit == Some(ModalHitKind::ListItem(idx));
                    let marker = if is_active { "● " } else { "  " };
                    let marker_color = if is_active {
                        theme::p().accent
                    } else {
                        theme::p().faint
                    };
                    let id_text = format!(" ({})", p.id);
                    let left_len = 2 + p.display_name.chars().count() + id_text.chars().count() + 1;
                    let badge_len = badge_text.chars().count();
                    let gap = list_width.saturating_sub(left_len + badge_len + 1).max(1);
                    let row = ListItem::new(Line::from(vec![
                        Span::styled(" ", Style::default()),
                        Span::styled(marker, Style::default().fg(marker_color)),
                        Span::styled(
                            p.display_name.clone(),
                            Style::default()
                                .fg(theme::p().text)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(id_text, Style::default().fg(theme::p().faint)),
                        Span::raw(" ".repeat(gap)),
                        Span::styled(badge_text, Style::default().fg(color)),
                    ]));
                    if is_hovered && !is_selected {
                        row.style(hover_row_style())
                    } else {
                        row
                    }
                })
                .collect();

            let mut state = ListState::default();
            if !providers.is_empty() {
                state.select(Some(selected_idx));
            }
            let list = List::new(list_items).highlight_style(selection_style());
            frame.render_stateful_widget(list, rows[2], &mut state);
            register_list_hit_zones(app, rows[2], state.offset(), providers.len());

            let footer = Paragraph::new(key_hints_line(&[
                ("Enter", "configure"),
                ("ctrl+n", "custom"),
                ("ctrl+f", "hf"),
                ("ctrl+e", "edit"),
                ("ctrl+d", "delete"),
                ("Esc", "close"),
            ]));
            frame.render_widget(footer, rows[4]);
        }
        ActiveModal::CustomProvider(panel) => {
            let popup = cap_width(centered_rect_fixed(area, 68, 24), 68);
            dim_backdrop(frame, area, popup);
            let title = match panel.editing_id.as_deref() {
                Some(id) => format!("Edit custom provider ({id})"),
                None => "Add custom provider (/connect custom)".to_string(),
            };
            let inner = dialog_frame(frame, app, popup, &title, true);

            let rows = Layout::vertical([
                Constraint::Length(2),
                Constraint::Length(2),
                Constraint::Length(2),
                Constraint::Length(2),
                Constraint::Length(2),
                Constraint::Length(2),
                Constraint::Length(2),
                Constraint::Length(2),
                Constraint::Min(1),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .split(inner);

            let adapter_id = meerai_common::providers::CUSTOM_PROVIDER_ADAPTERS
                .get(panel.adapter_idx)
                .map(|(id, _)| *id)
                .unwrap_or("openai");
            let adapter_label = format!(
                "◂ {} ({adapter_id}) ▸",
                meerai_common::providers::custom_provider_adapter_label(adapter_id)
            );
            let effort_label = format!("◂ {} ▸", panel.effort.label());
            let masked_key = if panel.api_key.is_empty() {
                String::new()
            } else {
                "•".repeat(panel.api_key.cursor_col())
            };

            let fields: [(&str, String, &str, bool, usize); 8] = [
                (
                    "Provider name",
                    panel.name.text.clone(),
                    "e.g. My Provider",
                    true,
                    panel.name.cursor_col(),
                ),
                (
                    "Base URL",
                    panel.base_url.text.clone(),
                    "https://api.example.com/v1/",
                    true,
                    panel.base_url.cursor_col(),
                ),
                ("Adapter (←/→)", adapter_label, "", false, 0),
                (
                    "API key (optional)",
                    masked_key,
                    if panel.editing_id.is_some() {
                        "(blank keeps existing key)"
                    } else {
                        "(blank = keyless or env var)"
                    },
                    true,
                    panel.api_key.cursor_col(),
                ),
                (
                    "Model",
                    panel.model.text.clone(),
                    "e.g. gpt-4o",
                    true,
                    panel.model.cursor_col(),
                ),
                (
                    "Max context (tokens)",
                    panel.context_window.text.clone(),
                    "e.g. 128000 or 256K (blank = catalog default)",
                    true,
                    panel.context_window.cursor_col(),
                ),
                ("Effort (←/→)", effort_label, "", false, 0),
                (
                    "Temperature",
                    panel.temperature.text.clone(),
                    "0.0..2.0 (blank = tier default)",
                    true,
                    panel.temperature.cursor_col(),
                ),
            ];

            for (idx, (label, value, placeholder, is_text, cursor_col)) in
                fields.into_iter().enumerate()
            {
                let focused = panel.field == idx;
                let hovered = app.hovered_modal_hit == Some(ModalHitKind::CustomProviderField(idx));
                let pair = Layout::vertical([Constraint::Length(1), Constraint::Length(1)])
                    .split(rows[idx]);
                let label_style = if focused {
                    Style::default()
                        .fg(theme::p().interactive)
                        .add_modifier(Modifier::BOLD)
                } else if hovered {
                    Style::default().fg(theme::p().accent)
                } else {
                    Style::default().fg(theme::p().muted)
                };
                frame.render_widget(Paragraph::new(Span::styled(label, label_style)), pair[0]);
                let band = input_band(frame, pair[1], focused);
                let (shown, val_style) = if value.is_empty() {
                    (
                        placeholder.to_string(),
                        Style::default().fg(theme::p().faint),
                    )
                } else {
                    (
                        value,
                        if focused {
                            Style::default()
                                .fg(theme::p().text)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(theme::p().text)
                        },
                    )
                };
                frame.render_widget(Paragraph::new(Span::styled(shown, val_style)), band);
                if focused && is_text {
                    place_input_cursor(frame, band, cursor_col);
                }
                app.modal_hit_zones.push(ModalHitZone {
                    rect: rows[idx],
                    kind: ModalHitKind::CustomProviderField(idx),
                });
            }

            let info_line = if let Some(err) = &panel.error {
                Line::from(Span::styled(
                    format!("Error: {err}"),
                    Style::default().fg(theme::p().error),
                ))
            } else if let Some(hint) =
                meerai_common::providers::context_window_hint(&panel.context_window.text)
            {
                Line::from(Span::styled(
                    format!("Max context: {hint}"),
                    Style::default().fg(theme::p().faint),
                ))
            } else {
                Line::from(Span::styled(
                    "Saved to host settings history for provider and model switching.",
                    Style::default().fg(theme::p().faint),
                ))
            };
            frame.render_widget(Paragraph::new(info_line), rows[9]);
            let footer = if panel.editing_id.is_some() {
                key_hints_line(&[
                    ("Tab", "next"),
                    ("←/→", "cycle"),
                    ("Enter", "save"),
                    ("ctrl+d", "delete"),
                    ("Esc", "back"),
                ])
            } else {
                key_hints_line(&[
                    ("Tab", "next field"),
                    ("←/→", "cycle"),
                    ("Enter", "save"),
                    ("Esc", "back"),
                ])
            };
            frame.render_widget(Paragraph::new(footer), rows[10]);
        }
        ActiveModal::CustomProviderDeleteConfirm {
            provider_id,
            provider_name,
        } => {
            let popup = cap_width(centered_rect_fixed(area, 64, 9), 64);
            dim_backdrop(frame, area, popup);
            let inner = dialog_frame(frame, app, popup, "Delete custom provider?", true);
            let rows = Layout::vertical([
                Constraint::Min(2),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .split(inner);
            frame.render_widget(
                Paragraph::new(format!(
                    "Delete '{provider_name}' ({provider_id}), its saved key, and its model history?"
                ))
                .wrap(Wrap { trim: false }),
                rows[0],
            );
            frame.render_widget(
                Paragraph::new(key_hints_line(&[
                    ("y/Enter", "delete"),
                    ("n/Esc", "cancel"),
                ])),
                rows[2],
            );
        }
        ActiveModal::LocalServers { selected, .. } => {
            let popup = cap_width(centered_rect_fixed(area, 86, 18), 86);
            dim_backdrop(frame, area, popup);
            let inner = dialog_frame(frame, app, popup, "Local Servers (shared)", true);
            let rows = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(6),
                Constraint::Length(6),
                Constraint::Min(0),
                Constraint::Length(1),
            ])
            .split(inner);
            frame.render_widget(
                Paragraph::new(Span::styled(
                    "Shared across Agent, Hub, and Studio on this machine.",
                    Style::default().fg(theme::p().muted),
                )),
                rows[0],
            );

            let llama = app.llama_server_status.as_ref();
            let llama_state = match llama.map(|s| s.state) {
                Some(meerai_common::llama_cpp::LlamaServerRunState::RunningManaged) => {
                    match llama.and_then(|s| s.pid) {
                        Some(pid) => format!("running (managed, pid {pid})"),
                        None => "running (managed)".to_string(),
                    }
                }
                Some(meerai_common::llama_cpp::LlamaServerRunState::RunningExternal) => {
                    "running (external)".to_string()
                }
                Some(meerai_common::llama_cpp::LlamaServerRunState::Starting) => {
                    "starting...".to_string()
                }
                Some(meerai_common::llama_cpp::LlamaServerRunState::Failed) => "failed".to_string(),
                _ => {
                    if llama.is_some_and(|s| !s.binary_found) {
                        "stopped (llama-server not found in PATH)".to_string()
                    } else {
                        "stopped".to_string()
                    }
                }
            };
            let llama_color = if llama.is_some_and(|s| s.state.is_running()) {
                theme::p().success
            } else if llama
                .is_some_and(|s| s.state == meerai_common::llama_cpp::LlamaServerRunState::Failed)
            {
                theme::p().error
            } else {
                theme::p().muted
            };
            let llama_prefix = if selected == 0 { "> " } else { "  " };
            let mut llama_lines = vec![
                Line::from(vec![
                    Span::styled(
                        format!("{llama_prefix}llama-server (llama.cpp)  "),
                        Style::default()
                            .fg(if selected == 0 {
                                theme::p().text
                            } else {
                                theme::p().muted
                            })
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(llama_state, Style::default().fg(llama_color)),
                ]),
                Line::from(Span::styled(
                    format!(
                        "    URL: {}",
                        llama
                            .map(|s| s.base_url.as_str())
                            .unwrap_or(meerai_common::llama_cpp::DEFAULT_LLAMA_CPP_BASE_URL)
                    ),
                    Style::default().fg(theme::p().faint),
                )),
                Line::from(Span::styled(
                    format!(
                        "    models.ini: {}",
                        llama
                            .and_then(|s| s.config_path.as_deref())
                            .unwrap_or("(unavailable)")
                    ),
                    Style::default().fg(theme::p().faint),
                )),
                Line::from(Span::styled(
                    format!(
                        "    Cache: {}",
                        llama
                            .and_then(|s| s.cache_dir.as_deref())
                            .unwrap_or("(default)")
                    ),
                    Style::default().fg(theme::p().faint),
                )),
            ];
            if let Some(err) = llama.and_then(|s| s.last_error.as_deref()) {
                llama_lines.push(Line::from(Span::styled(
                    format!("    Error: {err}"),
                    Style::default().fg(theme::p().error),
                )));
            }
            frame.render_widget(
                Paragraph::new(llama_lines).wrap(Wrap { trim: false }),
                rows[2],
            );

            let mlx = app.mlx_server_status.as_ref();
            let mlx_state = match mlx.map(|s| s.state) {
                Some(meerai_common::mlx::MlxServerRunState::RunningManaged) => {
                    match mlx.and_then(|s| s.pid) {
                        Some(pid) => format!("running (managed, pid {pid})"),
                        None => "running (managed)".to_string(),
                    }
                }
                Some(meerai_common::mlx::MlxServerRunState::RunningExternal) => {
                    "running (external)".to_string()
                }
                Some(meerai_common::mlx::MlxServerRunState::Starting) => "starting...".to_string(),
                Some(meerai_common::mlx::MlxServerRunState::Failed) => "failed".to_string(),
                _ => {
                    if mlx.is_some_and(|s| !s.binary_found) {
                        format!(
                            "stopped (not found — {})",
                            meerai_common::mlx::MLX_INSTALL_HINT
                        )
                    } else {
                        "stopped".to_string()
                    }
                }
            };
            let mlx_color = if mlx.is_some_and(|s| s.state.is_running()) {
                theme::p().success
            } else if mlx.is_some_and(|s| s.state == meerai_common::mlx::MlxServerRunState::Failed)
            {
                theme::p().error
            } else {
                theme::p().muted
            };
            let mlx_prefix = if selected == 1 { "> " } else { "  " };
            let mut mlx_lines = vec![
                Line::from(vec![
                    Span::styled(
                        format!("{mlx_prefix}mlx_lm.server (MLX)  "),
                        Style::default()
                            .fg(if selected == 1 {
                                theme::p().text
                            } else {
                                theme::p().muted
                            })
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(mlx_state, Style::default().fg(mlx_color)),
                ]),
                Line::from(Span::styled(
                    format!(
                        "    URL: {}",
                        mlx.map(|s| s.base_url.as_str())
                            .unwrap_or(meerai_common::mlx::DEFAULT_MLX_BASE_URL)
                    ),
                    Style::default().fg(theme::p().faint),
                )),
            ];
            if let Some(model) = mlx.and_then(|s| s.model.as_deref()) {
                mlx_lines.push(Line::from(Span::styled(
                    format!("    Model: {model}"),
                    Style::default().fg(theme::p().faint),
                )));
            }
            if let Some(err) = mlx.and_then(|s| s.last_error.as_deref()) {
                mlx_lines.push(Line::from(Span::styled(
                    format!("    Error: {err}"),
                    Style::default().fg(theme::p().error),
                )));
            }
            frame.render_widget(
                Paragraph::new(mlx_lines).wrap(Wrap { trim: false }),
                rows[3],
            );

            let mut hints = vec![
                ("j/k", "select"),
                ("s/Enter", "start/stop"),
                ("l", "logs"),
                ("r", "refresh"),
                ("f", "hf"),
            ];
            if selected == 0 {
                hints.push(("c", "cache"));
                hints.push(("d", "clean"));
            }
            hints.push(("Esc", "close"));
            frame.render_widget(Paragraph::new(key_hints_line(&hints)), rows[5]);
        }
        ActiveModal::LlamaServerStopConfirm => {
            let popup = cap_width(centered_rect_fixed(area, 64, 9), 64);
            dim_backdrop(frame, area, popup);
            let inner = dialog_frame(frame, app, popup, "Stop managed llama-server?", true);
            let rows = Layout::vertical([
                Constraint::Min(2),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .split(inner);
            let pid_text = app
                .llama_server_status
                .as_ref()
                .and_then(|status| status.pid)
                .map(|pid| format!(" (pid {pid})"))
                .unwrap_or_default();
            frame.render_widget(
                Paragraph::new(format!(
                    "Stop the managed llama-server process{pid_text}? Active requests will fail."
                ))
                .wrap(Wrap { trim: false }),
                rows[0],
            );
            frame.render_widget(
                Paragraph::new(key_hints_line(&[("y/Enter", "stop"), ("n/Esc", "cancel")])),
                rows[2],
            );
        }
        ActiveModal::MlxServerStopConfirm => {
            let popup = cap_width(centered_rect_fixed(area, 64, 9), 64);
            dim_backdrop(frame, area, popup);
            let inner = dialog_frame(frame, app, popup, "Stop managed mlx_lm.server?", true);
            let rows = Layout::vertical([
                Constraint::Min(2),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .split(inner);
            let pid_text = app
                .mlx_server_status
                .as_ref()
                .and_then(|status| status.pid)
                .map(|pid| format!(" (pid {pid})"))
                .unwrap_or_default();
            frame.render_widget(
                Paragraph::new(format!(
                    "Stop the managed mlx_lm.server process{pid_text}? Active requests will fail."
                ))
                .wrap(Wrap { trim: false }),
                rows[0],
            );
            frame.render_widget(
                Paragraph::new(key_hints_line(&[("y/Enter", "stop"), ("n/Esc", "cancel")])),
                rows[2],
            );
        }
        ActiveModal::MlxServerLogs { scroll } => {
            let popup = centered_rect(area, 82, 76, 56, 14);
            dim_backdrop(frame, area, popup);
            let inner = dialog_frame(frame, app, popup, "mlx_lm.server logs", true);
            let status = app.mlx_server_status.as_ref();
            let state_text = match status.map(|s| s.state) {
                Some(meerai_common::mlx::MlxServerRunState::RunningManaged) => {
                    match status.and_then(|s| s.pid) {
                        Some(pid) => format!("running (managed, pid {pid})"),
                        None => "running (managed)".to_string(),
                    }
                }
                Some(meerai_common::mlx::MlxServerRunState::RunningExternal) => {
                    "running (external)".to_string()
                }
                Some(meerai_common::mlx::MlxServerRunState::Starting) => "starting...".to_string(),
                Some(meerai_common::mlx::MlxServerRunState::Failed) => "failed".to_string(),
                Some(meerai_common::mlx::MlxServerRunState::Stopped) => {
                    if status.is_some_and(|s| s.binary_found) {
                        "stopped".to_string()
                    } else {
                        format!(
                            "stopped (not found — {})",
                            meerai_common::mlx::MLX_INSTALL_HINT
                        )
                    }
                }
                None => "checking...".to_string(),
            };
            let rows = Layout::vertical([
                Constraint::Length(2),
                Constraint::Min(4),
                Constraint::Length(1),
            ])
            .split(inner);
            let model_text = status
                .and_then(|s| s.model.as_deref())
                .unwrap_or("(default)");
            frame.render_widget(
                Paragraph::new(vec![
                    Line::from(Span::styled(
                        format!("State: {state_text}"),
                        Style::default().fg(theme::p().text),
                    )),
                    Line::from(Span::styled(
                        format!("Model: {model_text}"),
                        Style::default().fg(theme::p().faint),
                    )),
                ]),
                rows[0],
            );
            let logs = status.map(|s| s.recent_logs.as_slice()).unwrap_or(&[]);
            let visible = rows[1].height as usize;
            let max_scroll = logs.len().saturating_sub(visible);
            let effective_scroll = scroll.min(max_scroll);
            app.modal = Some(ActiveModal::MlxServerLogs {
                scroll: effective_scroll,
            });
            let lines: Vec<Line<'_>> = logs
                .iter()
                .skip(effective_scroll)
                .take(visible)
                .map(|line| {
                    Line::from(Span::styled(
                        line.clone(),
                        Style::default().fg(theme::p().muted),
                    ))
                })
                .collect();
            frame.render_widget(Paragraph::new(lines), rows[1]);
            frame.render_widget(
                Paragraph::new(key_hints_line(&[
                    ("j/k", "scroll"),
                    ("r", "refresh"),
                    ("q/Esc", "close"),
                ])),
                rows[2],
            );
        }
        ActiveModal::LlamaServerLogs { scroll } => {
            let popup = centered_rect(area, 82, 76, 56, 14);
            dim_backdrop(frame, area, popup);
            let inner = dialog_frame(frame, app, popup, "llama-server logs", true);
            let status = app.llama_server_status.as_ref();
            let state_text = match status.map(|s| s.state) {
                Some(meerai_common::llama_cpp::LlamaServerRunState::RunningManaged) => {
                    match status.and_then(|s| s.pid) {
                        Some(pid) => format!("running (managed, pid {pid})"),
                        None => "running (managed)".to_string(),
                    }
                }
                Some(meerai_common::llama_cpp::LlamaServerRunState::RunningExternal) => {
                    "running (external)".to_string()
                }
                Some(meerai_common::llama_cpp::LlamaServerRunState::Starting) => {
                    "starting...".to_string()
                }
                Some(meerai_common::llama_cpp::LlamaServerRunState::Failed) => "failed".to_string(),
                Some(meerai_common::llama_cpp::LlamaServerRunState::Stopped) | None => {
                    "stopped".to_string()
                }
            };
            let cfg_line = status
                .and_then(|s| s.config_path.as_deref())
                .unwrap_or("models.ini (unavailable)");
            let mut meta_lines = vec![
                Line::from(vec![
                    Span::styled(
                        "Status: ",
                        Style::default()
                            .fg(theme::p().muted)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(state_text, Style::default().fg(theme::p().text)),
                ]),
                Line::from(Span::styled(
                    format!("Config: {cfg_line}"),
                    Style::default().fg(theme::p().faint),
                )),
            ];
            if let Some(cache_dir) = status.and_then(|s| s.cache_dir.as_deref()) {
                let label = status
                    .and_then(|s| s.cache_source)
                    .map(meerai_common::llama_cpp::LlamaCacheSource::display_label)
                    .unwrap_or("default");
                meta_lines.push(Line::from(Span::styled(
                    format!("Cache: {cache_dir} ({label})"),
                    Style::default().fg(theme::p().faint),
                )));
            }
            let meta_len = meta_lines.len() as u16;
            let rows = Layout::vertical([
                Constraint::Length(meta_len),
                Constraint::Length(1),
                Constraint::Min(3),
                Constraint::Length(1),
            ])
            .split(inner);
            frame.render_widget(Paragraph::new(meta_lines), rows[0]);

            let logs: Vec<Line<'_>> = status
                .map(|s| s.recent_logs.as_slice())
                .unwrap_or(&[])
                .iter()
                .map(|line| {
                    Line::from(Span::styled(
                        line.clone(),
                        Style::default().fg(theme::p().muted),
                    ))
                })
                .collect();
            if logs.is_empty() {
                let empty_msg = match status.map(|s| s.state) {
                    Some(meerai_common::llama_cpp::LlamaServerRunState::RunningExternal) => {
                        "Server is running externally; logs are in its own terminal."
                    }
                    _ => "No logs captured yet.",
                };
                frame.render_widget(
                    Paragraph::new(Span::styled(
                        empty_msg,
                        Style::default().fg(theme::p().faint),
                    )),
                    rows[2],
                );
            } else {
                let visible = rows[2].height as usize;
                let max_scroll = logs.len().saturating_sub(visible);
                let effective_scroll = scroll.min(max_scroll);
                app.modal = Some(ActiveModal::LlamaServerLogs {
                    scroll: effective_scroll,
                });
                let shown: Vec<Line<'_>> = logs
                    .into_iter()
                    .skip(effective_scroll)
                    .take(visible)
                    .collect();
                frame.render_widget(Paragraph::new(shown), rows[2]);
            }

            frame.render_widget(
                Paragraph::new(key_hints_line(&[
                    ("↑↓", "scroll"),
                    ("r", "refresh"),
                    ("o", "open cache"),
                    ("c", "override"),
                    ("x", "clean"),
                    ("d", "hf models"),
                    ("Esc", "back"),
                ])),
                rows[3],
            );
        }
        ActiveModal::LlamaServerCacheInput { input, error } => {
            let popup = cap_width(centered_rect_fixed(area, 72, 11), 72);
            dim_backdrop(frame, area, popup);
            let inner = dialog_frame(frame, app, popup, "Override LLAMA_CACHE", true);
            let rows = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Min(1),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .split(inner);

            let active = app
                .llama_server_status
                .as_ref()
                .and_then(|s| {
                    s.cache_dir.as_deref().map(|dir| {
                        let label = s
                            .cache_source
                            .map(meerai_common::llama_cpp::LlamaCacheSource::display_label)
                            .unwrap_or("default");
                        format!("Active: {dir} ({label})")
                    })
                })
                .unwrap_or_else(|| "Active: (unknown)".to_string());
            frame.render_widget(
                Paragraph::new(Span::styled(active, Style::default().fg(theme::p().faint))),
                rows[0],
            );
            frame.render_widget(
                Paragraph::new(Span::styled(
                    "LLAMA_CACHE override (blank = inherit env/default)",
                    Style::default().fg(theme::p().muted),
                )),
                rows[2],
            );
            let band = input_band(frame, rows[3], true);
            let shown = if input.is_empty() {
                Span::styled(
                    "(e.g. /path/to/llama-cache)",
                    Style::default().fg(theme::p().faint),
                )
            } else {
                Span::styled(input.text.clone(), Style::default().fg(theme::p().text))
            };
            frame.render_widget(Paragraph::new(shown), band);
            place_input_cursor(frame, band, input.cursor_col());
            if let Some(err) = error {
                frame.render_widget(
                    Paragraph::new(Span::styled(
                        format!("Error: {err}"),
                        Style::default().fg(theme::p().error),
                    )),
                    rows[5],
                );
            } else {
                frame.render_widget(
                    Paragraph::new(Span::styled(
                        "Restart a running managed llama-server to apply changes.",
                        Style::default().fg(theme::p().faint),
                    )),
                    rows[5],
                );
            }
            frame.render_widget(
                Paragraph::new(key_hints_line(&[("Enter", "save"), ("Esc", "back")])),
                rows[6],
            );
        }
        ActiveModal::LlamaServerCacheCleanConfirm => {
            let popup = cap_width(centered_rect_fixed(area, 68, 10), 68);
            dim_backdrop(frame, area, popup);
            let inner = dialog_frame(frame, app, popup, "Clean cached llama.cpp models?", true);
            let rows = Layout::vertical([
                Constraint::Min(3),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .split(inner);
            let path = app
                .llama_server_status
                .as_ref()
                .and_then(|s| s.cache_dir.as_deref())
                .unwrap_or("(unresolved)");
            frame.render_widget(
                Paragraph::new(format!(
                    "Delete cached model files, partial downloads, and lock folders in:\n{path}\nUnrelated files are kept."
                ))
                .wrap(Wrap { trim: false }),
                rows[0],
            );
            frame.render_widget(
                Paragraph::new(key_hints_line(&[("y/Enter", "clean"), ("n/Esc", "cancel")])),
                rows[2],
            );
        }
        ActiveModal::LlamaPresetDeleteConfirm { model_id } => {
            let popup = cap_width(centered_rect_fixed(area, 64, 9), 64);
            dim_backdrop(frame, area, popup);
            let inner = dialog_frame(frame, app, popup, "Remove models.ini preset?", true);
            let rows = Layout::vertical([
                Constraint::Min(2),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .split(inner);
            frame.render_widget(
                Paragraph::new(format!(
                    "Remove [{model_id}] from llama-cpp models.ini? Downloaded model files are kept."
                ))
                .wrap(Wrap { trim: false }),
                rows[0],
            );
            frame.render_widget(
                Paragraph::new(key_hints_line(&[
                    ("y/Enter", "remove"),
                    ("n/Esc", "cancel"),
                ])),
                rows[2],
            );
        }
        ActiveModal::HfDirInput {
            input,
            error,
            return_to: _,
        } => {
            let popup = cap_width(centered_rect_fixed(area, 72, 11), 72);
            dim_backdrop(frame, area, popup);
            let inner = dialog_frame(frame, app, popup, "Override Hugging Face directory", true);
            let rows = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Min(1),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .split(inner);

            let active = app
                .hf_library
                .as_ref()
                .and_then(|s| {
                    s.download_root.as_deref().map(|dir| {
                        let label = s
                            .download_root_source
                            .map(meerai_common::hf::HfDownloadDirSource::display_label)
                            .unwrap_or("default");
                        format!("Active: {dir} ({label})")
                    })
                })
                .unwrap_or_else(|| "Active: (HF_HOME -> HF_HUB_CACHE -> default)".to_string());
            frame.render_widget(
                Paragraph::new(Span::styled(active, Style::default().fg(theme::p().faint))),
                rows[0],
            );
            frame.render_widget(
                Paragraph::new(Span::styled(
                    "Download root override (blank = inherit env/default)",
                    Style::default().fg(theme::p().muted),
                )),
                rows[2],
            );
            let band = input_band(frame, rows[3], true);
            let shown = if input.is_empty() {
                Span::styled(
                    "(e.g. /path/to/hf-models)",
                    Style::default().fg(theme::p().faint),
                )
            } else {
                Span::styled(input.text.clone(), Style::default().fg(theme::p().text))
            };
            frame.render_widget(Paragraph::new(shown), band);
            place_input_cursor(frame, band, input.cursor_col());
            if let Some(err) = error {
                frame.render_widget(
                    Paragraph::new(Span::styled(
                        format!("Error: {err}"),
                        Style::default().fg(theme::p().error),
                    )),
                    rows[5],
                );
            } else {
                frame.render_widget(
                    Paragraph::new(Span::styled(
                        "Shared across llama-cpp, Ollama, and custom providers.",
                        Style::default().fg(theme::p().faint),
                    )),
                    rows[5],
                );
            }
            frame.render_widget(
                Paragraph::new(key_hints_line(&[("Enter", "save"), ("Esc", "back")])),
                rows[6],
            );
        }
        ActiveModal::HfModelDeleteConfirm {
            repo_id,
            model_id,
            return_to: _,
        } => {
            let popup = cap_width(centered_rect_fixed(area, 68, 10), 68);
            dim_backdrop(frame, area, popup);
            let inner = dialog_frame(frame, app, popup, "Delete local Hugging Face repo?", true);
            let rows = Layout::vertical([
                Constraint::Min(3),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .split(inner);
            frame.render_widget(
                Paragraph::new(format!(
                    "Delete downloaded files for '{repo_id}' (selected: {model_id}) from local-models?"
                ))
                .wrap(Wrap { trim: false }),
                rows[0],
            );
            frame.render_widget(
                Paragraph::new(key_hints_line(&[
                    ("y/Enter", "delete"),
                    ("n/Esc", "cancel"),
                ])),
                rows[2],
            );
        }
        ActiveModal::HfModels {
            tab,
            selected,
            repo,
            include,
            target_dir,
            field,
            error,
            scroll,
            return_to,
        } => {
            let popup = centered_rect(area, 84, 80, 62, 18);
            dim_backdrop(frame, area, popup);
            let inner = dialog_frame(frame, app, popup, "Hugging Face Models (/hf)", true);
            let status = app.hf_download_status.as_ref();
            let library = app.hf_library.as_ref();
            let running = status.is_some_and(|s| s.state.is_running());
            let cli_text = match status {
                Some(s) if s.binary_found => s.binary_name.as_deref().unwrap_or("hf").to_string(),
                Some(_) => format!("not found ({})", meerai_common::hf::HF_INSTALL_HINT),
                None => "checking...".to_string(),
            };
            let root_text = library
                .and_then(|l| {
                    l.download_root.as_deref().map(|root| {
                        let label = l
                            .download_root_source
                            .map(meerai_common::hf::HfDownloadDirSource::display_label)
                            .unwrap_or("default");
                        format!("{root} ({label})")
                    })
                })
                .or_else(|| {
                    status.and_then(|s| {
                        s.download_root.as_deref().map(|root| {
                            let label = s
                                .download_root_source
                                .map(meerai_common::hf::HfDownloadDirSource::display_label)
                                .unwrap_or("default");
                            format!("{root} ({label})")
                        })
                    })
                })
                .unwrap_or_else(|| "(HF_HOME -> HF_HUB_CACHE -> default)".to_string());
            let lib_style = if tab == HfModalTab::Library {
                Style::default()
                    .fg(theme::p().accent)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme::p().muted)
            };
            let dl_style = if tab == HfModalTab::Download {
                Style::default()
                    .fg(theme::p().accent)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme::p().muted)
            };
            let model_count = library.map(|l| l.models.len()).unwrap_or(0);
            let header = vec![
                Line::from(vec![
                    Span::styled(format!("[Library ({model_count})]"), lib_style),
                    Span::raw("   "),
                    Span::styled(
                        if running {
                            "[Download · running]"
                        } else {
                            "[Download]"
                        },
                        dl_style,
                    ),
                    Span::styled(
                        format!("   cli: {cli_text}"),
                        Style::default().fg(theme::p().faint),
                    ),
                ]),
                Line::from(Span::styled(
                    format!("Root: {root_text}"),
                    Style::default().fg(theme::p().faint),
                )),
            ];

            if tab == HfModalTab::Library {
                let mut constraints = vec![Constraint::Length(2), Constraint::Length(1)];
                if error.is_some() {
                    constraints.push(Constraint::Length(1));
                }
                constraints.push(Constraint::Min(4));
                constraints.push(Constraint::Length(1));
                let rows = Layout::vertical(constraints).split(inner);
                frame.render_widget(Paragraph::new(header), rows[0]);
                let mut idx = 2usize;
                if let Some(err) = error.as_deref() {
                    frame.render_widget(
                        Paragraph::new(Span::styled(
                            format!("Error: {err}"),
                            Style::default().fg(theme::p().error),
                        )),
                        rows[idx],
                    );
                    idx += 1;
                }
                let list_area = rows[idx];
                let models = library.map(|l| l.models.as_slice()).unwrap_or(&[]);
                if models.is_empty() {
                    frame.render_widget(
                        Paragraph::new(Span::styled(
                            "No local GGUF models discovered. Press 'd' to download from Hugging Face.",
                            Style::default().fg(theme::p().faint),
                        )),
                        list_area,
                    );
                } else {
                    let clamped = selected.min(models.len() - 1);
                    let items: Vec<ListItem<'_>> = models
                        .iter()
                        .map(|m| {
                            let mut tags = vec![m.source.as_str().to_string()];
                            if m.format == meerai_common::hf::HfModelFormat::Mlx {
                                tags.push("mlx".to_string());
                            }
                            if m.mmproj_path.is_some() {
                                tags.push("vision".to_string());
                            }
                            if m.draft_path.is_some() {
                                tags.push("draft".to_string());
                            }
                            if !m.shards.is_empty() {
                                tags.push(format!("{} shard(s)", m.shards.len()));
                            }
                            let mut item_lines = vec![Line::from(vec![
                                Span::styled(
                                    format!(" {} ", m.id),
                                    Style::default()
                                        .fg(theme::p().text)
                                        .add_modifier(Modifier::BOLD),
                                ),
                                Span::styled(
                                    format!("[{}]", tags.join(" · ")),
                                    Style::default().fg(theme::p().muted),
                                ),
                            ])];
                            if m.format != meerai_common::hf::HfModelFormat::Mlx
                                && !m.ollama_ref.is_empty()
                            {
                                item_lines.push(Line::from(Span::styled(
                                    format!("   ollama: {}", m.ollama_ref),
                                    Style::default().fg(theme::p().faint),
                                )));
                            }
                            ListItem::new(item_lines)
                        })
                        .collect();
                    let mut state = ListState::default();
                    state.select(Some(clamped));
                    frame.render_stateful_widget(
                        List::new(items).highlight_style(selection_style()),
                        list_area,
                        &mut state,
                    );
                }
                frame.render_widget(
                    Paragraph::new(key_hints_line(&[
                        ("a", "llama.cpp"),
                        ("o", "ollama"),
                        ("u", "use"),
                        ("d", "download"),
                        ("c", "dir"),
                        ("x", "delete"),
                        ("r", "refresh"),
                        ("Esc", "close"),
                    ])),
                    rows[idx + 1],
                );
                return;
            }

            let state_text = status
                .map(|s| s.state.as_str().to_string())
                .unwrap_or_else(|| "idle".to_string());

            let mut constraints = vec![Constraint::Length(2), Constraint::Length(1)];
            if !running {
                constraints.extend([
                    Constraint::Length(2),
                    Constraint::Length(2),
                    Constraint::Length(2),
                    Constraint::Length(1),
                ]);
            }
            if error.is_some() {
                constraints.push(Constraint::Length(1));
            }
            let show_progress =
                running || status.is_some_and(|s| s.progress.is_some() && !s.state.is_running());
            if show_progress {
                constraints.push(Constraint::Length(1));
            }
            if status
                .and_then(|s| s.detected.as_ref())
                .is_some_and(|d| d.model.is_some())
            {
                constraints.push(Constraint::Length(2));
            }
            constraints.push(Constraint::Min(3));
            constraints.push(Constraint::Length(1));

            let rows = Layout::vertical(constraints).split(inner);
            frame.render_widget(Paragraph::new(header), rows[0]);

            let mut idx = 2usize;
            if !running {
                let fields: [(&str, &TextInput, &str); 3] = [
                    ("Repo ID / URL", &repo, "org/model-GGUF"),
                    (
                        "Include globs (comma/space separated)",
                        &include,
                        "*Q4_K_M*.gguf, mmproj-*",
                    ),
                    (
                        "Target dir override (blank = settings / HF_HOME)",
                        &target_dir,
                        "(inherit HF root)",
                    ),
                ];
                for (i, (label, input, hint)) in fields.iter().enumerate() {
                    let focused = field as usize == i;
                    let r = Layout::vertical([Constraint::Length(1), Constraint::Length(1)])
                        .split(rows[idx]);
                    frame.render_widget(
                        Paragraph::new(Span::styled(
                            *label,
                            Style::default().fg(if focused {
                                theme::p().text
                            } else {
                                theme::p().muted
                            }),
                        )),
                        r[0],
                    );
                    let band = input_band(frame, r[1], focused);
                    let shown = if input.is_empty() {
                        Span::styled(*hint, Style::default().fg(theme::p().faint))
                    } else {
                        Span::styled(input.text.clone(), Style::default().fg(theme::p().text))
                    };
                    frame.render_widget(Paragraph::new(shown), band);
                    if focused {
                        place_input_cursor(frame, band, input.cursor_col());
                    }
                    idx += 1;
                }
                idx += 1;
            }

            if let Some(err) = error.as_deref() {
                frame.render_widget(
                    Paragraph::new(Span::styled(
                        format!("Error: {err}"),
                        Style::default().fg(theme::p().error),
                    )),
                    rows[idx],
                );
                idx += 1;
            }

            if show_progress {
                let progress_line = match status.and_then(|s| s.progress.as_ref()) {
                    Some(p) => {
                        let bar = if let Some(pct) = p.percent {
                            let filled = ((pct as usize) * 16) / 100;
                            let empty = 16usize.saturating_sub(filled);
                            format!("[{}{}] {pct}%", "█".repeat(filled), "░".repeat(empty))
                        } else {
                            format!("[{state_text}]")
                        };
                        let mut parts = vec![bar];
                        match (p.transferred.as_deref(), p.total.as_deref()) {
                            (Some(tx), Some(tot)) => parts.push(format!("{tx}/{tot}")),
                            (Some(tx), None) => parts.push(tx.to_string()),
                            _ => {}
                        }
                        if let Some(speed) = p.speed.as_deref() {
                            parts.push(speed.to_string());
                        }
                        if let Some(eta) = p.eta.as_deref() {
                            parts.push(format!("ETA {eta}"));
                        }
                        parts.join(" · ")
                    }
                    None => format!("Status: {state_text}"),
                };
                frame.render_widget(
                    Paragraph::new(Span::styled(
                        progress_line,
                        Style::default().fg(theme::p().info),
                    )),
                    rows[idx],
                );
                idx += 1;
            }

            if let Some(detected) = status.and_then(|s| s.detected.as_ref())
                && detected.model.is_some()
            {
                let mut lines = Vec::new();
                if let Some(ref model) = detected.model {
                    lines.push(Line::from(Span::styled(
                        format!("Model: {model}"),
                        Style::default().fg(theme::p().text),
                    )));
                }
                let mut extras = Vec::new();
                if !detected.shards.is_empty() {
                    extras.push(format!("shard: {}", detected.shards.join(",")));
                }
                if let Some(ref mm) = detected.mmproj {
                    extras.push(format!("mmproj: {mm}"));
                }
                if let Some(ref draft) = detected.draft {
                    extras.push(format!("draft: {draft}"));
                }
                if !extras.is_empty() {
                    lines.push(Line::from(Span::styled(
                        extras.join("  |  "),
                        Style::default().fg(theme::p().muted),
                    )));
                }
                frame.render_widget(Paragraph::new(lines), rows[idx]);
                idx += 1;
            }

            let log_area = rows[idx];
            let logs: Vec<Line<'_>> = status
                .map(|s| s.recent_logs.as_slice())
                .unwrap_or(&[])
                .iter()
                .map(|line| {
                    Line::from(Span::styled(
                        line.clone(),
                        Style::default().fg(theme::p().muted),
                    ))
                })
                .collect();
            if logs.is_empty() {
                frame.render_widget(
                    Paragraph::new(Span::styled(
                        "No download logs yet.",
                        Style::default().fg(theme::p().faint),
                    )),
                    log_area,
                );
            } else {
                let visible = log_area.height as usize;
                let max_scroll = logs.len().saturating_sub(visible);
                let effective_scroll = scroll.min(max_scroll);
                app.modal = Some(ActiveModal::HfModels {
                    tab,
                    selected,
                    repo,
                    include,
                    target_dir,
                    field,
                    error,
                    scroll: effective_scroll,
                    return_to,
                });
                let shown: Vec<Line<'_>> = logs
                    .into_iter()
                    .skip(effective_scroll)
                    .take(visible)
                    .collect();
                frame.render_widget(Paragraph::new(shown), log_area);
            }

            let hints: &[(&str, &str)] = if running {
                &[
                    ("↑↓", "scroll"),
                    ("1", "library"),
                    ("r", "refresh"),
                    ("x", "cancel"),
                    ("Esc", "background"),
                ]
            } else {
                &[
                    ("Tab", "field"),
                    ("Enter", "download"),
                    ("ctrl+l", "library"),
                    ("Esc", "back"),
                ]
            };
            frame.render_widget(Paragraph::new(key_hints_line(hints)), rows[idx + 1]);
        }
        ActiveModal::AuthMethodSelect {
            provider_id,
            provider_name,
            selected,
        } => {
            let popup = centered_rect_fixed(area, 66, 11);
            dim_backdrop(frame, area, popup);
            let title = format!("Connect {provider_name} ({provider_id})");
            let inner = dialog_frame(frame, app, popup, &title, true);

            let rows = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Min(2),
                Constraint::Length(1),
            ])
            .split(inner);

            frame.render_widget(
                Paragraph::new(Span::styled(
                    "ChatGPT Plus/Pro plan usage",
                    Style::default().fg(theme::p().muted),
                )),
                rows[0],
            );

            let options = ["Continue with ChatGPT", "Use an API key"];
            let selected_idx = selected.min(options.len() - 1);
            let list_items: Vec<ListItem<'_>> = options
                .iter()
                .enumerate()
                .map(|(idx, label)| {
                    let is_selected = idx == selected_idx;
                    let is_hovered = app.hovered_modal_hit == Some(ModalHitKind::ListItem(idx));
                    let prefix = if is_selected { "▸ " } else { "  " };
                    let row = ListItem::new(Line::from(vec![
                        Span::styled(
                            prefix,
                            Style::default().fg(if is_selected {
                                theme::p().interactive
                            } else {
                                theme::p().faint
                            }),
                        ),
                        Span::styled(*label, Style::default().fg(theme::p().text)),
                    ]));
                    if is_hovered && !is_selected {
                        row.style(hover_row_style())
                    } else {
                        row
                    }
                })
                .collect();
            let mut state = ListState::default();
            state.select(Some(selected_idx));
            let list = List::new(list_items).highlight_style(selection_style());
            frame.render_stateful_widget(list, rows[2], &mut state);
            register_list_hit_zones(app, rows[2], state.offset(), options.len());

            frame.render_widget(
                Paragraph::new(key_hints_line(&[
                    ("Enter", "select"),
                    ("↑↓", "move"),
                    ("Esc", "back"),
                ])),
                rows[3],
            );
        }
        ActiveModal::ProviderConnection {
            provider_id,
            provider_name,
            status,
            selected,
        } => {
            let options = app.provider_connection_options(&provider_id, &status);
            let height = if options.len() > 3 { 14 } else { 12 };
            let popup = centered_rect_fixed(area, 66, height);
            dim_backdrop(frame, area, popup);
            let title = format!("Connect {provider_name} ({provider_id})");
            let inner = dialog_frame(frame, app, popup, &title, true);

            let rows = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Min(3),
                Constraint::Length(1),
            ])
            .split(inner);

            let (badge, badge_color) = key_status_style(&status);
            frame.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled(
                        "Status  ",
                        Style::default()
                            .fg(theme::p().muted)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(badge, Style::default().fg(badge_color)),
                ])),
                rows[0],
            );

            let selected_idx = selected.min(options.len().saturating_sub(1));
            let list_items: Vec<ListItem<'_>> = options
                .iter()
                .enumerate()
                .map(|(idx, action)| {
                    let is_selected = idx == selected_idx;
                    let is_hovered = app.hovered_modal_hit == Some(ModalHitKind::ListItem(idx));
                    let prefix = if is_selected { "▸ " } else { "  " };
                    let row = ListItem::new(Line::from(vec![
                        Span::styled(
                            prefix,
                            Style::default().fg(if is_selected {
                                theme::p().interactive
                            } else {
                                theme::p().faint
                            }),
                        ),
                        Span::styled(action.label(), Style::default().fg(theme::p().text)),
                    ]));
                    if is_hovered && !is_selected {
                        row.style(hover_row_style())
                    } else {
                        row
                    }
                })
                .collect();
            let mut state = ListState::default();
            if !options.is_empty() {
                state.select(Some(selected_idx));
            }
            let list = List::new(list_items).highlight_style(selection_style());
            frame.render_stateful_widget(list, rows[2], &mut state);
            register_list_hit_zones(app, rows[2], state.offset(), options.len());

            frame.render_widget(
                Paragraph::new(key_hints_line(&[
                    ("Enter", "select"),
                    ("↑↓", "move"),
                    ("Esc", "back"),
                ])),
                rows[3],
            );
        }
        ActiveModal::ChatGptLogin {
            provider_id,
            provider_name,
            url,
            input,
            error,
            busy,
        } => {
            let popup = centered_rect_fixed(area, 66, 19);
            dim_backdrop(frame, area, popup);
            let title = format!("Sign in with ChatGPT ({provider_id})");
            let inner = dialog_frame(frame, app, popup, &title, true);

            let rows = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Min(3),
                Constraint::Length(2),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Min(0),
                Constraint::Length(1),
            ])
            .split(inner);

            frame.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled(
                        "Provider  ",
                        Style::default()
                            .fg(theme::p().muted)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(provider_name.clone(), Style::default().fg(theme::p().text)),
                ])),
                rows[0],
            );

            let status = if url.is_none() && busy {
                "Starting sign-in..."
            } else {
                "Waiting for the browser callback..."
            };
            frame.render_widget(
                Paragraph::new(Span::styled(
                    status,
                    Style::default().fg(if url.is_some() {
                        theme::p().interactive
                    } else {
                        theme::p().muted
                    }),
                )),
                rows[1],
            );

            let url_text = url.clone().unwrap_or_else(|| "(preparing URL)".to_string());
            frame.render_widget(
                Paragraph::new(Span::styled(
                    url_text,
                    Style::default().fg(theme::p().faint),
                ))
                .wrap(Wrap { trim: false }),
                rows[2],
            );

            if let Some(error) = error {
                frame.render_widget(
                    Paragraph::new(Span::styled(
                        error.clone(),
                        Style::default().fg(theme::p().error),
                    ))
                    .wrap(Wrap { trim: false }),
                    rows[3],
                );
            }

            frame.render_widget(
                Paragraph::new(Span::styled(
                    "Paste the final redirect URL",
                    Style::default().fg(theme::p().muted),
                )),
                rows[4],
            );
            let input_area = input_band(frame, rows[5], true);
            let value = if input.is_empty() {
                Span::styled(
                    "(only needed when the browser cannot reach this host)",
                    Style::default().fg(theme::p().faint),
                )
            } else {
                Span::styled(input.clone(), Style::default().fg(theme::p().text))
            };
            frame.render_widget(Paragraph::new(value), input_area);
            place_input_cursor(frame, input_area, input.cursor_col());

            frame.render_widget(
                Paragraph::new(key_hints_line(&[
                    ("Enter", "paste"),
                    ("ctrl+y", "copy URL"),
                    ("Esc", "cancel"),
                ])),
                rows[7],
            );
        }
        ActiveModal::McpOAuth {
            server,
            url,
            callback_url: _,
            input,
            error,
            busy,
        } => {
            let popup = centered_rect_fixed(area, 68, 16);
            dim_backdrop(frame, area, popup);
            let title = format!("Authorize MCP ({server})");
            let inner = dialog_frame(frame, app, popup, &title, true);

            let rows = Layout::vertical([
                Constraint::Length(1),
                Constraint::Min(2),
                Constraint::Length(2),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Min(0),
                Constraint::Length(1),
            ])
            .split(inner);

            let status = if busy {
                "Completing authentication..."
            } else {
                "Press [o] to open browser or [ctrl+y] to copy URL."
            };
            frame.render_widget(
                Paragraph::new(Span::styled(
                    status,
                    Style::default().fg(theme::p().interactive),
                )),
                rows[0],
            );

            frame.render_widget(
                Paragraph::new(Span::styled(
                    truncate_single_line(&url, inner.width as usize),
                    Style::default().fg(theme::p().faint),
                )),
                rows[1],
            );

            if let Some(error) = error {
                frame.render_widget(
                    Paragraph::new(Span::styled(
                        error.clone(),
                        Style::default().fg(theme::p().error),
                    ))
                    .wrap(Wrap { trim: false }),
                    rows[2],
                );
            }

            frame.render_widget(
                Paragraph::new(Span::styled(
                    "Or paste redirect URL / code",
                    Style::default().fg(theme::p().muted),
                )),
                rows[3],
            );
            let input_area = input_band(frame, rows[4], true);
            let value = if input.is_empty() {
                Span::styled(
                    "(optional if browser auto-returns)",
                    Style::default().fg(theme::p().faint),
                )
            } else {
                Span::styled(input.clone(), Style::default().fg(theme::p().text))
            };
            frame.render_widget(Paragraph::new(value), input_area);
            place_input_cursor(frame, input_area, input.cursor_col());

            frame.render_widget(
                Paragraph::new(key_hints_line(&[
                    ("o", "open browser"),
                    ("ctrl+y", "copy URL"),
                    ("Enter", "complete"),
                    ("Esc", "close"),
                ])),
                rows[6],
            );
        }
        ActiveModal::ApiKeyInput {
            provider_id,
            provider_name,
            api_key,
            base_url,
            editing_base_url,
            existing_key_status,
            error,
        } => {
            let popup = centered_rect_fixed(area, 66, 15);
            dim_backdrop(frame, area, popup);
            let title = format!("Connect {provider_name} ({provider_id})");
            let inner = dialog_frame(frame, app, popup, &title, true);

            let rows = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Min(1),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .split(inner);

            let (badge, badge_color) = key_status_style(&existing_key_status);
            frame.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled(
                        "Status  ",
                        Style::default()
                            .fg(theme::p().muted)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(format!("[{badge}]"), Style::default().fg(badge_color)),
                ])),
                rows[0],
            );

            let key_focus = !editing_base_url;
            let key_label_style = if key_focus {
                Style::default()
                    .fg(theme::p().interactive)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme::p().muted)
            };
            frame.render_widget(
                Paragraph::new(Span::styled("API key", key_label_style)),
                rows[2],
            );
            let key_band_rect = rows[3];
            let key_input_area = input_band(frame, key_band_rect, key_focus);
            let masked_key = if api_key.is_empty() {
                if existing_key_status.is_configured() {
                    "(press Enter to keep existing key, or type new key)".to_string()
                } else {
                    "(paste or type API key)".to_string()
                }
            } else {
                "•".repeat(api_key.cursor_col())
            };
            let key_val_style = if api_key.is_empty() {
                Style::default().fg(theme::p().faint)
            } else {
                Style::default().fg(theme::p().text)
            };
            frame.render_widget(
                Paragraph::new(Span::styled(masked_key, key_val_style)),
                key_input_area,
            );
            app.modal_hit_zones.push(ModalHitZone {
                rect: key_band_rect,
                kind: ModalHitKind::ApiKeyField(false),
            });

            let url_label_style = if editing_base_url {
                Style::default()
                    .fg(theme::p().interactive)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme::p().muted)
            };
            frame.render_widget(
                Paragraph::new(Span::styled("Base URL", url_label_style)),
                rows[5],
            );
            let url_band_rect = rows[6];
            let url_input_area = input_band(frame, url_band_rect, editing_base_url);
            let default_url = app
                .active_provider_default_base_url(&provider_id)
                .unwrap_or_else(|| "provider default".to_string());
            let url_display = if base_url.is_empty() {
                format!("({default_url})")
            } else {
                base_url.text.clone()
            };
            let url_val_style = if base_url.is_empty() {
                Style::default().fg(theme::p().faint)
            } else {
                Style::default().fg(theme::p().text)
            };
            frame.render_widget(
                Paragraph::new(Span::styled(url_display, url_val_style)),
                url_input_area,
            );
            app.modal_hit_zones.push(ModalHitZone {
                rect: url_band_rect,
                kind: ModalHitKind::ApiKeyField(true),
            });

            if key_focus {
                place_input_cursor(frame, key_input_area, api_key.cursor_col());
            } else {
                place_input_cursor(frame, url_input_area, base_url.cursor_col());
            }

            let info_line = if let Some(err) = error {
                Line::from(Span::styled(
                    format!("Error: {err}"),
                    Style::default().fg(theme::p().error),
                ))
            } else {
                Line::from(Span::styled(
                    format!("Saved in {} (0600).", auth_file_display()),
                    Style::default().fg(theme::p().faint),
                ))
            };
            frame.render_widget(Paragraph::new(info_line), rows[8]);
            frame.render_widget(
                Paragraph::new(key_hints_line(&[
                    ("Enter", "save"),
                    ("Tab", "switch field"),
                    ("ctrl+d", "delete key"),
                    ("Esc", "back"),
                ])),
                rows[9],
            );
        }
        ActiveModal::ModelInput {
            input,
            selected,
            error,
            context_window,
            editing_context,
        } => {
            let active_provider = app.tab().active_provider.clone();
            let active_model = app.tab().model.clone();
            let can_probe = app
                .runtime
                .read()
                .ok()
                .is_some_and(|rt| rt.can_probe_provider(&active_provider));
            let is_llama_cpp = active_provider == "llama-cpp";
            let is_mlx = active_provider == "mlx";
            let llama_status = app.llama_server_status.clone();
            let mlx_status = app.mlx_server_status.clone();
            let local_hint = app.local_server_hint(
                input.trim(),
                meerai_common::providers::parse_context_window_tokens(context_window.trim())
                    .ok()
                    .flatten(),
            );
            let matches = app.model_candidates(&input);
            let probed_for_provider = app.probed_models.get(&active_provider).cloned();
            let highlighted_model = selected
                .and_then(|idx| matches.get(idx))
                .map(String::as_str)
                .or_else(|| {
                    let typed = input.trim();
                    (!typed.is_empty()).then_some(typed)
                });
            let probed_ctx = highlighted_model.and_then(|model_id| {
                probed_for_provider
                    .as_ref()
                    .and_then(|list| list.iter().find(|m| m.id == model_id))
                    .and_then(|m| m.context_window.or(m.n_ctx_train))
                    .or_else(|| {
                        app.runtime.read().ok().and_then(|rt| {
                            rt.catalog
                                .model_info(&active_provider, model_id)
                                .and_then(|info| info.context_window)
                        })
                    })
            });
            let hint_rows: u16 = if is_llama_cpp && let Some(status) = &llama_status {
                if status.cache_dir.is_some() { 4 } else { 3 }
            } else {
                local_hint
                    .as_ref()
                    .map_or(0, |hint| if hint.command.is_some() { 3 } else { 2 })
            };
            let height = if matches.is_empty() {
                12 + hint_rows
            } else {
                12 + (matches.len().min(8) as u16) + hint_rows
            };
            let popup = centered_rect_fixed(area, 76, height);
            dim_backdrop(frame, area, popup);
            let title = format!("Set model [{active_provider}] (/model)");
            let inner = dialog_frame(frame, app, popup, &title, true);

            let rows = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Min(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(hint_rows),
            ])
            .split(inner);

            let placeholder = match &local_hint {
                Some(hint) => format!("(Hugging Face repo, e.g. {})", hint.placeholder),
                None => app
                    .current_or_default_model(&active_provider)
                    .map(|m| format!("(type to filter, or Enter keeps '{m}')"))
                    .unwrap_or_else(|| "(type to filter, e.g. gpt or claude)".to_string()),
            };
            let input_display = if input.is_empty() {
                Span::styled(placeholder, Style::default().fg(theme::p().faint))
            } else {
                Span::styled(input.clone(), Style::default().fg(theme::p().text))
            };
            let input_area = input_band(frame, rows[0], !editing_context);
            frame.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled(
                        "Model  ",
                        Style::default()
                            .fg(if editing_context {
                                theme::p().muted
                            } else {
                                theme::p().interactive
                            })
                            .add_modifier(Modifier::BOLD),
                    ),
                    input_display,
                ])),
                input_area,
            );
            if !editing_context {
                place_input_cursor(frame, input_area, 7 + input.cursor_col());
            }

            let window_placeholder = match probed_ctx {
                Some(tokens) => format!("(probed: {tokens} — blank uses probed, or override)"),
                None => "(blank = catalog default, e.g. 256K)".to_string(),
            };
            let window_display = if context_window.is_empty() {
                Span::styled(window_placeholder, Style::default().fg(theme::p().faint))
            } else {
                Span::styled(
                    context_window.text.clone(),
                    Style::default().fg(theme::p().text),
                )
            };
            let window_hint = meerai_common::providers::context_window_hint(&context_window.text);
            let window_area = input_band(frame, rows[1], editing_context);
            frame.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled(
                        "Max context  ",
                        Style::default()
                            .fg(if editing_context {
                                theme::p().interactive
                            } else {
                                theme::p().muted
                            })
                            .add_modifier(Modifier::BOLD),
                    ),
                    window_display,
                    Span::styled(
                        window_hint
                            .map(|hint| format!("  ({hint})"))
                            .unwrap_or_default(),
                        Style::default().fg(theme::p().faint),
                    ),
                ])),
                window_area,
            );
            if editing_context {
                place_input_cursor(frame, window_area, 13 + context_window.cursor_col());
            }

            if matches.is_empty() {
                let text = if input.trim().is_empty() {
                    "No models are known for this provider.".to_string()
                } else {
                    format!(
                        "No catalog match for '{}' · Enter applies it as typed.",
                        input.trim()
                    )
                };
                frame.render_widget(
                    Paragraph::new(Line::from(Span::styled(
                        text,
                        Style::default().fg(theme::p().faint),
                    ))),
                    rows[4],
                );
            } else {
                let probe_badge = match &app.model_probe {
                    ModelProbeState::Probing => " · probing...",
                    ModelProbeState::Ready {
                        reachable: true, ..
                    } => " · live",
                    ModelProbeState::Ready {
                        reachable: false, ..
                    } => " · offline",
                    ModelProbeState::Idle => "",
                };
                let heading = if input.trim().is_empty() {
                    format!("MODELS{probe_badge}")
                } else {
                    format!("MODELS · {} match{probe_badge}", matches.len())
                };
                frame.render_widget(
                    Paragraph::new(Span::styled(
                        heading,
                        Style::default()
                            .fg(theme::p().faint)
                            .add_modifier(Modifier::BOLD),
                    )),
                    rows[3],
                );
                let list_items: Vec<ListItem<'_>> = matches
                    .iter()
                    .enumerate()
                    .map(|(idx, m)| {
                        let is_active = m == &active_model;
                        let is_selected = selected == Some(idx);
                        let is_hovered = app.hovered_modal_hit == Some(ModalHitKind::ListItem(idx));
                        let active_mark = if is_active { "● " } else { "  " };
                        let mut tags: Vec<String> = Vec::new();
                        if let Some(probed) = probed_for_provider
                            .as_ref()
                            .and_then(|list| list.iter().find(|p| p.id == *m))
                        {
                            if let Some(ctx) = probed.context_window.or(probed.n_ctx_train) {
                                tags.push(format!("{}k", (ctx / 1000).max(1)));
                            }
                            if probed.supports_vision == Some(true) {
                                tags.push("vision".to_string());
                            }
                            if probed.supports_tools == Some(true) {
                                tags.push("tools".to_string());
                            }
                            if probed
                                .effort_levels
                                .as_ref()
                                .is_some_and(|levels| !levels.is_empty())
                            {
                                tags.push("effort".to_string());
                            }
                            match probed.load_state {
                                meerai_common::providers::ModelLoadState::Loaded => {
                                    tags.push("loaded".to_string());
                                }
                                meerai_common::providers::ModelLoadState::Loading => {
                                    tags.push("loading".to_string());
                                }
                                meerai_common::providers::ModelLoadState::Unloaded => {
                                    tags.push("unloaded".to_string());
                                }
                                meerai_common::providers::ModelLoadState::Unknown => {}
                            }
                        } else if let Some(info) = app
                            .runtime
                            .read()
                            .ok()
                            .and_then(|rt| rt.catalog.model_info(&active_provider, m).cloned())
                        {
                            if let Some(ctx) = info.context_window {
                                tags.push(format!("{}k", (ctx / 1000).max(1)));
                            }
                            if info.supports_vision() {
                                tags.push("vision".to_string());
                            }
                        }
                        if m.starts_with("hf.co/") && !tags.iter().any(|t| t == "hf") {
                            tags.push("hf".to_string());
                        }
                        let mut spans = vec![
                            Span::raw(" "),
                            Span::styled(
                                active_mark,
                                Style::default().fg(if is_active {
                                    theme::p().accent
                                } else {
                                    theme::p().faint
                                }),
                            ),
                            Span::styled(
                                m.clone(),
                                Style::default()
                                    .fg(theme::p().text)
                                    .add_modifier(Modifier::BOLD),
                            ),
                        ];
                        if !tags.is_empty() {
                            spans.push(Span::styled(
                                format!("  [{}]", tags.join(" · ")),
                                Style::default().fg(theme::p().muted),
                            ));
                        }
                        let row = ListItem::new(Line::from(spans));
                        if is_hovered && !is_selected {
                            row.style(hover_row_style())
                        } else {
                            row
                        }
                    })
                    .collect();
                let mut state = ListState::default();
                if let Some(idx) = selected {
                    state.select(Some(idx.min(matches.len() - 1)));
                }
                let list = List::new(list_items).highlight_style(selection_style());
                frame.render_stateful_widget(list, rows[4], &mut state);
                register_list_hit_zones(app, rows[4], state.offset(), matches.len());
            }

            let status_line = if let Some(err) = error {
                Line::from(Span::styled(
                    format!("Error: {err}"),
                    Style::default().fg(theme::p().error),
                ))
            } else if let ModelProbeState::Ready {
                reachable: false,
                error: Some(err),
                ..
            } = &app.model_probe
            {
                Line::from(Span::styled(
                    format!("Probe: {err}"),
                    Style::default().fg(theme::p().warning),
                ))
            } else {
                Line::from(Span::styled(
                    "Any model name is accepted; validation runs on request.",
                    Style::default().fg(theme::p().faint),
                ))
            };
            frame.render_widget(Paragraph::new(status_line), rows[5]);
            if is_llama_cpp && let Some(status) = &llama_status {
                let state_text = match status.state {
                    meerai_common::llama_cpp::LlamaServerRunState::RunningManaged => {
                        match status.pid {
                            Some(pid) => format!("running (pid {pid})"),
                            None => "running".to_string(),
                        }
                    }
                    meerai_common::llama_cpp::LlamaServerRunState::RunningExternal => {
                        "running (external)".to_string()
                    }
                    meerai_common::llama_cpp::LlamaServerRunState::Starting => {
                        "starting...".to_string()
                    }
                    meerai_common::llama_cpp::LlamaServerRunState::Failed => "failed".to_string(),
                    meerai_common::llama_cpp::LlamaServerRunState::Stopped => {
                        "stopped — press ctrl+l or run /servers to manage".to_string()
                    }
                };
                let state_color = if status.state.is_running() {
                    theme::p().success
                } else if status.state == meerai_common::llama_cpp::LlamaServerRunState::Failed {
                    theme::p().error
                } else {
                    theme::p().muted
                };
                frame.render_widget(
                    Paragraph::new(vec![Line::from(vec![
                        Span::styled(
                            "llama-server: ",
                            Style::default()
                                .fg(theme::p().muted)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(state_text, Style::default().fg(state_color)),
                    ])])
                    .wrap(Wrap { trim: false }),
                    rows[7],
                );
            } else if is_mlx && let Some(status) = &mlx_status {
                let state_text = match status.state {
                    meerai_common::mlx::MlxServerRunState::RunningManaged => match status.pid {
                        Some(pid) => format!("running (pid {pid})"),
                        None => "running".to_string(),
                    },
                    meerai_common::mlx::MlxServerRunState::RunningExternal => {
                        "running (external)".to_string()
                    }
                    meerai_common::mlx::MlxServerRunState::Starting => "starting...".to_string(),
                    meerai_common::mlx::MlxServerRunState::Failed => "failed".to_string(),
                    meerai_common::mlx::MlxServerRunState::Stopped => {
                        "stopped — press ctrl+l or run /servers to manage".to_string()
                    }
                };
                let state_color = if status.state.is_running() {
                    theme::p().success
                } else if status.state == meerai_common::mlx::MlxServerRunState::Failed {
                    theme::p().error
                } else {
                    theme::p().muted
                };
                frame.render_widget(
                    Paragraph::new(vec![Line::from(vec![
                        Span::styled(
                            "mlx_lm.server: ",
                            Style::default()
                                .fg(theme::p().muted)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(state_text, Style::default().fg(state_color)),
                    ])])
                    .wrap(Wrap { trim: false }),
                    rows[7],
                );
            } else if let Some(hint) = &local_hint {
                let label = match hint.kind {
                    LocalServerKind::LlamaCpp => "Start llama-server (/servers)",
                    LocalServerKind::Ollama => "Start Ollama",
                    LocalServerKind::Mlx => "Start mlx_lm.server (/servers)",
                };
                let command = hint
                    .command
                    .clone()
                    .unwrap_or_else(|| "(type a model first)".to_string());
                frame.render_widget(
                    Paragraph::new(vec![
                        Line::from(Span::styled(
                            label,
                            Style::default()
                                .fg(theme::p().muted)
                                .add_modifier(Modifier::BOLD),
                        )),
                        Line::from(Span::styled(
                            command,
                            Style::default().fg(theme::p().interactive),
                        )),
                    ])
                    .wrap(Wrap { trim: false }),
                    rows[7],
                );
            }
            let hints: Vec<(&str, &str)> = if is_llama_cpp || is_mlx {
                vec![
                    ("Enter", "apply"),
                    ("s+Tab", "ctx"),
                    ("ctrl+r", "probe"),
                    ("ctrl+l", "servers"),
                    ("ctrl+d", "del"),
                    ("Esc", "close"),
                ]
            } else {
                let mut h = vec![
                    ("Enter", "apply"),
                    ("Tab", "complete"),
                    ("shift+Tab", "ctx"),
                    ("ctrl+f", "hf"),
                ];
                if can_probe {
                    h.push(("ctrl+r", "probe"));
                }
                h.push(("ctrl+d", "forget"));
                h.push(("esc", "close"));
                h
            };
            frame.render_widget(Paragraph::new(key_hints_line(&hints)), rows[6]);
        }
        _ => {}
    }
}
