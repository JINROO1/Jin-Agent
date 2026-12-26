//! Elm-architecture state container (`AppState`), events (`AppEvent`), and pure reducer (`update`).

use crate::highlight::extract_last_code_block;
use crate::keybindings::Keybindings;
use crate::themes::ThemeKind;
use jin_core::{AgentEvent, Role, Session, ThinkingLevel};
use jin_subagent::SubagentEvent;
use std::time::{Duration, Instant};

/// Slash commands advertised by the autocomplete bar.
pub const SLASH_COMMANDS: &[(&str, &str)] = &[
    ("/help", "Toggle help overlay"),
    ("/theme", "Switch theme (neo-terminal|dark|light|high-contrast|neon)"),
    ("/tree", "Open session hierarchy modal"),
    ("/compact", "Run context-projection compaction"),
    ("/search", "Search transcript: /search <query>"),
    ("/latest", "Jump to latest message"),
    ("/focus", "Toggle distraction-free focus mode"),
    ("/sidebar", "Toggle side info panel"),
    ("/tools", "Expand or collapse tool result cards"),
    ("/thinking", "Cycle thinking level (off|low|medium|high)"),
    ("/clear", "Clear current input buffer"),
    ("/quit", "Exit Jin Agent"),
];

const SPINNER_FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// Active modal dialog drawn over the main workspace.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ActiveModal {
    /// No modal open.
    #[default]
    None,
    /// Keyboard shortcuts and slash-command reference.
    Help,
    /// Session tree / hierarchy picker (`/tree`).
    Tree,
}

/// Summary row displayed inside the `/tree` modal.
#[derive(Debug, Clone)]
pub struct SessionTreeEntry {
    /// Session UUID string.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Parent ID if forked.
    pub parent_id: Option<String>,
    /// Working directory label.
    pub workdir: String,
    /// Number of messages.
    pub message_count: usize,
}

/// Ephemeral toast notification rendered in the top-right corner.
#[derive(Debug, Clone)]
pub struct Toast {
    /// Short text message.
    pub message: String,
    /// Error toast flag.
    pub is_error: bool,
    /// Creation timestamp.
    pub created_at: Instant,
    /// Lifetime duration.
    pub ttl: Duration,
}

/// Transient state for a streaming tool card.
#[derive(Debug, Clone)]
pub struct ActiveToolCard {
    /// Tool call ID.
    pub call_id: String,
    /// Tool name.
    pub tool: String,
    /// Compact arguments preview.
    pub args: String,
}

/// Complete Elm-architecture state rendered by [`crate::ui::draw`].
pub struct AppState {
    /// Active session transcript.
    pub session: Session,
    /// Available sessions shown in `/tree`.
    pub session_tree: Vec<SessionTreeEntry>,
    /// Highlighted row index inside `/tree`.
    pub tree_selected: usize,
    /// Active provider name.
    pub provider: String,
    /// Active model name.
    pub model: String,
    /// Active thinking effort.
    pub thinking_level: ThinkingLevel,
    /// Context window limit for the token gauge.
    pub context_limit: usize,
    /// Active theme.
    pub theme: ThemeKind,
    /// Active keybindings.
    pub keybindings: Keybindings,
    /// Current bottom input buffer.
    pub input: String,
    /// Cursor byte offset in `input`.
    pub cursor: usize,
    /// Submitted prompt history.
    pub history: Vec<String>,
    /// History browsing index (`None` when editing fresh input).
    pub history_idx: Option<usize>,
    /// Live streaming assistant buffer.
    pub streaming_text: String,
    /// Live streaming thinking buffer.
    pub streaming_thinking: String,
    /// Currently running tool call (if any).
    pub running_tool: Option<ActiveToolCard>,
    /// True while an agent prompt turn is executing.
    pub is_busy: bool,
    /// Spinner animation frame index.
    pub spinner_tick: usize,
    /// Whether tool output cards are expanded.
    pub tools_expanded: bool,
    /// Whether the right sidebar is enabled (also auto-hides below width 90).
    pub sidebar_visible: bool,
    /// Focus mode hides header and sidebar.
    pub focus_mode: bool,
    /// Active transcript search query.
    pub search_query: Option<String>,
    /// Vertical scroll offset from bottom (0 = pinned to latest).
    pub scroll_from_bottom: u16,
    /// Active modal dialog.
    pub modal: ActiveModal,
    /// Active toast notifications.
    pub toasts: Vec<Toast>,
    /// Active tool count for sidebar display.
    pub active_tool_count: usize,
    /// Active subagent summaries displayed in the sidebar.
    pub subagent_statuses: Vec<String>,
    /// Exit flag checked by the event loop.
    pub should_quit: bool,
}

