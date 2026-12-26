//! Language-aware pure-Rust syntax highlighter, diff colorizer, rich inline
//! Markdown renderer, and fenced code-block extractor for selective copy.

use crate::themes::ThemePalette;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

/// Recognized syntax highlighting language buckets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeLang {
    Rust,
    Python,
    JsTs,
    Bash,
    Json,
    TomlYaml,
    Diff,
    Plain,
}

impl CodeLang {
    /// Classifies a Markdown fence info string into a [`CodeLang`].
    pub fn from_fence(tag: &str) -> Self {
        match tag.trim().to_ascii_lowercase().as_str() {
            "rs" | "rust" => Self::Rust,
            "py" | "python" => Self::Python,
            "js" | "ts" | "jsx" | "tsx" | "javascript" | "typescript" => Self::JsTs,
            "sh" | "bash" | "zsh" | "shell" => Self::Bash,
            "json" | "jsonc" => Self::Json,
            "toml" | "yaml" | "yml" | "ini" => Self::TomlYaml,
            "diff" | "patch" => Self::Diff,
            _ => Self::Plain,
        }
    }
}

const RUST_KW: &[&str] = &[
    "fn", "let", "mut", "pub", "struct", "enum", "impl", "trait", "match", "if", "else", "for",
    "while", "loop", "return", "async", "await", "use", "mod", "where", "const", "type", "static",
    "unsafe", "ref", "move", "crate", "super", "self", "Self", "true", "false", "as", "in",
];
const RUST_TYPES: &[&str] = &[
    "String", "Vec", "Option", "Result", "Some", "None", "Ok", "Err", "Box", "Arc", "Mutex",
    "HashMap", "PathBuf", "usize", "isize", "u8", "u16", "u32", "u64", "i32", "i64", "f32", "f64",
    "bool", "str", "char",
];
const PY_KW: &[&str] = &[
    "def", "class", "import", "from", "return", "if", "elif", "else", "for", "while", "try",
    "except", "finally", "with", "as", "async", "await", "pass", "break", "continue", "lambda",
    "yield", "True", "False", "None", "and", "or", "not", "in", "is",
];
const JS_KW: &[&str] = &[
    "function", "const", "let", "var", "return", "if", "else", "for", "while", "switch", "case",
    "import", "export", "from", "default", "class", "extends", "async", "await", "try", "catch",
    "finally", "throw", "new", "true", "false", "null", "undefined", "type", "interface",
];
const BASH_KW: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "do", "done", "while", "case", "esac", "export",
    "local", "return", "echo", "exit", "set", "source", "cd", "cargo", "git", "curl", "tar",
];

/// Backwards-compatible generic line highlighter.
pub fn highlight_code_line<'a>(line: &'a str, palette: &ThemePalette) -> Line<'a> {
    highlight_code_line_for_lang(line, CodeLang::Rust, palette)
}

/// Highlights a single line of code according to `lang`.
pub fn highlight_code_line_for_lang<'a>(
    line: &'a str,
    lang: CodeLang,
    palette: &ThemePalette,
) -> Line<'a> {
    if lang == CodeLang::Diff {
        return style_diff_line(line, palette);
    }

    let trimmed = line.trim_start();
    let is_comment = match lang {
        CodeLang::Python | CodeLang::Bash | CodeLang::TomlYaml => trimmed.starts_with('#'),
        CodeLang::Rust | CodeLang::JsTs | CodeLang::Json => {
            trimmed.starts_with("//") || trimmed.starts_with("/*")
        }
        CodeLang::Plain => trimmed.starts_with('#') || trimmed.starts_with("//"),
        CodeLang::Diff => false,
    };
    if is_comment {
        return Line::from(Span::styled(
            line.to_string(),
            Style::default()
                .fg(palette.code_comment)
                .add_modifier(Modifier::ITALIC),
        ));
    }

    if lang == CodeLang::TomlYaml {
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            return Line::from(Span::styled(
                line.to_string(),
                Style::default()
                    .fg(palette.code_type)
                    .add_modifier(Modifier::BOLD),
            ));
        }
        if let Some(sep) = line.find('=').or_else(|| line.find(':')) {
            let key = line[..sep].to_string();
            let rest = &line[sep..];
            let mut spans = vec![Span::styled(
                key,
                Style::default().fg(palette.accent_alt),
            )];
            spans.extend(tokenize_generic(rest, CodeLang::Json, palette));
            return Line::from(spans);
        }
    }

    Line::from(tokenize_generic(line, lang, palette))
}

