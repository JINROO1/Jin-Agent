//! Elm-architecture state container (`AppState`), modal models, events (`AppEvent`),
//! and pure reducer (`update`) powering the upgraded Neo-Terminal Minimalista TUI.

use crate::helpers::{
    estimate_cost_usd, estimate_savings_usd, fuzzy_match, parse_submit_plan_args,
    parse_todo_output, suggest_at_mentions, summarize_tool_args, Attachment, ExtRow, PendingPlan,
    PromptTemplate, TodoEntry,
};
use crate::highlight::{extract_code_blocks, extract_last_code_block};
use crate::i18n::{tr, Lang};
use crate::input_buf::{InputBuffer, WrappedInputLayout};
use crate::keybindings::Keybindings;
use crate::themes::{TerminalCaps, ThemeKind};
use jin_core::{AgentEvent, JinConfig, Role, Session, ThinkingLevel};
use jin_subagent::SubagentEvent;
use ratatui::layout::Rect;
use ratatui::text::Span;
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

/// Slash commands advertised by the autocomplete bar and command palette.
pub const SLASH_COMMANDS: &[(&str, &str)] = &[
    ("/help", "Open help & shortcuts overlay"),
    ("/sessions", "Manage sessions: /sessions [filter]"),
    ("/new", "Start a new session: /new [name]"),
    ("/resume", "Resume session by id/name (latest if empty)"),
    ("/fork", "Fork active session: /fork [name]"),
    ("/delete", "Delete saved session: /delete <id|name>"),
    ("/save", "Save active session to disk now"),
    ("/tree", "Open session tree (open/new/fork/rename/delete)"),
    ("/rename", "Rename active session: /rename <name>"),
    ("/cd", "Switch working directory: /cd <path>"),
    ("/context", "Show active context, tokens, tools & instructions"),
    ("/checkpoints", "List turn file checkpoints for rollback"),
    ("/rollback", "Restore recent checkpoint(s): /rollback [n]"),
    ("/mode", "Switch prompt mode: default|chat|code|plan|review"),
    ("/run", "Run shell command directly: /run <cmd> (or !<cmd>)"),
    ("/memories", "Search long-term memory bank: /memories [query]"),
    ("/review", "Run local heuristic code review on Git diff"),
    ("/commit", "Suggest Conventional Commit or commit staged diff"),
    ("/stats", "Show session & global usage/cost statistics"),
    ("/cost", "Alias for /stats"),
    ("/logs", "Inspect recent diagnostic logs: /logs [n]"),
    ("/queue", "View or clear queued prompts: /queue [clear]"),
    ("/theme", "Open live theme picker or /theme <name>"),
    ("/model", "Open searchable model picker"),
    ("/provider", "Open searchable provider picker"),
    ("/login", "Configure provider API key inside TUI"),
    ("/compact", "Run context compaction (/compact [smart])"),
    ("/search", "Search transcript: /search <query>"),
    ("/latest", "Jump to latest message"),
    ("/focus", "Toggle distraction-free focus mode"),
    ("/sidebar", "Toggle Inspector sidebar"),
    ("/tools", "Toggle tool cards or /tools manage"),
    ("/thinking", "Cycle thinking effort (off|low|medium|high)"),
    ("/lang", "Switch UI language (en|es)"),
    ("/copy", "Copy code block or last reply"),
    ("/edit-prompt", "Open prompt in $VISUAL/$EDITOR (Ctrl+G)"),
    ("/retry", "Regenerate the last assistant turn"),
    ("/undo", "Remove the last user/assistant turn"),
    ("/export", "Export session: /export [md|json|path]"),
    ("/diff", "Inspect uncommitted Git diff & conflicts"),
    ("/templates", "Open reusable prompt templates"),
    ("/agents", "Inspect/steer background subagents"),
    ("/ext", "Manage extensions trust lifecycle"),
    ("/mcp", "View configured MCP servers"),
    ("/attach", "Attach a file or image: /attach <path>"),
    ("/pin", "Pin/unpin the last assistant reply"),
    ("/pins", "View and jump to pinned messages"),
    ("/doctor", "Run quick environment diagnostics"),
    ("/bansos", "Free OpenCode/KiloCode proxy, relay & WARP (/64 hop)"),
    ("/density", "Toggle comfortable / compact density"),
    ("/bell", "Toggle terminal bell notifications"),
    ("/touchbar", "Toggle bottom quick-action bar"),
    ("/transparent", "Toggle transparent background"),
    ("/ascii", "Toggle ASCII-safe borders & icons"),
    ("/clear", "Clear input & search filter"),
    ("/quit", "Exit Jin Agent"),
];

const SPINNER_FRAMES_UNICODE: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const SPINNER_FRAMES_ASCII: &[&str] = &["|", "/", "-", "\\"];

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
    /// Fuzzy command palette (`Ctrl+K` / `Ctrl+P`).
    CommandPalette,
    /// Reverse history search (`Ctrl+R`).
    ReverseSearch,
    /// Searchable provider picker (`/provider`).
    ProviderPicker,
    /// Searchable model picker (`/model`).
    ModelPicker,
    /// Searchable live-preview theme picker (`/theme`).
    ThemePicker,
    /// Masked API key entry (`/login`).
    Login,
    /// Unified Git diff viewer (`/diff`).
    Diff,
    /// Subagent inspector (`/agents`).
    Agents,
    /// Extensions / MCP / Tools manager (`/ext`, `/mcp`, `/tools manage`).
    ToolsExt,
    /// Reusable prompt templates (`/templates`).
    Templates,
    /// Selective code-block / reply copy picker (`/copy`).
    CopyPicker,
    /// Environment diagnostics (`/doctor`).
    Doctor,
    /// Pinned messages jump list (`/pins`).
    Pins,
    /// Interactive structured question from `ask` tool.
    Ask,
    /// Interactive approval card for `submit_plan`.
    PlanApproval,
    /// Interactive approval card for sensitive tool actions (`delete_file`, `git_commit`, risky `bash`).
    Approval,
    /// Interactive Y/N confirmation prompt.
    Confirm,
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
    /// Start timestamp for live duration display.
    pub started_at: Instant,
}

/// Subagent status record tracked for the Inspector and `/agents` modal.
#[derive(Debug, Clone)]
pub struct SubagentSummary {
    /// Subagent ID.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Status label (`running`, `completed`, `failed`, `stopped`).
    pub status: String,
    /// Last detail/output line.
    pub detail: String,
}

/// Copyable snippet displayed in `/copy`.
#[derive(Debug, Clone)]
pub struct CopyEntry {
    /// Display label.
    pub label: String,
    /// Raw text to copy via OSC 52.
    pub content: String,
}

/// Configurable visibility for Inspector sidebar sections.
#[derive(Debug, Clone)]
pub struct SidebarSections {
    /// Show model/theme/density stats.
    pub show_stats: bool,
    /// Show Git branch & dirty count.
    pub show_git: bool,
    /// Show context gauge & cost estimate.
    pub show_context: bool,
    /// Show live `todo` checklist.
    pub show_todos: bool,
    /// Show accumulated changed files (`+A -D`) in the session.
    pub show_changed_files: bool,
    /// Show subagent statuses.
    pub show_subagents: bool,
}

impl Default for SidebarSections {
    fn default() -> Self {
        Self {
            show_stats: true,
            show_git: true,
            show_context: true,
            show_todos: true,
            show_changed_files: true,
            show_subagents: true,
        }
    }
}

/// Quick-action button identifier for the optional tactile bottom bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchAction {
    /// Cancel active turn (or open palette when idle).
    StopOrPalette,
    /// Expand/collapse tool cards.
    Tools,
    /// Toggle touch/keyboard text selection mode inside the transcript.
    Select,
    /// Open copy picker / copy last code.
    Copy,
    /// Cycle theme.
    Theme,
    /// Jump to latest message.
    Latest,
}

