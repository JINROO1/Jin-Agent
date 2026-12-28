//! Pure rendering module drawing the Neo-Terminal Minimalista multi-panel TUI
//! with mobile/Termux compact layout, rich Markdown, language syntax highlighting,
//! diff cards, interactive modals, attachment chips, and optional touch bar.

use crate::helpers::format_tokens_compact;
use crate::highlight::{
    highlight_code_line_for_lang, looks_like_diff, render_rich_markdown_line, style_diff_line,
    styled_search_spans, CodeLang,
};
use crate::i18n::{tr, tr_cmd_desc, Lang};
use crate::state::{
    ActiveModal, AppState, InputQuickAction, TouchAction, TouchRegion, TranscriptSelection, UiCache,
};
use crate::themes::{parse_hex_rgb, ThemePalette};
use jin_core::{JinConfig, Role};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Gauge, List, ListItem, Paragraph, Wrap};
use ratatui::Frame;
use std::borrow::Cow;

/// Terminal width threshold below which the sidebar auto-hides for responsive layout.
pub const SIDEBAR_BREAKPOINT: u16 = 90;
/// Terminal width threshold below which compact mobile (Termux portrait) chrome activates.
pub const COMPACT_WIDTH_BREAKPOINT: u16 = 60;

/// Renders the entire interface from immutable [`AppState`] (updating layout hitboxes).
pub fn draw(frame: &mut Frame, state: &AppState) {
    let area = frame.area();
    let palette = state.active_palette();
    let border_type = if state.ascii_mode {
        BorderType::Plain
    } else {
        BorderType::Rounded
    };

    frame.render_widget(
        Block::default().style(Style::default().bg(palette.bg).fg(palette.fg)),
        area,
    );

    let layout = compute_main_layout(area, state);
    if let Some(header_area) = layout.header {
        render_header(frame, header_area, state, &palette, border_type, layout.is_compact_header);
    }

    render_transcript(frame, layout.transcript, state, &palette, border_type);
    if let Some(sidebar_area) = layout.sidebar {
        render_sidebar(frame, sidebar_area, state, &palette, border_type);
    }

    if let Some(sugg_area) = layout.suggestions {
        render_suggestions(
            frame,
            sugg_area,
            &layout.suggestions_list,
            state.suggestion_idx,
            state.language,
            &palette,
            border_type,
        );
    }
    if let Some(chips_area) = layout.chips {
        render_attachment_chips(frame, chips_area, state, &palette);
    }
    render_input(frame, layout.input, state, &palette, border_type);
    if let Some(footer_area) = layout.ext_footer {
        render_ext_footer(frame, footer_area, state, &palette);
    }
    if let Some(tb_area) = layout.touch_bar {
        render_touch_bar(frame, tb_area, state, &palette);
    }

    render_active_modal(frame, area, state, &palette, border_type);

    if !state.toasts.is_empty() {
        render_toasts(frame, area, state, &palette, border_type);
    }
}

/// Computes touch-bar button regions for mouse hit-testing without mutating `AppState`.
pub fn compute_touch_regions(area: Rect, state: &AppState) -> Vec<TouchRegion> {
    if !state.show_touch_bar || area.height < 9 || area.width < 32 {
        return Vec::new();
    }
    let Some(bar) = compute_main_layout(area, state).touch_bar else {
        return Vec::new();
    };
    compute_touch_regions_for_bar(bar, state)
}

fn compute_touch_regions_for_bar(area: Rect, state: &AppState) -> Vec<TouchRegion> {
    if !state.show_touch_bar || area.height == 0 || area.width < 28 {
        return Vec::new();
    }
    let y = area.y;
    let tight = area.width < 44;
    let sel_label = if state.selection_mode {
        if tight { "[S*]" } else { "[Sel*]" }
    } else if tight {
        "[Sel]"
    } else {
        "[Sel]"
    };
    let mut labels: Vec<(&str, TouchAction)> = if tight {
        vec![
            (if state.is_busy { "[Stp]" } else { "[Mnu]" }, TouchAction::StopOrPalette),
            ("[Tls]", TouchAction::Tools),
            ("[Cpy]", TouchAction::Copy),
            (sel_label, TouchAction::Select),
            ("[Thm]", TouchAction::Theme),
            ("[v]", TouchAction::Latest),
        ]
    } else {
        vec![
            (if state.is_busy { "[Stop]" } else { "[Menu]" }, TouchAction::StopOrPalette),
            ("[Tools]", TouchAction::Tools),
            ("[Copy]", TouchAction::Copy),
            (sel_label, TouchAction::Select),
            ("[Theme]", TouchAction::Theme),
            ("[v]", TouchAction::Latest),
        ]
    };
    for (idx, btn) in state.ext_touch_buttons.iter().enumerate() {
        if !btn.label.trim().is_empty() {
            labels.push((btn.label.as_str(), TouchAction::Custom(idx)));
        }
    }
    let gap = if tight { 1 } else { 2 };
    let mut x = area.x + 1;
    let mut out = Vec::new();
    for (lbl, action) in labels {
        let w = lbl.chars().count() as u16;
        if x + w > area.x + area.width {
            break;
        }
        out.push(TouchRegion {
            x0: x,
            x1: x + w,
            y,
            action,
        });
        x += w + gap;
    }
    out
}

/// Computes the cached UI hitboxes and wrapped plain-text snapshot for frame hit-testing.
pub fn compute_ui_cache(area: Rect, state: &AppState) -> UiCache {
    let layout = compute_main_layout(area, state);
    let palette = state.active_palette();

    // Transcript calculations
    let t_area = layout.transcript;
    let transcript_inner = Rect::new(
        t_area.x.saturating_add(1),
        t_area.y.saturating_add(1),
        t_area.width.saturating_sub(2),
        t_area.height.saturating_sub(2),
    );
    let lines = build_transcript_lines(t_area, state, &palette);
    let wrapped = wrap_styled_lines(lines, transcript_inner.width.max(1) as usize);
    let transcript_max_scroll = wrapped
        .len()
        .saturating_sub(transcript_inner.height as usize)
        .min(u16::MAX as usize) as u16;
    let scroll_from_bottom = state.scroll_from_bottom.min(transcript_max_scroll);
    let transcript_scroll_y = transcript_max_scroll.saturating_sub(scroll_from_bottom);

    let scrollbar_rect = if transcript_max_scroll > 0 && t_area.width >= 3 && transcript_inner.height > 0 {
        Some(Rect::new(
            t_area.x + t_area.width.saturating_sub(1),
            transcript_inner.y,
            1,
            transcript_inner.height,
        ))
    } else {
        None
    };

    let mut wrapped_transcript_plain = Vec::with_capacity(wrapped.len());
    let mut tool_toggle_rows = Vec::new();
    for (idx, line) in wrapped.iter().enumerate() {
        let mut text = String::new();
        for sp in &line.spans {
            text.push_str(sp.content.as_ref());
        }
        if text.contains("Ctrl+O")
            || text.contains("thinking (")
            || text.contains("[+N lines")
            || text.contains("tool_call")
            || (text.contains("• ") && (text.contains("OK") || text.contains("ERR")))
        {
            tool_toggle_rows.push(idx);
        }
        wrapped_transcript_plain.push(text);
    }

    // Input calculations
    let inp_area = layout.input;
    let input_inner = Rect::new(
        inp_area.x.saturating_add(1),
        inp_area.y.saturating_add(1),
        inp_area.width.saturating_sub(2),
        inp_area.height.saturating_sub(2),
    );
    let prefix = if state.ascii_mode { "> " } else { "› " };
    let input_layout = state.input.wrap_layout(prefix, input_inner.width.max(1));

    // Input quick buttons: [↵], [📋], [➤]
    let mut input_quick_buttons = Vec::new();
    if inp_area.width >= 36 {
        let y = inp_area.y;
        let x_send = inp_area.x + inp_area.width.saturating_sub(5);
        let x_paste = x_send.saturating_sub(4);
        let x_newline = x_paste.saturating_sub(4);
        input_quick_buttons.push((Rect::new(x_newline, y, 3, 1), InputQuickAction::Newline));
        input_quick_buttons.push((Rect::new(x_paste, y, 3, 1), InputQuickAction::Paste));
        input_quick_buttons.push((Rect::new(x_send, y, 3, 1), InputQuickAction::Send));
    }

    // Sidebar file rects
    let mut sidebar_file_rects = Vec::new();
    if let Some(sb_area) = layout.sidebar {
        let sb_inner = Rect::new(
            sb_area.x.saturating_add(1),
            sb_area.y.saturating_add(1),
            sb_area.width.saturating_sub(2),
            sb_area.height.saturating_sub(2),
        );
        let sec = &state.sidebar_sections;
        let mut constraints = Vec::new();
        if sec.show_stats {
            constraints.push(Constraint::Length(6));
        }
        if sec.show_git && state.git_branch.is_some() {
            constraints.push(Constraint::Length(2));
        }
        if sec.show_context {
            constraints.push(Constraint::Length(5));
        }
        if sec.show_changed_files && !state.file_changes.is_empty() {
            constraints.push(Constraint::Length((state.file_changes.len().min(5) + 1) as u16));
        }
        if sec.show_todos && !state.todo_items.is_empty() {
            constraints.push(Constraint::Length((state.todo_items.len().min(6) + 2) as u16));
        }
        if sec.show_subagents {
            constraints.push(Constraint::Min(3));
        }
        if !state.ext_widgets_for("sidebar").is_empty() {
            let h = (state.ext_widgets_for("sidebar").len() as u16 * 2 + 1).min(8);
            constraints.push(Constraint::Length(h));
        }
        if !constraints.is_empty() {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints(constraints)
                .split(sb_inner);
            let mut ci = 0;
            if sec.show_stats {
                ci += 1;
            }
            if sec.show_git && state.git_branch.is_some() {
                ci += 1;
            }
            if sec.show_context {
                ci += 1;
            }
            if sec.show_changed_files && !state.file_changes.is_empty() && ci < chunks.len() {
                let cf_chunk = chunks[ci];
                for (i, fc) in state.file_changes.iter().rev().take(5).enumerate() {
                    let r = Rect::new(cf_chunk.x, cf_chunk.y + 1 + i as u16, cf_chunk.width, 1);
                    sidebar_file_rects.push((r, fc.path.clone()));
                }
            }
        }
    }

    // Modal list rect
    let (modal_list_rect, modal_list_start, modal_list_len) = compute_modal_list_cache(area, state);

    UiCache {
        transcript_inner,
        scrollbar_rect,
        transcript_max_scroll,
        transcript_scroll_y,
        wrapped_transcript_plain,
        tool_toggle_rows,
        input_inner,
        input_layout,
        input_quick_buttons,
        sidebar_file_rects,
        modal_list_rect,
        modal_list_start,
        modal_list_len,
    }
}

fn compute_modal_list_cache(area: Rect, state: &AppState) -> (Option<Rect>, usize, usize) {
    match state.modal {
        ActiveModal::ThemePicker => {
            let popup = centered_rect(82, 74, area);
            let inner = Rect::new(
                popup.x.saturating_add(1),
                popup.y.saturating_add(2),
                popup.width.saturating_sub(2),
                popup.height.saturating_sub(3),
            );
            let list = state.filtered_theme_entries();
            let total = list.len();
            let visible_rows = inner.height as usize;
            let start = if total <= visible_rows || state.modal_selected < visible_rows / 2 {
                0
            } else if state.modal_selected + visible_rows / 2 >= total {
                total.saturating_sub(visible_rows)
            } else {
                state.modal_selected.saturating_sub(visible_rows / 2)
            };
            (Some(inner), start, total)
        }
        ActiveModal::ModelPicker => {
            let popup = centered_rect(76, 70, area);
            let inner = Rect::new(
                popup.x.saturating_add(1),
                popup.y.saturating_add(2),
                popup.width.saturating_sub(2),
                popup.height.saturating_sub(3),
            );
            let list = state.filtered_models();
            let total = list.len();
            let visible_rows = inner.height as usize;
            let start = if total <= visible_rows || state.modal_selected < visible_rows / 2 {
                0
            } else if state.modal_selected + visible_rows / 2 >= total {
                total.saturating_sub(visible_rows)
            } else {
                state.modal_selected.saturating_sub(visible_rows / 2)
            };
            (Some(inner), start, total)
        }
        ActiveModal::ProviderPicker => {
            let popup = centered_rect(82, 72, area);
            let inner = Rect::new(
                popup.x.saturating_add(1),
                popup.y.saturating_add(2),
                popup.width.saturating_sub(2),
                popup.height.saturating_sub(3),
            );
            let list = state.filtered_providers();
            let total = list.len();
            let visible_rows = inner.height as usize;
            let start = if total <= visible_rows || state.modal_selected < visible_rows / 2 {
                0
            } else if state.modal_selected + visible_rows / 2 >= total {
                total.saturating_sub(visible_rows)
            } else {
                state.modal_selected.saturating_sub(visible_rows / 2)
            };
            (Some(inner), start, total)
        }
        ActiveModal::CommandPalette => {
            let popup = centered_rect(74, 62, area);
            let inner = Rect::new(
                popup.x.saturating_add(1),
                popup.y.saturating_add(2),
                popup.width.saturating_sub(2),
                popup.height.saturating_sub(3),
            );
            let list = state.filtered_palette();
            let total = list.len();
            let visible_rows = inner.height as usize;
            let start = if total <= visible_rows || state.modal_selected < visible_rows / 2 {
                0
            } else if state.modal_selected + visible_rows / 2 >= total {
                total.saturating_sub(visible_rows)
            } else {
                state.modal_selected.saturating_sub(visible_rows / 2)
            };
            (Some(inner), start, total)
        }
        _ => (None, 0, 0),
    }
}