fn tokenize_generic<'a>(line: &'a str, lang: CodeLang, palette: &ThemePalette) -> Vec<Span<'a>> {
    let (kws, types): (&[&str], &[&str]) = match lang {
        CodeLang::Rust => (RUST_KW, RUST_TYPES),
        CodeLang::Python => (PY_KW, &[]),
        CodeLang::JsTs => (JS_KW, &[]),
        CodeLang::Bash => (BASH_KW, &[]),
        CodeLang::Json | CodeLang::TomlYaml => (&["true", "false", "null"], &[]),
        CodeLang::Diff | CodeLang::Plain => (RUST_KW, &[]),
    };

    let mut spans: Vec<Span<'a>> = Vec::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '"' || ch == '\'' {
            let quote = ch;
            let start = i;
            i += 1;
            let mut esc = false;
            while i < chars.len() {
                if esc {
                    esc = false;
                } else if chars[i] == '\\' {
                    esc = true;
                } else if chars[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            let is_json_key = lang == CodeLang::Json
                && chars[i..].iter().find(|c| !c.is_whitespace()) == Some(&':');
            let color = if is_json_key {
                palette.accent_alt
            } else {
                palette.code_string
            };
            spans.push(Span::styled(text, Style::default().fg(color)));
            continue;
        }
        if ch.is_ascii_digit() {
            let start = i;
            while i < chars.len()
                && (chars[i].is_ascii_alphanumeric() || chars[i] == '.' || chars[i] == '_')
            {
                i += 1;
            }
            let num: String = chars[start..i].iter().collect();
            spans.push(Span::styled(num, Style::default().fg(palette.code_number)));
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            if kws.contains(&word.as_str()) {
                spans.push(Span::styled(
                    word,
                    Style::default()
                        .fg(palette.code_keyword)
                        .add_modifier(Modifier::BOLD),
                ));
            } else if types.contains(&word.as_str())
                || (lang == CodeLang::Rust
                    && word.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
            {
                spans.push(Span::styled(word, Style::default().fg(palette.code_type)));
            } else {
                spans.push(Span::styled(word, Style::default().fg(palette.fg)));
            }
            continue;
        }
        let start = i;
        while i < chars.len()
            && !chars[i].is_ascii_alphanumeric()
            && chars[i] != '_'
            && chars[i] != '"'
            && chars[i] != '\''
        {
            i += 1;
        }
        let chunk: String = chars[start..i].iter().collect();
        spans.push(Span::styled(chunk, Style::default().fg(palette.fg)));
    }
    spans
}

/// Styles a unified diff line with green additions, red removals, and cyan headers.
pub fn style_diff_line<'a>(line: &'a str, palette: &ThemePalette) -> Line<'a> {
    if line.starts_with("+++") || line.starts_with("---") || line.starts_with("diff ") {
        Line::from(Span::styled(
            line.to_string(),
            Style::default()
                .fg(palette.accent_alt)
                .add_modifier(Modifier::BOLD),
        ))
    } else if line.starts_with("@@") {
        Line::from(Span::styled(
            line.to_string(),
            Style::default().fg(palette.thinking),
        ))
    } else if line.starts_with('+') {
        Line::from(Span::styled(
            line.to_string(),
            Style::default().fg(palette.tool_ok),
        ))
    } else if line.starts_with('-') {
        Line::from(Span::styled(
            line.to_string(),
            Style::default().fg(palette.tool_err),
        ))
    } else {
        Line::from(Span::styled(
            line.to_string(),
            Style::default().fg(palette.muted),
        ))
    }
}