/// Interactive quick-action button rendered directly on the input border.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputQuickAction {
    /// Insert newline (`[↵]`).
    Newline,
    /// Paste clipboard text (`[📋]`).
    Paste,
    /// Submit prompt (`[➤]`).
    Send,
}

/// Clickable/tappable hit area computed during rendering.
#[derive(Debug, Clone, Copy)]
pub struct TouchRegion {
    /// X start column (inclusive).
    pub x0: u16,
    /// X end column (exclusive).
    pub x1: u16,
    /// Terminal row.
    pub y: u16,
    /// Action dispatched on click/tap.
    pub action: TouchAction,
}

/// 0-based visual coordinate inside the wrapped transcript (`row`, `col`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TranscriptPos {
    /// Absolute wrapped visual line index inside transcript.
    pub row: usize,
    /// 0-based display column inside that wrapped visual line.
    pub col: u16,
}

/// Active mouse or two-tap text selection range inside the chat transcript.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TranscriptSelection {
    /// Selection anchor coordinate (mouse down / first tap).
    pub anchor: TranscriptPos,
    /// Selection head coordinate (current drag / second tap).
    pub head: TranscriptPos,
    /// True while mouse left button is held down during drag.
    pub dragging: bool,
}

impl TranscriptSelection {
    /// Returns ordered `(start, end)` visual positions.
    pub fn ordered(self) -> (TranscriptPos, TranscriptPos) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    /// Returns `true` when start == end (zero width).
    pub fn is_empty(self) -> bool {
        self.anchor == self.head
    }
}

/// Cached geometry & wrapped plain-text snapshot from the active frame for accurate
/// click-to-cursor placement, free transcript selection, scrollbar drags, and clickable rows.
#[derive(Debug, Clone, Default)]
pub struct UiCache {
    /// Inner drawable area of the transcript pane.
    pub transcript_inner: Rect,
    /// Interactive vertical scrollbar area along the transcript border (when scrollable).
    pub scrollbar_rect: Option<Rect>,
    /// Maximum scroll lines for the transcript.
    pub transcript_max_scroll: u16,
    /// Current scroll offset from top of wrapped transcript lines.
    pub transcript_scroll_y: u16,
    /// Plain-text characters of every wrapped transcript line for exact selection extraction.
    pub wrapped_transcript_plain: Vec<String>,
    /// Absolute wrapped transcript row indices corresponding to clickable tool/thinking toggles.
    pub tool_toggle_rows: Vec<usize>,
    /// Inner drawable area of the prompt input box.
    pub input_inner: Rect,
    /// Exact wrapped layout of the current prompt input buffer.
    pub input_layout: WrappedInputLayout,
    /// Clickable quick buttons on the prompt input border (`[↵]`, `[📋]`, `[➤]`).
    pub input_quick_buttons: Vec<(Rect, InputQuickAction)>,
    /// Clickable file entries in the Inspector `Changed files` list (`(row_rect, path)`).
    pub sidebar_file_rects: Vec<(Rect, String)>,
    /// Clickable list item region when an interactive list modal is open.
    pub modal_list_rect: Option<Rect>,
    /// First item index currently visible in `modal_list_rect`.
    pub modal_list_start: usize,
    /// Total item count in the open list modal.
    pub modal_list_len: usize,
}

/// Pending interactive `ask` tool dialog state.
#[derive(Debug, Clone)]
pub struct AskPromptState {
    /// Question text.
    pub question: String,
    /// Optional predefined choices.
    pub choices: Vec<String>,
    /// Selected choice index.
    pub selected: usize,
    /// Custom free-text answer buffer.
    pub input: String,
}

/// Pending confirmation dialog state.
#[derive(Debug, Clone)]
pub struct ConfirmState {
    /// Prompt message shown in the modal.
    pub message: String,
    /// Action description / command preview.
    pub detail: String,
    /// Optional queued user prompt to dispatch if confirmed.
    pub pending_prompt: Option<String>,
}

/// Accumulated diff summary for a single file modified during the active session.
#[derive(Debug, Clone)]
pub struct FileChangeEntry {
    /// Relative path (or absolute if outside workdir).
    pub path: String,
    /// Accumulated added lines.
    pub additions: usize,
    /// Accumulated deleted lines.
    pub deletions: usize,
    /// Most recent unified diff snippet.
    pub last_diff: String,
}

/// Inline diff card attached to a specific transcript tool-result message index.
#[derive(Debug, Clone)]
pub struct InlineDiffRecord {
    /// Message index in `session.messages()` that produced the diff.
    pub msg_idx: usize,
    /// File path changed.
    pub path: String,
    /// Added lines count.
    pub additions: usize,
    /// Deleted lines count.
    pub deletions: usize,
    /// Compact unified diff snippet.
    pub diff: String,
}

/// Pending interactive sensitive-action approval card state.
#[derive(Debug, Clone)]
pub struct ApprovalModalState {
    /// Tool name requesting execution.
    pub tool: String,
    /// Short human-readable summary.
    pub summary: String,
    /// Full JSON arguments detail.
    pub detail: String,
    /// Currently selected action button (`0=Allow once`, `1=Allow session`, `2=Deny`, `3=Detail`).
    pub selected: usize,
    /// Whether the full JSON detail block is expanded.
    pub show_detail: bool,
}

