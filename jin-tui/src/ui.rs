//! Pure rendering module drawing the Neo-Terminal Minimalista multi-panel TUI.

use crate::highlight::highlight_code_line;
use crate::state::{ActiveModal, AppState};
use crate::themes::ThemePalette;
use jin_core::Role;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Gauge, List, ListItem, Paragraph, Wrap};
use ratatui::Frame;

/// Terminal width threshold below which the sidebar auto-hides for responsive layout.
pub const SIDEBAR_BREAKPOINT: u16 = 90;

/// Renders the entire interface from immutable [`AppState`].
pub fn draw(frame: &mut Frame, state: &AppState) {
    let area = frame.area();
    let palette = state.theme.palette();

    frame.render_widget(
        Block::default().style(Style::default().bg(palette.bg).fg(palette.fg)),
        area,
    );

    let show_header = !state.focus_mode && area.height >= 8;
    let suggestions = state.slash_suggestions();
    let show_suggestions = !suggestions.is_empty() && area.height >= 10;

    let mut constraints = Vec::new();
    if show_header {
        constraints.push(Constraint::Length(3));
    }
    constraints.push(Constraint::Min(4));
    if show_suggestions {
        constraints.push(Constraint::Length(suggestions.len().min(5) as u16 + 2));
    }
    constraints.push(Constraint::Length(3));

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area);

    let mut idx = 0usize;
    if show_header {
        render_header(frame, chunks[idx], state, &palette);
        idx += 1;
    }

    let body_area = chunks[idx];
    idx += 1;
    let show_sidebar = !state.focus_mode && state.sidebar_visible && area.width >= SIDEBAR_BREAKPOINT;
    if show_sidebar {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Min(40), Constraint::Length(28)])
            .split(body_area);
        render_transcript(frame, cols[0], state, &palette);
        render_sidebar(frame, cols[1], state, &palette);
    } else {
        render_transcript(frame, body_area, state, &palette);
    }

    if show_suggestions {
        render_suggestions(frame, chunks[idx], &suggestions, &palette);
        idx += 1;
    }
    render_input(frame, chunks[idx], state, &palette);

    match state.modal {
        ActiveModal::Help => render_help_modal(frame, area, state, &palette),
        ActiveModal::Tree => render_tree_modal(frame, area, state, &palette),
        ActiveModal::None => {}
    }

    if !state.toasts.is_empty() {
        render_toasts(frame, area, state, &palette);
    }
}

