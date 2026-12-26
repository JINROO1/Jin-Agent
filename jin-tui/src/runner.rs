//! Async TUI runner with dedicated `crossterm` event thread, RAII terminal guard,
//! hotkeys, slash-command execution, and OSC 52 clipboard copy.

use crate::keybindings::Keybindings;
use crate::state::{update, ActiveModal, AppEvent, AppState, SessionTreeEntry};
use crate::themes::ThemeKind;
use crate::ui::draw;
use anyhow::Result;
use base64::Engine;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use jin_core::{Agent, AgentEvent, SessionManager, ThinkingLevel};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::io::{self, Write};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, Mutex};

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> Result<Self> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen)?;
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
    }
}

/// Runs the interactive Neo-Terminal TUI until the user exits (`Ctrl+C` or `/quit`).
pub async fn run_tui(
    agent: Arc<Mutex<Agent>>,
    session_manager: Option<SessionManager>,
    theme: ThemeKind,
    keybindings: Keybindings,
) -> Result<()> {
    run_tui_with_wakeups(agent, session_manager, theme, keybindings, None).await
}

/// Runs the interactive TUI with an optional background subagent wakeup receiver.
pub async fn run_tui_with_wakeups(
    agent: Arc<Mutex<Agent>>,
    session_manager: Option<SessionManager>,
    theme: ThemeKind,
    keybindings: Keybindings,
    mut subagent_rx: Option<mpsc::Receiver<jin_subagent::SubagentEvent>>,
) -> Result<()> {
    let _guard = TerminalGuard::enter()?;
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;

    let (session, provider, model, thinking_level, tool_count) = {
        let guard = agent.lock().await;
        (
            guard.session().clone(),
            guard.config().provider.clone(),
            guard.config().model.clone(),
            guard.config().thinking_level,
            guard.tools().active_tool_names().len(),
        )
    };

    let mut state = AppState::new(
        session,
        provider,
        model,
        thinking_level,
        theme,
        keybindings,
        tool_count,
    );

    let (key_tx, mut key_rx) = mpsc::channel::<KeyEvent>(128);
    let (agent_tx, mut agent_rx) = mpsc::channel::<AgentEvent>(256);

    // Dedicated blocking thread for crossterm key polling so async agent I/O never stalls input.
    std::thread::spawn(move || loop {
        if let Ok(true) = event::poll(Duration::from_millis(80)) {
            if let Ok(Event::Key(key)) = event::read() {
                if key.kind == KeyEventKind::Press && key_tx.blocking_send(key).is_err() {
                    break;
                }
            }
        }
    });

    let mut ticker = tokio::time::interval(Duration::from_millis(120));

    while !state.should_quit {
        terminal.draw(|f| draw(f, &state))?;

        tokio::select! {
            _ = ticker.tick() => {
                update(&mut state, AppEvent::Tick);
            }
            Some(ae) = agent_rx.recv() => {
                update(&mut state, AppEvent::Agent(ae));
            }
            Some(sub_evt) = async {
                match subagent_rx.as_mut() {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                }
            } => {
                update(&mut state, AppEvent::Agent(AgentEvent::SubagentWakeup { event: sub_evt }));
            }
            Some(key) = key_rx.recv() => {
                handle_key(&mut state, key, &agent, &session_manager, &agent_tx).await;
            }
        }
    }

    Ok(())
}