/// Complete Elm-architecture state rendered by [`crate::ui::draw`].
pub struct AppState {
    /// Active session transcript.
    pub session: Session,
    /// Available sessions shown in `/tree`.
    pub session_tree: Vec<SessionTreeEntry>,
    /// Highlighted row index inside `/tree`.
    pub tree_selected: usize,
    /// Inline rename buffer inside `/tree`.
    pub tree_renaming: Option<String>,
    /// Live filter text inside `/sessions` / `/tree`.
    pub tree_filter: String,
    /// True while typing a live filter inside `/sessions` / `/tree`.
    pub tree_filtering: bool,
    /// Two-step delete confirmation inside `/sessions` / `/tree`.
    pub tree_confirm_delete: bool,
    /// Active prompt mode (`default`, `chat`, `code`, `plan`, `review`).
    pub active_mode: String,
    /// Active provider name.
    pub provider: String,
    /// Active model name.
    pub model: String,
    /// Active thinking effort.
    pub thinking_level: ThinkingLevel,
    /// Whether the active provider has a usable API key (or needs none).
    pub has_api_key: bool,
    /// Real context window limit for the token gauge.
    pub context_limit: usize,
    /// Auto-scaled compaction threshold in tokens.
    pub compaction_threshold: usize,
    /// Source of resolved context window (`catalog`, `discovered`, `family`, `preset`, `custom`, `fallback`).
    pub context_source: &'static str,
    /// True when active provider/model is free or local ($0.00).
    pub is_free_model: bool,
    /// Cached remote `/models` context window sizes (`provider/model` -> tokens).
    pub model_context_cache: HashMap<String, usize>,
    /// Last real prompt/input token count reported by the provider.
    pub last_usage_input_tokens: Option<usize>,
    /// Last real completion/output token count reported by the provider.
    pub last_usage_output_tokens: usize,
    /// Active theme.
    pub theme: ThemeKind,
    /// Active UI language.
    pub language: Lang,
    /// Active keybindings.
    pub keybindings: Keybindings,
    /// Detected terminal capabilities.
    pub term_caps: TerminalCaps,
    /// Use transparent background (`Color::Reset`).
    pub transparent_bg: bool,
    /// Force clean ASCII borders/icons.
    pub ascii_mode: bool,
    /// Compact reading density for small screens (Termux).
    pub compact_density: bool,
    /// Show bottom tactile quick-action bar.
    pub show_touch_bar: bool,
    /// Emit terminal bell when long turns or subagents finish.
    pub bell_enabled: bool,
    /// Preferred sidebar width in columns.
    pub sidebar_width: u16,
    /// Visible sections inside the Inspector sidebar.
    pub sidebar_sections: SidebarSections,
    /// UTF-8 safe multiline bottom input buffer.
    pub input: InputBuffer,
    /// Internal vertical scroll offset for long (>5 line) prompts.
    pub input_scroll_y: u16,
    /// Unsubmitted prompt drafts keyed by `session.id`.
    pub drafts: HashMap<String, String>,
    /// Submitted prompt history (persisted in `~/.jin/agent/history`).
    pub history: Vec<String>,
    /// History browsing index (`None` when editing fresh input).
    pub history_idx: Option<usize>,
    /// Queued prompts submitted while the agent was busy.
    pub prompt_queue: VecDeque<String>,
    /// Attachments queued for the next prompt.
    pub attachments: Vec<Attachment>,
    /// Highlighted suggestion index in the autocomplete popup.
    pub suggestion_idx: usize,
    /// Live streaming assistant buffer.
    pub streaming_text: String,
    /// Live streaming thinking buffer.
    pub streaming_thinking: String,
    /// Currently running tool call (if any).
    pub running_tool: Option<ActiveToolCard>,
    /// Last 4 streamed lines from the currently running tool (e.g. `bash`).
    pub live_tool_tail: VecDeque<String>,
    /// Tool argument summary per call_id for rich tool cards.
    pub tool_summaries: HashMap<String, (String, Option<u128>)>,
    /// True while an agent prompt turn is executing.
    pub is_busy: bool,
    /// Turn start time for duration & tok/s calculation.
    pub turn_started_at: Option<Instant>,
    /// Live turn phase label (`Thinking`, `Streaming`, `Editing foo.rs`, `Running bash`).
    pub live_phase: String,
    /// Active loop iteration number (1-based).
    pub active_iteration: usize,
    /// Max tool iterations configured on the agent.
    pub max_iterations: usize,
    /// Last turn speed (tokens/sec).
    pub last_tok_per_sec: Option<f64>,
    /// Last turn duration (seconds).
    pub last_duration_secs: Option<f64>,
    /// Pending double Ctrl+C quit confirmation timestamp.
    pub last_ctrl_c: Option<Instant>,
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
    /// Message indices matching `search_query`.
    pub search_matches: Vec<usize>,
    /// Active match index inside `search_matches`.
    pub search_current: usize,
    /// Vertical scroll offset from bottom (0 = pinned to latest).
    pub scroll_from_bottom: u16,
    /// Last computed max scroll (updated on draw).
    pub last_max_scroll: u16,
    /// Number of new streaming chunks received while scrolled up.
    pub unseen_while_scrolled: usize,
    /// Active modal dialog.
    pub modal: ActiveModal,
    /// Filter query shared by palette/model/provider/reverse-search modals.
    pub modal_query: String,
    /// Selected row index inside list modals.
    pub modal_selected: usize,
    /// Active tab inside `ToolsExt` modal (0=Tools, 1=Extensions, 2=MCP).
    pub tools_ext_tab: usize,
    /// Scroll offset inside `/diff` modal.
    pub diff_scroll: u16,
    /// Previous theme stashed while live-previewing inside `ThemePicker`.
    pub theme_before_preview: Option<ThemeKind>,
    /// Masked API key entry buffer for `/login`.
    pub login_buffer: String,
    /// Provider targeted by `/login`.
    pub login_provider: String,
    /// Catalog of available providers `(id, display_name, default_model)`.
    pub available_providers: Vec<(String, String, String)>,
    /// Catalog of tool rows `(name, description, active)`.
    pub tool_rows: Vec<(String, String, bool)>,
    /// Discovered extension rows.
    pub extension_rows: Vec<ExtRow>,
    /// Configured MCP server summaries.
    pub mcp_rows: Vec<String>,
    /// Reusable prompt templates.
    pub templates: Vec<PromptTemplate>,
    /// Copy picker items.
    pub copy_entries: Vec<CopyEntry>,
    /// Diagnostics lines for `/doctor`.
    pub doctor_lines: Vec<(bool, String)>,
    /// Live `todo` items rendered in Inspector.
    pub todo_items: Vec<TodoEntry>,
    /// Git branch name for header/Inspector.
    pub git_branch: Option<String>,
    /// Git modified file count.
    pub git_dirty_count: usize,
    /// Cached Git diff output for `/diff`.
    pub git_diff_text: String,
    /// Parsed per-file diffs `(path, diff)` for interactive `/diff`.
    pub diff_files: Vec<(String, String)>,
    /// Selected file index inside `/diff`.
    pub diff_selected_file: usize,
    /// Files containing unresolved merge conflict markers (`<<<<<<<`).
    pub diff_conflicts: Vec<String>,
    /// Optional inline steer instruction buffer inside `/agents`.
    pub agent_steer_input: Option<String>,
    /// Whether full selected subagent output pane is expanded in `/agents`.
    pub agent_detail_open: bool,
    /// Deferred flag requesting runner to suspend TUI and open `$EDITOR` for prompt.
    pub pending_external_editor: bool,
    /// Interactive `ask` dialog state.
    pub ask_state: Option<AskPromptState>,
    /// Interactive `submit_plan` approval dialog state.
    pub pending_plan: Option<PendingPlan>,
    /// Interactive Y/N confirmation state.
    pub confirm_state: Option<ConfirmState>,
    /// Interactive sensitive-action approval card state.
    pub approval_state: Option<ApprovalModalState>,
    /// Tools allowed for the remainder of this session via Approval modal.
    pub session_allowed_tools: HashSet<String>,
    /// Accumulated per-file diff statistics for the Inspector `Changed files` panel.
    pub file_changes: Vec<FileChangeEntry>,
    /// Inline diff previews attached to transcript messages.
    pub inline_diffs: Vec<InlineDiffRecord>,
    /// Files edited during the currently running turn.
    pub turn_edited_files: usize,
    /// Suggested post-edit verify command (triggered by pressing `v` with empty input).
    pub pending_verify_cmd: Option<String>,
    /// Detected project ecosystem name (e.g. `rust`, `node`, `python`, `go`).
    pub project_ecosystem: Option<String>,
    /// Detected project verifier command (e.g. `cargo check`).
    pub project_verifier_cmd: Option<String>,
    /// Session tool execution counters for live success rate.
    pub tool_calls_ok: usize,
    /// Session failed tool execution counter.
    pub tool_calls_err: usize,
    /// Active toast notifications.
    pub toasts: Vec<Toast>,
    /// Active tool count for sidebar display.
    pub active_tool_count: usize,
    /// Active subagent summaries displayed in the sidebar.
    pub subagent_statuses: Vec<String>,
    /// Structured subagent records displayed in `/agents`.
    pub subagent_records: Vec<SubagentSummary>,
    /// Clickable hitboxes for the bottom touch bar.
    pub touch_regions: Vec<TouchRegion>,
    /// Active mouse/two-tap selection inside the chat transcript.
    pub transcript_selection: Option<TranscriptSelection>,
    /// Two-tap Termux text selection mode (`[Sel]` / `Alt+S`).
    pub selection_mode: bool,
    /// Cached frame geometry & wrapped transcript lines for mouse/touch hit-testing.
    pub ui_cache: UiCache,
    /// Estimated session cost in USD.
    pub estimated_cost_usd: f64,
    /// Equivalent commercial API spend saved using free/local models.
    pub estimated_savings_usd: f64,
    /// Optional compact `jin-bansos` indicator rendered in the header (`relay: ON`, `warp: ON`, etc.).
    pub bansos_indicator: Option<String>,
    /// Pending terminal bell flag consumed by runner.
    pub pending_bell: bool,
    /// Dirty flag: runner only redraws when `true` (saves CPU/battery on Termux).
    pub dirty: bool,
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
        let default_cfg = JinConfig::default();
        let ctx_info = default_cfg.resolve_model_context(&provider, &model);
        let compaction_threshold = default_cfg.effective_compaction_threshold(ctx_info.context_window);
        let tokens = session.token_count();
        let cost = estimate_cost_usd(&provider, &model, tokens);
        let savings = estimate_savings_usd(&provider, &model, tokens);
        let verifier = jin_core::detect_project_verifier(session.workdir());
        let term_caps = TerminalCaps::detect();
        Self {
            session,
            session_tree: Vec::new(),
            tree_selected: 0,
            tree_renaming: None,
            tree_filter: String::new(),
            tree_filtering: false,
            tree_confirm_delete: false,
            active_mode: "default".into(),
            provider,
            model,
            thinking_level,
            has_api_key: true,
            context_limit: ctx_info.context_window,
            compaction_threshold,
            context_source: ctx_info.source,
            is_free_model: ctx_info.is_free,
            model_context_cache: HashMap::new(),
            last_usage_input_tokens: None,
            last_usage_output_tokens: 0,
            theme,
            language: Lang::En,
            keybindings,
            term_caps,
            transparent_bg: false,
            ascii_mode: term_caps.ascii_fallback,
            compact_density: false,
            show_touch_bar: false,
            bell_enabled: false,
            sidebar_width: 28,
            sidebar_sections: SidebarSections::default(),
            input: InputBuffer::new(),
            input_scroll_y: 0,
            drafts: HashMap::new(),
            history: Vec::new(),
            history_idx: None,
            prompt_queue: VecDeque::new(),
            attachments: Vec::new(),
            suggestion_idx: 0,
            streaming_text: String::new(),
            streaming_thinking: String::new(),
            running_tool: None,
            live_tool_tail: VecDeque::new(),
            tool_summaries: HashMap::new(),
            is_busy: false,
            turn_started_at: None,
            live_phase: String::new(),
            active_iteration: 0,
            max_iterations: default_cfg.max_tool_iterations,
            last_tok_per_sec: None,
            last_duration_secs: None,
            last_ctrl_c: None,
            spinner_tick: 0,
            tools_expanded: false,
            sidebar_visible: true,
            focus_mode: false,
            search_query: None,
            search_matches: Vec::new(),
            search_current: 0,
            scroll_from_bottom: 0,
            last_max_scroll: 0,
            unseen_while_scrolled: 0,
            modal: ActiveModal::None,
            modal_query: String::new(),
            modal_selected: 0,
            tools_ext_tab: 0,
            diff_scroll: 0,
            theme_before_preview: None,
            login_buffer: String::new(),
            login_provider: String::new(),
            available_providers: Vec::new(),
            tool_rows: Vec::new(),
            extension_rows: Vec::new(),
            mcp_rows: Vec::new(),
            templates: Vec::new(),
            copy_entries: Vec::new(),
            doctor_lines: Vec::new(),
            todo_items: Vec::new(),
            git_branch: None,
            git_dirty_count: 0,
            git_diff_text: String::new(),
            diff_files: Vec::new(),
            diff_selected_file: 0,
            diff_conflicts: Vec::new(),
            agent_steer_input: None,
            agent_detail_open: false,
            pending_external_editor: false,
            ask_state: None,
            pending_plan: None,
            confirm_state: None,
            approval_state: None,
            session_allowed_tools: HashSet::new(),
            file_changes: Vec::new(),
            inline_diffs: Vec::new(),
            turn_edited_files: 0,
            pending_verify_cmd: None,
            project_ecosystem: verifier.as_ref().map(|v| v.ecosystem.clone()),
            project_verifier_cmd: verifier.map(|v| {
                if !v.test_cmd.is_empty() {
                    v.test_cmd.join(" ")
                } else {
                    v.check_cmd.join(" ")
                }
            }),
            tool_calls_ok: 0,
            tool_calls_err: 0,
            toasts: Vec::new(),
            active_tool_count,
            subagent_statuses: Vec::new(),
            subagent_records: Vec::new(),
            touch_regions: Vec::new(),
            transcript_selection: None,
            selection_mode: false,
            ui_cache: UiCache::default(),
            estimated_cost_usd: cost,
            estimated_savings_usd: savings,
            bansos_indicator: jin_core::bansos::status_bar_text(),
            pending_bell: false,
            dirty: true,
            should_quit: false,
        }
    }

    /// Returns the current spinner glyph.
    pub fn spinner_glyph(&self) -> &'static str {
        let frames = if self.ascii_mode {
            SPINNER_FRAMES_ASCII
        } else {
            SPINNER_FRAMES_UNICODE
        };
        frames[self.spinner_tick % frames.len()]
    }

    /// Marks the UI dirty so the event loop redraws on the next tick.
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// Returns the most accurate current token count (real provider usage if known, else heuristic).
    pub fn active_context_tokens(&self) -> usize {
        self.last_usage_input_tokens
            .map(|inp| inp.saturating_add(self.last_usage_output_tokens))
            .filter(|&v| v > 0)
            .unwrap_or_else(|| self.session.token_count())
    }

    /// Recomputes `context_limit`, `compaction_threshold`, cost, and savings from active model & tokens.
    pub fn refresh_metrics(&mut self) {
        let mut cfg = JinConfig::default();
        cfg.model_context_cache = self.model_context_cache.clone();
        self.refresh_metrics_with_config(&cfg);
    }

    /// Recomputes model context & cost metrics using a live [`JinConfig`].
    pub fn refresh_metrics_with_config(&mut self, cfg: &JinConfig) {
        let info = cfg.resolve_model_context(&self.provider, &self.model);
        self.context_limit = info.context_window;
        self.compaction_threshold = cfg.effective_compaction_threshold(info.context_window);
        self.context_source = info.source;
        self.is_free_model = info.is_free;
        self.model_context_cache = cfg.model_context_cache.clone();
        self.max_iterations = cfg.max_tool_iterations;
        let tokens = self.active_context_tokens();
        self.estimated_cost_usd = estimate_cost_usd(&self.provider, &self.model, tokens);
        self.estimated_savings_usd = estimate_savings_usd(&self.provider, &self.model, tokens);
    }

    /// Refreshes detected project ecosystem and verifier command for `session.workdir()`.
    pub fn refresh_project_info(&mut self) {
        let verifier = jin_core::detect_project_verifier(self.session.workdir());
        self.project_ecosystem = verifier.as_ref().map(|v| v.ecosystem.clone());
        self.project_verifier_cmd = verifier.map(|v| {
            if !v.test_cmd.is_empty() {
                v.test_cmd.join(" ")
            } else {
                v.check_cmd.join(" ")
            }
        });
    }

    /// Computes live streaming throughput (`tok/s`) when busy and emitting text/thinking.
    pub fn live_tok_per_sec(&self) -> Option<f64> {
        if !self.is_busy {
            return self.last_tok_per_sec;
        }
        let started = self.turn_started_at?;
        let chars = self.streaming_text.len() + self.streaming_thinking.len();
        let secs = started.elapsed().as_secs_f64();
        if chars >= 12 && secs >= 0.25 {
            Some((chars as f64 / 4.0) / secs)
        } else {
            None
        }
    }

    /// Collects recent error lines from the session for `@errors` expansion.
    pub fn recent_session_errors(&self) -> Vec<String> {
        self.session
            .messages()
            .iter()
            .rev()
            .filter(|m| {
                (m.role == Role::System && m.content.starts_with("Error:"))
                    || (m.role == Role::Tool && m.tool_success == Some(false))
            })
            .take(8)
            .map(|m| {
                let first: String = m.content.lines().next().unwrap_or("").chars().take(180).collect();
                if let Some(ref tool) = m.tool_name {
                    format!("[tool:{tool}] {first}")
                } else {
                    first
                }
            })
            .collect()
    }

    /// Jumps scroll offset to the previous (`prev = true`) or next user turn.
    /// Returns `Some((turn_number_1based, total_turns))` when turns exist.
    pub fn jump_turn(&mut self, prev: bool) -> Option<(usize, usize)> {
        let user_indices: Vec<usize> = self
            .session
            .messages()
            .iter()
            .enumerate()
            .filter_map(|(i, m)| (m.role == Role::User).then_some(i))
            .collect();
        if user_indices.is_empty() {
            return None;
        }
        let total = self.session.messages().len().max(1);
        let current_ratio = if self.last_max_scroll == 0 {
            1.0
        } else {
            1.0 - (self.scroll_from_bottom as f64 / self.last_max_scroll as f64)
        };
        let approx_msg = (current_ratio * total as f64).round() as usize;
        let target_pos = if prev {
            user_indices
                .iter()
                .rposition(|&idx| idx + 1 < approx_msg)
                .unwrap_or(0)
        } else {
            user_indices
                .iter()
                .position(|&idx| idx > approx_msg)
                .unwrap_or(user_indices.len() - 1)
        };
        let target_idx = user_indices[target_pos];
        jump_approx_to_message(self, target_idx);
        if target_pos == user_indices.len() - 1 && !prev {
            self.scroll_from_bottom = 0;
            self.unseen_while_scrolled = 0;
        }
        self.dirty = true;
        Some((target_pos + 1, user_indices.len()))
    }

    /// Returns inline diff record(s) associated with transcript message index `msg_idx`.
    pub fn inline_diffs_for(&self, msg_idx: usize) -> Vec<&InlineDiffRecord> {
        self.inline_diffs.iter().filter(|d| d.msg_idx == msg_idx).collect()
    }

    /// Refreshes the compact `jin-bansos` status indicator without touching disk unnecessarily.
    pub fn refresh_bansos_indicator(&mut self) {
        let next = jin_core::bansos::status_bar_text();
        if next != self.bansos_indicator {
            self.bansos_indicator = next;
            self.dirty = true;
        }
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
        self.dirty = true;
    }

    /// Removes expired toasts and returns true if any were removed.
    pub fn prune_toasts(&mut self) -> bool {
        let before = self.toasts.len();
        let now = Instant::now();
        self.toasts
            .retain(|t| now.saturating_duration_since(t.created_at) < t.ttl);
        let changed = self.toasts.len() != before;
        if changed {
            self.dirty = true;
        }
        changed
    }

    /// Returns matching slash-command, argument, or `@context` mention suggestions.
    pub fn slash_suggestions(&self) -> Vec<(String, String)> {
        let text = self.input.as_str();
        if !text.starts_with('/') {
            if let Some((_, tok)) = self.input.active_at_token() {
                return suggest_at_mentions(self.session.workdir(), tok);
            }
            return Vec::new();
        }
        if let Some(space_pos) = text.find(' ') {
            let cmd = &text[..space_pos];
            let arg = text[space_pos + 1..].to_ascii_lowercase();
            return match cmd {
                "/theme" => ThemeKind::ALL
                    .iter()
                    .map(|t| t.as_str())
                    .filter(|n| n.starts_with(&arg))
                    .map(|n| (format!("/theme {n}"), "theme".into()))
                    .collect(),
                "/lang" => ["en", "es"]
                    .iter()
                    .filter(|n| n.starts_with(&arg))
                    .map(|n| (format!("/lang {n}"), "language".into()))
                    .collect(),
                "/thinking" => ["off", "low", "medium", "high"]
                    .iter()
                    .filter(|n| n.starts_with(&arg))
                    .map(|n| (format!("/thinking {n}"), "reasoning effort".into()))
                    .collect(),
                "/export" => ["md", "json"]
                    .iter()
                    .filter(|n| n.starts_with(&arg))
                    .map(|n| (format!("/export {n}"), "export format".into()))
                    .collect(),
                "/mode" => [
                    ("default", "Balanced software engineering agent"),
                    ("chat", "Concise conversational assistant"),
                    ("code", "Focused coding, minimal chatter"),
                    ("plan", "Architecture & step-by-step planning first"),
                    ("review", "Critical code reviewer & bug hunter"),
                ]
                .iter()
                .filter(|(n, _)| n.starts_with(&arg))
                .map(|(n, d)| (format!("/mode {n}"), (*d).into()))
                .collect(),
                "/logs" => ["10", "25", "50", "100"]
                    .iter()
                    .filter(|n| n.starts_with(&arg))
                    .map(|n| (format!("/logs {n}"), "recent log lines".into()))
                    .collect(),
                "/queue" => [("clear", "Clear all queued prompts")]
                    .iter()
                    .filter(|(n, _)| n.starts_with(&arg))
                    .map(|(n, d)| (format!("/queue {n}"), (*d).into()))
                    .collect(),
                "/rollback" => ["1", "2", "3", "5"]
                    .iter()
                    .filter(|n| n.starts_with(&arg))
                    .map(|n| (format!("/rollback {n}"), "checkpoints to restore".into()))
                    .collect(),
                "/sessions" | "/resume" | "/delete" => self
                    .session_tree
                    .iter()
                    .filter(|s| {
                        arg.is_empty()
                            || fuzzy_match(&s.name, &arg)
                            || s.id.to_ascii_lowercase().starts_with(&arg)
                    })
                    .take(12)
                    .map(|s| {
                        let short_id: String = s.id.chars().take(8).collect();
                        (format!("{cmd} {short_id}"), s.name.clone())
                    })
                    .collect(),
                "/provider" => self
                    .available_providers
                    .iter()
                    .filter(|(id, name, _)| fuzzy_match(id, &arg) || fuzzy_match(name, &arg))
                    .map(|(id, name, _)| (format!("/provider {id}"), name.clone()))
                    .collect(),
                "/model" => self
                    .filtered_models_with_query(&arg)
                    .into_iter()
                    .map(|(id, _, m)| (format!("/model {m}"), id))
                    .collect(),
                "/bansos" => [
                    ("status", "Show proxy, relay pool, WARP & model health"),
                    ("install", "Install embedded jin-bansos extension"),
                    ("uninstall", "Remove jin-bansos extension & provider"),
                    ("on", "Enable cloud relay egress"),
                    ("off", "Disable relay (use WARP or direct)"),
                    ("list", "List saved cloud relays"),
                    ("refresh-models", "Fetch live free OpenCode + KiloCode models"),
                    ("url", "Save & activate relay URL (/bansos url <URL>)"),
                    ("use", "Switch active relay URL (/bansos use <URL>)"),
                    ("remove", "Delete saved relay (/bansos remove <URL>)"),
                    ("deploy", "Deploy Cloudflare Worker (/bansos deploy <TOKEN>)"),
                    ("deploy vercel", "Deploy Vercel Edge relay (/bansos deploy vercel <TOKEN>)"),
                    ("warp", "Show WARP /64 IPv6 status"),
                    ("warp setup", "Install wgcf + wireproxy (SHA-256 verified)"),
                    ("warp on", "Start WARP SOCKS/HTTP proxy egress"),
                    ("warp off", "Stop WARP proxy"),
                    ("warp hop", "Force rotate to a fresh IPv6 /64 block"),
                    ("warp status", "Inspect WARP IP, hops & spent blocks"),
                    ("warp proactive on", "Enable automatic proactive /64 rotation"),
                    ("warp proactive off", "Disable proactive /64 rotation"),
                    ("show", "Show bansos status indicator in header"),
                    ("hide", "Hide bansos status indicator from header"),
                ]
                .iter()
                .filter(|(sub, desc)| sub.starts_with(&arg) || fuzzy_match(desc, &arg))
                .map(|(sub, desc)| (format!("/bansos {sub}"), (*desc).into()))
                .collect(),
                _ => Vec::new(),
            };
        }
        let needle = text.to_ascii_lowercase();
        SLASH_COMMANDS
            .iter()
            .filter(|(cmd, _)| cmd.starts_with(&needle))
            .map(|(cmd, desc)| ((*cmd).to_string(), (*desc).to_string()))
            .collect()
    }

    /// Returns filtered command palette rows matching `modal_query`.
    pub fn filtered_palette(&self) -> Vec<(String, String)> {
        SLASH_COMMANDS
            .iter()
            .filter(|(cmd, desc)| {
                fuzzy_match(cmd, &self.modal_query) || fuzzy_match(desc, &self.modal_query)
            })
            .map(|(c, d)| ((*c).to_string(), (*d).to_string()))
            .collect()
    }

    /// Returns sessions matching `tree_filter` inside the unified `/sessions` / `/tree` modal.
    pub fn filtered_session_tree(&self) -> Vec<&SessionTreeEntry> {
        let q = self.tree_filter.trim().to_ascii_lowercase();
        if q.is_empty() {
            return self.session_tree.iter().collect();
        }
        self.session_tree
            .iter()
            .filter(|s| {
                fuzzy_match(&s.name, &q)
                    || s.id.to_ascii_lowercase().contains(&q)
                    || s.workdir.to_ascii_lowercase().contains(&q)
            })
            .collect()
    }

    /// Returns providers matching `modal_query`.
    pub fn filtered_providers(&self) -> Vec<(String, String, String)> {
        let q = self.modal_query.to_ascii_lowercase();
        self.available_providers
            .iter()
            .filter(|(id, name, _)| {
                q.is_empty()
                    || id.to_ascii_lowercase().contains(&q)
                    || name.to_ascii_lowercase().contains(&q)
            })
            .cloned()
            .collect()
    }

    /// Returns selectable models matching `modal_query`, including live `bansos` free models when installed.
    pub fn filtered_models(&self) -> Vec<(String, String, String)> {
        self.filtered_models_with_query(&self.modal_query)
    }

    /// Returns themes matching `modal_query`.
    pub fn filtered_themes(&self) -> Vec<ThemeKind> {
        let q = self.modal_query.trim().to_ascii_lowercase();
        let mut out: Vec<ThemeKind> = ThemeKind::ALL
            .iter()
            .copied()
            .filter(|t| {
                q.is_empty()
                    || t.as_str().contains(&q)
                    || t.description().to_ascii_lowercase().contains(&q)
                    || fuzzy_match(t.as_str(), &q)
                    || fuzzy_match(t.description(), &q)
                    || (q == "light" && t.is_light())
                    || (q == "dark" && !t.is_light())
            })
            .collect();
        if !q.is_empty() {
            out.sort_by_key(|t| {
                if t.as_str().contains(&q) {
                    0u8
                } else if t.description().to_ascii_lowercase().contains(&q) {
                    1
                } else {
                    2
                }
            });
        }
        out
    }

    /// Opens the live-preview theme picker, pre-selecting the current active theme.
    pub fn open_theme_picker(&mut self) {
        self.theme_before_preview = Some(self.theme);
        self.modal_query.clear();
        self.modal_selected = ThemeKind::ALL
            .iter()
            .position(|&t| t == self.theme)
            .unwrap_or(0);
        self.modal = ActiveModal::ThemePicker;
        self.dirty = true;
    }

    fn filtered_models_with_query(&self, query: &str) -> Vec<(String, String, String)> {
        let q = query.trim().to_ascii_lowercase();
        let mut combined = self.available_providers.clone();
        if jin_core::bansos::is_extension_installed()
            || self.provider == "bansos"
            || self.available_providers.iter().any(|(id, _, _)| id == "bansos")
        {
            for m in jin_core::bansos::get_alive_catalog() {
                if !combined
                    .iter()
                    .any(|(pid, _, model_id)| pid == "bansos" && model_id == &m.def.id)
                {
                    combined.push((
                        "bansos".to_string(),
                        format!("Bansos ({})", m.source.as_str()),
                        m.def.id,
                    ));
                }
            }
        }
        combined
            .into_iter()
            .filter(|(id, name, m)| {
                q.is_empty()
                    || id.to_ascii_lowercase().contains(&q)
                    || name.to_ascii_lowercase().contains(&q)
                    || m.to_ascii_lowercase().contains(&q)
            })
            .collect()
    }

    /// Returns filtered reverse history entries matching `modal_query`.
    pub fn filtered_reverse_history(&self) -> Vec<String> {
        self.history
            .iter()
            .rev()
            .filter(|h| fuzzy_match(h, &self.modal_query))
            .cloned()
            .collect()
    }

    /// Recomputes `search_matches` for the current `search_query`.
    pub fn recompute_search_matches(&mut self) {
        self.search_matches.clear();
        self.search_current = 0;
        let Some(ref q) = self.search_query else {
            return;
        };
        let needle = q.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return;
        }
        for (idx, msg) in self.session.messages().iter().enumerate() {
            if msg.content.to_ascii_lowercase().contains(&needle) {
                self.search_matches.push(idx);
            }
        }
    }

    /// Builds copyable entries from the latest assistant messages (code blocks + full reply).
    pub fn rebuild_copy_entries(&mut self) {
        let mut entries = Vec::new();
        if !self.streaming_text.is_empty() {
            for (i, (lang, code)) in extract_code_blocks(&self.streaming_text).into_iter().enumerate() {
                let tag = if lang.is_empty() { "code" } else { lang.as_str() };
                entries.push(CopyEntry {
                    label: format!("streaming #{}: {tag} ({}B)", i + 1, code.len()),
                    content: code,
                });
            }
        }
        for msg in self.session.messages().iter().rev() {
            if msg.role == Role::Assistant {
                for (i, (lang, code)) in extract_code_blocks(&msg.content).into_iter().enumerate().rev() {
                    let tag = if lang.is_empty() { "code" } else { lang.as_str() };
                    entries.push(CopyEntry {
                        label: format!("Block {} ({tag}, {}B)", i + 1, code.len()),
                        content: code,
                    });
                }
                entries.push(CopyEntry {
                    label: format!("Last full reply ({}B)", msg.content.len()),
                    content: msg.content.clone(),
                });
                break;
            }
        }
        self.copy_entries = entries;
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

    /// Returns pinned message indices with compact excerpts.
    pub fn pinned_entries(&self) -> Vec<(usize, String)> {
        self.session
            .messages()
            .iter()
            .enumerate()
            .filter(|(_, m)| m.pinned)
            .map(|(i, m)| {
                let first: String = m
                    .content
                    .lines()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("(empty)")
                    .chars()
                    .take(64)
                    .collect();
                (i, format!("#{i} {first}"))
            })
            .collect()
    }

    /// Saves the active unsubmitted input draft under the current session ID before switching.
    pub fn save_current_draft(&mut self) {
        let key = self.session.id.to_string();
        let text = self.input.as_str().to_string();
        if text.is_empty() {
            self.drafts.remove(&key);
        } else {
            self.drafts.insert(key, text);
        }
    }

    /// Restores any saved unsubmitted draft for `session_id` into `self.input`.
    pub fn restore_draft_for(&mut self, session_id: &str) {
        self.history_idx = None;
        self.input_scroll_y = 0;
        if let Some(draft) = self.drafts.get(session_id).cloned() {
            self.input.set(draft);
        } else {
            self.input.clear();
        }
        self.dirty = true;
    }

    /// Clears any active transcript highlight and exits two-tap selection mode.
    pub fn clear_transcript_selection(&mut self) {
        if self.transcript_selection.take().is_some() || self.selection_mode {
            self.selection_mode = false;
            self.dirty = true;
        }
    }

    /// Adjusts `input_scroll_y` so the active input cursor row stays visible in the prompt box.
    pub fn ensure_input_cursor_visible(&mut self, visible_rows: usize) {
        let vis = visible_rows.max(1);
        let cur = self.ui_cache.input_layout.cursor_row;
        let scroll = self.input_scroll_y as usize;
        if cur < scroll {
            self.input_scroll_y = cur as u16;
        } else if cur >= scroll + vis {
            self.input_scroll_y = (cur + 1 - vis) as u16;
        }
        let max_scroll = self.ui_cache.input_layout.rows.len().saturating_sub(vis);
        if (self.input_scroll_y as usize) > max_scroll {
            self.input_scroll_y = max_scroll as u16;
        }
    }

    /// Extracts plain text covered by `transcript_selection` from `ui_cache.wrapped_transcript_plain`.
    pub fn extract_selected_transcript_text(&self) -> Option<String> {
        let sel = self.transcript_selection?;
        if sel.is_empty() || self.ui_cache.wrapped_transcript_plain.is_empty() {
            return None;
        }
        let (start, end) = sel.ordered();
        let last_idx = self.ui_cache.wrapped_transcript_plain.len().saturating_sub(1);
        let r0 = start.row.min(last_idx);
        let r1 = end.row.min(last_idx);
        let mut out_lines = Vec::new();
        for r in r0..=r1 {
            let line = &self.ui_cache.wrapped_transcript_plain[r];
            let c_from = if r == r0 { start.col } else { 0 };
            let c_to = if r == r1 { end.col } else { u16::MAX };
            let slice = slice_plain_by_display_cols(line, c_from, c_to);
            out_lines.push(slice.trim_end().to_string());
        }
        let joined = out_lines.join("\n");
        if joined.trim().is_empty() {
            None
        } else {
            Some(joined)
        }
    }
}