fn render_header(
    frame: &mut Frame,
    area: Rect,
    state: &AppState,
    palette: &ThemePalette,
    border_type: BorderType,
    compact: bool,
) {
    let status_lbl = if state.is_busy {
        let elapsed = state
            .turn_started_at
            .map(|t| format!(" {:.1}s", t.elapsed().as_secs_f64()))
            .unwrap_or_default();
        let phase = if state.live_phase.is_empty() {
            tr(state.language, "working").to_string()
        } else {
            state.live_phase.clone()
        };
        let iter = if state.active_iteration > 0 {
            if state.max_iterations == 0 {
                let inf = if state.ascii_mode { "inf" } else { "∞" };
                format!(" {}/{inf}", state.active_iteration)
            } else {
                format!(" {}/{}", state.active_iteration, state.max_iterations)
            }
        } else {
            String::new()
        };
        format!(" {} {phase}{iter}{elapsed}", state.spinner_glyph())
    } else {
        let dot = if state.ascii_mode { "*" } else { "●" };
        let ready_lbl = state
            .ext_ui
            .status_ready
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| tr(state.language, "ready"));
        format!(" {dot} {ready_lbl}")
    };
    let status_color = if state.is_busy {
        palette.accent_alt
    } else {
        palette.accent
    };
    let brand_custom = state
        .ext_ui
        .brand_title
        .as_deref()
        .filter(|s| !s.trim().is_empty());
    let brand = brand_custom.unwrap_or(if state.ascii_mode { "jin" } else { "◆ Jin" });
    let header_widgets = state.ext_widgets_for("header");
    let tokens = state.active_context_tokens();
    let tok_compact = format_tokens_compact(tokens);
    let lim_compact = format_tokens_compact(state.context_limit.max(1));

    if compact {
        let ultra_narrow = area.width < 44;
        let model_max = if ultra_narrow { 11 } else { 16 };
        let mut spans = vec![
            Span::styled(
                if ultra_narrow && brand_custom.is_none() {
                    if state.ascii_mode { " * ".to_string() } else { " ◆ ".to_string() }
                } else {
                    format!(" {brand} ")
                },
                Style::default()
                    .fg(palette.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{} ", short_model(&state.model, model_max)),
                Style::default().fg(palette.accent_alt),
            ),
        ];
        if area.width >= 36 {
            spans.push(Span::styled(
                format!("· {tok_compact}/{lim_compact}"),
                Style::default().fg(palette.muted),
            ));
        }
        if !state.prompt_queue.is_empty() {
            spans.push(Span::styled(
                format!(" · Q{}", state.prompt_queue.len()),
                Style::default().fg(palette.thinking),
            ));
        }
        if !ultra_narrow {
            if let Some(ref b) = state.bansos_indicator {
                spans.push(Span::styled(
                    format!(" · {b}"),
                    Style::default().fg(palette.accent),
                ));
            }
            for w in header_widgets.iter().take(2) {
                let txt = state.render_widget_template(&w.template);
                let txt = txt.lines().next().unwrap_or("").trim();
                if !txt.is_empty() {
                    let fg = widget_accent_color(w.color_hex.as_deref(), palette.accent_alt);
                    spans.push(Span::styled(format!(" · {txt}"), Style::default().fg(fg)));
                }
            }
        }
        spans.push(Span::styled(
            if ultra_narrow && !state.is_busy {
                format!(" {}", if state.ascii_mode { "*" } else { "●" })
            } else {
                status_lbl
            },
            Style::default()
                .fg(status_color)
                .add_modifier(Modifier::BOLD),
        ));
        frame.render_widget(
            Paragraph::new(Line::from(spans)).style(Style::default().bg(palette.panel_bg)),
            area,
        );
        return;
    }

    let brand_full = if brand_custom.is_some() {
        format!(" {brand} ")
    } else {
        format!(" {brand} Agent ")
    };
    let mut spans = vec![
        Span::styled(
            brand_full,
            Style::default()
                .fg(palette.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("[{}] ", state.session.name),
            Style::default().fg(palette.fg),
        ),
        Span::styled(
            format!("{} / {} ", state.provider, state.model),
            Style::default().fg(palette.accent_alt),
        ),
    ];
    if let Some(ref br) = state.git_branch {
        let dirty = if state.git_dirty_count > 0 {
            format!("*{}", state.git_dirty_count)
        } else {
            String::new()
        };
        let icon = if state.ascii_mode { "git:" } else { "⎇ " };
        spans.push(Span::styled(
            format!("{icon}{br}{dirty} "),
            Style::default().fg(palette.thinking),
        ));
    }
    spans.push(Span::styled(
        format!("· {tok_compact}/{lim_compact} "),
        Style::default().fg(palette.muted),
    ));
    if let Some(tps) = state.live_tok_per_sec() {
        spans.push(Span::styled(
            format!("· {tps:.0} tok/s "),
            Style::default().fg(palette.muted),
        ));
    }
    if !state.prompt_queue.is_empty() {
        spans.push(Span::styled(
            format!("· {} {} ", state.prompt_queue.len(), tr(state.language, "queued")),
            Style::default().fg(palette.thinking),
        ));
    }
    if let Some(ref b) = state.bansos_indicator {
        spans.push(Span::styled(
            format!("· {b} "),
            Style::default().fg(palette.accent),
        ));
    }
    for w in header_widgets.iter().take(4) {
        let txt = state.render_widget_template(&w.template);
        let txt = txt.lines().next().unwrap_or("").trim();
        if !txt.is_empty() {
            let fg = widget_accent_color(w.color_hex.as_deref(), palette.accent_alt);
            spans.push(Span::styled(format!("· {txt} "), Style::default().fg(fg)));
        }
    }
    spans.push(Span::styled(
        format!("{status_lbl} "),
        Style::default()
            .fg(status_color)
            .add_modifier(Modifier::BOLD),
    ));

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(border_type)
        .border_style(Style::default().fg(palette.border))
        .style(Style::default().bg(palette.panel_bg));
    frame.render_widget(Paragraph::new(Line::from(spans)).block(block), area);
}

struct MainLayout {
    header: Option<Rect>,
    transcript: Rect,
    sidebar: Option<Rect>,
    suggestions: Option<Rect>,
    chips: Option<Rect>,
    input: Rect,
    ext_footer: Option<Rect>,
    touch_bar: Option<Rect>,
    is_compact_header: bool,
    suggestions_list: Vec<(String, String)>,
}

#[derive(Clone, Copy)]
enum VSlot {
    Header,
    Body,
    Suggestions,
    Chips,
    Input,
    ExtFooter,
    TouchBar,
}

fn compute_main_layout(area: Rect, state: &AppState) -> MainLayout {
    let header_pos = state.ext_ui.header_position.trim().to_ascii_lowercase();
    let show_header = !state.focus_mode && area.height >= 8 && header_pos != "hidden";
    let header_bottom = header_pos == "bottom";
    let input_top = state.ext_ui.input_position.trim().eq_ignore_ascii_case("top");
    let sidebar_left = state.ext_ui.sidebar_position.trim().eq_ignore_ascii_case("left");

    let is_compact_header = area.width < COMPACT_WIDTH_BREAKPOINT || state.compact_density;
    let header_h = if is_compact_header { 1 } else { 3 };
    let suggestions_list = state.slash_suggestions();
    let show_suggestions =
        state.modal == ActiveModal::None && !suggestions_list.is_empty() && area.height >= 10;
    let show_chips = !state.attachments.is_empty() && area.height >= 9;
    let show_ext_footer =
        !state.focus_mode && !state.ext_widgets_for("footer").is_empty() && area.height >= 10;
    let show_touch_bar = state.show_touch_bar && area.height >= 9 && area.width >= 32;

    let inner_input_w = area.width.saturating_sub(4).max(10);
    let prefix = if state.ascii_mode { "> " } else { "› " };
    let input_layout = state.input.wrap_layout(prefix, inner_input_w);
    let input_wrapped_lines = input_layout.rows.len().clamp(1, 5) as u16;
    let input_h = (input_wrapped_lines + 2).min(area.height / 2).max(3);

    let mut slots: Vec<(VSlot, Constraint)> = Vec::new();
    if show_header && !header_bottom {
        slots.push((VSlot::Header, Constraint::Length(header_h)));
    }
    if input_top {
        if show_chips {
            slots.push((VSlot::Chips, Constraint::Length(1)));
        }
        slots.push((VSlot::Input, Constraint::Length(input_h)));
        if show_suggestions {
            slots.push((
                VSlot::Suggestions,
                Constraint::Length(suggestions_list.len().min(6) as u16 + 2),
            ));
        }
    }
    slots.push((VSlot::Body, Constraint::Min(4)));
    if !input_top {
        if show_suggestions {
            slots.push((
                VSlot::Suggestions,
                Constraint::Length(suggestions_list.len().min(6) as u16 + 2),
            ));
        }
        if show_chips {
            slots.push((VSlot::Chips, Constraint::Length(1)));
        }
        slots.push((VSlot::Input, Constraint::Length(input_h)));
    }
    if show_ext_footer {
        slots.push((VSlot::ExtFooter, Constraint::Length(1)));
    }
    if show_header && header_bottom {
        slots.push((VSlot::Header, Constraint::Length(header_h)));
    }
    if show_touch_bar {
        slots.push((VSlot::TouchBar, Constraint::Length(1)));
    }

    let constraints: Vec<Constraint> = slots.iter().map(|(_, c)| *c).collect();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area);

    let mut header = None;
    let mut body_area = area;
    let mut suggestions = None;
    let mut chips = None;
    let mut input = area;
    let mut ext_footer = None;
    let mut touch_bar = None;

    for (idx, (slot, _)) in slots.iter().enumerate() {
        let r = chunks[idx];
        match slot {
            VSlot::Header => header = Some(r),
            VSlot::Body => body_area = r,
            VSlot::Suggestions => suggestions = Some(r),
            VSlot::Chips => chips = Some(r),
            VSlot::Input => input = r,
            VSlot::ExtFooter => ext_footer = Some(r),
            VSlot::TouchBar => touch_bar = Some(r),
        }
    }

    let show_sidebar =
        !state.focus_mode && state.sidebar_visible && area.width >= SIDEBAR_BREAKPOINT;
    let (transcript, sidebar) = if show_sidebar {
        let sb_w = state.sidebar_width.clamp(22, 42).min(body_area.width / 3);
        if sidebar_left {
            let cols = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Length(sb_w), Constraint::Min(40)])
                .split(body_area);
            (cols[1], Some(cols[0]))
        } else {
            let cols = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Min(40), Constraint::Length(sb_w)])
                .split(body_area);
            (cols[0], Some(cols[1]))
        }
    } else {
        (body_area, None)
    };

    MainLayout {
        header,
        transcript,
        sidebar,
        suggestions,
        chips,
        input,
        ext_footer,
        touch_bar,
        is_compact_header,
        suggestions_list,
    }
}

#[inline]
fn char_display_width(c: char) -> usize {
    if c.is_ascii() {
        return if c.is_control() { 0 } else { 1 };
    }
    let mut buf = [0u8; 4];
    let s: &str = c.encode_utf8(&mut buf);
    Span::raw(s).width()
}

fn push_styled_char<'a>(spans: &mut Vec<Span<'a>>, ch: char, style: Style) {
    if let Some(last) = spans.last_mut() {
        if last.style == style {
            match &mut last.content {
                Cow::Owned(s) => s.push(ch),
                Cow::Borrowed(b) => {
                    let mut owned = (*b).to_string();
                    owned.push(ch);
                    last.content = Cow::Owned(owned);
                }
            }
            return;
        }
    }
    spans.push(Span::styled(ch.to_string(), style));
}

fn make_aligned_line<'a>(spans: Vec<Span<'a>>, align: Option<ratatui::layout::Alignment>) -> Line<'a> {
    let mut line = Line::from(spans);
    if let Some(a) = align {
        line = line.alignment(a);
    }
    line
}

fn flush_word<'a>(
    word: &mut Vec<(char, Style)>,
    word_w: &mut usize,
    cur_spans: &mut Vec<Span<'a>>,
    cur_w: &mut usize,
    out: &mut Vec<Line<'a>>,
    align: Option<ratatui::layout::Alignment>,
    max_width: usize,
) {
    if word.is_empty() {
        return;
    }
    if *cur_w + *word_w <= max_width {
        for (c, st) in word.drain(..) {
            push_styled_char(cur_spans, c, st);
        }
        *cur_w += *word_w;
        *word_w = 0;
        return;
    }
    if *word_w <= max_width {
        if !cur_spans.is_empty() || *cur_w > 0 {
            out.push(make_aligned_line(std::mem::take(cur_spans), align));
            *cur_w = 0;
        }
        for (c, st) in word.drain(..) {
            push_styled_char(cur_spans, c, st);
        }
        *cur_w = *word_w;
        *word_w = 0;
        return;
    }
    // Unbreakable token wider than `max_width`: flush current line (unless tiny 1-4 col indent)
    // and split cleanly on character display-width boundaries.
    if *cur_w > 4 {
        out.push(make_aligned_line(std::mem::take(cur_spans), align));
        *cur_w = 0;
    }
    for (c, st) in word.drain(..) {
        let cw = char_display_width(c);
        if *cur_w > 0 && *cur_w + cw > max_width {
            out.push(make_aligned_line(std::mem::take(cur_spans), align));
            *cur_w = 0;
        }
        push_styled_char(cur_spans, c, st);
        *cur_w += cw;
    }
    *word_w = 0;
}

/// Word-wraps styled [`Line`]s to exact visual `max_width` terminal columns (respecting
/// word boundaries and Unicode display widths), ensuring rendered row count matches
/// [`compute_transcript_max_scroll`] 1:1 with zero bottom cutoff.
pub fn wrap_styled_lines<'a>(lines: Vec<Line<'a>>, max_width: usize) -> Vec<Line<'a>> {
    let w = max_width.max(1);
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        if line.width() <= w {
            out.push(line);
            continue;
        }
        let align = line.alignment;
        let mut cur_spans: Vec<Span<'a>> = Vec::new();
        let mut cur_w: usize = 0;
        let mut word: Vec<(char, Style)> = Vec::new();
        let mut word_w: usize = 0;
        let start_len = out.len();

        for sp in line.spans {
            let st = sp.style;
            for raw_ch in sp.content.chars() {
                let ch = if raw_ch == '\t' { ' ' } else { raw_ch };
                if ch.is_whitespace() {
                    flush_word(&mut word, &mut word_w, &mut cur_spans, &mut cur_w, &mut out, align, w);
                    let cw = char_display_width(ch);
                    if cur_w + cw <= w {
                        push_styled_char(&mut cur_spans, ch, st);
                        cur_w += cw;
                    } else {
                        out.push(make_aligned_line(std::mem::take(&mut cur_spans), align));
                        cur_w = 0;
                    }
                } else {
                    let cw = char_display_width(ch);
                    word.push((ch, st));
                    word_w += cw;
                }
            }
        }
        flush_word(&mut word, &mut word_w, &mut cur_spans, &mut cur_w, &mut out, align, w);
        if !cur_spans.is_empty() || out.len() == start_len {
            out.push(make_aligned_line(cur_spans, align));
        }
    }
    out
}

/// Computes the exact wrapped `max_scroll` for the transcript pane so scroll clamping,
/// mouse scrolling, and `n`/`N` or `/pins` jumps reach the true bottom on any screen width.
pub fn compute_transcript_max_scroll(area: Rect, state: &AppState) -> u16 {
    let layout = compute_main_layout(area, state);
    let t_area = layout.transcript;
    let palette = state.active_palette();
    let lines = build_transcript_lines(t_area, state, &palette);
    let inner_width = t_area.width.saturating_sub(2).max(1) as usize;
    let inner_height = t_area.height.saturating_sub(2) as usize;
    let wrapped = wrap_styled_lines(lines, inner_width);
    wrapped
        .len()
        .saturating_sub(inner_height)
        .min(u16::MAX as usize) as u16
}

fn apply_selection_to_line<'a>(
    line: Line<'a>,
    row_idx: usize,
    sel: &TranscriptSelection,
    sel_style: Style,
) -> Line<'a> {
    if sel.is_empty() {
        return line;
    }
    let (start, end) = sel.ordered();
    if row_idx < start.row || row_idx > end.row {
        return line;
    }

    let c_start = if row_idx == start.row { start.col } else { 0 };
    let c_end = if row_idx == end.row { end.col } else { u16::MAX };
    if c_end <= c_start {
        return line;
    }

    let mut out_spans = Vec::new();
    let mut cur_col: u16 = 0;

    for sp in line.spans {
        let orig_style = sp.style;
        let mut slice_normal = String::new();
        let mut slice_sel = String::new();

        for ch in sp.content.chars() {
            let cw = char_display_width(ch) as u16;
            let in_sel = cur_col >= c_start && cur_col < c_end;
            if in_sel {
                if !slice_normal.is_empty() {
                    out_spans.push(Span::styled(std::mem::take(&mut slice_normal), orig_style));
                }
                slice_sel.push(ch);
            } else {
                if !slice_sel.is_empty() {
                    out_spans.push(Span::styled(std::mem::take(&mut slice_sel), sel_style));
                }
                slice_normal.push(ch);
            }
            cur_col += cw;
        }

        if !slice_normal.is_empty() {
            out_spans.push(Span::styled(slice_normal, orig_style));
        }
        if !slice_sel.is_empty() {
            out_spans.push(Span::styled(slice_sel, sel_style));
        }
    }

    Line::from(out_spans)
}

