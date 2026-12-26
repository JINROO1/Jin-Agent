//! Neo-Terminal Minimalista Elm-architecture TUI powered by `ratatui` and `crossterm`.

pub mod highlight;
pub mod keybindings;
pub mod runner;
pub mod state;
pub mod themes;
pub mod ui;

pub use highlight::{extract_last_code_block, highlight_code_line};
pub use keybindings::Keybindings;
pub use runner::{copy_osc52, run_tui, run_tui_with_wakeups};
pub use state::{update, ActiveModal, AppEvent, AppState, SessionTreeEntry, Toast, SLASH_COMMANDS};
pub use themes::{ThemeKind, ThemePalette};
pub use ui::{draw, SIDEBAR_BREAKPOINT};

#[cfg(test)]
mod tests {
    use super::*;
    use jin_core::{AgentEvent, Session, ThinkingLevel};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn sample_state() -> AppState {
        let mut session = Session::ephemeral("demo", "/tmp/project");
        session.add_user_message("Show a Rust function");
        session.add_assistant_message(
            "Here you go:\n```rust\nfn greet() -> &'static str {\n    \"hello\"\n}\n```",
            Some("keep it concise".into()),
            vec![],
        );
        AppState::new(
            session,
            "local-echo".into(),
            "jin-echo-v1".into(),
            ThinkingLevel::Medium,
            ThemeKind::NeoTerminal,
            Keybindings::default(),
            29,
        )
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
        let _ = uuid::Uuid::new_v4();
    }

    #[test]
    fn renders_wide_and_narrow_responsive_layouts() {
        let state = sample_state();

        let mut wide = Terminal::new(TestBackend::new(120, 32)).expect("wide backend");
        wide.draw(|f| draw(f, &state)).expect("draw wide");
        let wide_buf = wide.backend().buffer().clone();
        let wide_text: String = wide_buf.content().iter().map(|c| c.symbol()).collect();
        assert!(wide_text.contains("Inspector"));
        assert!(wide_text.contains("Transcript"));

        let mut narrow = Terminal::new(TestBackend::new(72, 24)).expect("narrow backend");
        narrow.draw(|f| draw(f, &state)).expect("draw narrow");
        let narrow_buf = narrow.backend().buffer().clone();
        let narrow_text: String = narrow_buf.content().iter().map(|c| c.symbol()).collect();
        assert!(!narrow_text.contains("Inspector"));
        assert!(narrow_text.contains("Transcript"));
    }

    #[test]
    fn slash_autocomplete_filters_commands() {
        let mut state = sample_state();
        state.input = "/th".into();
        let suggestions = state.slash_suggestions();
        assert!(suggestions.iter().any(|(c, _)| *c == "/theme"));
        assert!(suggestions.iter().any(|(c, _)| *c == "/thinking"));
        assert!(!suggestions.iter().any(|(c, _)| *c == "/quit"));
    }
}
