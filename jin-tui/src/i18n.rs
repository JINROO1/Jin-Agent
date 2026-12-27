//! Lightweight English / Spanish localization for the `jin-tui` interface.

use serde::{Deserialize, Serialize};

/// Supported UI languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    /// English interface (default).
    #[default]
    En,
    /// Spanish interface.
    Es,
}

impl Lang {
    /// Parses `"en"` / `"es"` (case-insensitive).
    pub fn from_code(code: &str) -> Option<Self> {
        match code.trim().to_ascii_lowercase().as_str() {
            "en" | "english" | "ing" => Some(Self::En),
            "es" | "spanish" | "esp" | "español" => Some(Self::Es),
            _ => None,
        }
    }

    /// Canonical ISO code.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Es => "es",
        }
    }

    /// Toggles between English and Spanish.
    pub fn toggle(self) -> Self {
        match self {
            Self::En => Self::Es,
            Self::Es => Self::En,
        }
    }
}

/// Returns a localized UI string for `lang` and `key`.
pub fn tr(lang: Lang, key: &str) -> &'static str {
    match (lang, key) {
        (Lang::En, "ready") => "READY",
        (Lang::Es, "ready") => "LISTO",
        (Lang::En, "working") => "WORKING",
        (Lang::Es, "working") => "TRABAJANDO",
        (Lang::En, "welcome_title") => "Welcome to Jin Agent",
        (Lang::Es, "welcome_title") => "Bienvenido a Jin Agent",
        (Lang::En, "welcome_hint") => "Type a prompt, @file to attach, /help for commands, or Ctrl+K for palette.",
        (Lang::Es, "welcome_hint") => "Escribe un prompt, @archivo para adjuntar, /help o Ctrl+K para la paleta.",
        (Lang::En, "missing_key") => "No API key detected for this provider. Run /login to configure one.",
        (Lang::Es, "missing_key") => "Falta la API key para este proveedor. Ejecuta /login para configurarla.",
        (Lang::En, "transcript") => "Transcript",
        (Lang::Es, "transcript") => "Transcripción",
        (Lang::En, "inspector") => "Inspector",
        (Lang::Es, "inspector") => "Inspector",
        (Lang::En, "new_messages") => "new messages",
        (Lang::Es, "new_messages") => "nuevos mensajes",
        (Lang::En, "queued") => "queued",
        (Lang::Es, "queued") => "en cola",
        (Lang::En, "focus_on") => "Focus mode ON",
        (Lang::Es, "focus_on") => "Modo enfoque activado",
        (Lang::En, "focus_off") => "Focus mode OFF",
        (Lang::Es, "focus_off") => "Modo enfoque desactivado",
        (Lang::En, "cards_expanded") => "Tool cards expanded",
        (Lang::Es, "cards_expanded") => "Tarjetas expandidas",
        (Lang::En, "cards_collapsed") => "Tool cards collapsed",
        (Lang::Es, "cards_collapsed") => "Tarjetas colapsadas",
        (Lang::En, "turn_cancelled") => "Turn cancelled",
        (Lang::Es, "turn_cancelled") => "Turno cancelado",
        (Lang::En, "quit_confirm") => "Press Ctrl+C again to quit (or Esc to cancel turn)",
        (Lang::Es, "quit_confirm") => "Pulsa Ctrl+C otra vez para salir (o Esc para cancelar el turno)",
        (Lang::En, "help_title") => "Help & Shortcuts",
        (Lang::Es, "help_title") => "Ayuda y Atajos",
        (Lang::En, "close_hint") => "Press Esc to close",
        (Lang::Es, "close_hint") => "Pulsa Esc para cerrar",
        (Lang::En, "no_sessions") => "No saved sessions yet.",
        (Lang::Es, "no_sessions") => "Aún no hay sesiones guardadas.",
        (Lang::En, "no_pins") => "No pinned messages yet. Use /pin to bookmark the last reply.",
        (Lang::Es, "no_pins") => "Sin mensajes fijados. Usa /pin para fijar la última respuesta.",
        (Lang::En, "none_active") => "none active",
        (Lang::Es, "none_active") => "ninguno activo",
        (Lang::En, "tasks") => "Tasks",
        (Lang::Es, "tasks") => "Tareas",
        (Lang::En, "subagents") => "Subagents",
        (Lang::Es, "subagents") => "Subagentes",
        (Lang::En, "context") => "Context",
        (Lang::Es, "context") => "Contexto",
        (Lang::En, "cost") => "Est. cost",
        (Lang::Es, "cost") => "Coste est.",
        (Lang::En, "empty_diff") => "Working tree is clean (no uncommitted changes).",
        (Lang::Es, "empty_diff") => "El repositorio no tiene cambios sin confirmar.",
        (Lang::En, "no_code_blocks") => "No fenced code blocks found to copy.",
        (Lang::Es, "no_code_blocks") => "No se encontraron bloques de código para copiar.",
        (Lang::En, "approve_plan") => "Approve & continue",
        (Lang::Es, "approve_plan") => "Aprobar y continuar",
        (Lang::En, "edit_plan") => "Request edits",
        (Lang::Es, "edit_plan") => "Pedir cambios",
        (Lang::En, "reject_plan") => "Reject plan",
        (Lang::Es, "reject_plan") => "Rechazar plan",
        (Lang::En, "confirm_title") => "Confirm Action",
        (Lang::Es, "confirm_title") => "Confirmar Acción",
        (Lang::En, "confirm_hint") => "Press Y to allow · N / Esc to deny",
        (Lang::Es, "confirm_hint") => "Pulsa Y/S para permitir · N / Esc para denegar",
        (Lang::En, "input_placeholder") => "Ask anything… (@file, /cmd, Alt+Enter=newline)",
        (Lang::Es, "input_placeholder") => "Escribe aquí… (@archivo, /cmd, Alt+Enter=salto)",
        (Lang::En, "selection_start") => "Selection mode: tap start then end of text (Esc cancel)",
        (Lang::Es, "selection_start") => "Modo selección: toca inicio y fin del texto (Esc cancela)",
        (Lang::En, "selection_end") => "Start set — tap end of text to copy",
        (Lang::Es, "selection_end") => "Inicio marcado — toca el final del texto para copiar",
        _ => "ok",
    }
}