fn render_transcript(
    frame: &mut Frame,
    area: Rect,
    state: &AppState,
    palette: &ThemePalette,
    border_type: BorderType,
) {
    let lines = build_transcript_lines(area, state, palette);
    let inner_width = area.width.saturating_sub(2).max(1) as usize;
    let inner_height = area.height.saturating_sub(2) as usize;
    let mut wrapped = wrap_styled_lines(lines, inner_width);

    // Apply transcript selection highlight if present
    if let Some(ref sel) = state.transcript_selection {
        let sel_style = Style::default()
            .bg(palette.highlight_bg)
            .fg(palette.highlight_fg)
            .add_modifier(Modifier::BOLD);
        for (idx, line) in wrapped.iter_mut().enumerate() {
            let original = std::mem::replace(line, Line::default());
            *line = apply_selection_to_line(original, idx, sel, sel_style);
        }
    }

    let max_scroll = wrapped
        .len()
        .saturating_sub(inner_height)
        .min(u16::MAX as usize) as u16;
    let scroll_from_bottom = state.scroll_from_bottom.min(max_scroll);
    let scroll_y = max_scroll.saturating_sub(scroll_from_bottom);

    let title_base = tr(state.language, "transcript");
    let title = if state.selection_mode {
        format!(" {title_base} · [{}] ", tr(state.language, "selection_start"))
    } else if let Some(q) = &state.search_query {
        let count = if state.search_matches.is_empty() {
            "0/0".to_string()
        } else {
            format!("{}/{}", state.search_current + 1, state.search_matches.len())
        };
        format!(" {title_base} ('{q}' · {count} · n/N) ")
    } else if state.unseen_while_scrolled > 0 && scroll_from_bottom > 0 {
        format!(
            " {title_base} (↓ {} {} · End) ",
            state.unseen_while_scrolled,
            tr(state.language, "new_messages")
        )
    } else if scroll_from_bottom > 0 {
        format!(" {title_base} (+{scroll_from_bottom} ↑ · End) ")
    } else {
        format!(" {title_base} ")
    };

    let block = Block::default()
        .title(Span::styled(title, Style::default().fg(palette.accent)))
        .borders(Borders::ALL)
        .border_type(border_type)
        .border_style(Style::default().fg(palette.border))
        .style(Style::default().bg(palette.bg));

    let para = Paragraph::new(wrapped)
        .block(block)
        .scroll((scroll_y, 0));
    frame.render_widget(para, area);

    // Interactive scrollbar thumb on right border when scrollable
    if max_scroll > 0 && area.width >= 3 && inner_height > 0 {
        let track_len = inner_height as u16;
        let thumb_len = ((track_len as f64) * (track_len as f64 / (track_len as f64 + max_scroll as f64)))
            .round()
            .max(1.0) as u16;
        let thumb_top = ((scroll_y as f64 / max_scroll as f64) * (track_len.saturating_sub(thumb_len) as f64))
            .round() as u16;
        let scroll_x = area.x + area.width.saturating_sub(1);
        let thumb_char = if state.ascii_mode { "#" } else { "█" };
        let thumb_style = Style::default().fg(palette.accent);
        for row in 0..thumb_len {
            let sy = area.y + 1 + thumb_top + row;
            if sy < area.y + area.height.saturating_sub(1) {
                frame.render_widget(
                    Paragraph::new(Span::styled(thumb_char, thumb_style)),
                    Rect::new(scroll_x, sy, 1, 1),
                );
            }
        }
    }
}

fn build_transcript_lines<'a>(
    area: Rect,
    state: &'a AppState,
    palette: &ThemePalette,
) -> Vec<Line<'a>> {
    let mut lines: Vec<Line<'a>> = Vec::new();
    let search = state
        .search_query
        .as_deref()
        .map(str::to_ascii_lowercase);
    let compact = state.compact_density || area.width < COMPACT_WIDTH_BREAKPOINT;

    if state.session.messages().is_empty() && state.streaming_text.is_empty() {
        render_welcome(state, palette, &mut lines);
    }

    let rule_width = area.width.saturating_sub(4).clamp(16, 68) as usize;
    let user_bg = palette.user_bg;
    let rail = if state.ascii_mode { "|" } else { "│" };
    let user_bar = if state.ascii_mode { "| " } else { "▌ " };
    let branch = if state.ascii_mode { "|-" } else { "├─" };
    let corner = if state.ascii_mode { "`-" } else { "└─" };
    let dots = if state.ascii_mode { "..." } else { "⋯" };

    for (msg_idx, msg) in state.session.messages().iter().enumerate() {
        let time_str = msg.timestamp.format("%H:%M").to_string();
        let pin_badge = if msg.pinned {
            if state.ascii_mode { " [PIN]" } else { " ★" }
        } else {
            ""
        };
        let is_active_match = state
            .search_matches
            .get(state.search_current)
            .is_some_and(|&i| i == msg_idx);

        match msg.role {
            Role::User => {
                if msg_idx > 0 {
                    if !compact {
                        lines.push(Line::from(""));
                    }
                    let rule_char = if state.ascii_mode { "-" } else { "─" };
                    lines.push(Line::from(Span::styled(
                        format!("  {}", rule_char.repeat(rule_width)),
                        Style::default().fg(palette.border),
                    )));
                }
                let tag = if state.ascii_mode { "> you" } else { "▸ you" };
                lines.push(Line::from(vec![
                    Span::styled(
                        format!(" {tag} "),
                        Style::default()
                            .fg(palette.user_tag)
                            .bg(user_bg)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!(" {time_str}{pin_badge} "),
                        Style::default().fg(palette.muted).bg(user_bg),
                    ),
                ]));
                for raw in msg.content.lines() {
                    let mut spans = vec![
                        Span::styled(
                            format!("  {user_bar}"),
                            Style::default().fg(palette.user_tag).bg(user_bg),
                        ),
                        Span::styled(
                            raw.to_string(),
                            Style::default().fg(palette.fg).bg(user_bg),
                        ),
                    ];
                    if is_active_match {
                        spans.insert(0, Span::styled("►", Style::default().fg(palette.accent)));
                    }
                    lines.push(styled_search_spans(spans, search.as_deref(), palette));
                }
                if msg.content.is_empty() {
                    lines.push(Line::from(Span::styled(
                        format!("  {user_bar}"),
                        Style::default().fg(palette.user_tag).bg(user_bg),
                    )));
                }
                if !compact {
                    lines.push(Line::from(""));
                }
            }
            Role::Assistant => {
                let prev_is_assistant_or_tool = msg_idx > 0
                    && matches!(
                        state.session.messages()[msg_idx - 1].role,
                        Role::Assistant | Role::Tool
                    );
                let tag = if state.ascii_mode { "* jin" } else { "◈ jin" };
                if !prev_is_assistant_or_tool {
                    lines.push(Line::from(vec![
                        Span::styled(
                            format!(" {tag} "),
                            Style::default()
                                .fg(palette.assistant_tag)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(
                            format!(" {} · {time_str}{pin_badge}", state.model),
                            Style::default().fg(palette.muted),
                        ),
                    ]));
                } else {
                    lines.push(Line::from(vec![
                        Span::styled(
                            format!("  {branch} "),
                            Style::default().fg(palette.border),
                        ),
                        Span::styled(
                            format!("{tag} "),
                            Style::default()
                                .fg(palette.assistant_tag)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(
                            format!("{time_str}{pin_badge}"),
                            Style::default().fg(palette.muted),
                        ),
                    ]));
                }
                if let Some(thinking) = &msg.thinking {
                    let trimmed = thinking.trim();
                    if !trimmed.is_empty() {
                        if state.tools_expanded {
                            lines.push(Line::from(Span::styled(
                                format!("  {dots} thinking ({} chars)", trimmed.len()),
                                Style::default()
                                    .fg(palette.thinking)
                                    .add_modifier(Modifier::ITALIC | Modifier::BOLD),
                            )));
                            for tline in trimmed.lines() {
                                lines.push(Line::from(vec![
                                    Span::styled(
                                        format!("  {rail} "),
                                        Style::default().fg(palette.thinking),
                                    ),
                                    Span::styled(
                                        tline.to_string(),
                                        Style::default()
                                            .fg(palette.thinking)
                                            .add_modifier(Modifier::ITALIC),
                                    ),
                                ]));
                            }
                        } else {
                            let preview: String = trimmed
                                .lines()
                                .find(|l| !l.trim().is_empty())
                                .unwrap_or("")
                                .trim()
                                .chars()
                                .take(56)
                                .collect();
                            let suffix = if preview.is_empty() {
                                String::new()
                            } else {
                                format!(" — {preview}")
                            };
                            lines.push(Line::from(Span::styled(
                                format!(
                                    "  {dots} thinking ({} chars · Ctrl+O){suffix}",
                                    trimmed.len()
                                ),
                                Style::default()
                                    .fg(palette.thinking)
                                    .add_modifier(Modifier::ITALIC),
                            )));
                        }
                    }
                }
                if !msg.content.is_empty() {
                    render_markdown_block(&msg.content, search.as_deref(), palette, state.ascii_mode, &mut lines);
                }
                if !compact {
                    lines.push(Line::from(""));
                }
            }
            Role::Tool => {
                let name = msg.tool_name.as_deref().unwrap_or("tool");
                let ok = msg.tool_success.unwrap_or(true);
                let icon = if ok {
                    if state.ascii_mode { "OK" } else { "✓" }
                } else if state.ascii_mode {
                    "ERR"
                } else {
                    "✗"
                };
                let color = if ok { palette.tool_ok } else { palette.tool_err };
                let (arg_summary, dur_ms) = msg
                    .tool_call_id
                    .as_ref()
                    .and_then(|id| state.tool_summaries.get(id))
                    .map(|(a, d)| (a.as_str(), *d))
                    .unwrap_or(("", None));
                let dur_str = dur_ms
                    .map(|ms| format!(" {ms}ms"))
                    .unwrap_or_default();
                let ctx_str = if arg_summary.is_empty() {
                    String::new()
                } else {
                    format!(" · {arg_summary}")
                };
                let total_lines = msg.content.lines().count();
                lines.push(Line::from(vec![
                    Span::styled(
                        format!("  {branch} "),
                        Style::default().fg(palette.border),
                    ),
                    Span::styled(
                        format!("[{icon} {name}]{dur_str}"),
                        Style::default().fg(color).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        if state.tools_expanded {
                            ctx_str
                        } else {
                            let preview: String = msg
                                .content
                                .lines()
                                .next()
                                .unwrap_or("")
                                .chars()
                                .take(48)
                                .collect();
                            format!("{ctx_str}  {preview} ({total_lines}L · Ctrl+O)")
                        },
                        Style::default().fg(palette.muted),
                    ),
                ]));
                let inline_diffs = state.inline_diffs_for(msg_idx);
                if state.tools_expanded {
                    let max_lines = 200usize;
                    let is_diff = matches!(name, "edit" | "hashline_edit" | "multi_edit") || looks_like_diff(&msg.content);
                    let pipe = if state.ascii_mode { "  |   " } else { "  │   " };
                    for raw in msg.content.lines().take(max_lines) {
                        if is_diff {
                            let mut dl = style_diff_line(raw, palette);
                            dl.spans.insert(0, Span::styled(pipe, Style::default().fg(palette.border)));
                            lines.push(dl);
                        } else {
                            lines.push(Line::from(Span::styled(
                                format!("{pipe}{raw}"),
                                Style::default().fg(palette.muted),
                            )));
                        }
                    }
                    if total_lines > max_lines {
                        lines.push(Line::from(Span::styled(
                            format!("  {corner} … (+{} more lines)", total_lines - max_lines),
                            Style::default()
                                .fg(palette.muted)
                                .add_modifier(Modifier::ITALIC),
                        )));
                    }
                }
                for rec in inline_diffs {
                    let pipe = if state.ascii_mode { "  |   " } else { "  │   " };
                    lines.push(Line::from(vec![
                        Span::styled(format!("  {branch} "), Style::default().fg(palette.border)),
                        Span::styled(format!("{} ", rec.path), Style::default().fg(palette.fg).add_modifier(Modifier::BOLD)),
                        Span::styled(format!("+{}", rec.additions), Style::default().fg(palette.tool_ok).add_modifier(Modifier::BOLD)),
                        Span::styled(" ", Style::default()),
                        Span::styled(format!("-{}", rec.deletions), Style::default().fg(palette.tool_err).add_modifier(Modifier::BOLD)),
                    ]));
                    let preview_limit = if state.tools_expanded { 48 } else { 8 };
                    let diff_lines: Vec<&str> = rec.diff.lines().collect();
                    for raw in diff_lines.iter().take(preview_limit) {
                        let mut dl = style_diff_line(raw, palette);
                        dl.spans.insert(0, Span::styled(pipe, Style::default().fg(palette.border)));
                        lines.push(dl);
                    }
                    if diff_lines.len() > preview_limit {
                        lines.push(Line::from(Span::styled(
                            format!("{pipe}… ({} more diff lines · Ctrl+O)", diff_lines.len() - preview_limit),
                            Style::default().fg(palette.muted).add_modifier(Modifier::ITALIC),
                        )));
                    }
                }
            }
            Role::System => {
                if let Some(err_body) = msg.content.strip_prefix("Error:").or_else(|| msg.content.strip_prefix("error:")) {
                    let err_icon = if state.ascii_mode { "!" } else { "✗" };
                    lines.push(Line::from(vec![
                        Span::styled(
                            format!("  {err_icon} error "),
                            Style::default()
                                .fg(palette.tool_err)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(time_str, Style::default().fg(palette.muted)),
                    ]));
                    for eline in err_body.trim().lines() {
                        lines.push(Line::from(vec![
                            Span::styled(
                                format!("  {rail} "),
                                Style::default().fg(palette.tool_err),
                            ),
                            Span::styled(
                                eline.to_string(),
                                Style::default().fg(palette.fg),
                            ),
                        ]));
                    }
                    if !compact {
                        lines.push(Line::from(""));
                    }
                } else {
                    let bullet = if state.ascii_mode { "*" } else { "•" };
                    lines.push(Line::from(Span::styled(
                        format!("  {bullet} {}", msg.content),
                        Style::default()
                            .fg(palette.muted)
                            .add_modifier(Modifier::ITALIC),
                    )));
                }
            }
        }
    }

    let elapsed_secs = state
        .turn_started_at
        .map(|t| t.elapsed().as_secs_f64())
        .unwrap_or(0.0);

    if !state.streaming_thinking.is_empty() {
        let trimmed = state.streaming_thinking.trim();
        lines.push(Line::from(Span::styled(
            format!(
                "  {} thinking ({} chars · {elapsed_secs:.1}s)",
                state.spinner_glyph(),
                trimmed.len()
            ),
            Style::default()
                .fg(palette.thinking)
                .add_modifier(Modifier::ITALIC | Modifier::BOLD),
        )));
        let non_empty: Vec<&str> = trimmed
            .lines()
            .filter(|l| !l.trim().is_empty())
            .collect();
        let skip = non_empty.len().saturating_sub(4);
        for tline in non_empty.into_iter().skip(skip) {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  {rail} "),
                    Style::default().fg(palette.thinking),
                ),
                Span::styled(
                    tline.to_string(),
                    Style::default()
                        .fg(palette.thinking)
                        .add_modifier(Modifier::ITALIC),
                ),
            ]));
        }
    }
    if let Some(tool) = &state.running_tool {
        let elapsed = tool.started_at.elapsed().as_secs_f64();
        let preview = if tool.args.is_empty() {
            String::new()
        } else {
            format!(" · {}", tool.args)
        };
        lines.push(Line::from(Span::styled(
            format!(
                "  {branch} {} `{}` ({elapsed:.1}s){preview}",
                state.spinner_glyph(),
                tool.tool
            ),
            Style::default()
                .fg(palette.accent_alt)
                .add_modifier(Modifier::BOLD),
        )));
        for tline in &state.live_tool_tail {
            let trimmed: String = tline.chars().take(120).collect();
            let pipe = if state.ascii_mode { "|" } else { "│" };
            lines.push(Line::from(vec![
                Span::styled(format!("    {pipe} "), Style::default().fg(palette.border)),
                Span::styled(trimmed, Style::default().fg(palette.muted)),
            ]));
        }
    }
    if !state.streaming_text.is_empty() {
        let tag = if state.ascii_mode { "* jin" } else { "◈ jin" };
        lines.push(Line::from(vec![
            Span::styled(
                format!(" {tag} "),
                Style::default()
                    .fg(palette.assistant_tag)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(" {} · streaming ({} chars · {elapsed_secs:.1}s)", state.model, state.streaming_text.len()),
                Style::default().fg(palette.muted),
            ),
        ]));
        render_markdown_block(&state.streaming_text, search.as_deref(), palette, state.ascii_mode, &mut lines);
        let cursor = if state.ascii_mode { "_" } else { "▍" };
        if let Some(last) = lines.last_mut() {
            last.spans.push(Span::styled(
                cursor,
                Style::default()
                    .fg(palette.accent)
                    .add_modifier(Modifier::BOLD),
            ));
        } else {
            lines.push(Line::from(Span::styled(
                format!("  {cursor}"),
                Style::default().fg(palette.accent),
            )));
        }
    } else if state.is_busy && state.streaming_thinking.is_empty() && state.running_tool.is_none() {
        lines.push(Line::from(Span::styled(
            format!(
                "  {} waiting for {} ({elapsed_secs:.1}s)…",
                state.spinner_glyph(),
                state.model
            ),
            Style::default()
                .fg(palette.accent_alt)
                .add_modifier(Modifier::ITALIC),
        )));
    }

    lines
}

