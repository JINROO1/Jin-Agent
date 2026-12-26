//! Language-aware structural code matcher powering `ast_grep`.
//!
//! Tokenizes source files skipping comments (`//`, `/* */`, `#` for Python/Shell/
//! TOML/YAML), preserving string literals intact, tracking balanced delimiters
//! (`()`, `[]`, `{}`), capturing single balanced expressions with `$VAR`, and
//! capturing variadic token spans with `$$$` (or `$$$NAME`).

use ignore::WalkBuilder;
use std::collections::HashMap;
use std::path::Path;

/// Single structural match returned by [`search_dir`] or [`search_source_pattern`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AstMatch {
    /// File path (empty for direct source searches).
    pub path: String,
    /// 1-based starting line number.
    pub line: usize,
    /// Matched source snippet (trimmed, truncated for display).
    pub snippet: String,
    /// Captured metavariable bindings (`$VAR` -> matched text).
    pub captures: HashMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TokenKind {
    Word,
    Str,
    Punct,
    MetaVar,
    Variadic,
}

#[derive(Debug, Clone)]
struct Token {
    kind: TokenKind,
    text: String,
    start: usize,
    end: usize,
    line: usize,
}

fn uses_hash_comments(ext: Option<&str>) -> bool {
    matches!(ext, Some("py" | "sh" | "bash" | "zsh" | "toml" | "yaml" | "yml" | "rb" | "r"))
}

fn tokenize(src: &str, ext: Option<&str>, allow_metavars: bool) -> Vec<Token> {
    let bytes = src.as_bytes();
    let hash_comments = uses_hash_comments(ext);
    let mut tokens = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            line += 1;
            i += 1;
            continue;
        }
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Line comment `//`
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Block comment `/* ... */`
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    line += 1;
                }
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        // Hash comment `# ...` (Python, Shell, TOML, YAML, Ruby)
        if hash_comments && b == b'#' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // String / char literals
        if b == b'"' || b == b'\'' || b == b'`' {
            let start = i;
            let start_line = line;
            let quote = b;
            i += 1;
            while i < bytes.len() {
                let c = bytes[i];
                if c == b'\\' {
                    if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                        line += 1;
                    }
                    i = (i + 2).min(bytes.len());
                    continue;
                }
                if c == b'\n' {
                    line += 1;
                }
                if c == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            tokens.push(Token {
                kind: TokenKind::Str,
                text: src[start..i].to_string(),
                start,
                end: i,
                line: start_line,
            });
            continue;
        }
        // Metavariables (`$$$` or `$VAR`) inside patterns
        if allow_metavars && b == b'$' {
            let start = i;
            if bytes.get(i + 1) == Some(&b'$') && bytes.get(i + 2) == Some(&b'$') {
                i += 3;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                tokens.push(Token {
                    kind: TokenKind::Variadic,
                    text: src[start..i].to_string(),
                    start,
                    end: i,
                    line,
                });
                continue;
            }
            if bytes
                .get(i + 1)
                .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
            {
                i += 2;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                tokens.push(Token {
                    kind: TokenKind::MetaVar,
                    text: src[start..i].to_string(),
                    start,
                    end: i,
                    line,
                });
                continue;
            }
        }
        // Identifiers / numbers
        if b.is_ascii_alphanumeric() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            tokens.push(Token {
                kind: TokenKind::Word,
                text: src[start..i].to_string(),
                start,
                end: i,
                line,
            });
            continue;
        }
        // Single-character punctuation / delimiters
        let start = i;
        let ch_len = src[i..].chars().next().map(char::len_utf8).unwrap_or(1);
        i = (i + ch_len).min(bytes.len());
        tokens.push(Token {
            kind: TokenKind::Punct,
            text: src[start..i].to_string(),
            start,
            end: i,
            line,
        });
    }
    tokens
}

fn is_open(tok: &Token) -> bool {
    matches!(tok.text.as_str(), "(" | "[" | "{")
}

fn is_close(tok: &Token) -> bool {
    matches!(tok.text.as_str(), ")" | "]" | "}")
}

fn matching_delimiter(open: &str) -> Option<&'static str> {
    match open {
        "(" => Some(")"),
        "[" => Some("]"),
        "{" => Some("}"),
        _ => None,
    }
}

/// Consumes one balanced expression token span starting at `src_idx`.
fn balanced_span_end(src: &[Token], start: usize) -> Option<usize> {
    if start >= src.len() {
        return None;
    }
    let mut stack: Vec<&'static str> = Vec::new();
    let mut i = start;
    while i < src.len() {
        let tok = &src[i];
        if let Some(close) = matching_delimiter(&tok.text) {
            stack.push(close);
            i += 1;
            continue;
        }
        if is_close(tok) {
            if let Some(expected) = stack.pop() {
                if tok.text != expected {
                    return None;
                }
                i += 1;
                if stack.is_empty() {
                    return Some(i);
                }
                continue;
            }
            return if i > start { Some(i) } else { None };
        }
        if stack.is_empty() && matches!(tok.text.as_str(), "," | ";" | ")" | "]" | "}") {
            return if i > start { Some(i) } else { None };
        }
        i += 1;
        if stack.is_empty() {
            // Allow trailing member/call chains (`foo.bar(baz)`)
            let next_is_chain = src
                .get(i)
                .is_some_and(|n| matches!(n.text.as_str(), "." | "(" | "[" | ":" | "!"));
            if !next_is_chain {
                return Some(i);
            }
        }
    }
    if stack.is_empty() && i > start {
        Some(i)
    } else {
        None
    }
}