/// Returns true when a snippet looks like a unified diff.
pub fn looks_like_diff(text: &str) -> bool {
    let mut plus = false;
    let mut minus = false;
    for l in text.lines().take(24) {
        if l.starts_with("@@ ") || l.starts_with("diff --git") {
            return true;
        }
        if l.starts_with("+") && !l.starts_with("+++") {
            plus = true;
        }
        if l.starts_with("-") && !l.starts_with("---") {
            minus = true;
        }
    }
    plus && minus
}

/// Renders a single Markdown prose line (headings, rules, blockquotes, lists, bold, italic, inline code)
/// and applies contrast-safe search highlighting.
pub fn render_rich_markdown_line<'a>(
    raw: &str,
    search: Option<&str>,
    palette: &ThemePalette,
    ascii_mode: bool,
) -> Line<'a> {
    let trimmed = raw.trim_start();

    if trimmed == "---" || trimmed == "***" || trimmed == "___" {
        let rule = if ascii_mode {
            "  ------------------------".to_string()
        } else {
            "  ────────────────────────".to_string()
        };
        return Line::from(Span::styled(rule, Style::default().fg(palette.border)));
    }

    if let Some(rest) = trimmed.strip_prefix("### ") {
        return styled_search_spans(
            vec![Span::styled(
                format!("  {rest}"),
                Style::default()
                    .fg(palette.accent_alt)
                    .add_modifier(Modifier::BOLD),
            )],
            search,
            palette,
        );
    }
    if let Some(rest) = trimmed.strip_prefix("## ") {
        return styled_search_spans(
            vec![Span::styled(
                format!("  {rest}"),
                Style::default()
                    .fg(palette.accent)
                    .add_modifier(Modifier::BOLD),
            )],
            search,
            palette,
        );
    }
    if let Some(rest) = trimmed.strip_prefix("# ") {
        return styled_search_spans(
            vec![Span::styled(
                format!("  {rest}"),
                Style::default()
                    .fg(palette.accent)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
            )],
            search,
            palette,
        );
    }
    if let Some(rest) = trimmed.strip_prefix("> ") {
        let bar = if ascii_mode { "  | " } else { "  ▍ " };
        let mut spans = vec![Span::styled(bar.to_string(), Style::default().fg(palette.accent_alt))];
        spans.extend(parse_inline_markdown(
            rest,
            Style::default()
                .fg(palette.muted)
                .add_modifier(Modifier::ITALIC),
            palette,
        ));
        return styled_search_spans(spans, search, palette);
    }

    if let Some(rest) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
        let indent_len = raw.len().saturating_sub(trimmed.len());
        let indent = " ".repeat(indent_len + 2);
        let bullet = if ascii_mode { "- " } else { "• " };
        let mut spans = vec![Span::styled(
            format!("{indent}{bullet}"),
            Style::default().fg(palette.accent),
        )];
        spans.extend(parse_inline_markdown(
            rest,
            Style::default().fg(palette.fg),
            palette,
        ));
        return styled_search_spans(spans, search, palette);
    }

    let mut spans = vec![Span::styled("  ".to_string(), Style::default().fg(palette.fg))];
    spans.extend(parse_inline_markdown(
        raw,
        Style::default().fg(palette.fg),
        palette,
    ));
    styled_search_spans(spans, search, palette)
}