fn render_welcome<'a>(state: &AppState, palette: &ThemePalette, lines: &mut Vec<Line<'a>>) {
    let welcome_widgets = state.ext_widgets_for("welcome");
    if !state.ext_ui.hide_default_welcome {
        let brand = if state.ascii_mode { "*" } else { "◆" };
        let title_str = state
            .ext_ui
            .brand_title
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|b| format!("  {brand} {b}"))
            .unwrap_or_else(|| format!("  {brand} {}", tr(state.language, "welcome_title")));
        lines.push(Line::from(Span::styled(
            title_str,
            Style::default()
                .fg(palette.accent)
                .add_modifier(Modifier::BOLD),
        )));
        let sub_str = state
            .ext_ui
            .welcome_subtitle
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| tr(state.language, "welcome_hint"));
        lines.push(Line::from(Span::styled(
            format!("  {sub_str}"),
            Style::default().fg(palette.muted),
        )));
        lines.push(Line::from(""));

        let wd = state.session.workdir().display().to_string();
        let eco = state
            .project_ecosystem
            .as_deref()
            .unwrap_or("generic");
        let ctx_label = format_tokens_compact(state.context_limit);
        let free_tag = if state.is_free_model { tr(state.language, "free_tag") } else { "" };

        lines.push(Line::from(vec![
            Span::styled(tr(state.language, "welcome_dir"), Style::default().fg(palette.muted)),
            Span::styled(wd.clone(), Style::default().fg(palette.fg)),
            Span::styled(format!("  [{eco}]"), Style::default().fg(palette.thinking)),
        ]));
        if let Some(ref br) = state.git_branch {
            let dirty = if state.git_dirty_count > 0 {
                format!(" ({} {})", state.git_dirty_count, tr(state.language, "modified_word"))
            } else {
                tr(state.language, "clean_paren").into()
            };
            lines.push(Line::from(vec![
                Span::styled(tr(state.language, "welcome_git"), Style::default().fg(palette.muted)),
                Span::styled(br.clone(), Style::default().fg(palette.fg)),
                Span::styled(dirty, Style::default().fg(palette.muted)),
            ]));
        }
        lines.push(Line::from(vec![
            Span::styled(tr(state.language, "welcome_model"), Style::default().fg(palette.muted)),
            Span::styled(
                format!("{} / {}", state.provider, state.model),
                Style::default().fg(palette.accent_alt),
            ),
            Span::styled(
                format!(" · {ctx_label} ctx{free_tag}"),
                Style::default().fg(palette.muted),
            ),
        ]));
        if let Some(ref vcmd) = state.project_verifier_cmd {
            lines.push(Line::from(vec![
                Span::styled(tr(state.language, "welcome_verify"), Style::default().fg(palette.muted)),
                Span::styled(vcmd.clone(), Style::default().fg(palette.tool_ok)),
            ]));
        }
        if !state.has_api_key {
            lines.push(Line::from(""));
            let warn = if state.ascii_mode { "!" } else { "⚠" };
            lines.push(Line::from(Span::styled(
                format!("  {warn} {}", tr(state.language, "missing_key")),
                Style::default()
                    .fg(palette.tool_err)
                    .add_modifier(Modifier::BOLD),
            )));
        }

        let recent_here: Vec<_> = state
            .session_tree
            .iter()
            .filter(|s| s.workdir == wd && s.id != state.session.id.to_string())
            .take(4)
            .collect();
        if !recent_here.is_empty() {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                tr(state.language, "recent_sessions"),
                Style::default().fg(palette.accent).add_modifier(Modifier::BOLD),
            )));
            for (i, s) in recent_here.iter().enumerate() {
                let short_id: String = s.id.chars().take(8).collect();
                lines.push(Line::from(vec![
                    Span::styled(format!("  [{}] ", i + 1), Style::default().fg(palette.accent_alt)),
                    Span::styled(s.name.clone(), Style::default().fg(palette.fg)),
                    Span::styled(
                        format!(" · {short_id} ({} msgs)", s.message_count),
                        Style::default().fg(palette.muted),
                    ),
                ]));
            }
        }

        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            tr(state.language, "welcome_quick"),
            Style::default().fg(palette.muted),
        )));
    }

    for w in welcome_widgets {
        let fg = widget_accent_color(w.color_hex.as_deref(), palette.accent);
        lines.push(Line::from(""));
        if let Some(ref title) = w.title {
            lines.push(Line::from(Span::styled(
                format!("  {title}"),
                Style::default().fg(fg).add_modifier(Modifier::BOLD),
            )));
        }
        let body = state.render_widget_template(&w.template);
        for l in body.lines() {
            lines.push(Line::from(Span::styled(
                format!("  {l}"),
                Style::default().fg(palette.fg),
            )));
        }
    }
}

fn render_markdown_block<'a>(
    content: &'a str,
    search: Option<&str>,
    palette: &ThemePalette,
    ascii_mode: bool,
    out: &mut Vec<Line<'a>>,
) {
    let mut in_code = false;
    let mut code_lang = CodeLang::Plain;
    let mut line_num = 0usize;
    let show_line_nums = content.lines().count() > 8;

    for raw in content.lines() {
        let trimmed = raw.trim_start();
        if trimmed.starts_with("```") {
            in_code = !in_code;
            let tag = trimmed.trim_start_matches('`').trim();
            if in_code {
                code_lang = CodeLang::from_fence(tag);
                line_num = 0;
                let corner = if ascii_mode { "  +-" } else { "  ┌─" };
                let label = if tag.is_empty() {
                    format!("{corner} code")
                } else {
                    format!("{corner} {tag}")
                };
                out.push(Line::from(Span::styled(
                    label,
                    Style::default().fg(palette.muted),
                )));
            } else {
                let corner = if ascii_mode { "  +-" } else { "  └─" };
                out.push(Line::from(Span::styled(
                    corner.to_string(),
                    Style::default().fg(palette.muted),
                )));
            }
            continue;
        }
        if in_code {
            line_num += 1;
            let mut line = highlight_code_line_for_lang(raw, code_lang, palette);
            let pipe = if ascii_mode { "|" } else { "│" };
            let prefix = if show_line_nums {
                format!("  {pipe}{line_num:>3} ")
            } else {
                format!("  {pipe} ")
            };
            line.spans
                .insert(0, Span::styled(prefix, Style::default().fg(palette.muted)));
            out.push(line);
        } else {
            out.push(render_rich_markdown_line(raw, search, palette, ascii_mode));
        }
    }
}

fn render_sidebar(
    frame: &mut Frame,
    area: Rect,
    state: &AppState,
    palette: &ThemePalette,
    border_type: BorderType,
) {
    let block = Block::default()
        .title(Span::styled(
            format!(" {} ", tr(state.language, "inspector")),
            Style::default().fg(palette.accent),
        ))
        .borders(Borders::ALL)
        .border_type(border_type)
        .border_style(Style::default().fg(palette.border))
        .style(Style::default().bg(palette.panel_bg));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let sec = &state.sidebar_sections;
    let mut constraints = Vec::new();
    if sec.show_stats {
        constraints.push(Constraint::Length(6));
    }
    if sec.show_git && state.git_branch.is_some() {
        constraints.push(Constraint::Length(2));
    }
    if sec.show_context {
        constraints.push(Constraint::Length(5));
    }
    if sec.show_changed_files && !state.file_changes.is_empty() {
        constraints.push(Constraint::Length((state.file_changes.len().min(5) + 1) as u16));
    }
    if sec.show_todos && !state.todo_items.is_empty() {
        constraints.push(Constraint::Length((state.todo_items.len().min(6) + 2) as u16));
    }
    let sb_widgets = state.ext_widgets_for("sidebar");
    if sec.show_subagents {
        constraints.push(Constraint::Min(3));
    }
    if !sb_widgets.is_empty() {
        let h = (sb_widgets.len() as u16 * 2 + 1).min(8);
        constraints.push(Constraint::Length(h));
    }
    if constraints.is_empty() {
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(inner);
    let mut ci = 0usize;

    if sec.show_stats {
        let info = vec![
            Line::from(vec![
                Span::styled(tr(state.language, "lbl_theme"), Style::default().fg(palette.muted)),
                Span::styled(state.theme.as_str(), Style::default().fg(palette.accent)),
            ]),
            Line::from(vec![
                Span::styled(tr(state.language, "lbl_think"), Style::default().fg(palette.muted)),
                Span::styled(
                    state.thinking_level.to_string(),
                    Style::default().fg(palette.thinking),
                ),
            ]),
            Line::from(vec![
                Span::styled(tr(state.language, "lbl_tools"), Style::default().fg(palette.muted)),
                Span::styled(
                    format!("{} {}", state.active_tool_count, tr(state.language, "lbl_active")),
                    Style::default().fg(palette.fg),
                ),
            ]),
            Line::from(vec![
                Span::styled(tr(state.language, "lbl_msgs"), Style::default().fg(palette.muted)),
                Span::styled(
                    state.session.messages().len().to_string(),
                    Style::default().fg(palette.fg),
                ),
            ]),
            Line::from(vec![
                Span::styled(tr(state.language, "lbl_lang"), Style::default().fg(palette.muted)),
                Span::styled(state.language.as_str(), Style::default().fg(palette.fg)),
            ]),
        ];
        frame.render_widget(Paragraph::new(info), chunks[ci]);
        ci += 1;
    }

    if sec.show_git {
        if let Some(ref br) = state.git_branch {
            let icon = if state.ascii_mode { "git " } else { "⎇ " };
            let dirty = if state.git_dirty_count > 0 {
                format!(" ({} {})", state.git_dirty_count, tr(state.language, "mod_short"))
            } else {
                tr(state.language, "clean_paren").into()
            };
            frame.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled(icon, Style::default().fg(palette.thinking)),
                    Span::styled(br.as_str(), Style::default().fg(palette.fg)),
                    Span::styled(dirty, Style::default().fg(palette.muted)),
                ])),
                chunks[ci],
            );
            ci += 1;
        }
    }

    if sec.show_context {
        let tokens = state.active_context_tokens();
        let limit = state.context_limit.max(1);
        let ratio = (tokens as f64 / limit as f64).clamp(0.0, 1.0);
        let pct = (ratio * 100.0).round() as usize;
        let gauge_fg = if pct >= 85 {
            palette.tool_err
        } else if pct >= 60 {
            Color::Rgb(245, 179, 66)
        } else {
            palette.tool_ok
        };
        let label = format!(
            "{} / {} · {pct}%",
            format_tokens_compact(tokens),
            format_tokens_compact(limit)
        );
        let compact_at = format_tokens_compact(state.compaction_threshold);
        let ctx_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(3), Constraint::Length(1), Constraint::Length(1)])
            .split(chunks[ci]);
        let gauge = Gauge::default()
            .block(Block::default().title(Span::styled(
                format!("{} ({compact_at})", tr(state.language, "context")),
                Style::default().fg(palette.muted),
            )))
            .gauge_style(Style::default().fg(gauge_fg).bg(palette.bg))
            .ratio(ratio)
            .label(label);
        frame.render_widget(gauge, ctx_chunks[0]);

        let cost_spans = if state.is_free_model {
            let mut spans = Vec::new();
            if ctx_chunks[1].width >= 28 {
                spans.push(Span::styled(
                    format!("{}: ", tr(state.language, "cost")),
                    Style::default().fg(palette.muted),
                ));
            }
            spans.push(Span::styled(
                "$0.00",
                Style::default()
                    .fg(palette.tool_ok)
                    .add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::styled(
                format!(" · ~${:.2} {}", state.estimated_savings_usd, tr(state.language, "saved_word")),
                Style::default().fg(palette.accent_alt),
            ));
            spans
        } else {
            vec![
                Span::styled(
                    format!("{}: ", tr(state.language, "cost")),
                    Style::default().fg(palette.muted),
                ),
                Span::styled(
                    format!("${:.4}", state.estimated_cost_usd),
                    Style::default().fg(palette.accent_alt),
                ),
            ]
        };
        frame.render_widget(Paragraph::new(Line::from(cost_spans)), ctx_chunks[1]);

        let total_tools = state.tool_calls_ok + state.tool_calls_err;
        let meta_line = if total_tools > 0 {
            let rate = (state.tool_calls_ok as f64 / total_tools as f64) * 100.0;
            format!("{}: {rate:.0}% ({}/{total_tools})", tr(state.language, "tools_ok_lbl"), state.tool_calls_ok)
        } else {
            format!("ctx src: {}", state.context_source)
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(meta_line, Style::default().fg(palette.muted)))),
            ctx_chunks[2],
        );
        ci += 1;
    }

    if sec.show_changed_files && !state.file_changes.is_empty() && ci < chunks.len() {
        let mut flines = vec![Line::from(Span::styled(
            format!("{} ({})", tr(state.language, "changed_files"), state.file_changes.len()),
            Style::default()
                .fg(palette.accent)
                .add_modifier(Modifier::BOLD),
        ))];
        for fc in state.file_changes.iter().rev().take(5) {
            let name = fc.path.rsplit('/').next().unwrap_or(&fc.path);
            let short_name = short_model(name, 14);
            flines.push(Line::from(vec![
                Span::styled(format!(" {short_name:<14} "), Style::default().fg(palette.fg)),
                Span::styled(format!("+{}", fc.additions), Style::default().fg(palette.tool_ok)),
                Span::styled(" ", Style::default()),
                Span::styled(format!("-{}", fc.deletions), Style::default().fg(palette.tool_err)),
            ]));
        }
        frame.render_widget(Paragraph::new(flines), chunks[ci]);
        ci += 1;
    }

    if sec.show_todos && !state.todo_items.is_empty() {
        let done = state.todo_items.iter().filter(|t| t.status == "done").count();
        let mut tlines = vec![Line::from(Span::styled(
            format!("{} [{done}/{}]", tr(state.language, "tasks"), state.todo_items.len()),
            Style::default()
                .fg(palette.accent)
                .add_modifier(Modifier::BOLD),
        ))];
        for t in state.todo_items.iter().take(6) {
            let (glyph, color) = match t.status.as_str() {
                "done" => (if state.ascii_mode { "[x]" } else { "✓" }, palette.tool_ok),
                "in_progress" => (if state.ascii_mode { "[~]" } else { "●" }, palette.accent_alt),
                _ => (if state.ascii_mode { "[ ]" } else { "○" }, palette.muted),
            };
            tlines.push(Line::from(vec![
                Span::styled(format!(" {glyph} "), Style::default().fg(color)),
                Span::styled(t.title.clone(), Style::default().fg(palette.fg)),
            ]));
        }
        frame.render_widget(Paragraph::new(tlines), chunks[ci]);
        ci += 1;
    }

    if sec.show_subagents && ci < chunks.len() {
        let mut sub_lines = vec![Line::from(Span::styled(
            tr(state.language, "subagents"),
            Style::default()
                .fg(palette.muted)
                .add_modifier(Modifier::BOLD),
        ))];
        if state.subagent_statuses.is_empty() {
            sub_lines.push(Line::from(Span::styled(
                format!("  {}", tr(state.language, "none_active")),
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
        frame.render_widget(Paragraph::new(sub_lines), chunks[ci]);
        ci += 1;
    }

    if !sb_widgets.is_empty() && ci < chunks.len() {
        let mut wlines = Vec::new();
        for w in sb_widgets {
            let fg = widget_accent_color(w.color_hex.as_deref(), palette.accent_alt);
            if let Some(ref title) = w.title {
                wlines.push(Line::from(Span::styled(
                    title.clone(),
                    Style::default().fg(fg).add_modifier(Modifier::BOLD),
                )));
            }
            let body = state.render_widget_template(&w.template);
            for raw in body.lines().take(3) {
                wlines.push(Line::from(Span::styled(
                    format!(" {raw}"),
                    Style::default().fg(palette.fg),
                )));
            }
        }
        frame.render_widget(Paragraph::new(wlines).wrap(Wrap { trim: true }), chunks[ci]);
    }
}

/// Computes a clamped sliding viewport `(start, end)` so `selected` is always
/// visible within `visible_rows` items.
pub fn list_window(total: usize, selected: usize, visible_rows: usize) -> (usize, usize) {
    if total == 0 || visible_rows == 0 {
        return (0, 0);
    }
    let sel = selected.min(total.saturating_sub(1));
    let win = visible_rows.min(total);
    let start = if sel >= win {
        (sel + 1).saturating_sub(win)
    } else {
        0
    }
    .min(total.saturating_sub(win));
    (start, start + win)
}

fn title_with_pos(base: &str, total: usize, selected: usize, visible_rows: usize) -> String {
    if total == 0 {
        return format!(" {base} ");
    }
    let sel = selected.min(total.saturating_sub(1)) + 1;
    if total > visible_rows {
        let (start, end) = list_window(total, selected, visible_rows);
        let up = if start > 0 { "↑" } else { "" };
        let dn = if end < total { "↓" } else { "" };
        let arrows = if !up.is_empty() || !dn.is_empty() {
            format!(" {up}{dn}")
        } else {
            String::new()
        };
        format!(" {base} [{sel}/{total}{arrows}] ")
    } else {
        format!(" {base} [{sel}/{total}] ")
    }
}

fn render_suggestions(
    frame: &mut Frame,
    area: Rect,
    suggestions: &[(String, String)],
    selected: usize,
    lang: Lang,
    palette: &ThemePalette,
    border_type: BorderType,
) {
    let visible_rows = area.height.saturating_sub(2).max(1) as usize;
    let total = suggestions.len();
    let sel = selected.min(total.saturating_sub(1));
    let (start, end) = list_window(total, sel, visible_rows);
    let items: Vec<ListItem<'_>> = suggestions[start..end]
        .iter()
        .enumerate()
        .map(|(offset, (cmd, desc))| {
            let is_sel = start + offset == sel;
            let style = if is_sel {
                Style::default()
                    .fg(palette.bg)
                    .bg(palette.accent)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(palette.accent)
            };
            let desc_style = if is_sel {
                Style::default().fg(palette.bg).bg(palette.accent)
            } else {
                Style::default().fg(palette.muted)
            };
            let shown_desc = if cmd.starts_with('/') {
                tr_cmd_desc(lang, cmd, desc)
            } else {
                desc.as_str()
            };
            let cmd_w = if area.width >= 60 { 26 } else { 16 };
            ListItem::new(Line::from(vec![
                Span::styled(format!(" {cmd:<cmd_w$}"), style),
                Span::styled(format!("{shown_desc} "), desc_style),
            ]))
        })
        .collect();
    let title = title_with_pos(tr(lang, "commands_title"), total, sel, visible_rows);
    let list = List::new(items).block(
        Block::default()
            .title(Span::styled(title, Style::default().fg(palette.muted)))
            .borders(Borders::ALL)
            .border_type(border_type)
            .border_style(Style::default().fg(palette.border))
            .style(Style::default().bg(palette.panel_bg)),
    );
    frame.render_widget(list, area);
}

fn render_attachment_chips(
    frame: &mut Frame,
    area: Rect,
    state: &AppState,
    palette: &ThemePalette,
) {
    let mut spans = vec![Span::styled(" ", Style::default())];
    for a in &state.attachments {
        spans.push(Span::styled(
            format!(" {} ", a.chip_label(state.ascii_mode)),
            Style::default()
                .fg(palette.bg)
                .bg(palette.accent_alt)
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(" ", Style::default()));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_input(
    frame: &mut Frame,
    area: Rect,
    state: &AppState,
    palette: &ThemePalette,
    border_type: BorderType,
) {
    let is_compact = area.width < COMPACT_WIDTH_BREAKPOINT;
    let prompt_label = if state.is_busy {
        let phase = if state.live_phase.is_empty() {
            tr(state.language, "streaming")
        } else {
            &state.live_phase
        };
        let elapsed = state
            .turn_started_at
            .map(|t| format!(" {:.1}s", t.elapsed().as_secs_f64()))
            .unwrap_or_default();
        let tps = state
            .live_tok_per_sec()
            .map(|v| format!(" · {v:.0}t/s"))
            .unwrap_or_default();
        if is_compact {
            format!(" {} {phase}{elapsed} Esc=stop ", state.spinner_glyph())
        } else {
            format!(
                " {} {phase}{elapsed}{tps} · {} ",
                state.spinner_glyph(),
                tr(state.language, "input_busy_tail")
            )
        }
    } else if let Some(ref vcmd) = state.pending_verify_cmd {
        format!(
            " Prompt · [v] {} ({vcmd}) · {} ",
            tr(state.language, "verify_word"),
            tr(state.language, "input_verify_tail")
        )
    } else if is_compact {
        tr(state.language, "input_hint_compact").to_string()
    } else {
        tr(state.language, "input_hint_full").to_string()
    };
    let block = Block::default()
        .title(Span::styled(prompt_label, Style::default().fg(palette.muted)))
        .borders(Borders::ALL)
        .border_type(border_type)
        .border_style(Style::default().fg(palette.border_focused))
        .style(Style::default().bg(palette.panel_bg));

    let inner = block.inner(area);
    let prefix = if state.ascii_mode { "> " } else { "› " };

    if state.input.is_empty() {
        let placeholder = state
            .ext_ui
            .input_placeholder
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| tr(state.language, "input_placeholder"));
        let p_line = Line::from(vec![
            Span::styled(prefix, Style::default().fg(palette.accent)),
            Span::styled(
                placeholder,
                Style::default()
                    .fg(palette.muted)
                    .add_modifier(Modifier::ITALIC),
            ),
        ]);
        frame.render_widget(
            Paragraph::new(vec![p_line])
                .block(block)
                .style(Style::default().bg(palette.panel_bg)),
            area,
        );
    } else {
        let layout = state.input.wrap_layout(prefix, inner.width);
        let scroll_y = state.input_scroll_y as usize;
        let visible_count = inner.height as usize;
        let mut lines = Vec::new();
        for row in layout.rows.iter().skip(scroll_y).take(visible_count) {
            lines.push(Line::from(Span::styled(
                row.text.clone(),
                Style::default().fg(palette.fg),
            )));
        }
        frame.render_widget(
            Paragraph::new(lines)
                .block(block)
                .style(Style::default().bg(palette.panel_bg)),
            area,
        );
    }

    // Interactive quick touch buttons on the prompt border: [↵], [📋], [➤]
    if area.width >= 36 {
        let y = area.y;
        let x_send = area.x + area.width.saturating_sub(5);
        let x_paste = x_send.saturating_sub(4);
        let x_newline = x_paste.saturating_sub(4);
        let send_fg = if state.input.is_empty() {
            palette.muted
        } else {
            palette.accent
        };

        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled("[↵]", Style::default().fg(palette.muted)),
                Span::styled(" ", Style::default()),
                Span::styled("[📋]", Style::default().fg(palette.muted)),
                Span::styled(" ", Style::default()),
                Span::styled(
                    "[➤]",
                    Style::default().fg(send_fg).add_modifier(Modifier::BOLD),
                ),
            ])),
            Rect::new(x_newline, y, 12, 1),
        );
    }

    if state.modal == ActiveModal::None && inner.width > 2 && inner.height > 0 {
        let layout = state.input.wrap_layout(prefix, inner.width);
        let cur_row = layout.cursor_row;
        let cur_col = layout.cursor_col;
        let scroll_y = state.input_scroll_y as usize;
        if cur_row >= scroll_y && cur_row < scroll_y + inner.height as usize {
            let screen_x = inner.x + (cur_col as u16).min(inner.width.saturating_sub(1));
            let screen_y = inner.y + (cur_row - scroll_y) as u16;
            frame.set_cursor_position((screen_x, screen_y));
        }
    }
}

fn render_ext_footer(frame: &mut Frame, area: Rect, state: &AppState, palette: &ThemePalette) {
    let widgets = state.ext_widgets_for("footer");
    let mut spans: Vec<Span<'_>> = vec![Span::raw(" ")];
    for (idx, w) in widgets.iter().enumerate() {
        if idx > 0 {
            spans.push(Span::styled("  │  ", Style::default().fg(palette.border)));
        }
        let fg = widget_accent_color(w.color_hex.as_deref(), palette.accent);
        if let Some(ref title) = w.title {
            spans.push(Span::styled(
                format!("{title}: "),
                Style::default().fg(fg).add_modifier(Modifier::BOLD),
            ));
        }
        let rendered = state.render_widget_template(&w.template);
        let one_line = rendered.lines().next().unwrap_or("").trim().to_string();
        spans.push(Span::styled(one_line, Style::default().fg(palette.fg)));
    }
    frame.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(palette.panel_bg)),
        area,
    );
}

