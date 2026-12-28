//! Neo-Terminal Minimalista Elm-architecture TUI powered by `ratatui` and `crossterm`.

pub mod helpers;
pub mod highlight;
pub mod i18n;
pub mod input_buf;
pub mod keybindings;
pub mod runner;
pub mod state;
pub mod themes;
pub mod ui;

pub use highlight::{
    extract_code_blocks, extract_last_code_block, highlight_code_line,
    highlight_code_line_for_lang, looks_like_diff, render_rich_markdown_line, style_diff_line,
    CodeLang,
};
pub use i18n::{tr, Lang};
pub use input_buf::InputBuffer;
pub use keybindings::Keybindings;
pub use runner::{copy_osc52, run_tui, run_tui_with_options, run_tui_with_wakeups, TuiLaunchOptions};
pub use state::{
    update, ActiveModal, AppEvent, AppState, ConfirmState, SessionTreeEntry, Toast,
    SLASH_COMMANDS,
};
pub use themes::{TerminalCaps, ThemeKind, ThemePalette};
pub use ui::{
    compute_touch_regions, compute_transcript_max_scroll, compute_ui_cache, draw, list_window,
    wrap_styled_lines, COMPACT_WIDTH_BREAKPOINT, SIDEBAR_BREAKPOINT,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helpers::{
        context_limit_for, count_wrapped_lines, estimate_cost_usd, fuzzy_match, is_risky_command,
        parse_submit_plan_args, parse_todo_output, summarize_tool_args,
    };
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use jin_core::{AgentEvent, Session, ThinkingLevel};
    use ratatui::backend::TestBackend;
    use ratatui::layout::Rect;
    use ratatui::Terminal;

    fn sample_state() -> AppState {
        let mut session = Session::ephemeral("demo", "/tmp/project");
        session.add_user_message("Show a Rust function");
        session.add_assistant_message(
            "Here you go:\n```rust\nfn greet() -> &'static str {\n    \"hello\"\n}\n```",
            Some("keep it concise".into()),
            vec![],
        );
        let mut state = AppState::new(
            session,
            "local-echo".into(),
            "jin-echo-v1".into(),
            ThinkingLevel::Medium,
            ThemeKind::NeoTerminal,
            Keybindings::default(),
            29,
        );
        state.ascii_mode = false;
        state
    }

    #[test]
    fn reducer_handles_streaming_theme_cycle_and_code_extraction() {
        let mut state = sample_state();
        update(&mut state, AppEvent::CycleTheme);
        assert_eq!(state.theme, ThemeKind::Dark);

        update(
            &mut state,
            AppEvent::Agent(AgentEvent::TokenChunk {
                text: "streaming...".into(),
            }),
        );
        assert_eq!(state.streaming_text, "streaming...");
        update(
            &mut state,
            AppEvent::Agent(AgentEvent::Finished {
                response: "final reply".into(),
                total_tokens: 42,
            }),
        );
        assert!(!state.is_busy);
        assert!(state.streaming_text.is_empty());

        let code = extract_last_code_block("text\n```rust\nlet x = 1;\n```\nmore");
        assert_eq!(code, Some("let x = 1;".to_string()));
        let blocks = extract_code_blocks("```py\nprint(1)\n```\n```sh\nls\n```");
        assert_eq!(blocks.len(), 2);
        let _ = uuid::Uuid::new_v4();
    }

    #[test]
    fn renders_wide_narrow_and_mobile_termux_layouts() {
        let mut state = sample_state();
        state.show_touch_bar = true;

        let mut wide = Terminal::new(TestBackend::new(120, 34)).expect("wide backend");
        wide.draw(|f| draw(f, &state)).expect("draw wide");
        let wide_text: String = wide
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(wide_text.contains("Inspector"));
        assert!(wide_text.contains("Transcript"));
        assert!(wide_text.contains("[Menu]"));

        let mut narrow = Terminal::new(TestBackend::new(72, 24)).expect("narrow backend");
        narrow.draw(|f| draw(f, &state)).expect("draw narrow");
        let narrow_text: String = narrow
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(!narrow_text.contains("Inspector"));
        assert!(narrow_text.contains("Transcript"));

        let mut mobile = Terminal::new(TestBackend::new(48, 24)).expect("mobile backend");
        mobile.draw(|f| draw(f, &state)).expect("draw mobile");
        let mobile_text: String = mobile
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(mobile_text.contains("Jin"));
        assert!(!mobile_text.contains("Inspector"));

        let regions = compute_touch_regions(Rect::new(0, 0, 48, 24), &state);
        assert!(regions.len() >= 4);
    }

    #[test]
    fn input_buffer_handles_utf8_cursor_and_multiline_editing() {
        let mut buf = InputBuffer::new();
        buf.insert_str("hola ñandú 🚀");
        assert_eq!(buf.line_col().0, 0);
        buf.move_left();
        buf.move_left();
        buf.insert_char('!');
        assert_eq!(buf.as_str(), "hola ñandú! 🚀");
        buf.move_home();
        buf.insert_str("> ");
        assert!(buf.as_str().starts_with("> "));
        buf.move_end();
        buf.insert_newline();
        buf.insert_str("line 2 @src/ma");
        assert_eq!(buf.line_col().0, 1);
        let tok = buf.active_at_token();
        assert_eq!(tok.map(|(_, t)| t), Some("src/ma"));
        if let Some((start, _)) = tok {
            buf.replace_before_cursor(start, "@src/main.rs");
        }
        assert!(buf.as_str().ends_with("@src/main.rs"));
        buf.delete_word_back();
        assert!(!buf.as_str().ends_with("main.rs"));
        buf.kill_to_line_start();
        assert!(!buf.as_str().contains("line 2"));
    }

    #[test]
    fn slash_autocomplete_filters_commands() {
        let mut state = sample_state();
        state.input.set("/th");
        let suggestions = state.slash_suggestions();
        assert!(suggestions.iter().any(|(c, _)| *c == "/theme"));
        assert!(suggestions.iter().any(|(c, _)| *c == "/thinking"));
        assert!(!suggestions.iter().any(|(c, _)| *c == "/quit"));
    }

    #[test]
    fn keybindings_matcher_parses_configurable_shortcuts() {
        let kb = Keybindings::default();
        let ctrl_b = KeyEvent::new(KeyCode::Char('b'), KeyModifiers::CONTROL);
        let esc = KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);
        assert!(Keybindings::matches(&kb.toggle_sidebar, ctrl_b));
        assert!(!Keybindings::matches(&kb.cycle_theme, ctrl_b));
        assert!(Keybindings::matches(&kb.cancel, esc));
        assert!(Keybindings::matches("Ctrl+Shift+P", KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL | KeyModifiers::SHIFT)));
    }

    #[test]
    fn themes_support_all_palettes_transparency_and_256_color_fallback() {
        let names = [
            "neo-terminal",
            "dark",
            "light",
            "high-contrast",
            "neon",
            "tokyo-night",
            "catppuccin",
            "gruvbox",
        ];
        for n in names {
            let kind = ThemeKind::from_name(n).expect("theme should parse");
            let p = kind.resolved_palette(true, false);
            assert_eq!(p.bg, ratatui::style::Color::Reset);
            assert_ne!(p.highlight_fg, p.highlight_bg);
        }
        let hc = ThemeKind::HighContrast.palette();
        assert_ne!(hc.highlight_fg, hc.highlight_bg);
        let light = ThemeKind::Light.palette();
        assert_ne!(light.highlight_fg, light.highlight_bg);
    }

    #[test]
    fn markdown_diff_and_language_highlighting_render_cleanly() {
        let p = ThemeKind::TokyoNight.palette();
        let md = render_rich_markdown_line("## Title with **bold** and `code`", None, &p, false);
        assert!(!md.spans.is_empty());
        let diff_ok = looks_like_diff("--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n+new");
        assert!(diff_ok);
        let added = style_diff_line("+let x = 1;", &p);
        assert_eq!(added.spans[0].style.fg, Some(p.tool_ok));
        let py = highlight_code_line_for_lang("def foo(): return 42 # note", CodeLang::Python, &p);
        assert!(py.spans.len() >= 2);
        assert_eq!(CodeLang::from_fence("rust"), CodeLang::Rust);
        assert_eq!(CodeLang::from_fence("ts"), CodeLang::JsTs);
        assert_eq!(CodeLang::from_fence("sh"), CodeLang::Bash);
    }

    #[test]
    fn helpers_cover_context_limits_cost_todos_plan_fuzzy_and_wrap() {
        assert_eq!(context_limit_for("gemini", "gemini-2.5-pro"), 1_048_576);
        assert_eq!(context_limit_for("anthropic", "claude-sonnet-4"), 200_000);
        assert_eq!(context_limit_for("ollama", "llama3"), 64_000);
        assert!(estimate_cost_usd("anthropic", "claude-sonnet-4", 10_000) > 0.0);
        assert_eq!(estimate_cost_usd("ollama", "llama3", 10_000), 0.0);

        let todos = parse_todo_output("[done] #1: init\n[in_progress] #2: test\n[pending] #3: ship");
        assert_eq!(todos.len(), 3);
        assert_eq!(todos[0].status, "done");

        let plan = parse_submit_plan_args(r#"{"title":"Ship v2","steps":["Build","Verify"]}"#)
            .expect("plan parses");
        assert_eq!(plan.title, "Ship v2");
        assert_eq!(plan.steps.len(), 2);

        assert!(fuzzy_match("/templates", "tpl"));
        assert!(!fuzzy_match("/quit", "xyz"));
        assert_eq!(count_wrapped_lines(&[0, 10, 25], 10), 1 + 1 + 3);
        assert_eq!(summarize_tool_args("bash", r#"{"command":"cargo test"}"#), "cargo test");
        assert!(is_risky_command("rm -rf /tmp/foo"));
        assert!(!is_risky_command("cargo test"));
    }

    #[test]
    fn renders_all_key_modals_without_panicking() {
        let mut state = sample_state();
        state.language = Lang::Es;
        state.doctor_lines = vec![(true, "OK".into())];
        let modals = [
            ActiveModal::Help,
            ActiveModal::CommandPalette,
            ActiveModal::ReverseSearch,
            ActiveModal::ProviderPicker,
            ActiveModal::ModelPicker,
            ActiveModal::Login,
            ActiveModal::AddProvider,
            ActiveModal::Diff,
            ActiveModal::Agents,
            ActiveModal::AgentProfiles,
            ActiveModal::AgentEditor,
            ActiveModal::ToolsExt,
            ActiveModal::Templates,
            ActiveModal::CopyPicker,
            ActiveModal::Doctor,
            ActiveModal::Pins,
            ActiveModal::Ask,
            ActiveModal::PlanApproval,
            ActiveModal::Confirm,
        ];
        state.ask_state = Some(state::AskPromptState {
            question: "Pick?".into(),
            choices: vec!["A".into(), "B".into()],
            selected: 0,
            input: String::new(),
        });
        state.pending_plan = parse_submit_plan_args(r#"{"title":"Plan","steps":["One"]}"#);
        state.confirm_state = Some(ConfirmState {
            message: "Confirm?".into(),
            detail: "rm -rf test".into(),
            pending_prompt: None,
        });
        let mut term = Terminal::new(TestBackend::new(80, 24)).expect("modal backend");
        for m in modals {
            state.modal = m;
            term.draw(|f| draw(f, &state)).expect("draw modal");
        }
        let max_s = compute_transcript_max_scroll(Rect::new(0, 0, 48, 24), &state);
        assert!(max_s <= 100);
    }

    #[test]
    fn search_next_prev_and_smart_scroll_work() {
        let mut state = sample_state();
        state.session.add_user_message("alpha match");
        state.session.add_assistant_message("beta alpha match", None, vec![]);
        state.last_max_scroll = 20;
        update(&mut state, AppEvent::SetSearch(Some("alpha".into())));
        assert_eq!(state.search_matches.len(), 2);
        update(&mut state, AppEvent::SearchNext);
        assert_eq!(state.search_current, 1);
        update(&mut state, AppEvent::SearchPrev);
        assert_eq!(state.search_current, 0);

        state.scroll_from_bottom = 5;
        update(
            &mut state,
            AppEvent::Agent(AgentEvent::TokenChunk {
                text: "new".into(),
            }),
        );
        assert!(state.unseen_while_scrolled > 0);
        update(&mut state, AppEvent::JumpLatest);
        assert_eq!(state.scroll_from_bottom, 0);
        assert_eq!(state.unseen_while_scrolled, 0);
    }

    #[test]
    fn modal_lists_scroll_and_follow_cursor() {
        assert_eq!(list_window(0, 0, 5), (0, 0));
        assert_eq!(list_window(3, 2, 5), (0, 3));
        assert_eq!(list_window(44, 0, 10), (0, 10));
        assert_eq!(list_window(44, 9, 10), (0, 10));
        assert_eq!(list_window(44, 10, 10), (1, 11));
        assert_eq!(list_window(44, 43, 10), (34, 44));

        let mut state = sample_state();
        state.available_providers = (0..44)
            .map(|i| (format!("prov-{i:02}"), format!("Provider {i:02}"), format!("model-{i:02}")))
            .collect();
        state.modal = ActiveModal::ProviderPicker;
        state.modal_selected = 40;
        let mut term = Terminal::new(TestBackend::new(80, 24)).expect("backend");
        term.draw(|f| draw(f, &state)).expect("draw providers");
        let text: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(text.contains("Filter:"));
        assert!(text.contains("prov-40"));
        assert!(text.contains("41/44"));

        state.modal = ActiveModal::None;
        state.input.set("/");
        state.suggestion_idx = 15;
        let suggestions = state.slash_suggestions();
        let expected_cmd = suggestions[15].0.clone();
        term.draw(|f| draw(f, &state)).expect("draw suggestions");
        let stext: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(stext.contains(&expected_cmd));
    }

    #[test]
    fn streaming_preserves_multi_iteration_and_error_output() {
        let mut state = sample_state();
        let base = state.session.messages().len();
        update(
            &mut state,
            AppEvent::Agent(AgentEvent::ThinkingChunk {
                text: "First pass thought".into(),
            }),
        );
        update(
            &mut state,
            AppEvent::Agent(AgentEvent::TokenChunk {
                text: "Checking files...".into(),
            }),
        );
        update(
            &mut state,
            AppEvent::Agent(AgentEvent::ToolExecutionStarted {
                call_id: "c1".into(),
                tool: "ls".into(),
                args: "{}".into(),
            }),
        );
        assert!(state.streaming_text.is_empty());
        assert!(state.streaming_thinking.is_empty());
        assert_eq!(state.session.messages().len(), base + 1);
        assert_eq!(state.session.messages()[base].content, "Checking files...");
        assert_eq!(
            state.session.messages()[base].thinking.as_deref(),
            Some("First pass thought")
        );

        update(
            &mut state,
            AppEvent::Agent(AgentEvent::TokenChunk {
                text: "Partial answer".into(),
            }),
        );
        update(
            &mut state,
            AppEvent::Agent(AgentEvent::Error {
                message: "connection reset".into(),
            }),
        );
        let msgs = state.session.messages();
        assert_eq!(msgs.len(), base + 3);
        assert!(msgs[base + 1].content.contains("Partial answer"));
        assert!(msgs[base + 1].content.contains("stream interrupted"));
        assert_eq!(msgs[base + 2].content, "Error: connection reset");
    }

    #[test]
    fn expanded_thinking_and_errors_render_full_hierarchy() {
        let mut state = sample_state();
        state.tools_expanded = true;
        state.session.add_user_message("Explain the bug");
        state.session.add_assistant_message(
            "Found it.",
            Some("line one\nline two\nline three".into()),
            vec![],
        );
        state.session.add_system_message("Error: timeout reached");
        let mut term = Terminal::new(TestBackend::new(80, 24)).expect("backend");
        term.draw(|f| draw(f, &state)).expect("draw transcript");
        let text: String = term
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(text.contains("line one"));
        assert!(text.contains("line two"));
        assert!(text.contains("line three"));
        assert!(text.contains("error"));
        assert!(text.contains("timeout reached"));
    }

    #[test]
    fn new_commands_autocomplete_and_session_tree_filter_work() {
        let mut state = sample_state();
        for expected in [
            "/sessions", "/new", "/resume", "/fork", "/delete", "/save",
            "/cd", "/context", "/checkpoints", "/rollback", "/mode",
            "/run", "/memories", "/review", "/commit", "/stats", "/cost",
            "/logs", "/queue",
        ] {
            assert!(
                SLASH_COMMANDS.iter().any(|(c, _)| *c == expected),
                "missing slash command {expected}"
            );
        }

        state.input.set("/mode p");
        let mode_sugg = state.slash_suggestions();
        assert_eq!(mode_sugg.len(), 1);
        assert_eq!(mode_sugg[0].0, "/mode plan");

        state.input.set("/queue c");
        assert!(state.slash_suggestions().iter().any(|(c, _)| c == "/queue clear"));

        state.input.set("/logs ");
        assert!(state.slash_suggestions().len() >= 3);

        state.input.set("/rollback ");
        assert!(state.slash_suggestions().iter().any(|(c, _)| c == "/rollback 1"));

        state.session_tree = vec![
            SessionTreeEntry {
                id: "11111111-1111-1111-1111-111111111111".into(),
                name: "alpha-termux-dns".into(),
                parent_id: None,
                workdir: "/tmp/alpha".into(),
                message_count: 4,
            },
            SessionTreeEntry {
                id: "22222222-2222-2222-2222-222222222222".into(),
                name: "beta-refactor".into(),
                parent_id: Some("11111111-1111-1111-1111-111111111111".into()),
                workdir: "/tmp/beta".into(),
                message_count: 9,
            },
        ];
        state.input.set("/sessions dns");
        let ss = state.slash_suggestions();
        assert_eq!(ss.len(), 1);
        assert_eq!(ss[0].0, "/sessions 11111111");

        state.tree_filter = "beta".into();
        let filtered = state.filtered_session_tree();
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].name, "beta-refactor");

        state.modal = ActiveModal::Tree;
        state.tree_confirm_delete = true;
        let mut term = Terminal::new(TestBackend::new(90, 24)).expect("backend");
        term.draw(|f| draw(f, &state)).expect("draw tree modal");
        let rendered: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(rendered.contains("confirm"));
        assert!(rendered.contains("beta-refactor"));
    }

    #[test]
    fn mode_context_and_stats_formatters_work() {
        let mut state = sample_state();
        assert!(runner::mode_system_prompt("plan").is_some());
        assert!(runner::mode_system_prompt("review").is_some());
        assert!(runner::mode_system_prompt("invalid").is_none());

        state.active_mode = "code".into();
        let ctx_text = runner::format_context_summary(&state, 3, &["JIN.md".into()]);
        assert!(ctx_text.contains("Mode: code"));
        assert!(ctx_text.contains("Checkpoints: 3"));
        assert!(ctx_text.contains("JIN.md"));

        state.session.add_tool_result("t1", "git_status", "clean", true);
        let stats_text = runner::format_stats_summary(&state.session, &[]);
        assert!(stats_text.contains("Tool calls: 1"));
        assert!(stats_text.contains("git_status(1)"));
    }

    #[test]
    fn context_formatting_savings_and_at_mention_expansion_work() {
        use crate::helpers::{estimate_savings_usd, expand_at_mentions, format_tokens_compact};

        assert_eq!(format_tokens_compact(850), "850");
        assert_eq!(format_tokens_compact(18_400), "18.4k");
        assert_eq!(format_tokens_compact(200_000), "200k");
        assert_eq!(format_tokens_compact(1_048_576), "1.0M");
        assert_eq!(format_tokens_compact(4_194_304), "4.2M");

        assert_eq!(estimate_cost_usd("bansos", "hy4-flash-free", 50_000), 0.0);
        assert!(estimate_savings_usd("bansos", "hy4-flash-free", 50_000) > 0.0);
        assert_eq!(estimate_savings_usd("anthropic", "claude-sonnet-4", 50_000), 0.0);

        let tmp = std::env::temp_dir().join(format!("jin_tui_at_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).expect("mkdir");
        std::fs::write(tmp.join("demo.rs"), "line1\nline2\nline3\nline4\n").expect("write");

        let (expanded, labels) = expand_at_mentions(
            "Check @demo.rs:2-3 and @errors and @repo and @diff and @../secret",
            &tmp,
            &["Error: boom".into()],
        );
        let _ = std::fs::remove_dir_all(&tmp);
        assert!(expanded.contains("line2"));
        assert!(expanded.contains("line3"));
        assert!(!expanded.contains("line4"));
        assert!(expanded.contains("Error: boom"));
        assert!(expanded.contains("demo.rs"));
        assert!(labels.iter().any(|l| l.contains("demo.rs")));
        // Path traversal must never be expanded.
        assert!(!expanded.contains("root:x:"));
        assert!(!labels.iter().any(|l| l.contains("secret")));
    }

    #[test]
    fn reducer_tracks_usage_file_changes_activity_verify_and_turn_jump() {
        let mut state = sample_state();
        state.project_verifier_cmd = Some("cargo test".into());
        update(
            &mut state,
            AppEvent::Agent(AgentEvent::ThinkingStarted { iteration: 2 }),
        );
        assert_eq!(state.active_iteration, 2);
        update(
            &mut state,
            AppEvent::Agent(AgentEvent::UsageUpdated {
                input_tokens: 18_400,
                output_tokens: 600,
            }),
        );
        assert_eq!(state.active_context_tokens(), 19_000);

        update(
            &mut state,
            AppEvent::Agent(AgentEvent::ToolExecutionFinished {
                call_id: "c1".into(),
                tool: "edit".into(),
                result: "updated".into(),
                success: true,
            }),
        );
        update(
            &mut state,
            AppEvent::Agent(AgentEvent::FileChanged {
                path: "src/main.rs".into(),
                tool: "edit".into(),
                additions: 3,
                deletions: 1,
                diff: "-old\n+new1\n+new2\n+new3".into(),
            }),
        );
        assert_eq!(state.file_changes.len(), 1);
        assert_eq!(state.file_changes[0].additions, 3);
        assert_eq!(state.file_changes[0].deletions, 1);
        assert_eq!(state.inline_diffs.len(), 1);
        assert_eq!(state.turn_edited_files, 1);
        assert_eq!(state.tool_calls_ok, 1);

        update(
            &mut state,
            AppEvent::Agent(AgentEvent::Finished {
                response: "done".into(),
                total_tokens: 19_000,
            }),
        );
        assert_eq!(state.pending_verify_cmd.as_deref(), Some("cargo test"));

        // Add more messages and test turn navigation.
        for i in 0..8 {
            state.session.add_user_message(&format!("turn {i}"));
            state.session.add_assistant_message(&"reply line\n".repeat(4), None, vec![]);
        }
        state.last_max_scroll = 40;
        assert!(state.jump_turn(true).is_some());
        assert!(state.scroll_from_bottom > 0);
        assert!(state.jump_turn(false).is_some());
    }

    #[test]
    fn headless_renders_dashboard_gauge_model_badges_changes_and_approval() {
        // 1. Smart empty home dashboard with recent session for workdir.
        let empty = Session::ephemeral("new", "/tmp/project");
        let mut dash = AppState::new(
            empty,
            "bansos".into(),
            "hy4-flash-free".into(),
            ThinkingLevel::Medium,
            ThemeKind::NeoTerminal,
            Keybindings::default(),
            30,
        );
        dash.git_branch = Some("main".into());
        dash.git_dirty_count = 2;
        dash.project_ecosystem = Some("rust".into());
        dash.project_verifier_cmd = Some("cargo test".into());
        dash.session_tree = vec![SessionTreeEntry {
            id: "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee".into(),
            name: "termux-dns-fix".into(),
            parent_id: None,
            workdir: "/tmp/project".into(),
            message_count: 6,
        }];
        dash.refresh_metrics();
        let mut term = Terminal::new(TestBackend::new(120, 36)).expect("backend");
        term.draw(|f| draw(f, &dash)).expect("draw dashboard");
        let dt: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(dt.contains("rust"));
        assert!(dt.contains("main"));
        assert!(dt.contains("1.0M ctx"));
        assert!(dt.contains("[free]"));
        assert!(dt.contains("cargo test"));
        assert!(dt.contains("termux-dns-fix"));

        // 2. Semantic context gauge + savings + Changed files panel.
        dash.last_usage_input_tokens = Some(120_000);
        dash.last_usage_output_tokens = 2_000;
        dash.file_changes.push(state::FileChangeEntry {
            path: "src/lib.rs".into(),
            additions: 12,
            deletions: 4,
            last_diff: "-old\n+new".into(),
        });
        dash.refresh_metrics();
        term.draw(|f| draw(f, &dash)).expect("draw sidebar");
        let st: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(st.contains("122k / 1.0M"));
        assert!(st.contains("saved"));
        assert!(st.contains("Changed files"));
        assert!(st.contains("+12"));
        assert!(st.contains("-4"));

        // 3. Enriched /model picker with real ctx and [free] badge.
        dash.available_providers = vec![("bansos".into(), "Bansos".into(), "hy4-flash-free".into())];
        dash.modal = ActiveModal::ModelPicker;
        term.draw(|f| draw(f, &dash)).expect("draw model picker");
        let mt: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(mt.contains("hy4-flash-free"));
        assert!(mt.contains("1.0M"));
        assert!(mt.contains("[free]"));

        // 4. Approval modal.
        dash.approval_state = Some(state::ApprovalModalState {
            tool: "delete_file".into(),
            summary: "old.rs".into(),
            detail: r#"{"path":"old.rs"}"#.into(),
            selected: 0,
            show_detail: true,
        });
        dash.modal = ActiveModal::Approval;
        term.draw(|f| draw(f, &dash)).expect("draw approval");
        let at: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(at.contains("Allow once"));
        assert!(at.contains("Allow session"));
        assert!(at.contains("Always rule"));
        assert!(at.contains("Deny"));
        assert!(at.contains("delete_file"));
    }

    #[test]
    fn theme_picker_22_themes_narrow_termux_fuzzy_files_diff_agents_and_streaming_tail() {
        use crate::helpers::{find_workspace_conflicts, parse_diff_files, suggest_at_mentions};

        // 1. All 29 themes (including 7 pure #000000 AMOLED themes) + light/dark categorization + live preview open/filter.
        assert_eq!(ThemeKind::ALL.len(), 29);
        assert!(ThemeKind::SolarizedLight.is_light());
        assert!(ThemeKind::RosePineDawn.is_light());
        assert!(!ThemeKind::TokyoNight.is_light());
        assert!(!ThemeKind::AmoledCyan.is_light());
        assert_eq!(ThemeKind::AmoledCyan.palette().bg, ratatui::style::Color::Rgb(0, 0, 0));

        let mut state = sample_state();
        state.open_theme_picker();
        assert_eq!(state.modal, ActiveModal::ThemePicker);
        assert_eq!(state.theme_before_preview, Some(ThemeKind::NeoTerminal));
        assert_eq!(state.filtered_themes().len(), 29);
        state.modal_query = "amoled".into();
        let amoled = state.filtered_themes();
        let amoled_exact: Vec<_> = amoled
            .iter()
            .copied()
            .filter(|t| t.as_str().starts_with("amoled-"))
            .collect();
        assert_eq!(amoled_exact.len(), 7);
        assert!(amoled[..7].iter().all(|t| t.as_str().starts_with("amoled-")));
        for t in &amoled_exact {
            assert_eq!(t.palette().bg, ratatui::style::Color::Rgb(0, 0, 0));
        }
        state.modal_query = "rose".into();
        let rose = state.filtered_themes();
        assert!(rose.contains(&ThemeKind::RosePine));
        assert!(rose.contains(&ThemeKind::RosePineDawn));
        state.modal_query.clear();

        // Render ThemePicker in both 80x24 and ultra-narrow 36x18 Termux dimensions.
        let mut wide = Terminal::new(TestBackend::new(80, 24)).expect("wide");
        wide.draw(|f| draw(f, &state)).expect("draw theme picker wide");
        let wt: String = wide.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(wt.contains("Theme Picker"));

        let mut narrow = Terminal::new(TestBackend::new(36, 18)).expect("narrow");
        narrow.draw(|f| draw(f, &state)).expect("draw theme picker narrow");

        // 2. Fuzzy @file autocomplete + conflict scan + diff file splitting.
        let tmp = std::env::temp_dir().join(format!("jin_tui_new_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(tmp.join("src")).expect("mkdir");
        std::fs::write(tmp.join("src/runner_helper.rs"), "fn ok() {}\n").expect("write");
        std::fs::write(
            tmp.join("src/conflict.rs"),
            "<<<<<<< HEAD\nlet x = 1;\n=======\nlet x = 2;\n>>>>>>> branch\n",
        )
        .expect("write conflict");

        let sugg = suggest_at_mentions(&tmp, "runh");
        assert!(sugg.iter().any(|(s, _)| s.contains("src/runner_helper.rs")));
        let conflicts = find_workspace_conflicts(&tmp);
        assert_eq!(conflicts, vec!["src/conflict.rs"]);
        let _ = std::fs::remove_dir_all(&tmp);

        let multi_diff = "diff --git a/foo.rs b/foo.rs\n--- a/foo.rs\n+++ b/foo.rs\n@@ -1 +1 @@\n-a\n+b\ndiff --git a/bar.rs b/bar.rs\n--- a/bar.rs\n+++ b/bar.rs\n@@ -1 +1 @@\n-c\n+d\n";
        let files = parse_diff_files(multi_diff);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].0, "foo.rs");
        assert_eq!(files[1].0, "bar.rs");

        // 3. Interactive Diff modal with conflict markers & Agents modal detail/steer.
        state.diff_files = files;
        state.diff_conflicts = vec!["foo.rs".into()];
        state.modal = ActiveModal::Diff;
        wide.draw(|f| draw(f, &state)).expect("draw diff modal");
        let dt: String = wide.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(dt.contains("foo.rs"));
        assert!(dt.contains("revert"));
        assert!(dt.contains("conflict"));

        state.subagent_records.push(state::SubagentSummary {
            id: "sub-1".into(),
            name: "reviewer".into(),
            status: "running".into(),
            detail: "Inspecting crate structure".into(),
        });
        state.agent_detail_open = true;
        state.agent_steer_input = Some("focus on tests".into());
        state.modal = ActiveModal::Agents;
        wide.draw(|f| draw(f, &state)).expect("draw agents modal");
        let agt: String = wide.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(agt.contains("reviewer"));
        assert!(agt.contains("focus on tests"));

        // 4. Live tool streaming tail in transcript.
        state.modal = ActiveModal::None;
        update(
            &mut state,
            AppEvent::Agent(AgentEvent::ToolExecutionStarted {
                call_id: "b1".into(),
                tool: "bash".into(),
                args: r#"{"command":"cargo test"}"#.into(),
            }),
        );
        update(
            &mut state,
            AppEvent::Agent(AgentEvent::ToolProgress {
                call_id: "b1".into(),
                tool: "bash".into(),
                line: "running 42 tests".into(),
            }),
        );
        wide.draw(|f| draw(f, &state)).expect("draw live tail");
        let lt: String = wide.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(lt.contains("running 42 tests"));
    }

    #[test]
    fn word_wrap_scroll_always_reaches_final_transcript_line_without_cutoff() {
        let mut session = Session::ephemeral("que puedes hacer", "/tmp/project");
        session.add_user_message("que puedes hacer en este proyecto");
        let mut body = String::from(
            "Puedo ayudarte con tareas completas de ingenieria, analisis profundo de codigo, \
             ejecucion de pruebas automaticas y automatizacion multiarchivo en tu repositorio.\n\n",
        );
        for sec in ["Codigo", "Ejecucion", "Git", "Investigacion", "Agentes"] {
            body.push_str(&format!("**{sec}**\n"));
            body.push_str("- Herramienta con descripcion larga que envuelve palabras completas por limite de ancho visual en terminal\n");
            body.push_str("- Otra capacidad con iconos Unicode 🔹🔸🚀 y varios argumentos extensos para provocar saltos\n\n");
        }
        body.push_str("**Otros**\n- Preguntar al usuario con ask y planificar\n- FINAL_VISIBLE_TAIL\n");
        session.add_assistant_message(&body, Some("pensamiento largo".into()), vec![]);

        let mut state = AppState::new(
            session,
            "bansos".into(),
            "hy4-flash-free".into(),
            ThinkingLevel::High,
            ThemeKind::Dracula,
            Keybindings::default(),
            46,
        );
        state.ascii_mode = false;

        for (w, h) in [(110u16, 26u16), (44u16, 20u16)] {
            let rect = Rect::new(0, 0, w, h);
            state.last_max_scroll = compute_transcript_max_scroll(rect, &state);
            assert!(state.last_max_scroll > 0);
            state.scroll_from_bottom = 0;

            let mut term = Terminal::new(TestBackend::new(w, h)).expect("backend");
            term.draw(|f| draw(f, &state)).expect("draw bottom");
            let buf: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
            assert!(
                buf.contains("FINAL_VISIBLE_TAIL"),
                "final line cut off at {w}x{h}!"
            );

            // Scroll up then scroll all the way down again; must land back on final line.
            update(&mut state, AppEvent::Scroll(8));
            assert!(state.scroll_from_bottom > 0);
            update(&mut state, AppEvent::Scroll(-20));
            assert_eq!(state.scroll_from_bottom, 0);
            term.draw(|f| draw(f, &state)).expect("draw scrolled back");
            let buf2: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
            assert!(buf2.contains("FINAL_VISIBLE_TAIL"));
        }

        // Verify wrap_styled_lines keeps every row <= max_width display columns.
        let wrapped = wrap_styled_lines(
            vec![ratatui::text::Line::from("alpha beta gamma delta epsilon zeta")],
            12,
        );
        assert!(wrapped.len() >= 3);
        assert!(wrapped.iter().all(|l| l.width() <= 12));
    }

    #[test]
    fn test_input_visual_cursor_selection_drafts_and_amoled_themes() {
        use crate::state::{TranscriptPos, TranscriptSelection};
        use ratatui::style::Color;

        // 1. Input buffer undo/redo, word navigation, and visual wrapping layout
        let mut input = InputBuffer::new();
        assert!(input.is_empty());
        input.insert_str("hola mundo rustico");
        assert_eq!(input.as_str(), "hola mundo rustico");

        input.undo();
        assert_eq!(input.as_str(), "");
        input.redo();
        assert_eq!(input.as_str(), "hola mundo rustico");

        // Word navigation
        input.move_word_left();
        let cur_word = input.cursor();
        assert!(cur_word < "hola mundo rustico".len());
        input.move_word_right();
        assert_eq!(input.cursor(), "hola mundo rustico".len());

        // Visual layout wrapping & cursor placement
        let layout = input.wrap_layout("> ", 12);
        assert!(layout.rows.len() >= 2);
        assert_eq!(layout.cursor_row, layout.rows.len() - 1);

        // Visual click placement
        input.set_cursor_visual("> ", 12, 0, 3);
        assert!(input.cursor() <= 5);

        // Visual multiline Up/Down
        let mut multiline = InputBuffer::new();
        multiline.insert_str("first line text\nsecond line text\nthird line text");
        assert_eq!(multiline.cursor(), "first line text\nsecond line text\nthird line text".len());
        let moved_up = multiline.move_visual_up("> ", 40);
        assert!(moved_up);
        let moved_up_again = multiline.move_visual_up("> ", 40);
        assert!(moved_up_again);
        let at_top = multiline.move_visual_up("> ", 40);
        assert!(!at_top, "should be at top row");
        let moved_down = multiline.move_visual_down("> ", 40);
        assert!(moved_down);

        // 2. Transcript selection & text extraction
        let mut state = sample_state();
        state.ui_cache.wrapped_transcript_plain = vec![
            "▸ you  12:00".to_string(),
            "  ▌ Show a Rust function".to_string(),
            "◈ jin  jin-echo-v1 · 12:00".to_string(),
            "  fn greet() -> &'static str {".to_string(),
            "      \"hello\"".to_string(),
            "  }".to_string(),
        ];
        let sel = TranscriptSelection {
            anchor: TranscriptPos { row: 3, col: 2 },
            head: TranscriptPos { row: 4, col: 13 },
            dragging: false,
        };
        assert!(!sel.is_empty());
        let (s_pos, e_pos) = sel.ordered();
        assert_eq!(s_pos.row, 3);
        assert_eq!(e_pos.row, 4);

        state.transcript_selection = Some(sel);
        let extracted = state.extract_selected_transcript_text();
        assert!(extracted.is_some());
        let txt = extracted.unwrap();
        assert!(txt.contains("fn greet()"));
        assert!(txt.contains("\"hello\""));

        // Clear selection
        state.clear_transcript_selection();
        assert!(state.transcript_selection.is_none());
        assert!(!state.selection_mode);

        // 3. Draft persistence across session switches
        let session_id = state.session.id.to_string();
        state.input.set("draft for session alpha".to_string());
        state.save_current_draft();
        assert_eq!(state.drafts.get(&session_id).map(|s| s.as_str()), Some("draft for session alpha"));

        state.input.clear();
        assert_eq!(state.input.as_str(), "");
        state.restore_draft_for(&session_id);
        assert_eq!(state.input.as_str(), "draft for session alpha");

        // 4. 7 Pure AMOLED themes
        let amoled_themes = [
            ThemeKind::AmoledCyan,
            ThemeKind::AmoledEmerald,
            ThemeKind::AmoledCrimson,
            ThemeKind::AmoledViolet,
            ThemeKind::AmoledAmber,
            ThemeKind::AmoledNord,
            ThemeKind::AmoledMono,
        ];
        for t in &amoled_themes {
            assert!(t.as_str().starts_with("amoled-"));
            let pal = t.resolved_palette(false, true);
            assert_eq!(pal.bg, Color::Rgb(0, 0, 0), "theme {:?} must be pitch black #000000", t);
        }
        assert_eq!(ThemeKind::ALL.len(), 29);

        // 5. Headless draw with selection mode, dim placeholder, and AMOLED theme
        state.theme = ThemeKind::AmoledCyan;
        state.input.clear();
        state.selection_mode = true;
        state.show_touch_bar = true;
        let mut term = Terminal::new(TestBackend::new(80, 24)).expect("term");
        let area = Rect::new(0, 0, 80, 24);
        state.ui_cache = compute_ui_cache(area, &state);
        term.draw(|f| draw(f, &state)).expect("draw with selection mode");
        let buf: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(buf.contains("[Sel*]") || buf.contains("[S*]"));
    }

    #[test]
    fn spanish_language_translates_full_tui() {
        let mut state = sample_state();
        state.session = Session::ephemeral("demo", "/tmp/project");
        state.language = Lang::Es;
        state.sidebar_visible = true;
        state.show_touch_bar = true;

        let render = |st: &AppState| {
            let mut term = Terminal::new(TestBackend::new(110, 32)).expect("term");
            term.draw(|f| draw(f, st)).expect("draw");
            term.backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect::<String>()
        };

        let base = render(&state);
        assert!(base.contains("LISTO"), "expected Spanish header status");
        assert!(base.contains("Bienvenido a Jin Agent"), "expected Spanish welcome title");
        assert!(base.contains("carpeta"), "expected Spanish welcome dir label");
        assert!(base.contains("Tema :"), "expected Spanish sidebar theme label");
        assert!(base.contains("Escribe aquí"), "expected Spanish input placeholder");
        assert!(base.contains("[Menú]") || base.contains("[Parar]"), "expected Spanish touch bar");

        state.modal = ActiveModal::Help;
        let help = render(&state);
        assert!(help.contains("Ayuda y Atajos"));
        assert!(help.contains("Atajos"));
        assert!(help.contains("Comandos"));

        state.modal = ActiveModal::CommandPalette;
        let pal = render(&state);
        assert!(pal.contains("Paleta de Comandos"));
        assert!(pal.contains("Abrir ayuda y atajos"));

        state.modal = ActiveModal::ProviderPicker;
        state.available_providers = vec![("openai".into(), "OpenAI".into(), "gpt-4o".into())];
        let prov = render(&state);
        assert!(prov.contains("Elegir Proveedor"));
        assert!(prov.contains("Filtro:"));

        state.modal = ActiveModal::AgentProfiles;
        let ap = render(&state);
        assert!(ap.contains("Agentes y Subagentes"));
        assert!(ap.contains("Aún no hay agentes personalizados"));

        state.agent_editor = Some(crate::state::AgentEditorState::new_agent());
        state.modal = ActiveModal::AgentEditor;
        let ae = render(&state);
        assert!(ae.contains("Nuevo Perfil de Agente"));
        assert!(ae.contains("Herramientas"));
        assert!(ae.contains("Ctrl+S guardar"));
    }

    #[test]
    fn extensions_can_customize_all_ui_elements_layout_and_modals() {
        use crate::state::{
            ExtCommandItem, ExtKeybindingItem, ExtTouchButtonItem, ExtUiOverrides, ExtWidgetItem,
        };
        let mut state = sample_state();
        state.session = Session::ephemeral("demo", "/tmp/project");
        state.sidebar_visible = true;
        state.show_touch_bar = true;

        // Custom layout & chrome overrides
        state.ext_ui = ExtUiOverrides {
            brand_title: Some("AETHER STUDIO".into()),
            welcome_subtitle: Some("Custom extension welcome line".into()),
            input_placeholder: Some("Ask Aether...".into()),
            status_ready: Some("ONLINE".into()),
            header_position: "bottom".into(),
            sidebar_position: "left".into(),
            input_position: "top".into(),
            hide_default_welcome: false,
            modal_title_overrides: [("help".into(), "Aether Shortcuts".into())]
                .into_iter()
                .collect(),
            modal_footer_banner: Some("Powered by {provider}".into()),
        };

        // Widgets in all 4 slots (header, sidebar, welcome, footer)
        state.ext_widgets = vec![
            ExtWidgetItem {
                ext_name: "aether-ui".into(),
                id: "hdr".into(),
                slot: "header".into(),
                title: None,
                template: "HDR:{model}".into(),
                color_hex: Some("#38d39f".into()),
                order: 1,
            },
            ExtWidgetItem {
                ext_name: "aether-ui".into(),
                id: "sb".into(),
                slot: "sidebar".into(),
                title: Some("EXT WIDGET".into()),
                template: "SIDE:{lang}".into(),
                color_hex: Some("#56b6f5".into()),
                order: 1,
            },
            ExtWidgetItem {
                ext_name: "aether-ui".into(),
                id: "wel".into(),
                slot: "welcome".into(),
                title: Some("WELCOME BOARD".into()),
                template: "WELEM:{theme}".into(),
                color_hex: Some("#af91eb".into()),
                order: 1,
            },
            ExtWidgetItem {
                ext_name: "aether-ui".into(),
                id: "ftr".into(),
                slot: "footer".into(),
                title: Some("STATUS".into()),
                template: "FTR:{provider}".into(),
                color_hex: Some("#5cd68a".into()),
                order: 1,
            },
        ];

        // Custom slash command, touch button, keybinding, and extension theme
        state.ext_commands = vec![ExtCommandItem {
            ext_name: "aether-ui".into(),
            name: "/deploy-ui".into(),
            description: "Deploy extension view".into(),
            command: None,
            wasm_module: None,
            wasm_export: None,
            open_panel: Some("dash".into()),
            output_mode: "panel".into(),
        }];
        state.ext_touch_buttons = vec![ExtTouchButtonItem {
            label: "[Deploy]".into(),
            command: "/deploy-ui".into(),
            color_hex: Some("#38d39f".into()),
        }];
        state.ext_keybindings = vec![ExtKeybindingItem {
            key: "F6".into(),
            command: "/deploy-ui".into(),
            description: "Open deploy dashboard".into(),
        }];
        state.ext_theme_names = vec!["aether-neon".into()];

        // 1. Slash autocomplete & palette include extension commands and themes
        state.input.set("/dep");
        assert!(state.slash_suggestions().iter().any(|(c, _)| c == "/deploy-ui"));
        state.input.set("/theme aet");
        assert!(state.slash_suggestions().iter().any(|(c, _)| c == "/theme aether-neon"));
        state.input.clear();
        state.modal_query = "deploy".into();
        assert!(state.filtered_palette().iter().any(|(c, _)| c == "/deploy-ui"));
        state.modal_query.clear();

        // 2. Touch bar exposes TouchAction::Custom(0)
        let area = Rect::new(0, 0, 120, 34);
        let regions = compute_touch_regions(area, &state);
        assert!(regions.iter().any(|r| r.action == crate::state::TouchAction::Custom(0)));

        // 3. Render main dashboard & inspect spatial coordinates + all slot text
        let mut term = Terminal::new(TestBackend::new(120, 34)).expect("term");
        term.draw(|f| draw(f, &state)).expect("draw");
        let buf = term.backend().buffer();
        let row_str = |y: u16| -> String {
            (0..120)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        };
        let all: String = (0..34).map(row_str).collect::<Vec<_>>().join("\n");

        assert!(all.contains("AETHER STUDIO"), "custom brand title missing");
        assert!(all.contains("ONLINE"), "custom ready status missing");
        assert!(all.contains("HDR:jin-echo-v1"), "header widget missing");
        assert!(all.contains("EXT WIDGET") && all.contains("SIDE:en"), "sidebar widget missing");
        assert!(all.contains("WELCOME BOARD") && all.contains("WELEM:neo-terminal"), "welcome widget missing");
        assert!(all.contains("STATUS: FTR:local-echo"), "footer widget missing");
        assert!(all.contains("Ask Aether..."), "custom input placeholder missing");
        assert!(all.contains("[Deploy]"), "custom touch button missing");

        // Verify spatial swaps: input_position = "top" places Ask Aether in rows 0..=4;
        // header_position = "bottom" places AETHER STUDIO in bottom 6 rows;
        // sidebar_position = "left" places Inspector on columns < 36.
        let top_rows = (0..6).map(row_str).collect::<Vec<_>>().join("\n");
        let bottom_rows = (28..34).map(row_str).collect::<Vec<_>>().join("\n");
        assert!(top_rows.contains("Ask Aether..."), "expected input near top");
        assert!(bottom_rows.contains("AETHER STUDIO"), "expected header near bottom");
        let left_cols: String = (3..28)
            .map(|y| (0..34).map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(left_cols.contains("Inspector"), "expected sidebar on the left");

        // 4. Help modal shows overridden title, footer banner, and extension keybindings/commands
        state.modal = ActiveModal::Help;
        term.draw(|f| draw(f, &state)).expect("draw help");
        let help_buf: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(help_buf.contains("Aether Shortcuts"), "modal title override missing");
        assert!(help_buf.contains("Powered by local-echo"), "modal footer banner missing");
        assert!(help_buf.contains("F6") && help_buf.contains("/deploy-ui"), "extension keybinding/cmd missing in /help");
    }

    #[test]
    fn create_extension_command_autocomplete_parsing_and_help_work() {
        use crate::helpers::{parse_create_command_arg, CreateCommandAction};
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        assert!(SLASH_COMMANDS.iter().any(|(c, _)| *c == "/create"));

        let mut state = sample_state();
        state.input.set("/cre");
        assert!(state.slash_suggestions().iter().any(|(c, _)| c == "/create"));

        state.input.set("/create ");
        assert_eq!(state.slash_suggestions()[0].0, "/create extension ");

        state.input.set("/create ext");
        assert_eq!(state.slash_suggestions()[0].0, "/create extension ");

        state.input.set("/create extension add a header clock");
        assert!(state.slash_suggestions().is_empty());

        state.input.clear();
        state.modal_query = "create".into();
        assert!(state.filtered_palette().iter().any(|(c, _)| c == "/create"));
        state.modal_query.clear();

        assert_eq!(parse_create_command_arg(""), CreateCommandAction::PrefillExtension);
        assert_eq!(parse_create_command_arg("extension"), CreateCommandAction::PrefillExtension);
        assert_eq!(parse_create_command_arg("ext   "), CreateCommandAction::PrefillExtension);
        assert_eq!(parse_create_command_arg("theme foo"), CreateCommandAction::InvalidUsage);
        assert_eq!(
            parse_create_command_arg("extension Build a WASM status bar"),
            CreateCommandAction::ExtensionPrompt("Build a WASM status bar".into())
        );
        assert_eq!(
            parse_create_command_arg("ext   Build a WASM status bar"),
            CreateCommandAction::ExtensionPrompt("Build a WASM status bar".into())
        );

        state.modal = ActiveModal::Help;
        let mut term = Terminal::new(TestBackend::new(110, 32)).expect("term");
        term.draw(|f| draw(f, &state)).expect("draw help");
        let buf: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(buf.contains("/create extension"));
    }

    #[test]
    fn extension_themes_appear_in_theme_picker_with_preview_and_restore() {
        use crate::state::{ExtThemeItem, ThemeEntry};

        let mut state = sample_state();
        state.term_caps.truecolor = true;
        assert_eq!(state.filtered_themes().len(), 29);
        assert_eq!(state.filtered_theme_entries().len(), 29);

        let custom_pal = crate::themes::ThemePalette::from_hex_colors(
            "#140e1a",
            "#1d1526",
            "#3d2a4d",
            "#ff7a59",
            "#ff7a59",
            "#ffd166",
            "#f7edf8",
            "#9b87a8",
            "#6ee7b7",
            "#fb7185",
            "#c084fc",
            "#261a33",
            false,
            true,
        );
        state.ext_theme_names = vec!["sunset-glow".into()];
        state.ext_themes = vec![ExtThemeItem {
            ext_name: "sunset-theme".into(),
            name: "sunset-glow".into(),
            description: "Warm sunset palette".into(),
            palette: custom_pal,
            is_light: crate::themes::is_hex_light("#140e1a"),
        }];
        assert!(!state.ext_themes[0].is_light);
        assert!(crate::themes::is_hex_light("#fafafa"));

        state.open_theme_picker();
        assert_eq!(state.modal, ActiveModal::ThemePicker);
        // Built-ins stay 29, unified /theme picker becomes 29 + 1 = 30.
        assert_eq!(state.filtered_themes().len(), 29);
        let all = state.filtered_theme_entries();
        assert_eq!(all.len(), 30);
        assert!(matches!(&all[29], ThemeEntry::Extension(e) if e.name == "sunset-glow"));

        // Live preview switches active palette to the extension theme.
        state.modal_selected = 29;
        state.preview_theme_entry(&all[29]);
        assert_eq!(state.custom_theme_name.as_deref(), Some("sunset-glow"));
        assert_eq!(state.active_palette().accent, custom_pal.accent);

        // Rendering /theme shows total (30) and the extension theme with [ext].
        state.modal_query = "sunset".into();
        let filtered = state.filtered_theme_entries();
        assert!(!filtered.is_empty());
        assert_eq!(filtered[0].name(), "sunset-glow");
        state.modal_selected = 0;
        let mut term = Terminal::new(TestBackend::new(100, 24)).expect("term");
        term.draw(|f| draw(f, &state)).expect("draw filtered ext theme");
        let text: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(text.contains("sunset-glow"));
        assert!(text.contains("[ext]"));
        assert!(text.contains("Warm sunset palette"));

        // Full list shows count 30.
        state.modal_query.clear();
        term.draw(|f| draw(f, &state)).expect("draw full 30 themes");
        let full_text: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(full_text.contains("(30)"));

        // Pressing Esc restores the previous built-in theme cleanly.
        state.restore_theme_before_preview();
        assert_eq!(state.custom_theme_name, None);
        assert!(state.custom_theme_palette.is_none());
        assert_eq!(state.theme, ThemeKind::NeoTerminal);

        // Re-opening /theme while an extension theme is active pre-selects it and restores it on Esc.
        state.preview_theme_entry(&all[29]);
        state.open_theme_picker();
        assert_eq!(state.modal_selected, 29);
        assert_eq!(
            state.custom_theme_before_preview.as_ref().map(|(n, _)| n.as_str()),
            Some("sunset-glow")
        );
        state.preview_theme_entry(&all[0]);
        assert_eq!(state.custom_theme_name, None);
        state.restore_theme_before_preview();
        assert_eq!(state.custom_theme_name.as_deref(), Some("sunset-glow"));
    }
}