fn slice_plain_by_display_cols(line: &str, col_from: u16, col_to: u16) -> String {
    if col_to <= col_from {
        return String::new();
    }
    let mut out = String::new();
    let mut col: u16 = 0;
    for ch in line.chars() {
        let w = if ch.is_ascii() {
            if ch.is_control() { 0 } else { 1 }
        } else {
            let mut buf = [0u8; 4];
            let s: &str = &*ch.encode_utf8(&mut buf);
            Span::raw(s).width() as u16
        };
        let end_col = col.saturating_add(w);
        if end_col > col_from && col < col_to {
            out.push(ch);
        }
        col = end_col;
        if col >= col_to {
            break;
        }
    }
    out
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
    /// Toggle compact/comfortable reading density.
    ToggleDensity,
    /// Jump transcript scroll to bottom.
    JumpLatest,
    /// Scroll transcript up/down by delta lines.
    Scroll(i16),
    /// Set active search highlight query.
    SetSearch(Option<String>),
    /// Advance to next search match.
    SearchNext,
    /// Step back to previous search match.
    SearchPrev,
    /// Push a toast notification.
    Toast {
        /// Toast text.
        message: String,
        /// Error styling flag.
        is_error: bool,
    },
    /// Active turn was cancelled by user.
    TurnCancelled,
    /// Request exit.
    Quit,
}