fn render_touch_bar(frame: &mut Frame, area: Rect, state: &AppState, palette: &ThemePalette) {
    let regions = compute_touch_regions_for_bar(area, state);
    let mut spans = Vec::new();
    let mut cur_x = area.x;
    for r in regions {
        if r.x0 > cur_x {
            spans.push(Span::styled(
                " ".repeat((r.x0 - cur_x) as usize),
                Style::default().bg(palette.panel_bg),
            ));
        }
        let tight = area.width < 44;
        let (lbl, custom_color): (&str, Option<&str>) = match r.action {
            TouchAction::StopOrPalette => (
                if state.is_busy {
                    if tight { "[Stp]" } else { tr(state.language, "tb_stop") }
                } else if tight {
                    "[Mnu]"
                } else {
                    tr(state.language, "tb_menu")
                },
                None,
            ),
            TouchAction::Tools => (if tight { "[Tls]" } else { tr(state.language, "tb_tools") }, None),
            TouchAction::Copy => (if tight { "[Cpy]" } else { tr(state.language, "tb_copy") }, None),
            TouchAction::Select => (
                if state.selection_mode {
                    if tight { "[S*]" } else { "[Sel*]" }
                } else {
                    "[Sel]"
                },
                None,
            ),
            TouchAction::Theme => (if tight { "[Thm]" } else { tr(state.language, "tb_theme") }, None),
            TouchAction::Latest => ("[v]", None),
            TouchAction::Custom(idx) => {
                if let Some(btn) = state.ext_touch_buttons.get(idx) {
                    (btn.label.as_str(), btn.color_hex.as_deref())
                } else {
                    ("", None)
                }
            }
        };
        let mut st = Style::default().bg(palette.panel_bg);
        if r.action == TouchAction::Select && state.selection_mode {
            st = st.bg(palette.highlight_bg).fg(palette.highlight_fg).add_modifier(Modifier::BOLD);
        } else {
            let fg = if custom_color.is_some() {
                widget_accent_color(custom_color, palette.accent_alt)
            } else if matches!(r.action, TouchAction::Custom(_)) {
                palette.accent_alt
            } else {
                palette.accent
            };
            st = st.fg(fg).add_modifier(Modifier::BOLD);
        }
        spans.push(Span::styled(lbl, st));
        cur_x = r.x1;
    }
    frame.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(palette.panel_bg)),
        area,
    );
}

fn render_active_modal(
    frame: &mut Frame,
    area: Rect,
    state: &AppState,
    palette: &ThemePalette,
    border_type: BorderType,
) {
    match state.modal {
        ActiveModal::None => {}
        ActiveModal::Help => render_help_modal(frame, area, state, palette, border_type),
        ActiveModal::Tree => render_tree_modal(frame, area, state, palette, border_type),
        ActiveModal::CommandPalette => render_palette_modal(frame, area, state, palette, border_type),
        ActiveModal::ReverseSearch => render_reverse_search_modal(frame, area, state, palette, border_type),
        ActiveModal::ProviderPicker => render_provider_modal(frame, area, state, palette, border_type),
        ActiveModal::ModelPicker => render_model_modal(frame, area, state, palette, border_type),
        ActiveModal::ThemePicker => render_theme_modal(frame, area, state, palette, border_type),
        ActiveModal::Login => render_login_modal(frame, area, state, palette, border_type),
        ActiveModal::AddProvider => render_add_provider_modal(frame, area, state, palette, border_type),
        ActiveModal::Diff => render_diff_modal(frame, area, state, palette, border_type),
        ActiveModal::Agents => render_agents_modal(frame, area, state, palette, border_type),
        ActiveModal::AgentProfiles => render_agent_profiles_modal(frame, area, state, palette, border_type),
        ActiveModal::AgentEditor => render_agent_editor_modal(frame, area, state, palette, border_type),
        ActiveModal::ToolsExt => render_tools_ext_modal(frame, area, state, palette, border_type),
        ActiveModal::ExtensionPanel => render_extension_panel_modal(frame, area, state, palette, border_type),
        ActiveModal::Templates => render_templates_modal(frame, area, state, palette, border_type),
        ActiveModal::CopyPicker => render_copy_modal(frame, area, state, palette, border_type),
        ActiveModal::Doctor => render_doctor_modal(frame, area, state, palette, border_type),
        ActiveModal::Pins => render_pins_modal(frame, area, state, palette, border_type),
        ActiveModal::Ask => render_ask_modal(frame, area, state, palette, border_type),
        ActiveModal::PlanApproval => render_plan_modal(frame, area, state, palette, border_type),
        ActiveModal::Approval => render_approval_modal(frame, area, state, palette, border_type),
        ActiveModal::Confirm => render_confirm_modal(frame, area, state, palette, border_type),
    }
}

fn render_extension_panel_modal(
    frame: &mut Frame,
    area: Rect,
    state: &AppState,
    p: &ThemePalette,
    bt: BorderType,
) {
    let popup = centered_rect(86, 76, area);
    frame.render_widget(Clear, popup);
    let hint = tr(state.language, "ext_panel_hint");
    let title = format!(" {} ({hint}) ", state.ext_panel_title);
    let widget = Paragraph::new(state.ext_panel_body.as_str())
        .wrap(Wrap { trim: false })
        .scroll((state.ext_panel_scroll, 0))
        .style(Style::default().fg(p.fg).bg(p.panel_bg))
        .block(modal_popup_block(state, title, p, bt));
    frame.render_widget(widget, popup);
}

fn widget_accent_color(hex: Option<&str>, fallback: Color) -> Color {
    hex.and_then(parse_hex_rgb).unwrap_or(fallback)
}

fn modal_key(modal: &ActiveModal) -> &'static str {
    match modal {
        ActiveModal::None => "none",
        ActiveModal::Help => "help",
        ActiveModal::Tree => "tree",
        ActiveModal::CommandPalette => "palette",
        ActiveModal::ReverseSearch => "reverse_search",
        ActiveModal::ProviderPicker => "provider",
        ActiveModal::ModelPicker => "model",
        ActiveModal::ThemePicker => "theme",
        ActiveModal::Login => "login",
        ActiveModal::AddProvider => "add_provider",
        ActiveModal::Diff => "diff",
        ActiveModal::Agents => "agents",
        ActiveModal::AgentProfiles => "agent",
        ActiveModal::AgentEditor => "agent_editor",
        ActiveModal::ToolsExt => "tools_ext",
        ActiveModal::ExtensionPanel => "ext_panel",
        ActiveModal::Templates => "templates",
        ActiveModal::CopyPicker => "copy",
        ActiveModal::Doctor => "doctor",
        ActiveModal::Pins => "pins",
        ActiveModal::Ask => "ask",
        ActiveModal::PlanApproval => "plan",
        ActiveModal::Approval => "approval",
        ActiveModal::Confirm => "confirm",
    }
}

fn popup_block<'a>(title: String, palette: &ThemePalette, border_type: BorderType) -> Block<'a> {
    Block::default()
        .title(Span::styled(title, Style::default().fg(palette.accent).add_modifier(Modifier::BOLD)))
        .borders(Borders::ALL)
        .border_type(border_type)
        .border_style(Style::default().fg(palette.border_focused))
        .style(Style::default().bg(palette.panel_bg).fg(palette.fg))
}

fn modal_popup_block<'a>(
    state: &AppState,
    default_title: String,
    palette: &ThemePalette,
    border_type: BorderType,
) -> Block<'a> {
    let key = modal_key(&state.modal);
    let title = state
        .ext_ui
        .modal_title_overrides
        .get(key)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| format!(" {s} "))
        .unwrap_or(default_title);
    let mut block = popup_block(title, palette, border_type);
    if let Some(ref banner) = state.ext_ui.modal_footer_banner {
        let trimmed = banner.trim();
        if !trimmed.is_empty() {
            let rendered = state.render_widget_template(trimmed);
            block = block.title_bottom(Line::from(Span::styled(
                format!(" {rendered} "),
                Style::default().fg(palette.muted),
            )));
        }
    }
    block
}

