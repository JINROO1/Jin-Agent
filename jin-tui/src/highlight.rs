//! Pure-Rust syntax highlighter for fenced code blocks plus code extraction for `Ctrl+Y`.

use crate::themes::ThemePalette;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

const KEYWORDS: &[&str] = &[
    "fn", "let", "mut", "pub", "struct", "enum", "impl", "trait", "match", "if", "else", "for",
    "while", "loop", "return", "async", "await", "use", "mod", "where", "const", "type", "def",
    "class", "import", "from", "function", "export", "true", "false", "None", "Some", "Ok", "Err",
];

/// Highlights a single line of code into styled `ratatui` spans.
pub fn highlight_code_line<'a>(line: &'a str, palette: &ThemePalette) -> Line<'a> {
    let trimmed = line.trim_start();
    if trimmed.starts_with("//") || trimmed.starts_with('#') {
        return Line::from(Span::styled(
            line.to_string(),
            Style::default()
                .fg(palette.code_comment)
                .add_modifier(Modifier::ITALIC),
        ));
    }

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
            spans.push(Span::styled(text, Style::default().fg(palette.code_string)));
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            if KEYWORDS.contains(&word.as_str()) {
                spans.push(Span::styled(
                    word,
                    Style::default()
                        .fg(palette.code_keyword)
                        .add_modifier(Modifier::BOLD),
                ));
            } else {
                spans.push(Span::styled(word, Style::default().fg(palette.fg)));
            }
            continue;
        }
        let start = i;
        while i < chars.len()
            && !chars[i].is_ascii_alphabetic()
            && chars[i] != '_'
            && chars[i] != '"'
            && chars[i] != '\''
        {
            i += 1;
        }
        let chunk: String = chars[start..i].iter().collect();
        spans.push(Span::styled(chunk, Style::default().fg(palette.fg)));
    }
    Line::from(spans)
}

/// Extracts the last fenced Markdown code block (``` ... ```) from `text`, if any.
pub fn extract_last_code_block(text: &str) -> Option<String> {
    let mut in_block = false;
    let mut current = Vec::new();
    let mut last: Option<String> = None;

    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            if in_block {
                last = Some(current.join("\n"));
                current.clear();
                in_block = false;
            } else {
                in_block = true;
                current.clear();
            }
        } else if in_block {
            current.push(line);
        }
    }
    if in_block && !current.is_empty() {
        last = Some(current.join("\n"));
    }
    last
}