fn render_header(frame: &mut Frame, area: Rect, state: &AppState, palette: &ThemePalette) {
    let status = if state.is_busy {
        format!(" {} WORKING ", state.spinner_glyph())
    } else {
        " ● READY ".to_string()
    };
    let status_color = if state.is_busy {
        palette.accent_alt
    } else {
        palette.accent
    };
    let tokens = state.session.token_count();
    let title = Line::from(vec![
        Span::styled(
            " ◆ Jin Agent ",
            Style::default()
                .fg(palette.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("v0.91  ", Style::default().fg(palette.muted)),
        Span::styled(
            format!("[{}] ", state.session.name),
            Style::default().fg(palette.fg),
        ),
        Span::styled(
            format!("{} / {} ", state.provider, state.model),
            Style::default().fg(palette.accent_alt),
        ),
        Span::styled(
            format!("· {} tok ", tokens),
            Style::default().fg(palette.muted),
        ),
        Span::styled(
            status,
            Style::default()
                .fg(status_color)
                .add_modifier(Modifier::BOLD),
        ),
    ]);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(palette.border))
        .style(Style::default().bg(palette.panel_bg));
    frame.render_widget(Paragraph::new(title).block(block), area);
}

fn render_transcript(frame: &mut Frame, area: Rect, state: &AppState, palette: &ThemePalette) {
    let mut lines: Vec<Line<'_>> = Vec::new();
    let search = state
        .search_query
        .as_deref()
        .map(str::to_ascii_lowercase);

    if state.session.messages().is_empty() && state.streaming_text.is_empty() {
        lines.push(Line::from(Span::styled(
            "  Welcome to Jin Agent (Rust Neo-Terminal TUI)",
            Style::default()
                .fg(palette.accent)
                .add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(Span::styled(
            "  Type a prompt below, or run /help for commands and shortcuts.",
            Style::default().fg(palette.muted),
        )));
    }

    for msg in state.session.messages() {
        match msg.role {
            Role::User => {
                lines.push(Line::from(Span::styled(
                    "▸ you",
                    Style::default()
                        .fg(palette.user_tag)
                        .add_modifier(Modifier::BOLD),
                )));
                for raw in msg.content.lines() {
                    lines.push(styled_search_line(
                        format!("  {raw}"),
                        search.as_deref(),
                        palette,
                        Style::default().fg(palette.fg),
                    ));
                }
                lines.push(Line::from(""));
            }
            Role::Assistant => {
                lines.push(Line::from(Span::styled(
                    "◈ jin",
                    Style::default()
                        .fg(palette.assistant_tag)
                        .add_modifier(Modifier::BOLD),
                )));
                if let Some(thinking) = &msg.thinking {
                    let label = if state.tools_expanded {
                        format!("  ⋯ thinking: {thinking}")
                    } else {
                        format!("  ⋯ thinking ({} chars, Ctrl+O to expand)", thinking.len())
                    };
                    lines.push(Line::from(Span::styled(
                        label,
                        Style::default()
                            .fg(palette.thinking)
                            .add_modifier(Modifier::ITALIC),
                    )));
                }
                render_markdown_lines(&msg.content, search.as_deref(), palette, &mut lines);
                lines.push(Line::from(""));
            }
            Role::Tool => {
                let name = msg.tool_name.as_deref().unwrap_or("tool");
                let ok = msg.tool_success.unwrap_or(true);
                let icon = if ok { "✓" } else { "✗" };
                let color = if ok { palette.tool_ok } else { palette.tool_err };
                lines.push(Line::from(vec![
                    Span::styled(format!("  [{icon} {name}] "), Style::default().fg(color).add_modifier(Modifier::BOLD)),
                    Span::styled(
                        if state.tools_expanded {
                            String::new()
                        } else {
                            let preview: String = msg.content.lines().next().unwrap_or("").chars().take(72).collect();
                            format!("{preview}  (Ctrl+O)")
                        },
                        Style::default().fg(palette.muted),
                    ),
                ]));
                if state.tools_expanded {
                    for raw in msg.content.lines().take(24) {
                        lines.push(Line::from(Span::styled(
                            format!("    │ {raw}"),
                            Style::default().fg(palette.muted),
                        )));
                    }
                }
            }
            Role::System => {
                lines.push(Line::from(Span::styled(
                    format!("  • {}", msg.content),
                    Style::default().fg(palette.muted).add_modifier(Modifier::ITALIC),
                )));
            }
        }
    }

    if !state.streaming_thinking.is_empty() {
        lines.push(Line::from(Span::styled(
            format!("  {} thinking ({} chars)...", state.spinner_glyph(), state.streaming_thinking.len()),
            Style::default().fg(palette.thinking).add_modifier(Modifier::ITALIC),
        )));
    }
    if let Some(tool) = &state.running_tool {
        lines.push(Line::from(Span::styled(
            format!("  {} running tool `{}`...", state.spinner_glyph(), tool.tool),
            Style::default().fg(palette.accent_alt).add_modifier(Modifier::BOLD),
        )));
    }
    if !state.streaming_text.is_empty() {
        lines.push(Line::from(Span::styled(
            "◈ jin",
            Style::default()
                .fg(palette.assistant_tag)
                .add_modifier(Modifier::BOLD),
        )));
        render_markdown_lines(&state.streaming_text, search.as_deref(), palette, &mut lines);
    }

    let inner_height = area.height.saturating_sub(2) as usize;
    let total = lines.len();
    let max_scroll = total.saturating_sub(inner_height) as u16;
    let scroll_from_bottom = state.scroll_from_bottom.min(max_scroll);
    let scroll_y = max_scroll.saturating_sub(scroll_from_bottom);

    let title = if let Some(q) = &state.search_query {
        format!(" Transcript (search: '{q}') ")
    } else if scroll_from_bottom > 0 {
        format!(" Transcript (+{scroll_from_bottom} ↑ · End = latest) ")
    } else {
        " Transcript ".to_string()
    };

    let block = Block::default()
        .title(Span::styled(title, Style::default().fg(palette.accent)))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(palette.border))
        .style(Style::default().bg(palette.bg));

    let para = Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: false })
        .scroll((scroll_y, 0));
    frame.render_widget(para, area);
}

fn render_markdown_lines<'a>(
    content: &'a str,
    search: Option<&str>,
    palette: &ThemePalette,
    out: &mut Vec<Line<'a>>,
) {
    let mut in_code = false;
    for raw in content.lines() {
        let trimmed = raw.trim_start();
        if trimmed.starts_with("```") {
            in_code = !in_code;
            let lang = trimmed.trim_start_matches('`').trim();
            let label = if in_code {
                if lang.is_empty() {
                    "  ┌─ code".to_string()
                } else {
                    format!("  ┌─ {lang}")
                }
            } else {
                "  └─".to_string()
            };
            out.push(Line::from(Span::styled(
                label,
                Style::default().fg(palette.muted),
            )));
            continue;
        }
        if in_code {
            let mut line = highlight_code_line(raw, palette);
            line.spans.insert(0, Span::styled("  │ ", Style::default().fg(palette.muted)));
            out.push(line);
        } else {
            out.push(styled_search_line(
                format!("  {raw}"),
                search,
                palette,
                Style::default().fg(palette.fg),
            ));
        }
    }
}