fn render_help_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(76, 74, area);
    frame.render_widget(Clear, popup);
    let kb = &state.keybindings;
    let l = state.language;
    let mut lines = vec![
        Line::from(Span::styled(tr(l, "shortcuts_heading"), Style::default().fg(p.accent).add_modifier(Modifier::BOLD))),
        Line::from(format!("  {:<10} {:<22} {:<10} {}", kb.quit, tr(l, "hk_quit"), kb.cancel, tr(l, "hk_cancel"))),
        Line::from(format!("  {:<10} {:<22} {:<10} {}", kb.palette, tr(l, "hk_palette"), kb.reverse_search, tr(l, "hk_reverse"))),
        Line::from(format!("  {:<10} {:<22} {:<10} {}", kb.toggle_sidebar, tr(l, "hk_sidebar"), kb.cycle_theme, tr(l, "hk_theme"))),
        Line::from(format!("  {:<10} {:<22} {:<10} {}", kb.toggle_focus, tr(l, "hk_focus"), kb.toggle_tools, tr(l, "hk_tools"))),
        Line::from(format!("  {:<10} {:<22} {:<10} {}", kb.copy_code, tr(l, "hk_copy"), kb.tree, tr(l, "hk_tree"))),
        Line::from(format!("  {:<10} {:<22} {:<10} {}", kb.diff, tr(l, "hk_diff"), kb.density, tr(l, "hk_density"))),
        Line::from(format!("  {:<10} {:<22} {:<10} {}", kb.jump_latest, tr(l, "hk_latest"), "n / N", tr(l, "hk_search"))),
        Line::from(""),
        Line::from(Span::styled(tr(l, "commands_heading"), Style::default().fg(p.accent).add_modifier(Modifier::BOLD))),
        Line::from("  /sessions · /new · /resume · /fork · /delete · /save · /tree · /rename"),
        Line::from("  /cd · /context · /checkpoints · /rollback · /mode · /run (!cmd) · /stats"),
        Line::from("  /memories · /review · /commit · /logs · /queue · /compact · /export"),
        Line::from("  /model · /provider · /login · /search · /retry · /undo · /diff · /agent · /agents"),
        Line::from("  /templates · /ext · /create extension · /mcp · /attach · /pin · /pins · /copy · /doctor"),
        Line::from("  /bansos · /lang · /density · /bell · /touchbar · /transparent · /ascii"),
    ];
    if !state.ext_keybindings.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "  Extension keybindings",
            Style::default().fg(p.accent_alt).add_modifier(Modifier::BOLD),
        )));
        for ek in &state.ext_keybindings {
            lines.push(Line::from(format!("  {:<10} {} ({})", ek.key, ek.command, ek.description)));
        }
    }
    if !state.ext_commands.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "  Extension commands",
            Style::default().fg(p.accent_alt).add_modifier(Modifier::BOLD),
        )));
        for ec in &state.ext_commands {
            lines.push(Line::from(format!("  {:<14} {}", ec.name, ec.description)));
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(tr(state.language, "close_hint"), Style::default().fg(p.muted))));
    frame.render_widget(
        Paragraph::new(lines)
            .block(modal_popup_block(state, format!(" {} ", tr(state.language, "help_title")), p, bt))
            .wrap(Wrap { trim: false }),
        popup,
    );
}

fn render_tree_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(82, 68, area);
    frame.render_widget(Clear, popup);
    let visible_rows = popup.height.saturating_sub(2).max(1) as usize;
    let entries = state.filtered_session_tree();
    let total = entries.len();
    let sel = state.tree_selected.min(total.saturating_sub(1));
    let l = state.language;
    let title = if let Some(ref name) = state.tree_renaming {
        format!(" {}: {name}_ ({}) ", tr(l, "tree_rename_lbl"), tr(l, "save_esc_cancel"))
    } else if state.tree_filtering {
        format!(" {}: {}_ ({}) ", tr(l, "tree_filter_lbl"), state.tree_filter, tr(l, "keep_esc_clear"))
    } else if state.tree_confirm_delete {
        tr(l, "tree_delete_confirm").to_string()
    } else {
        let base = if state.tree_filter.is_empty() {
            tr(l, "tree_title").to_string()
        } else {
            format!(
                "{} [{}: {}]",
                tr(l, "tree_title"),
                tr(l, "tree_filter_tag"),
                state.tree_filter
            )
        };
        title_with_pos(&base, total, sel, visible_rows)
    };
    let active_id = state.session.id.to_string();
    let items: Vec<ListItem<'_>> = if total == 0 {
        vec![ListItem::new(Span::styled(
            format!("  {}", tr(state.language, "no_sessions")),
            Style::default().fg(p.muted),
        ))]
    } else {
        let (start, end) = list_window(total, sel, visible_rows);
        entries[start..end]
            .iter()
            .enumerate()
            .map(|(offset, s)| {
                let i = start + offset;
                let is_active = s.id == active_id;
                let prefix = if is_active {
                    if state.ascii_mode { "> " } else { "▶ " }
                } else if s.parent_id.is_some() {
                    if state.ascii_mode { "  +- " } else { "  └─ " }
                } else if state.ascii_mode {
                    "* "
                } else {
                    "● "
                };
                let style = if i == sel {
                    Style::default().fg(p.bg).bg(p.accent).add_modifier(Modifier::BOLD)
                } else if is_active {
                    Style::default().fg(p.accent).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(p.fg)
                };
                let short_id: String = s.id.chars().take(8).collect();
                ListItem::new(Span::styled(
                    format!("{prefix}{} [{short_id}] ({} msgs · {})", s.name, s.message_count, s.workdir),
                    style,
                ))
            })
            .collect()
    };
    frame.render_widget(List::new(items).block(modal_popup_block(state, title, p, bt)), popup);
}

fn render_palette_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(72, 66, area);
    frame.render_widget(Clear, popup);
    let filtered = state.filtered_palette();
    let visible_rows = popup.height.saturating_sub(3).max(1) as usize;
    let total = filtered.len();
    let sel = state.modal_selected.min(total.saturating_sub(1));
    let (start, end) = list_window(total, sel, visible_rows);
    let mut items = vec![ListItem::new(Line::from(vec![
        Span::styled(" > ", Style::default().fg(p.accent).add_modifier(Modifier::BOLD)),
        Span::styled(format!("{}_", state.modal_query), Style::default().fg(p.fg)),
    ]))];
    for (offset, (cmd, desc)) in filtered[start..end].iter().enumerate() {
        let style = if start + offset == sel {
            Style::default().fg(p.bg).bg(p.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(p.fg)
        };
        let shown = tr_cmd_desc(state.language, cmd, desc);
        items.push(ListItem::new(Span::styled(format!("  {cmd:<14} {shown}"), style)));
    }
    let title = title_with_pos(tr(state.language, "palette_title"), total, sel, visible_rows);
    frame.render_widget(
        List::new(items).block(modal_popup_block(state, title, p, bt)),
        popup,
    );
}

fn render_reverse_search_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(72, 60, area);
    frame.render_widget(Clear, popup);
    let hits = state.filtered_reverse_history();
    let visible_rows = popup.height.saturating_sub(3).max(1) as usize;
    let total = hits.len();
    let sel = state.modal_selected.min(total.saturating_sub(1));
    let (start, end) = list_window(total, sel, visible_rows);
    let mut items = vec![ListItem::new(Line::from(vec![
        Span::styled(tr(state.language, "reverse_prompt"), Style::default().fg(p.accent_alt)),
        Span::styled(format!("{}_", state.modal_query), Style::default().fg(p.fg)),
    ]))];
    for (offset, h) in hits[start..end].iter().enumerate() {
        let style = if start + offset == sel {
            Style::default().fg(p.bg).bg(p.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(p.fg)
        };
        items.push(ListItem::new(Span::styled(format!("  {h}"), style)));
    }
    let title = title_with_pos(tr(state.language, "history_title"), total, sel, visible_rows);
    frame.render_widget(
        List::new(items).block(modal_popup_block(state, title, p, bt)),
        popup,
    );
}

fn render_provider_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(82, 72, area);
    frame.render_widget(Clear, popup);
    let q = state.modal_query.to_ascii_lowercase();
    let list: Vec<_> = state
        .available_providers
        .iter()
        .filter(|(id, name, _)| {
            q.is_empty()
                || id.to_ascii_lowercase().contains(&q)
                || name.to_ascii_lowercase().contains(&q)
        })
        .collect();
    let visible_rows = popup.height.saturating_sub(3).max(1) as usize;
    let total = list.len();
    let sel = state.modal_selected.min(total.saturating_sub(1));
    let (start, end) = list_window(total, sel, visible_rows);
    let l = state.language;
    let mut items = vec![ListItem::new(Span::styled(
        format!(" {}: {}_", tr(l, "filter_label"), state.modal_query),
        Style::default().fg(p.accent_alt),
    ))];
    for (offset, (id, name, model)) in list[start..end].iter().enumerate() {
        let is_selected = start + offset == sel;
        let row_style = if is_selected {
            Style::default().fg(p.bg).bg(p.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(p.fg)
        };
        let active = if *id == state.provider { "*" } else { " " };
        let configured = state.configured_providers.contains(id);
        let key_badge = if configured {
            if state.ascii_mode { "[ok] " } else { "[✓]  " }
        } else {
            "[key]"
        };
        let key_style = if is_selected {
            row_style
        } else if configured {
            Style::default().fg(p.tool_ok)
        } else {
            Style::default().fg(p.thinking)
        };
        let custom_tag = if state.custom_provider_ids.contains(id) {
            tr(l, "custom_tag")
        } else {
            ""
        };
        let count_note = match state.discovered_models.get(id).map(|v| v.len()) {
            Some(n) if n > 1 => format!(" ({n} {})", tr(l, "models_word")),
            _ => format!(" ({model})"),
        };
        items.push(ListItem::new(Line::from(vec![
            Span::styled(format!(" {active} "), row_style),
            Span::styled(key_badge, key_style),
            Span::styled(format!(" {id:<16} {name:<22}{custom_tag}{count_note}"), row_style),
        ])));
    }
    let title = title_with_pos(
        tr(l, "provider_title"),
        total,
        sel,
        visible_rows,
    );
    frame.render_widget(
        List::new(items).block(modal_popup_block(state, title, p, bt)),
        popup,
    );
}

fn render_model_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(86, 70, area);
    frame.render_widget(Clear, popup);
    let list = state.filtered_models();
    let visible_rows = popup.height.saturating_sub(3).max(1) as usize;
    let total = list.len();
    let sel = state.modal_selected.min(total.saturating_sub(1));
    let (start, end) = list_window(total, sel, visible_rows);
    let mut cfg = JinConfig::default();
    cfg.model_context_cache = state.model_context_cache.clone();
    let l = state.language;
    let scope_lbl = match state.model_picker_provider.as_deref() {
        Some(pid) => format!("{} [{pid} · {}]: {}_", tr(l, "filter_label"), tr(l, "model_tab_all"), state.modal_query),
        None => format!("{}: {}_", tr(l, "model_filter_all"), state.modal_query),
    };
    let loading_lbl = match state.fetching_models_for.as_deref() {
        Some(pid) => format!("  {} {pid}…", tr(l, "loading_word")),
        None => String::new(),
    };
    let mut items = vec![ListItem::new(Line::from(vec![
        Span::styled(format!(" {scope_lbl}"), Style::default().fg(p.accent_alt)),
        Span::styled(loading_lbl, Style::default().fg(p.thinking)),
    ]))];
    for (offset, (id, _, m)) in list[start..end].iter().enumerate() {
        let is_active = *id == state.provider && *m == state.model;
        let info = cfg.resolve_model_context(id, m);
        let ctx_s = format_tokens_compact(info.context_window);
        let mut badges = String::new();
        if info.supports_thinking {
            badges.push_str(" [think]");
        }
        if info.supports_vision {
            badges.push_str(" [vis]");
        }
        if info.is_free {
            badges.push_str(tr(l, "free_tag"));
        }
        let star = if is_active {
            if state.ascii_mode { "*" } else { "★" }
        } else {
            " "
        };
        let style = if start + offset == sel {
            Style::default().fg(p.bg).bg(p.accent).add_modifier(Modifier::BOLD)
        } else if is_active {
            Style::default().fg(p.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(p.fg)
        };
        items.push(ListItem::new(Span::styled(
            format!(" {star} {m:<32} {ctx_s:>5} [{id}]{badges}"),
            style,
        )));
    }
    let title = title_with_pos(
        tr(l, "model_title"),
        total,
        sel,
        visible_rows,
    );
    frame.render_widget(
        List::new(items).block(modal_popup_block(state, title, p, bt)),
        popup,
    );
}

fn render_theme_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(82, 74, area);
    frame.render_widget(Clear, popup);
    let themes = state.filtered_theme_entries();
    let visible_rows = popup.height.saturating_sub(3).max(1) as usize;
    let total = themes.len();
    let sel = state.modal_selected.min(total.saturating_sub(1));
    let (start, end) = list_window(total, sel, visible_rows);
    let l = state.language;
    let mut items = vec![ListItem::new(Span::styled(
        format!(" {} ({}): {}_", tr(l, "theme_filter"), total, state.modal_query),
        Style::default().fg(p.accent_alt),
    ))];
    let narrow = popup.width < 56;
    let saved_custom_name = state
        .custom_theme_before_preview
        .as_ref()
        .map(|(n, _)| n.as_str())
        .or_else(|| {
            if state.theme_before_preview.is_none() {
                state.custom_theme_name.as_deref()
            } else {
                None
            }
        });
    for (offset, entry) in themes[start..end].iter().enumerate() {
        let is_selected = start + offset == sel;
        let is_saved = match entry {
            crate::state::ThemeEntry::Builtin(kind) => {
                saved_custom_name.is_none()
                    && state.theme_before_preview.unwrap_or(state.theme) == *kind
            }
            crate::state::ThemeEntry::Extension(ext) => saved_custom_name
                .map(|n| n.eq_ignore_ascii_case(&ext.name))
                .unwrap_or(false),
        };
        let star = if is_saved {
            if state.ascii_mode { "*" } else { "★" }
        } else {
            " "
        };
        let (pal, name, mode_tag, desc_text) = match entry {
            crate::state::ThemeEntry::Builtin(kind) => {
                let pal = kind.resolved_palette(false, state.term_caps.truecolor);
                let mode = if kind.is_light() {
                    tr(l, "mode_light")
                } else {
                    tr(l, "mode_dark")
                };
                (pal, kind.as_str().to_string(), format!("[{mode}]"), kind.description().to_string())
            }
            crate::state::ThemeEntry::Extension(ext) => {
                let mode = if ext.is_light {
                    tr(l, "mode_light")
                } else {
                    tr(l, "mode_dark")
                };
                let desc = if ext.description.trim().is_empty() {
                    format!("Extension: {}", ext.ext_name)
                } else {
                    ext.description.clone()
                };
                (ext.palette, ext.name.clone(), format!("[{mode}] [ext]"), desc)
            }
        };
        let swatch_ch = if state.ascii_mode { "#" } else { "■" };
        let row_style = if is_selected {
            Style::default().fg(p.bg).bg(p.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(p.fg)
        };
        let mut spans = vec![
            Span::styled(format!(" {star} "), row_style),
            Span::styled(swatch_ch, Style::default().fg(pal.bg).bg(pal.panel_bg)),
            Span::styled(swatch_ch, Style::default().fg(pal.accent)),
            Span::styled(swatch_ch, Style::default().fg(pal.accent_alt)),
            Span::styled(swatch_ch, Style::default().fg(pal.thinking)),
            Span::styled(format!(" {:<16}", name), row_style),
        ];
        if !narrow {
            spans.push(Span::styled(
                format!(" {mode_tag}  {desc_text}"),
                if is_selected {
                    row_style
                } else {
                    Style::default().fg(p.muted)
                },
            ));
        }
        items.push(ListItem::new(Line::from(spans)));
    }
    let title = title_with_pos(
        tr(l, "theme_title"),
        total,
        sel,
        visible_rows,
    );
    frame.render_widget(
        List::new(items).block(modal_popup_block(state, title, p, bt)),
        popup,
    );
}