fn parse_inline_markdown<'a>(text: &str, base: Style, palette: &ThemePalette) -> Vec<Span<'a>> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    let mut buf = String::new();

    let flush = |b: &mut String, out: &mut Vec<Span<'a>>, style: Style| {
        if !b.is_empty() {
            out.push(Span::styled(std::mem::take(b), style));
        }
    };

    while i < chars.len() {
        // Inline code: `...`
        if chars[i] == '`' {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == '`') {
                flush(&mut buf, &mut out, base);
                let code: String = chars[i + 1..i + 1 + end].iter().collect();
                let bg = if palette.panel_bg == Color::Reset {
                    palette.bg
                } else {
                    palette.panel_bg
                };
                out.push(Span::styled(
                    format!(" {code} "),
                    Style::default()
                        .fg(palette.accent_alt)
                        .bg(bg)
                        .add_modifier(Modifier::BOLD),
                ));
                i = i + 2 + end;
                continue;
            }
        }
        // Bold: **...**
        if i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '*' {
            if let Some(end) = (i + 2..chars.len().saturating_sub(1))
                .find(|&p| chars[p] == '*' && chars[p + 1] == '*')
            {
                flush(&mut buf, &mut out, base);
                let inner: String = chars[i + 2..end].iter().collect();
                out.push(Span::styled(inner, base.add_modifier(Modifier::BOLD)));
                i = end + 2;
                continue;
            }
        }
        // Italic: *...*
        if chars[i] == '*' {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == '*') {
                if end > 0 {
                    flush(&mut buf, &mut out, base);
                    let inner: String = chars[i + 1..i + 1 + end].iter().collect();
                    out.push(Span::styled(inner, base.add_modifier(Modifier::ITALIC)));
                    i = i + 2 + end;
                    continue;
                }
            }
        }
        buf.push(chars[i]);
        i += 1;
    }
    flush(&mut buf, &mut out, base);
    out
}

/// Applies contrast-safe search highlight across a sequence of styled spans.
pub fn styled_search_spans<'a>(
    spans: Vec<Span<'a>>,
    search: Option<&str>,
    palette: &ThemePalette,
) -> Line<'a> {
    let Some(needle) = search.filter(|s| !s.is_empty()) else {
        return Line::from(spans);
    };
    let needle_lower = needle.to_ascii_lowercase();
    let mut out = Vec::new();
    for sp in spans {
        let text = sp.content.to_string();
        let hay = text.to_ascii_lowercase();
        if !hay.contains(&needle_lower) {
            out.push(sp);
            continue;
        }
        let mut offset = 0usize;
        while let Some(pos) = hay[offset..].find(&needle_lower) {
            let start = offset + pos;
            let end = start + needle_lower.len();
            if start > offset {
                out.push(Span::styled(text[offset..start].to_string(), sp.style));
            }
            out.push(Span::styled(
                text[start..end].to_string(),
                sp.style
                    .bg(palette.highlight_bg)
                    .fg(palette.highlight_fg)
                    .add_modifier(Modifier::BOLD),
            ));
            offset = end;
        }
        if offset < text.len() {
            out.push(Span::styled(text[offset..].to_string(), sp.style));
        }
    }
    Line::from(out)
}

/// Extracts all fenced Markdown code blocks as `(language, code)` pairs.
pub fn extract_code_blocks(text: &str) -> Vec<(String, String)> {
    let mut in_block = false;
    let mut lang = String::new();
    let mut current = Vec::new();
    let mut blocks = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            if in_block {
                blocks.push((std::mem::take(&mut lang), current.join("\n")));
                current.clear();
                in_block = false;
            } else {
                in_block = true;
                lang = trimmed.trim_start_matches('`').trim().to_string();
                current.clear();
            }
        } else if in_block {
            current.push(line);
        }
    }
    if in_block && !current.is_empty() {
        blocks.push((lang, current.join("\n")));
    }
    blocks
}

/// Extracts the last fenced Markdown code block (``` ... ```) from `text`, if any.
pub fn extract_last_code_block(text: &str) -> Option<String> {
    extract_code_blocks(text).pop().map(|(_, code)| code)
}