fn styled_search_line<'a>(
    text: String,
    search: Option<&str>,
    palette: &ThemePalette,
    base: Style,
) -> Line<'a> {
    let Some(needle) = search else {
        return Line::from(Span::styled(text, base));
    };
    if needle.is_empty() {
        return Line::from(Span::styled(text, base));
    }
    let hay = text.to_ascii_lowercase();
    if !hay.contains(needle) {
        return Line::from(Span::styled(text, base));
    }
    let mut spans = Vec::new();
    let mut offset = 0usize;
    while let Some(pos) = hay[offset..].find(needle) {
        let start = offset + pos;
        let end = start + needle.len();
        if start > offset {
            spans.push(Span::styled(text[offset..start].to_string(), base));
        }
        spans.push(Span::styled(
            text[start..end].to_string(),
            base.bg(palette.highlight_bg).add_modifier(Modifier::BOLD),
        ));
        offset = end;
    }
    if offset < text.len() {
        spans.push(Span::styled(text[offset..].to_string(), base));
    }
    Line::from(spans)
}

fn render_sidebar(frame: &mut Frame, area: Rect, state: &AppState, palette: &ThemePalette) {
    let block = Block::default()
        .title(Span::styled(" Inspector ", Style::default().fg(palette.accent)))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(palette.border))
        .style(Style::default().bg(palette.panel_bg));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(6),
            Constraint::Length(3),
            Constraint::Min(3),
        ])
        .split(inner);

    let info = vec![
        Line::from(vec![
            Span::styled("Theme: ", Style::default().fg(palette.muted)),
            Span::styled(state.theme.as_str(), Style::default().fg(palette.accent)),
        ]),
        Line::from(vec![
            Span::styled("Think: ", Style::default().fg(palette.muted)),
            Span::styled(
                state.thinking_level.to_string(),
                Style::default().fg(palette.thinking),
            ),
        ]),
        Line::from(vec![
            Span::styled("Tools: ", Style::default().fg(palette.muted)),
            Span::styled(
                format!("{} active", state.active_tool_count),
                Style::default().fg(palette.fg),
            ),
        ]),
        Line::from(vec![
            Span::styled("Msgs : ", Style::default().fg(palette.muted)),
            Span::styled(
                state.session.messages().len().to_string(),
                Style::default().fg(palette.fg),
            ),
        ]),
        Line::from(vec![
            Span::styled("Cards: ", Style::default().fg(palette.muted)),
            Span::styled(
                if state.tools_expanded { "expanded" } else { "compact" },
                Style::default().fg(palette.muted),
            ),
        ]),
    ];
    frame.render_widget(Paragraph::new(info), sections[0]);

    let tokens = state.session.token_count();
    let ratio = (tokens as f64 / state.context_limit.max(1) as f64).clamp(0.0, 1.0);
    let gauge = Gauge::default()
        .block(Block::default().title(Span::styled("Context", Style::default().fg(palette.muted))))
        .gauge_style(Style::default().fg(palette.accent).bg(palette.bg))
        .ratio(ratio)
        .label(format!("{tokens}/{}", state.context_limit));
    frame.render_widget(gauge, sections[1]);

    let mut sub_lines = vec![Line::from(Span::styled(
        "Subagents",
        Style::default()
            .fg(palette.muted)
            .add_modifier(Modifier::BOLD),
    ))];
    if state.subagent_statuses.is_empty() {
        sub_lines.push(Line::from(Span::styled(
            "  none active",
            Style::default().fg(palette.muted),
        )));
    } else {
        for s in state.subagent_statuses.iter().rev().take(6) {
            sub_lines.push(Line::from(Span::styled(
                format!("  {s}"),
                Style::default().fg(palette.fg),
            )));
        }
    }
    frame.render_widget(Paragraph::new(sub_lines), sections[2]);
}

fn render_suggestions(
    frame: &mut Frame,
    area: Rect,
    suggestions: &[(&str, &str)],
    palette: &ThemePalette,
) {
    let items: Vec<ListItem<'_>> = suggestions
        .iter()
        .take(5)
        .map(|(cmd, desc)| {
            ListItem::new(Line::from(vec![
                Span::styled(
                    format!("{cmd:<12}"),
                    Style::default()
                        .fg(palette.accent)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(*desc, Style::default().fg(palette.muted)),
            ]))
        })
        .collect();
    let list = List::new(items).block(
        Block::default()
            .title(Span::styled(" Commands (Tab) ", Style::default().fg(palette.muted)))
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(palette.border))
            .style(Style::default().bg(palette.panel_bg)),
    );
    frame.render_widget(list, area);
}