fn render_login_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(68, 40, area);
    frame.render_widget(Clear, popup);
    let l = state.language;
    let masked = "*".repeat(state.login_buffer.chars().count());
    let mut lines = vec![
        Line::from(vec![
            Span::styled(tr(l, "login_provider"), Style::default().fg(p.muted)),
            Span::styled(
                state.login_provider.clone(),
                Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
            ),
        ]),
    ];
    if !state.provider_key_env_hint.is_empty() {
        lines.push(Line::from(Span::styled(
            format!("{}: {}", tr(l, "login_env"), state.provider_key_env_hint),
            Style::default().fg(p.muted),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("  API key : ", Style::default().fg(p.accent_alt)),
        Span::styled(format!("{masked}_"), Style::default().fg(p.fg)),
    ]));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        tr(l, "login_note1"),
        Style::default().fg(p.muted),
    )));
    lines.push(Line::from(Span::styled(
        tr(l, "login_note2"),
        Style::default().fg(p.muted),
    )));
    frame.render_widget(
        Paragraph::new(lines)
            .block(modal_popup_block(state, tr(l, "login_title").into(), p, bt))
            .wrap(Wrap { trim: false }),
        popup,
    );
}

fn render_add_provider_modal(
    frame: &mut Frame,
    area: Rect,
    state: &AppState,
    p: &ThemePalette,
    bt: BorderType,
) {
    let popup = centered_rect(76, 80, area);
    frame.render_widget(Clear, popup);
    let f = &state.add_provider_form;
    let masked_key = "*".repeat(f.api_key.chars().count());
    let proto_val = format!("< {} >", f.protocol_label());

    let l = state.language;
    let fields: [(&str, String, &str); 6] = [
        ("ID", f.id.clone(), "my-gateway"),
        (tr(l, "fld_name"), f.display_name.clone(), "My Custom Provider"),
        (tr(l, "fld_protocol"), proto_val, ""),
        (tr(l, "fld_base_url"), f.base_url.clone(), "https://api.example.com/v1"),
        (tr(l, "fld_default_model"), f.default_model.clone(), "auto from /models (optional)"),
        ("API key", masked_key, tr(l, "fld_api_key_ph")),
    ];

    let mut lines = vec![Line::from(Span::styled(
        tr(l, "add_provider_desc"),
        Style::default().fg(p.muted),
    ))];
    lines.push(Line::from(""));

    for (idx, (label, val, placeholder)) in fields.iter().enumerate() {
        let focused = f.active_field == idx;
        let marker = if focused { "▸ " } else { "  " };
        let label_style = if focused {
            Style::default().fg(p.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(p.muted)
        };
        let display_val = if idx == 2 {
            val.clone()
        } else if val.is_empty() && !focused {
            placeholder.to_string()
        } else if focused {
            format!("{val}_")
        } else {
            val.clone()
        };
        let val_style = if focused {
            Style::default().fg(p.fg).add_modifier(Modifier::BOLD)
        } else if val.is_empty() {
            Style::default().fg(p.muted)
        } else {
            Style::default().fg(p.fg)
        };
        lines.push(Line::from(vec![
            Span::styled(format!(" {marker}{label:<14}: "), label_style),
            Span::styled(display_val, val_style),
        ]));
    }

    if let Some(ref err) = f.error {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("  ! {err}"),
            Style::default().fg(p.tool_err).add_modifier(Modifier::BOLD),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        tr(l, "add_provider_hint"),
        Style::default().fg(p.muted),
    )));
    frame.render_widget(
        Paragraph::new(lines)
            .block(modal_popup_block(state, tr(l, "add_provider_title").into(), p, bt))
            .wrap(Wrap { trim: false }),
        popup,
    );
}

fn render_diff_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(90, 82, area);
    frame.render_widget(Clear, popup);
    let l = state.language;
    let conflict_badge = if state.diff_conflicts.is_empty() {
        String::new()
    } else {
        format!(" · {} {}", state.diff_conflicts.len(), tr(l, "conflict_word"))
    };
    let title = if popup.width < 54 {
        format!(" Diff{conflict_badge} · [r]ev [m]erge Esc ")
    } else {
        format!(" {}{conflict_badge} ({}) ", tr(l, "diff_title"), tr(l, "diff_hint"))
    };

    if state.diff_files.is_empty() && state.diff_conflicts.is_empty() {
        let lines: Vec<Line<'_>> = if state.git_diff_text.trim().is_empty() {
            vec![Line::from(Span::styled(
                format!("  {}", tr(state.language, "empty_diff")),
                Style::default().fg(p.muted),
            ))]
        } else {
            state.git_diff_text.lines().map(|l| style_diff_line(l, p)).collect()
        };
        frame.render_widget(
            Paragraph::new(lines)
                .scroll((state.diff_scroll, 0))
                .block(modal_popup_block(state, title, p, bt)),
            popup,
        );
        return;
    }

    let block = modal_popup_block(state, title, p, bt);
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let (list_area, body_area) = if inner.width >= 68 {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
            .split(inner);
        (cols[0], cols[1])
    } else {
        let file_rows = (state.diff_files.len().max(1) as u16 + 2).min(inner.height / 2).max(3);
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(file_rows), Constraint::Min(3)])
            .split(inner);
        (rows[0], rows[1])
    };

    let sel = state.diff_selected_file.min(state.diff_files.len().saturating_sub(1));
    let mut file_items: Vec<ListItem<'_>> = Vec::new();
    for (idx, (path, _)) in state.diff_files.iter().enumerate() {
        let has_conflict = state.diff_conflicts.iter().any(|c| c == path);
        let prefix = if has_conflict { "! " } else { "M " };
        let style = if idx == sel {
            Style::default().fg(p.bg).bg(p.accent).add_modifier(Modifier::BOLD)
        } else if has_conflict {
            Style::default().fg(p.tool_err)
        } else {
            Style::default().fg(p.fg)
        };
        file_items.push(ListItem::new(Span::styled(format!(" {prefix}{path}"), style)));
    }
    for c in &state.diff_conflicts {
        if !state.diff_files.iter().any(|(p, _)| p == c) {
            file_items.push(ListItem::new(Span::styled(
                format!(" ! {c}"),
                Style::default().fg(p.tool_err),
            )));
        }
    }
    frame.render_widget(
        List::new(file_items).block(
            Block::default()
                .borders(Borders::RIGHT)
                .border_style(Style::default().fg(p.border)),
        ),
        list_area,
    );

    let body_text = state
        .diff_files
        .get(sel)
        .map(|(_, chunk)| chunk.as_str())
        .unwrap_or(&state.git_diff_text);
    let body_lines: Vec<Line<'_>> = if body_text.trim().is_empty() {
        vec![Line::from(Span::styled(
            tr(state.language, "diff_conflicts_hint"),
            Style::default().fg(p.accent_alt),
        ))]
    } else {
        body_text.lines().map(|l| style_diff_line(l, p)).collect()
    };
    frame.render_widget(
        Paragraph::new(body_lines).scroll((state.diff_scroll, 0)),
        body_area,
    );
}

fn render_agents_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(80, 68, area);
    frame.render_widget(Clear, popup);
    let total = state.subagent_records.len();
    let sel = state.modal_selected.min(total.saturating_sub(1));
    let title = if state.agent_steer_input.is_some() {
        tr(state.language, "agents_steer_title").to_string()
    } else {
        title_with_pos(
            tr(state.language, "agents_title"),
            total,
            sel,
            popup.height.saturating_sub(2).max(1) as usize,
        )
    };
    let block = modal_popup_block(state, title, p, bt);
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let steer_h = if state.agent_steer_input.is_some() { 3 } else { 0 };
    let detail_h = if state.agent_detail_open && total > 0 && inner.height > 10 {
        inner.height / 2
    } else {
        0
    };
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(3),
            Constraint::Length(detail_h),
            Constraint::Length(steer_h),
        ])
        .split(inner);

    let visible_rows = chunks[0].height.max(1) as usize;
    let items: Vec<ListItem<'_>> = if total == 0 {
        vec![ListItem::new(Span::styled(
            format!("  {}", tr(state.language, "none_active")),
            Style::default().fg(p.muted),
        ))]
    } else {
        let (start, end) = list_window(total, sel, visible_rows);
        state.subagent_records[start..end]
            .iter()
            .enumerate()
            .map(|(offset, s)| {
                let style = if start + offset == sel {
                    Style::default().fg(p.bg).bg(p.accent).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(p.fg)
                };
                let preview: String = s.detail.lines().next().unwrap_or("").chars().take(60).collect();
                ListItem::new(Span::styled(
                    format!("  [{}] {} — {}", s.status, s.name, preview),
                    style,
                ))
            })
            .collect()
    };
    frame.render_widget(List::new(items), chunks[0]);

    if detail_h > 0 {
        if let Some(rec) = state.subagent_records.get(sel) {
            let detail_text = if rec.detail.trim().is_empty() {
                tr(state.language, "agents_no_output").to_string()
            } else {
                rec.detail.clone()
            };
            frame.render_widget(
                Paragraph::new(detail_text)
                    .style(Style::default().fg(p.fg))
                    .wrap(Wrap { trim: false })
                    .block(
                        Block::default()
                            .title(Span::styled(
                                format!(" {} {} ", rec.name, tr(state.language, "agents_output_word")),
                                Style::default().fg(p.accent_alt),
                            ))
                            .borders(Borders::TOP)
                            .border_style(Style::default().fg(p.border)),
                    ),
                chunks[1],
            );
        }
    }

    if let Some(ref buf) = state.agent_steer_input {
        frame.render_widget(
            Paragraph::new(format!("{}{buf}_", tr(state.language, "agents_steer_prompt")))
                .style(Style::default().fg(p.accent))
                .block(
                    Block::default()
                        .borders(Borders::TOP)
                        .border_style(Style::default().fg(p.border)),
                ),
            chunks[2],
        );
    }
}

fn render_agent_profiles_modal(
    frame: &mut Frame,
    area: Rect,
    state: &AppState,
    p: &ThemePalette,
    bt: BorderType,
) {
    let popup = centered_rect(84, 76, area);
    frame.render_widget(Clear, popup);
    let rows = state.agent_profile_rows();
    let total = rows.len();
    let sel = state.modal_selected.min(total.saturating_sub(1));
    let l = state.language;
    let title = title_with_pos(
        tr(l, "agent_profiles_title"),
        total,
        sel,
        popup.height.saturating_sub(6).max(1) as usize,
    );
    let block = modal_popup_block(state, title, p, bt);
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let preview_h = if total > 0 && inner.height >= 12 { 5 } else { 0 };
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(3), Constraint::Length(preview_h)])
        .split(inner);

    let visible_rows = chunks[0].height.max(1) as usize;
    let items: Vec<ListItem<'_>> = if rows.is_empty() {
        vec![
            ListItem::new(Span::styled(
                tr(l, "no_custom_agents_l1"),
                Style::default().fg(p.muted),
            )),
            ListItem::new(Span::styled(
                tr(l, "no_custom_agents_l2"),
                Style::default().fg(p.accent_alt),
            )),
        ]
    } else {
        let (start, end) = list_window(total, sel, visible_rows);
        rows[start..end]
            .iter()
            .enumerate()
            .map(|(offset, (_, label, desc, is_active))| {
                let is_selected = start + offset == sel;
                let star = if *is_active {
                    if state.ascii_mode { "*" } else { "★" }
                } else {
                    " "
                };
                let style = if is_selected {
                    Style::default().fg(p.bg).bg(p.accent).add_modifier(Modifier::BOLD)
                } else if *is_active {
                    Style::default().fg(p.tool_ok).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(p.fg)
                };
                let desc_style = if is_selected {
                    style
                } else {
                    Style::default().fg(p.muted)
                };
                ListItem::new(Line::from(vec![
                    Span::styled(format!(" {star} {label} "), style),
                    Span::styled(format!("— {desc}"), desc_style),
                ]))
            })
            .collect()
    };
    frame.render_widget(List::new(items), chunks[0]);

    if preview_h > 0 {
        let (preview_title, prompt_text) = match rows.get(sel).map(|r| r.0) {
            Some(crate::state::AgentProfileRowKind::Agent(ai)) => {
                if let Some(a) = state.agent_profiles.get(ai) {
                    (format!(" {} · {} ", a.id, tr(l, "prompt_preview").trim()), a.system_prompt.clone())
                } else {
                    (tr(l, "prompt_preview").into(), String::new())
                }
            }
            Some(crate::state::AgentProfileRowKind::Subagent(ai, si)) => {
                if let Some(s) = state.agent_profiles.get(ai).and_then(|a| a.subagents.get(si)) {
                    (format!(" {} · {} ", s.id, tr(l, "prompt_preview").trim()), s.system_prompt.clone())
                } else {
                    (tr(l, "prompt_preview").into(), String::new())
                }
            }
            None => (tr(l, "prompt_preview").into(), String::new()),
        };
        let shown = if prompt_text.trim().is_empty() {
            tr(l, "empty_prompt_hint").to_string()
        } else {
            prompt_text
        };
        frame.render_widget(
            Paragraph::new(shown)
                .style(Style::default().fg(p.fg))
                .wrap(Wrap { trim: false })
                .block(
                    Block::default()
                        .title(Span::styled(preview_title, Style::default().fg(p.accent_alt)))
                        .borders(Borders::TOP)
                        .border_style(Style::default().fg(p.border)),
                ),
            chunks[1],
        );
    }
}