/// Pure Elm reducer applying `event` to `state`.
pub fn update(state: &mut AppState, event: AppEvent) {
    match event {
        AppEvent::Tick => {
            if state.is_busy {
                state.spinner_tick = state.spinner_tick.wrapping_add(1);
                state.dirty = true;
            }
            state.prune_toasts();
        }
        AppEvent::ToggleSidebar => {
            state.sidebar_visible = !state.sidebar_visible;
            state.dirty = true;
        }
        AppEvent::CycleTheme => {
            state.theme = state.theme.next();
            state.push_toast(format!("Theme: {}", state.theme.as_str()), false);
        }
        AppEvent::ToggleFocus => {
            state.focus_mode = !state.focus_mode;
            let key = if state.focus_mode { "focus_on" } else { "focus_off" };
            state.push_toast(tr(state.language, key), false);
        }
        AppEvent::ToggleTools => {
            state.tools_expanded = !state.tools_expanded;
            let key = if state.tools_expanded {
                "cards_expanded"
            } else {
                "cards_collapsed"
            };
            state.push_toast(tr(state.language, key), false);
        }
        AppEvent::ToggleDensity => {
            state.compact_density = !state.compact_density;
            state.push_toast(
                if state.compact_density {
                    "Density: compact"
                } else {
                    "Density: comfortable"
                },
                false,
            );
        }
        AppEvent::JumpLatest => {
            state.scroll_from_bottom = 0;
            state.unseen_while_scrolled = 0;
            state.dirty = true;
        }
        AppEvent::Scroll(delta) => {
            if delta > 0 {
                state.scroll_from_bottom = state
                    .scroll_from_bottom
                    .saturating_add(delta as u16)
                    .min(state.last_max_scroll.max(state.scroll_from_bottom.saturating_add(delta as u16)));
            } else {
                state.scroll_from_bottom = state
                    .scroll_from_bottom
                    .saturating_sub(delta.unsigned_abs());
                if state.scroll_from_bottom == 0 {
                    state.unseen_while_scrolled = 0;
                }
            }
            state.dirty = true;
        }
        AppEvent::SetSearch(query) => {
            state.search_query = query.filter(|s| !s.trim().is_empty());
            state.recompute_search_matches();
            state.dirty = true;
        }
        AppEvent::SearchNext => {
            if !state.search_matches.is_empty() {
                state.search_current = (state.search_current + 1) % state.search_matches.len();
                jump_approx_to_message(state, state.search_matches[state.search_current]);
                state.dirty = true;
            }
        }
        AppEvent::SearchPrev => {
            if !state.search_matches.is_empty() {
                state.search_current = if state.search_current == 0 {
                    state.search_matches.len() - 1
                } else {
                    state.search_current - 1
                };
                jump_approx_to_message(state, state.search_matches[state.search_current]);
                state.dirty = true;
            }
        }
        AppEvent::Toast { message, is_error } => {
            state.push_toast(message, is_error);
        }
        AppEvent::TurnCancelled => {
            if !state.streaming_text.is_empty() || !state.streaming_thinking.is_empty() {
                let partial = if state.streaming_text.is_empty() {
                    String::new()
                } else {
                    format!("{}\n\n_(cancelled)_", state.streaming_text)
                };
                let thinking = if state.streaming_thinking.is_empty() {
                    None
                } else {
                    Some(std::mem::take(&mut state.streaming_thinking))
                };
                state.session.add_assistant_message(&partial, thinking, Vec::new());
            }
            state.streaming_text.clear();
            state.streaming_thinking.clear();
            state.running_tool = None;
            state.live_tool_tail.clear();
            state.is_busy = false;
            state.live_phase.clear();
            state.active_iteration = 0;
            state.turn_started_at = None;
            state.push_toast(tr(state.language, "turn_cancelled"), false);
        }
        AppEvent::Quit => {
            state.should_quit = true;
            state.dirty = true;
        }
        AppEvent::Agent(ae) => match ae {
            AgentEvent::ThinkingStarted { iteration } => {
                state.is_busy = true;
                state.active_iteration = iteration;
                state.live_phase = "Thinking".into();
                if state.turn_started_at.is_none() {
                    state.turn_started_at = Some(Instant::now());
                }
                state.dirty = true;
            }
            AgentEvent::TokenChunk { text } => {
                state.streaming_text.push_str(&text);
                state.live_phase = "Streaming".into();
                if state.scroll_from_bottom > 0 {
                    state.unseen_while_scrolled = state.unseen_while_scrolled.saturating_add(1);
                }
                state.dirty = true;
            }
            AgentEvent::ThinkingChunk { text } => {
                state.streaming_thinking.push_str(&text);
                state.live_phase = "Thinking".into();
                state.dirty = true;
            }
            AgentEvent::UsageUpdated {
                input_tokens,
                output_tokens,
            } => {
                if input_tokens > 0 {
                    state.last_usage_input_tokens = Some(input_tokens);
                }
                state.last_usage_output_tokens = output_tokens;
                let tokens = state.active_context_tokens();
                state.estimated_cost_usd = estimate_cost_usd(&state.provider, &state.model, tokens);
                state.estimated_savings_usd = estimate_savings_usd(&state.provider, &state.model, tokens);
                state.dirty = true;
            }
            AgentEvent::FileChanged {
                path,
                tool: _,
                additions,
                deletions,
                diff,
            } => {
                state.turn_edited_files = state.turn_edited_files.saturating_add(1);
                let msg_idx = state.session.messages().len().saturating_sub(1);
                state.inline_diffs.push(InlineDiffRecord {
                    msg_idx,
                    path: path.clone(),
                    additions,
                    deletions,
                    diff: diff.clone(),
                });
                if let Some(existing) = state.file_changes.iter_mut().find(|f| f.path == path) {
                    existing.additions = existing.additions.saturating_add(additions);
                    existing.deletions = existing.deletions.saturating_add(deletions);
                    existing.last_diff = diff;
                } else {
                    state.file_changes.push(FileChangeEntry {
                        path,
                        additions,
                        deletions,
                        last_diff: diff,
                    });
                }
                state.dirty = true;
            }
            AgentEvent::ToolExecutionStarted {
                call_id,
                tool,
                args,
            } => {
                flush_streaming_buffers(state, None);
                let summary = summarize_tool_args(&tool, &args);
                let short_target: String = summary
                    .rsplit('/')
                    .next()
                    .unwrap_or(&summary)
                    .chars()
                    .take(24)
                    .collect();
                state.live_phase = match tool.as_str() {
                    "edit" | "write" | "hashline_edit" | "multi_edit" if !short_target.is_empty() => {
                        format!("Editing {short_target}")
                    }
                    "read" | "symbol_outline" if !short_target.is_empty() => {
                        format!("Reading {short_target}")
                    }
                    "grep" | "ast_grep" | "find" => "Searching".into(),
                    "run_tests" => "Running tests".into(),
                    _ => format!("Running {tool}"),
                };
                state
                    .tool_summaries
                    .insert(call_id.clone(), (summary.clone(), None));
                if tool == "submit_plan" {
                    if let Some(plan) = parse_submit_plan_args(&args) {
                        state.pending_plan = Some(plan);
                        state.modal_selected = 0;
                        state.modal = ActiveModal::PlanApproval;
                    }
                }
                state.live_tool_tail.clear();
                state.running_tool = Some(ActiveToolCard {
                    call_id,
                    tool,
                    args: summary,
                    started_at: Instant::now(),
                });
                state.dirty = true;
            }
            AgentEvent::ToolProgress { line, .. } => {
                let clean = line.trim_end();
                if !clean.is_empty() {
                    while state.live_tool_tail.len() >= 4 {
                        state.live_tool_tail.pop_front();
                    }
                    state.live_tool_tail.push_back(clean.to_string());
                    state.dirty = true;
                }
            }
            AgentEvent::ToolExecutionFinished {
                call_id,
                tool,
                result,
                success,
            } => {
                let elapsed_ms = state
                    .running_tool
                    .as_ref()
                    .filter(|c| c.call_id == call_id)
                    .map(|c| c.started_at.elapsed().as_millis());
                if let Some(entry) = state.tool_summaries.get_mut(&call_id) {
                    entry.1 = elapsed_ms;
                }
                if tool == "todo" && success {
                    state.todo_items = parse_todo_output(&result);
                }
                if success {
                    state.tool_calls_ok = state.tool_calls_ok.saturating_add(1);
                } else {
                    state.tool_calls_err = state.tool_calls_err.saturating_add(1);
                }
                state.running_tool = None;
                state.live_tool_tail.clear();
                state.session.add_tool_result(&call_id, &tool, &result, success);
                if !success {
                    state.push_toast(format!("Tool '{tool}' failed"), true);
                }
                state.dirty = true;
            }
            AgentEvent::CompactionTriggered {
                original_tokens,
                new_tokens,
                projected_tools,
            } => {
                state.last_usage_input_tokens = None;
                state.refresh_metrics();
                state.push_toast(
                    format!("Compacted {original_tokens} -> {new_tokens} tok ({projected_tools} tools)"),
                    false,
                );
            }
            AgentEvent::SubagentWakeup { event } => match event {
                SubagentEvent::Started { id, name } => {
                    state.subagent_statuses.push(format!("… {name}"));
                    state.subagent_records.push(SubagentSummary {
                        id: id.to_string(),
                        name,
                        status: "running".into(),
                        detail: String::new(),
                    });
                    state.dirty = true;
                }
                SubagentEvent::Completed { id, name, result } => {
                    update_subagent_record(state, &id.to_string(), &name, "completed", &result);
                    state.subagent_statuses.push(format!("✓ {name}"));
                    if state.bell_enabled {
                        state.pending_bell = true;
                    }
                    state.push_toast(format!("Subagent '{name}' done"), false);
                }
                SubagentEvent::Failed { id, name, error } => {
                    update_subagent_record(state, &id.to_string(), &name, "failed", &error);
                    state.subagent_statuses.push(format!("✗ {name}"));
                    if state.bell_enabled {
                        state.pending_bell = true;
                    }
                    state.push_toast(format!("Subagent '{name}' failed: {error}"), true);
                }
                SubagentEvent::Stopped { id, name } => {
                    update_subagent_record(state, &id.to_string(), &name, "stopped", "stopped by user");
                    state.subagent_statuses.push(format!("■ {name}"));
                    state.push_toast(format!("Subagent '{name}' stopped"), false);
                }
            },
            AgentEvent::IterationFinished { .. } => {
                if flush_streaming_buffers(state, None) {
                    state.dirty = true;
                }
            }
            AgentEvent::Finished { response, .. } => {
                if !response.is_empty() || !state.streaming_text.is_empty() || !state.streaming_thinking.is_empty() {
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
                    let approx_tokens = body.len().max(1) as f64 / 4.0;
                    if let Some(started) = state.turn_started_at.take() {
                        let secs = started.elapsed().as_secs_f64().max(0.05);
                        state.last_duration_secs = Some(secs);
                        state.last_tok_per_sec = Some(approx_tokens / secs);
                        if state.bell_enabled && secs >= 5.0 {
                            state.pending_bell = true;
                        }
                    }
                    state.session.add_assistant_message(&body, thinking, Vec::new());
                } else {
                    state.turn_started_at = None;
                }
                state.streaming_text.clear();
                state.streaming_thinking.clear();
                state.running_tool = None;
                state.live_tool_tail.clear();
                state.is_busy = false;
                state.live_phase.clear();
                if state.turn_edited_files > 0 {
                    if let Some(ref cmd) = state.project_verifier_cmd {
                        state.pending_verify_cmd = Some(cmd.clone());
                    }
                    state.turn_edited_files = 0;
                }
                if state.scroll_from_bottom == 0 {
                    state.unseen_while_scrolled = 0;
                }
                state.refresh_metrics();
                state.recompute_search_matches();
                state.dirty = true;
            }
            AgentEvent::Error { message } => {
                flush_streaming_buffers(state, Some("_(incomplete: stream interrupted)_"));
                state.is_busy = false;
                state.running_tool = None;
                state.live_tool_tail.clear();
                state.live_phase.clear();
                state.turn_started_at = None;
                state.turn_edited_files = 0;
                state.push_toast(message.clone(), true);
                state
                    .session
                    .add_system_message(&format!("Error: {message}"));
                state.dirty = true;
            }
        },
    }
}