impl AppState {
    /// Initializes state for `session`.
    pub fn new(
        session: Session,
        provider: String,
        model: String,
        thinking_level: ThinkingLevel,
        theme: ThemeKind,
        keybindings: Keybindings,
        active_tool_count: usize,
    ) -> Self {
        Self {
            session,
            session_tree: Vec::new(),
            tree_selected: 0,
            provider,
            model,
            thinking_level,
            context_limit: 128_000,
            theme,
            keybindings,
            input: String::new(),
            cursor: 0,
            history: Vec::new(),
            history_idx: None,
            streaming_text: String::new(),
            streaming_thinking: String::new(),
            running_tool: None,
            is_busy: false,
            spinner_tick: 0,
            tools_expanded: false,
            sidebar_visible: true,
            focus_mode: false,
            search_query: None,
            scroll_from_bottom: 0,
            modal: ActiveModal::None,
            toasts: Vec::new(),
            active_tool_count,
            subagent_statuses: Vec::new(),
            should_quit: false,
        }
    }

    /// Returns the current spinner glyph.
    pub fn spinner_glyph(&self) -> &'static str {
        SPINNER_FRAMES[self.spinner_tick % SPINNER_FRAMES.len()]
    }

    /// Enqueues a toast notification.
    pub fn push_toast(&mut self, message: impl Into<String>, is_error: bool) {
        self.toasts.push(Toast {
            message: message.into(),
            is_error,
            created_at: Instant::now(),
            ttl: Duration::from_secs(4),
        });
        if self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
    }

    /// Removes expired toasts.
    pub fn prune_toasts(&mut self) {
        let now = Instant::now();
        self.toasts
            .retain(|t| now.saturating_duration_since(t.created_at) < t.ttl);
    }

    /// Returns matching slash-command suggestions when input starts with `/`.
    pub fn slash_suggestions(&self) -> Vec<(&'static str, &'static str)> {
        if !self.input.starts_with('/') || self.input.contains(' ') {
            return Vec::new();
        }
        let needle = self.input.to_ascii_lowercase();
        SLASH_COMMANDS
            .iter()
            .copied()
            .filter(|(cmd, _)| cmd.starts_with(&needle))
            .collect()
    }

    /// Extracts the most recent fenced code block from assistant messages.
    pub fn latest_code_block(&self) -> Option<String> {
        if let Some(block) = extract_last_code_block(&self.streaming_text) {
            return Some(block);
        }
        for msg in self.session.messages().iter().rev() {
            if msg.role == Role::Assistant {
                if let Some(block) = extract_last_code_block(&msg.content) {
                    return Some(block);
                }
            }
        }
        None
    }
}

/// High-level events fed into the Elm [`update`] reducer.
#[derive(Debug, Clone)]
pub enum AppEvent {
    /// Periodic animation/toast-cleanup tick.
    Tick,
    /// Streaming event emitted by the background [`jin_core::Agent`].
    Agent(AgentEvent),
    /// Toggle right info sidebar.
    ToggleSidebar,
    /// Cycle theme palette.
    CycleTheme,
    /// Toggle distraction-free focus mode.
    ToggleFocus,
    /// Expand or collapse tool output cards.
    ToggleTools,
    /// Jump transcript scroll to bottom.
    JumpLatest,
    /// Scroll transcript up/down by delta lines.
    Scroll(i16),
    /// Set active search highlight query.
    SetSearch(Option<String>),
    /// Push a toast notification.
    Toast {
        /// Toast text.
        message: String,
        /// Error styling flag.
        is_error: bool,
    },
    /// Request exit.
    Quit,
}