async fn handle_key(
    state: &mut AppState,
    key: KeyEvent,
    agent: &Arc<Mutex<Agent>>,
    session_manager: &Option<SessionManager>,
    agent_tx: &mpsc::Sender<AgentEvent>,
) {
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        match key.code {
            KeyCode::Char('c') => {
                update(state, AppEvent::Quit);
                return;
            }
            KeyCode::Char('b') => {
                update(state, AppEvent::ToggleSidebar);
                return;
            }
            KeyCode::Char('t') => {
                update(state, AppEvent::CycleTheme);
                return;
            }
            KeyCode::Char('f') => {
                update(state, AppEvent::ToggleFocus);
                return;
            }
            KeyCode::Char('o') => {
                update(state, AppEvent::ToggleTools);
                return;
            }
            KeyCode::Char('y') => {
                if let Some(code) = state.latest_code_block() {
                    if copy_osc52(&code).is_ok() {
                        update(
                            state,
                            AppEvent::Toast {
                                message: format!("Copied {} bytes via OSC 52", code.len()),
                                is_error: false,
                            },
                        );
                    } else {
                        update(
                            state,
                            AppEvent::Toast {
                                message: "Failed to emit OSC 52 clipboard sequence".to_string(),
                                is_error: true,
                            },
                        );
                    }
                } else {
                    update(
                        state,
                        AppEvent::Toast {
                            message: "No fenced code block to copy".to_string(),
                            is_error: true,
                        },
                    );
                }
                return;
            }
            _ => {}
        }
    }

    match state.modal {
        ActiveModal::Help => {
            if matches!(key.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q')) {
                state.modal = ActiveModal::None;
            }
            return;
        }
        ActiveModal::Tree => {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => state.modal = ActiveModal::None,
                KeyCode::Up => state.tree_selected = state.tree_selected.saturating_sub(1),
                KeyCode::Down => {
                    if state.tree_selected + 1 < state.session_tree.len() {
                        state.tree_selected += 1;
                    }
                }
                _ => {}
            }
            return;
        }
        ActiveModal::None => {}
    }

    match key.code {
        KeyCode::End => update(state, AppEvent::JumpLatest),
        KeyCode::PageUp => update(state, AppEvent::Scroll(8)),
        KeyCode::PageDown => update(state, AppEvent::Scroll(-8)),
        KeyCode::Up => {
            if !state.history.is_empty() {
                let next_idx = match state.history_idx {
                    None => state.history.len() - 1,
                    Some(i) => i.saturating_sub(1),
                };
                state.history_idx = Some(next_idx);
                state.input = state.history[next_idx].clone();
                state.cursor = state.input.len();
            }
        }
        KeyCode::Down => {
            if let Some(i) = state.history_idx {
                if i + 1 < state.history.len() {
                    state.history_idx = Some(i + 1);
                    state.input = state.history[i + 1].clone();
                } else {
                    state.history_idx = None;
                    state.input.clear();
                }
                state.cursor = state.input.len();
            }
        }
        KeyCode::Tab => {
            let matches = state.slash_suggestions();
            if let Some((cmd, _)) = matches.first() {
                state.input = (*cmd).to_string();
                state.cursor = state.input.len();
            }
        }
        KeyCode::Backspace => {
            if !state.input.is_empty() {
                state.input.pop();
                state.cursor = state.input.len();
            }
        }
        KeyCode::Enter => {
            let text = std::mem::take(&mut state.input);
            state.cursor = 0;
            state.history_idx = None;
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return;
            }
            state.history.push(trimmed.to_string());
            if trimmed.starts_with('/') {
                handle_slash_command(state, trimmed, agent, session_manager).await;
            } else if !state.is_busy {
                state.session.add_user_message(trimmed);
                state.is_busy = true;
                state.streaming_text.clear();
                state.streaming_thinking.clear();
                state.scroll_from_bottom = 0;
                let prompt = trimmed.to_string();
                let ag = Arc::clone(agent);
                let tx = agent_tx.clone();
                tokio::spawn(async move {
                    let mut guard = ag.lock().await;
                    let _ = guard.run_prompt(&prompt, tx, None).await;
                });
            } else {
                update(
                    state,
                    AppEvent::Toast {
                        message: "Agent is busy — wait for current turn".to_string(),
                        is_error: false,
                    },
                );
            }
        }
        KeyCode::Char(c) => {
            state.input.push(c);
            state.cursor = state.input.len();
        }
        _ => {}
    }
}

async fn handle_slash_command(
    state: &mut AppState,
    cmd_line: &str,
    agent: &Arc<Mutex<Agent>>,
    session_manager: &Option<SessionManager>,
) {
    let mut parts = cmd_line.splitn(2, ' ');
    let cmd = parts.next().unwrap_or("");
    let arg = parts.next().unwrap_or("").trim();

    match cmd {
        "/help" => state.modal = ActiveModal::Help,
        "/quit" | "/exit" => update(state, AppEvent::Quit),
        "/clear" => {
            state.input.clear();
            state.search_query = None;
        }
        "/latest" => update(state, AppEvent::JumpLatest),
        "/focus" => update(state, AppEvent::ToggleFocus),
        "/sidebar" => update(state, AppEvent::ToggleSidebar),
        "/tools" => update(state, AppEvent::ToggleTools),
        "/search" => {
            if arg.is_empty() {
                update(state, AppEvent::SetSearch(None));
                state.push_toast("Search cleared", false);
            } else {
                let hits = state.session.search(arg).len();
                update(state, AppEvent::SetSearch(Some(arg.to_string())));
                state.push_toast(format!("{hits} match(es) for '{arg}'"), false);
            }
        }
        "/theme" => {
            if arg.is_empty() {
                update(state, AppEvent::CycleTheme);
            } else if let Some(kind) = ThemeKind::from_name(arg) {
                state.theme = kind;
                state.push_toast(format!("Theme: {}", kind.as_str()), false);
            } else {
                state.push_toast(format!("Unknown theme '{arg}'"), true);
            }
        }
        "/thinking" => {
            let next = match state.thinking_level {
                ThinkingLevel::Off => ThinkingLevel::Low,
                ThinkingLevel::Low => ThinkingLevel::Medium,
                ThinkingLevel::Medium => ThinkingLevel::High,
                ThinkingLevel::High => ThinkingLevel::Off,
            };
            state.thinking_level = next;
            let mut guard = agent.lock().await;
            guard.update_config(|cfg| cfg.thinking_level = next);
            state.push_toast(format!("Thinking: {next}"), false);
        }
        "/compact" => {
            let mut guard = agent.lock().await;
            let (before, after) = guard.compact_now();
            state.session = guard.session().clone();
            state.push_toast(format!("Compacted {before} -> {after} tokens"), false);
        }
        "/tree" => {
            if let Some(mgr) = session_manager {
                if let Ok(list) = mgr.list_all() {
                    state.session_tree = list
                        .into_iter()
                        .map(|s| SessionTreeEntry {
                            id: s.id.to_string(),
                            name: s.name,
                            parent_id: s.parent_id.map(|p| p.to_string()),
                            workdir: s.workdir.to_string_lossy().to_string(),
                            message_count: s.messages.len(),
                        })
                        .collect();
                }
            }
            state.tree_selected = 0;
            state.modal = ActiveModal::Tree;
        }
        other => {
            state.push_toast(format!("Unknown command: {other}"), true);
        }
    }
}

/// Emits an OSC 52 escape sequence to copy `text` to the host clipboard.
pub fn copy_osc52(text: &str) -> io::Result<()> {
    let encoded = base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
    let mut stdout = io::stdout();
    write!(stdout, "\x1b]52;c;{encoded}\x07")?;
    stdout.flush()
}