fn match_from(
    pat: &[Token],
    pi: usize,
    src: &[Token],
    si: usize,
    full_src: &str,
    caps: &mut HashMap<String, String>,
) -> Option<usize> {
    if pi == pat.len() {
        return Some(si);
    }
    let ptok = &pat[pi];
    match ptok.kind {
        TokenKind::Variadic => {
            // Try matching 0..N tokens until the next pattern token aligns cleanly
            for end in si..=src.len() {
                // Keep delimiter depth balanced across variadic span
                if end > si && !is_balanced_slice(&src[si..end]) {
                    continue;
                }
                let mut branch_caps = caps.clone();
                if ptok.text.len() > 3 {
                    let text = if end > si {
                        full_src[src[si].start..src[end - 1].end].to_string()
                    } else {
                        String::new()
                    };
                    branch_caps.insert(ptok.text.clone(), text);
                }
                if let Some(final_si) = match_from(pat, pi + 1, src, end, full_src, &mut branch_caps) {
                    *caps = branch_caps;
                    return Some(final_si);
                }
            }
            None
        }
        TokenKind::MetaVar => {
            // Allow metavariable to capture either a single balanced atom or multi-token expression
            let min_end = balanced_span_end(src, si)?;
            for end in (min_end..=src.len()).rev() {
                if !is_balanced_slice(&src[si..end]) {
                    continue;
                }
                let captured = full_src[src[si].start..src[end - 1].end].to_string();
                let mut branch_caps = caps.clone();
                if let Some(existing) = branch_caps.get(&ptok.text) {
                    if existing != &captured {
                        continue;
                    }
                } else {
                    branch_caps.insert(ptok.text.clone(), captured);
                }
                if let Some(final_si) = match_from(pat, pi + 1, src, end, full_src, &mut branch_caps) {
                    *caps = branch_caps;
                    return Some(final_si);
                }
                if end == min_end {
                    break;
                }
            }
            None
        }
        _ => {
            let stok = src.get(si)?;
            if stok.text == ptok.text && stok.kind == ptok.kind {
                match_from(pat, pi + 1, src, si + 1, full_src, caps)
            } else {
                None
            }
        }
    }
}

fn is_balanced_slice(tokens: &[Token]) -> bool {
    let mut stack: Vec<&'static str> = Vec::new();
    for tok in tokens {
        if let Some(close) = matching_delimiter(&tok.text) {
            stack.push(close);
        } else if is_close(tok) {
            if stack.pop() != Some(tok.text.as_str()) {
                return false;
            }
        } else if is_open(tok) {
            return false;
        }
    }
    stack.is_empty()
}

/// Searches a single source string for structural matches of `pattern`.
pub fn search_source_pattern(source: &str, pattern: &str, ext: Option<&str>) -> Vec<AstMatch> {
    let pat_tokens = tokenize(pattern, ext, true);
    if pat_tokens.is_empty() {
        return Vec::new();
    }
    let src_tokens = tokenize(source, ext, false);
    let mut matches = Vec::new();
    let mut si = 0usize;
    while si < src_tokens.len() {
        let mut caps = HashMap::new();
        if let Some(end_si) = match_from(&pat_tokens, 0, &src_tokens, si, source, &mut caps) {
            if end_si > si {
                let byte_start = src_tokens[si].start;
                let byte_end = src_tokens[end_si - 1].end;
                let raw = source[byte_start..byte_end]
                    .lines()
                    .map(str::trim)
                    .collect::<Vec<_>>()
                    .join(" ");
                let snippet = if raw.len() > 200 {
                    format!("{}...", &raw[..197])
                } else {
                    raw
                };
                matches.push(AstMatch {
                    path: String::new(),
                    line: src_tokens[si].line,
                    snippet,
                    captures: caps,
                });
                si = end_si;
                continue;
            }
        }
        si += 1;
    }
    matches
}

/// Walks `root` honoring `.gitignore` and searches files matching optional `lang` extension.
pub fn search_dir(
    root: &Path,
    workdir: &Path,
    pattern: &str,
    lang: Option<&str>,
    max_matches: usize,
) -> Vec<AstMatch> {
    let mut results = Vec::new();
    for entry in WalkBuilder::new(root).build().flatten() {
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let ext = entry.path().extension().and_then(|e| e.to_str());
        if let Some(filter) = lang {
            if ext != Some(filter) {
                continue;
            }
        }
        let Ok(content) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let rel = entry
            .path()
            .strip_prefix(workdir)
            .unwrap_or(entry.path())
            .display()
            .to_string();
        for mut m in search_source_pattern(&content, pattern, ext) {
            m.path = rel.clone();
            results.push(m);
            if results.len() >= max_matches {
                return results;
            }
        }
    }
    results
}