fn render_agent_editor_modal(
    frame: &mut Frame,
    area: Rect,
    state: &AppState,
    p: &ThemePalette,
    bt: BorderType,
) {
    let popup = centered_rect(86, 86, area);
    frame.render_widget(Clear, popup);
    let l = state.language;
    let Some(ref ed) = state.agent_editor else {
        frame.render_widget(
            Paragraph::new(tr(l, "agent_editor_none"))
                .block(modal_popup_block(state, tr(l, "agent_editor_title_fallback").into(), p, bt)),
            popup,
        );
        return;
    };

    let heading = if ed.is_subagent {
        let parent = ed.parent_agent_id.as_deref().unwrap_or("?");
        if ed.editing_original_id.is_some() {
            format!(" {} ({} '{parent}') ", tr(l, "edit_subagent_heading"), tr(l, "under_word"))
        } else {
            format!(" {} ({} '{parent}') ", tr(l, "new_subagent_heading"), tr(l, "under_word"))
        }
    } else if ed.editing_original_id.is_some() {
        tr(l, "edit_agent_heading").to_string()
    } else {
        tr(l, "new_agent_heading").to_string()
    };

    let block = modal_popup_block(state, heading, p, bt);
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let field_rows: u16 = if ed.is_subagent { 4 } else { 6 };
    let err_h: u16 = if ed.error.is_some() { 1 } else { 0 };
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(field_rows),
            Constraint::Min(5),
            Constraint::Length(err_h),
            Constraint::Length(1),
        ])
        .split(inner);

    let fields: Vec<(&str, &str, &str)> = if ed.is_subagent {
        vec![
            ("ID", &ed.id, "reviewer"),
            (tr(l, "fld_name"), &ed.name, "Code Reviewer"),
            (tr(l, "fld_desc"), &ed.description, tr(l, "ph_sub_desc")),
            (tr(l, "fld_tools"), &ed.allowed_tools, tr(l, "ph_opt_tools_sub")),
        ]
    } else {
        vec![
            ("ID", &ed.id, "architect"),
            (tr(l, "fld_name"), &ed.name, "Rust Architect"),
            (tr(l, "fld_desc"), &ed.description, tr(l, "ph_agent_desc")),
            (tr(l, "fld_provider"), &ed.provider, tr(l, "ph_opt_override")),
            (tr(l, "fld_model"), &ed.model, tr(l, "ph_opt_override")),
            (tr(l, "fld_tools"), &ed.allowed_tools, tr(l, "ph_opt_tools_agent")),
        ]
    };

    let mut form_lines = Vec::with_capacity(fields.len());
    for (idx, (label, val, placeholder)) in fields.iter().enumerate() {
        let focused = ed.active_field == idx;
        let marker = if focused { "▸ " } else { "  " };
        let lstyle = if focused {
            Style::default().fg(p.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(p.muted)
        };
        let (shown, vstyle) = if val.is_empty() && !focused {
            (placeholder.to_string(), Style::default().fg(p.muted))
        } else if focused {
            (format!("{val}_"), Style::default().fg(p.fg).add_modifier(Modifier::BOLD))
        } else {
            (val.to_string(), Style::default().fg(p.fg))
        };
        form_lines.push(Line::from(vec![
            Span::styled(format!(" {marker}{label:<12}: "), lstyle),
            Span::styled(shown, vstyle),
        ]));
    }
    frame.render_widget(Paragraph::new(form_lines), chunks[0]);

    let prompt_focused = ed.is_prompt_focused();
    let prompt_border_color = if prompt_focused { p.border_focused } else { p.border };
    let prompt_title = format!(
        " Prompt ({} chars · {}) ",
        ed.prompt.as_str().chars().count(),
        tr(l, "prompt_box_hint")
    );
    let prompt_block = Block::default()
        .title(Span::styled(
            prompt_title,
            Style::default().fg(if prompt_focused { p.accent } else { p.accent_alt }),
        ))
        .borders(Borders::ALL)
        .border_type(bt)
        .border_style(Style::default().fg(prompt_border_color));
    let prompt_inner = prompt_block.inner(chunks[1]);
    frame.render_widget(prompt_block, chunks[1]);

    let inner_w = prompt_inner.width.max(1);
    let inner_h = prompt_inner.height.max(1) as usize;
    let layout = ed.prompt.wrap_layout("", inner_w);
    let text_str = ed.prompt.as_str();
    let total_rows = layout.rows.len();
    let max_scroll = total_rows.saturating_sub(inner_h);
    let scroll_y = if prompt_focused {
        if layout.cursor_row < ed.prompt_scroll_y as usize {
            layout.cursor_row
        } else if layout.cursor_row >= ed.prompt_scroll_y as usize + inner_h {
            layout.cursor_row.saturating_sub(inner_h.saturating_sub(1))
        } else {
            (ed.prompt_scroll_y as usize).min(max_scroll)
        }
    } else {
        (ed.prompt_scroll_y as usize).min(max_scroll)
    };

    if ed.prompt.is_empty() && !prompt_focused {
        frame.render_widget(
            Paragraph::new(tr(l, "prompt_box_ph"))
                .style(Style::default().fg(p.muted)),
            prompt_inner,
        );
    } else {
        let mut p_lines = Vec::with_capacity(inner_h);
        for row in layout.rows.iter().skip(scroll_y).take(inner_h) {
            let slice = &text_str[row.start_byte..row.end_byte];
            p_lines.push(Line::from(Span::styled(slice, Style::default().fg(p.fg))));
        }
        frame.render_widget(Paragraph::new(p_lines), prompt_inner);
    }

    if prompt_focused && prompt_inner.width > 0 && prompt_inner.height > 0 {
        let rel_row = layout.cursor_row.saturating_sub(scroll_y) as u16;
        let cx = prompt_inner
            .x
            .saturating_add(layout.cursor_col.min(prompt_inner.width.saturating_sub(1)));
        let cy = prompt_inner
            .y
            .saturating_add(rel_row.min(prompt_inner.height.saturating_sub(1)));
        frame.set_cursor_position((cx, cy));
    }

    if err_h > 0 {
        if let Some(ref err) = ed.error {
            frame.render_widget(
                Paragraph::new(format!(" ! {err}"))
                    .style(Style::default().fg(p.tool_err).add_modifier(Modifier::BOLD)),
                chunks[2],
            );
        }
    }

    frame.render_widget(
        Paragraph::new(tr(l, "agent_editor_footer"))
            .style(Style::default().fg(p.muted)),
        chunks[3],
    );
}

fn render_tools_ext_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(78, 70, area);
    frame.render_widget(Clear, popup);
    let visible_rows = popup.height.saturating_sub(2).max(1) as usize;
    let l = state.language;
    let tabs = [tr(l, "tab_tools"), tr(l, "tab_extensions"), "MCP"];
    let header: String = tabs
        .iter()
        .enumerate()
        .map(|(i, t)| if i == state.tools_ext_tab { format!("[{t}]") } else { format!(" {t} ") })
        .collect::<Vec<_>>()
        .join(" ");
    let mut items = Vec::new();
    let (total, sel) = match state.tools_ext_tab {
        0 => {
            let total = state.tool_rows.len();
            let sel = state.modal_selected.min(total.saturating_sub(1));
            let (start, end) = list_window(total, sel, visible_rows);
            for (offset, (name, desc, active)) in state.tool_rows[start..end].iter().enumerate() {
                let mark = if *active { "[ON]" } else { "[  ]" };
                let style = if start + offset == sel {
                    Style::default().fg(p.bg).bg(p.accent).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(if *active { p.fg } else { p.muted })
                };
                items.push(ListItem::new(Span::styled(
                    format!("  {mark} {name:<20} {}", desc.chars().take(40).collect::<String>()),
                    style,
                )));
            }
            (total, sel)
        }
        1 => {
            let total = state.extension_rows.len();
            let sel = state.modal_selected.min(total.saturating_sub(1));
            if total == 0 {
                items.push(ListItem::new(Span::styled(tr(l, "no_extensions"), Style::default().fg(p.muted))));
            } else {
                let (start, end) = list_window(total, sel, visible_rows);
                for (offset, e) in state.extension_rows[start..end].iter().enumerate() {
                    let style = if start + offset == sel {
                        Style::default().fg(p.bg).bg(p.accent).add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(p.fg)
                    };
                    items.push(ListItem::new(Span::styled(
                        format!("  {:<24} [{}]", e.name, e.state),
                        style,
                    )));
                }
            }
            (total, sel)
        }
        _ => {
            let total = state.mcp_rows.len();
            let sel = state.modal_selected.min(total.saturating_sub(1));
            if total == 0 {
                items.push(ListItem::new(Span::styled(tr(l, "no_mcp"), Style::default().fg(p.muted))));
            } else {
                let (start, end) = list_window(total, sel, visible_rows);
                for (offset, s) in state.mcp_rows[start..end].iter().enumerate() {
                    let style = if start + offset == sel {
                        Style::default().fg(p.bg).bg(p.accent).add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(p.fg)
                    };
                    items.push(ListItem::new(Span::styled(format!("  • {s}"), style)));
                }
            }
            (total, sel)
        }
    };
    let title = title_with_pos(
        &format!("{header} ({})", tr(l, "tools_ext_hint")),
        total,
        sel,
        visible_rows,
    );
    frame.render_widget(
        List::new(items).block(modal_popup_block(state, title, p, bt)),
        popup,
    );
}

fn render_templates_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(72, 60, area);
    frame.render_widget(Clear, popup);
    let visible_rows = popup.height.saturating_sub(2).max(1) as usize;
    let total = state.templates.len();
    let sel = state.modal_selected.min(total.saturating_sub(1));
    let (start, end) = list_window(total, sel, visible_rows);
    let items: Vec<ListItem<'_>> = state.templates[start..end]
        .iter()
        .enumerate()
        .map(|(offset, t)| {
            let style = if start + offset == sel {
                Style::default().fg(p.bg).bg(p.accent).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(p.fg)
            };
            ListItem::new(Span::styled(
                format!("  {:<12} {}", t.name, t.description),
                style,
            ))
        })
        .collect();
    let title = title_with_pos(tr(state.language, "templates_title"), total, sel, visible_rows);
    frame.render_widget(
        List::new(items).block(modal_popup_block(state, title, p, bt)),
        popup,
    );
}

fn render_copy_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(68, 55, area);
    frame.render_widget(Clear, popup);
    let visible_rows = popup.height.saturating_sub(2).max(1) as usize;
    let total = state.copy_entries.len();
    let sel = state.modal_selected.min(total.saturating_sub(1));
    let items: Vec<ListItem<'_>> = if total == 0 {
        vec![ListItem::new(Span::styled(
            format!("  {}", tr(state.language, "no_code_blocks")),
            Style::default().fg(p.muted),
        ))]
    } else {
        let (start, end) = list_window(total, sel, visible_rows);
        state.copy_entries[start..end]
            .iter()
            .enumerate()
            .map(|(offset, c)| {
                let style = if start + offset == sel {
                    Style::default().fg(p.bg).bg(p.accent).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(p.fg)
                };
                ListItem::new(Span::styled(format!("  {}", c.label), style))
            })
            .collect()
    };
    let title = title_with_pos(tr(state.language, "copy_title"), total, sel, visible_rows);
    frame.render_widget(
        List::new(items).block(modal_popup_block(state, title, p, bt)),
        popup,
    );
}

fn render_doctor_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(76, 58, area);
    frame.render_widget(Clear, popup);
    let lines: Vec<Line<'_>> = state
        .doctor_lines
        .iter()
        .map(|(ok, msg)| {
            let icon = if *ok { "✓" } else { "✗" };
            let color = if *ok { p.tool_ok } else { p.tool_err };
            Line::from(vec![
                Span::styled(format!("  {icon} "), Style::default().fg(color).add_modifier(Modifier::BOLD)),
                Span::styled(msg.clone(), Style::default().fg(p.fg)),
            ])
        })
        .collect();
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(modal_popup_block(state, tr(state.language, "doctor_title").into(), p, bt)),
        popup,
    );
}

fn render_pins_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(70, 56, area);
    frame.render_widget(Clear, popup);
    let pins = state.pinned_entries();
    let visible_rows = popup.height.saturating_sub(2).max(1) as usize;
    let total = pins.len();
    let sel = state.modal_selected.min(total.saturating_sub(1));
    let items: Vec<ListItem<'_>> = if total == 0 {
        vec![ListItem::new(Span::styled(
            format!("  {}", tr(state.language, "no_pins")),
            Style::default().fg(p.muted),
        ))]
    } else {
        let (start, end) = list_window(total, sel, visible_rows);
        pins[start..end]
            .iter()
            .enumerate()
            .map(|(offset, (_, text))| {
                let style = if start + offset == sel {
                    Style::default().fg(p.bg).bg(p.accent).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(p.fg)
                };
                ListItem::new(Span::styled(format!("  ★ {text}"), style))
            })
            .collect()
    };
    let title = title_with_pos(tr(state.language, "pins_title"), total, sel, visible_rows);
    frame.render_widget(
        List::new(items).block(modal_popup_block(state, title, p, bt)),
        popup,
    );
}

fn render_ask_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(72, 52, area);
    frame.render_widget(Clear, popup);
    let Some(ref ask) = state.ask_state else {
        return;
    };
    let mut lines = vec![
        Line::from(Span::styled(
            format!("  {}", ask.question),
            Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];
    let visible_choices = popup.height.saturating_sub(6).max(1) as usize;
    let (start, end) = list_window(ask.choices.len(), ask.selected, visible_choices);
    for (offset, c) in ask.choices[start..end].iter().enumerate() {
        let i = start + offset;
        let style = if i == ask.selected {
            Style::default().fg(p.bg).bg(p.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(p.fg)
        };
        lines.push(Line::from(Span::styled(format!("  › {c}"), style)));
    }
    if ask.choices.is_empty() {
        lines.push(Line::from(format!("  > {}_", ask.input)));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        tr(state.language, "ask_hint"),
        Style::default().fg(p.muted),
    )));
    let title = title_with_pos(tr(state.language, "ask_title"), ask.choices.len(), ask.selected, visible_choices);
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(modal_popup_block(state, title, p, bt)),
        popup,
    );
}

fn render_plan_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(74, 62, area);
    frame.render_widget(Clear, popup);
    let Some(ref plan) = state.pending_plan else {
        return;
    };
    let mut lines = vec![
        Line::from(Span::styled(
            format!("  {}", plan.title),
            Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];
    for (i, s) in plan.steps.iter().enumerate() {
        lines.push(Line::from(format!("  {}. {s}", i + 1)));
    }
    lines.push(Line::from(""));
    let actions = [
        tr(state.language, "approve_plan"),
        tr(state.language, "edit_plan"),
        tr(state.language, "reject_plan"),
    ];
    let mut row = vec![Span::styled("  ", Style::default())];
    for (i, a) in actions.iter().enumerate() {
        let style = if i == state.modal_selected {
            Style::default().fg(p.bg).bg(p.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(p.muted)
        };
        row.push(Span::styled(format!(" [{a}] "), style));
        row.push(Span::styled(" ", Style::default()));
    }
    lines.push(Line::from(row));
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(modal_popup_block(state, tr(state.language, "plan_title").into(), p, bt)),
        popup,
    );
}

fn render_approval_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(76, 48, area);
    frame.render_widget(Clear, popup);
    let Some(ref req) = state.approval_state else {
        return;
    };
    let l = state.language;
    let mut lines = vec![
        Line::from(vec![
            Span::styled(tr(l, "approval_tool"), Style::default().fg(p.muted)),
            Span::styled(req.tool.clone(), Style::default().fg(p.accent_alt).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(Span::styled(
            format!("  {}", req.summary),
            Style::default().fg(p.fg).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];
    if req.show_detail {
        lines.push(Line::from(Span::styled(
            tr(l, "approval_args"),
            Style::default().fg(p.muted),
        )));
        for raw in req.detail.lines().take(8) {
            lines.push(Line::from(Span::styled(
                format!("    {raw}"),
                Style::default().fg(p.fg),
            )));
        }
        lines.push(Line::from(""));
    }
    let actions = [
        tr(l, "appr_allow_once"),
        tr(l, "appr_allow_session"),
        tr(l, "appr_always"),
        tr(l, "appr_deny"),
        if req.show_detail { tr(l, "appr_hide_detail") } else { tr(l, "appr_view_detail") },
    ];
    let mut row = vec![Span::styled("  ", Style::default())];
    for (i, a) in actions.iter().enumerate() {
        let style = if i == req.selected {
            Style::default().fg(p.bg).bg(p.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(p.muted)
        };
        row.push(Span::styled(format!(" [{a}] "), style));
        row.push(Span::styled(" ", Style::default()));
    }
    lines.push(Line::from(row));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        tr(l, "approval_hint"),
        Style::default().fg(p.muted),
    )));
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(modal_popup_block(state, tr(l, "approval_title").into(), p, bt)),
        popup,
    );
}

fn render_confirm_modal(frame: &mut Frame, area: Rect, state: &AppState, p: &ThemePalette, bt: BorderType) {
    let popup = centered_rect(64, 34, area);
    frame.render_widget(Clear, popup);
    let Some(ref c) = state.confirm_state else {
        return;
    };
    let lines = vec![
        Line::from(Span::styled(
            format!("  {}", c.message),
            Style::default().fg(p.tool_err).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(format!("  {}", c.detail), Style::default().fg(p.fg))),
        Line::from(""),
        Line::from(Span::styled(
            format!("  {}", tr(state.language, "confirm_hint")),
            Style::default().fg(p.muted),
        )),
    ];
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(modal_popup_block(state, format!(" {} ", tr(state.language, "confirm_title")), p, bt)),
        popup,
    );
}

fn render_toasts(
    frame: &mut Frame,
    area: Rect,
    state: &AppState,
    palette: &ThemePalette,
    border_type: BorderType,
) {
    if area.width < 32 || area.height < 6 {
        return;
    }
    let width = area.width.min(48);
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
            let icon = if t.is_error {
                if state.ascii_mode { "!" } else { "✗" }
            } else if state.ascii_mode {
                "*"
            } else {
                "✓"
            };
            Line::from(Span::styled(
                format!(" {icon} {}", t.message),
                Style::default().fg(color),
            ))
        })
        .collect();
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(border_type)
        .border_style(Style::default().fg(palette.border_focused))
        .style(Style::default().bg(palette.panel_bg));
    frame.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: true }),
        toast_area,
    );
}

fn short_model(model: &str, max: usize) -> String {
    if model.chars().count() <= max {
        model.to_string()
    } else {
        let mut s: String = model.chars().take(max.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let px = if r.width < 52 {
        percent_x.max(96)
    } else if r.width < 72 {
        percent_x.max(88)
    } else {
        percent_x
    };
    let py = if r.height < 22 {
        percent_y.max(86)
    } else {
        percent_y
    };
    let v = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - py) / 2),
            Constraint::Percentage(py),
            Constraint::Percentage((100 - py) / 2),
        ])
        .split(r);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - px) / 2),
            Constraint::Percentage(px),
            Constraint::Percentage((100 - px) / 2),
        ])
        .split(v[1])[1]
}