fn flush_streaming_buffers(state: &mut AppState, suffix: Option<&str>) -> bool {
    if state.streaming_text.is_empty() && state.streaming_thinking.is_empty() {
        return false;
    }
    let text = if state.streaming_text.is_empty() {
        String::new()
    } else if let Some(sfx) = suffix {
        format!("{}\n\n{sfx}", state.streaming_text)
    } else {
        std::mem::take(&mut state.streaming_text)
    };
    state.streaming_text.clear();
    let thinking = if state.streaming_thinking.is_empty() {
        None
    } else {
        Some(std::mem::take(&mut state.streaming_thinking))
    };
    state.session.add_assistant_message(&text, thinking, Vec::new());
    true
}

fn update_subagent_record(state: &mut AppState, id: &str, name: &str, status: &str, detail: &str) {
    if let Some(rec) = state.subagent_records.iter_mut().find(|r| r.id == id) {
        rec.status = status.to_string();
        rec.detail = detail.chars().take(120).collect();
    } else {
        state.subagent_records.push(SubagentSummary {
            id: id.to_string(),
            name: name.to_string(),
            status: status.to_string(),
            detail: detail.chars().take(120).collect(),
        });
    }
}

fn jump_approx_to_message(state: &mut AppState, msg_idx: usize) {
    let total = state.session.messages().len().max(1);
    let from_end = total.saturating_sub(msg_idx + 1);
    let ratio = from_end as f64 / total as f64;
    state.scroll_from_bottom = ((state.last_max_scroll as f64) * ratio).round() as u16;
}