/// Pure Elm reducer applying `event` to `state`.
pub fn update(state: &mut AppState, event: AppEvent) {
    match event {
        AppEvent::Tick => {
            if state.is_busy {
                state.spinner_tick = state.spinner_tick.wrapping_add(1);
            }
            state.prune_toasts();
        }
        AppEvent::ToggleSidebar => {
            state.sidebar_visible = !state.sidebar_visible;
        }
        AppEvent::CycleTheme => {
            state.theme = state.theme.next();
            state.push_toast(format!("Theme: {}", state.theme.as_str()), false);
        }
        AppEvent::ToggleFocus => {
            state.focus_mode = !state.focus_mode;
            state.push_toast(
                if state.focus_mode {
                    "Focus mode ON"
                } else {
                    "Focus mode OFF"
                },
                false,
            );
        }
        AppEvent::ToggleTools => {
            state.tools_expanded = !state.tools_expanded;
            state.push_toast(
                if state.tools_expanded {
                    "Tool cards expanded"
                } else {
                    "Tool cards collapsed"
                },
                false,
            );
        }
        AppEvent::JumpLatest => {
            state.scroll_from_bottom = 0;
        }
        AppEvent::Scroll(delta) => {
            if delta > 0 {
                state.scroll_from_bottom = state.scroll_from_bottom.saturating_add(delta as u16);
            } else {
                state.scroll_from_bottom = state
                    .scroll_from_bottom
                    .saturating_sub(delta.unsigned_abs());
            }
        }
        AppEvent::SetSearch(query) => {
            state.search_query = query.filter(|s| !s.trim().is_empty());
        }
        AppEvent::Toast { message, is_error } => {
            state.push_toast(message, is_error);
        }
        AppEvent::Quit => {
            state.should_quit = true;
        }
        AppEvent::Agent(ae) => match ae {
            AgentEvent::ThinkingStarted { .. } => {
                state.is_busy = true;
            }
            AgentEvent::TokenChunk { text } => {
                state.streaming_text.push_str(&text);
                state.scroll_from_bottom = 0;
            }
            AgentEvent::ThinkingChunk { text } => {
                state.streaming_thinking.push_str(&text);
            }
            AgentEvent::ToolExecutionStarted {
                call_id,
                tool,
                args,
            } => {
                state.running_tool = Some(ActiveToolCard {
                    call_id,
                    tool,
                    args,
                });
            }
            AgentEvent::ToolExecutionFinished {
                call_id,
                tool,
                result,
                success,
            } => {
                state.running_tool = None;
                state.session.add_tool_result(&call_id, &tool, &result, success);
                if !success {
                    state.push_toast(format!("Tool '{tool}' failed"), true);
                }
            }
            AgentEvent::CompactionTriggered {
                original_tokens,
                new_tokens,
                projected_tools,
            } => {
                state.push_toast(
                    format!("Compacted {original_tokens} -> {new_tokens} tok ({projected_tools} tools)"),
                    false,
                );
            }
            AgentEvent::SubagentWakeup { event } => match event {
                SubagentEvent::Started { name, .. } => {
                    state.subagent_statuses.push(format!("… {name}"));
                }
                SubagentEvent::Completed { name, .. } => {
                    state.subagent_statuses.push(format!("✓ {name}"));
                    state.push_toast(format!("Subagent '{name}' done"), false);
                }
                SubagentEvent::Failed { name, error, .. } => {
                    state.subagent_statuses.push(format!("✗ {name}"));
                    state.push_toast(format!("Subagent '{name}' failed: {error}"), true);
                }
                SubagentEvent::Stopped { name, .. } => {
                    state.subagent_statuses.push(format!("■ {name}"));
                    state.push_toast(format!("Subagent '{name}' stopped"), false);
                }
            },
            AgentEvent::IterationFinished { .. } => {}
            AgentEvent::Finished { response, .. } => {
                if !response.is_empty() || !state.streaming_text.is_empty() {
                    let body = if !response.is_empty() {
                        response
                    } else {
                        std::mem::take(&mut state.streaming_text)
                    };
                    let thinking = if state.streaming_thinking.is_empty() {
                        None
                    } else {
                        Some(std::mem::take(&mut state.streaming_thinking))
                    };
                    state.session.add_assistant_message(&body, thinking, Vec::new());
                }
                state.streaming_text.clear();
                state.streaming_thinking.clear();
                state.running_tool = None;
                state.is_busy = false;
                state.scroll_from_bottom = 0;
            }
            AgentEvent::Error { message } => {
                state.is_busy = false;
                state.running_tool = None;
                state.push_toast(message.clone(), true);
                state.session.add_system_message(&format!("Error: {message}"));
            }
        },
    }
}