fn render_input(frame: &mut Frame, area: Rect, state: &AppState, palette: &ThemePalette) {
    let prompt_label = if state.is_busy {
        format!(" {} streaming (Ctrl+C quit) ", state.spinner_glyph())
    } else {
        " Prompt · ^B sidebar · ^T theme · ^F focus · ^O tools · ^Y copy ".to_string()
    };
    let block = Block::default()
        .title(Span::styled(prompt_label, Style::default().fg(palette.muted)))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(palette.border_focused))
        .style(Style::default().bg(palette.panel_bg));

    let text = format!("› {}", state.input);
    frame.render_widget(
        Paragraph::new(Span::styled(text, Style::default().fg(palette.fg))).block(block),
        area,
    );
}

fn render_help_modal(frame: &mut Frame, area: Rect, state: &AppState, palette: &ThemePalette) {
    let popup = centered_rect(64, 62, area);
    frame.render_widget(Clear, popup);
    let kb = &state.keybindings;
    let lines = vec![
        Line::from(Span::styled("Keyboard Shortcuts", Style::default().fg(palette.accent).add_modifier(Modifier::BOLD))),
        Line::from(format!("  {}  Quit", kb.quit)),
        Line::from(format!("  {}  Toggle sidebar", kb.toggle_sidebar)),
        Line::from(format!("  {}  Cycle theme", kb.cycle_theme)),
        Line::from(format!("  {}  Toggle focus mode", kb.toggle_focus)),
        Line::from(format!("  {}  Expand/collapse tool cards", kb.toggle_tools)),
        Line::from(format!("  {}  Copy last code block (OSC 52)", kb.copy_code)),
        Line::from(format!("  {}     Jump to latest message", kb.jump_latest)),
        Line::from(""),
        Line::from(Span::styled("Slash Commands", Style::default().fg(palette.accent).add_modifier(Modifier::BOLD))),
        Line::from("  /theme <name> · /tree · /compact · /search <q> · /thinking · /quit"),
        Line::from(""),
        Line::from(Span::styled("Press Esc or /help to close", Style::default().fg(palette.muted))),
    ];
    let block = Block::default()
        .title(Span::styled(" Help ", Style::default().fg(palette.accent)))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(palette.border_focused))
        .style(Style::default().bg(palette.panel_bg).fg(palette.fg));
    frame.render_widget(Paragraph::new(lines).block(block).wrap(Wrap { trim: false }), popup);
}

fn render_tree_modal(frame: &mut Frame, area: Rect, state: &AppState, palette: &ThemePalette) {
    let popup = centered_rect(68, 60, area);
    frame.render_widget(Clear, popup);
    let items: Vec<ListItem<'_>> = if state.session_tree.is_empty() {
        vec![ListItem::new(Span::styled(
            "  No saved sessions yet.",
            Style::default().fg(palette.muted),
        ))]
    } else {
        state
            .session_tree
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let prefix = if s.parent_id.is_some() { "  └─ " } else { "● " };
                let style = if i == state.tree_selected {
                    Style::default()
                        .fg(palette.bg)
                        .bg(palette.accent)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(palette.fg)
                };
                ListItem::new(Span::styled(
                    format!("{prefix}{} ({} msgs · {})", s.name, s.message_count, s.workdir),
                    style,
                ))
            })
            .collect()
    };
    let list = List::new(items).block(
        Block::default()
            .title(Span::styled(
                " Session Tree (/tree · Esc to close) ",
                Style::default().fg(palette.accent),
            ))
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(palette.border_focused))
            .style(Style::default().bg(palette.panel_bg)),
    );
    frame.render_widget(list, popup);
}

fn render_toasts(frame: &mut Frame, area: Rect, state: &AppState, palette: &ThemePalette) {
    if area.width < 32 || area.height < 6 {
        return;
    }
    let width = area.width.min(44);
    let height = (state.toasts.len() as u16 + 2).min(area.height / 2);
    let toast_area = Rect {
        x: area.x + area.width.saturating_sub(width + 1),
        y: area.y + 1,
        width,
        height,
    };
    frame.render_widget(Clear, toast_area);
    let lines: Vec<Line<'_>> = state
        .toasts
        .iter()
        .map(|t| {
            let color = if t.is_error {
                palette.tool_err
            } else {
                palette.accent
            };
            Line::from(Span::styled(
                format!(" {} {}", if t.is_error { "✗" } else { "✓" }, t.message),
                Style::default().fg(color),
            ))
        })
        .collect();
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(palette.border_focused))
        .style(Style::default().bg(palette.panel_bg));
    frame.render_widget(Paragraph::new(lines).block(block).wrap(Wrap { trim: true }), toast_area);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let v = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(v[1])[1]
}
