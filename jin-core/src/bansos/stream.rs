//! SSE/JSON stream restoration (`ToolAliasRestorer`, bounded cross-chunk
//! `StreamLineRestorer`) and KiloCode free-fallback request/response translators.

use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;

/// Maximum buffered cross-chunk incomplete tail before forced flush (512 KiB).
pub const MAX_CARRY_CHARS: usize = 512 * 1024;

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Restores OpenCode wire-aliased tool names (`run_command`, `file_edit`, `file_read`, `*_pi`)
/// back to the caller's original tool identifiers with word-boundary safety.
#[derive(Debug, Clone)]
pub struct ToolAliasRestorer {
    map: HashMap<String, String>,
    regex: Option<Regex>,
}

impl ToolAliasRestorer {
    /// Builds a restorer from `{ wire_alias -> caller_tool_name }`.
    pub fn from_aliases(aliases: &HashMap<String, String>) -> Option<Self> {
        if aliases.is_empty() {
            return None;
        }
        let mut keys: Vec<&str> = aliases.keys().map(String::as_str).collect();
        keys.sort_by(|a, b| b.len().cmp(&a.len()));
        let pattern = keys
            .into_iter()
            .map(regex::escape)
            .collect::<Vec<_>>()
            .join("|");
        let regex = Regex::new(&pattern).ok()?;
        Some(Self {
            map: aliases.clone(),
            regex: Some(regex),
        })
    }

    /// Restores all standalone occurrences of aliased tool names in `text`.
    pub fn restore(&self, text: &str) -> String {
        let Some(ref re) = self.regex else {
            return text.to_string();
        };
        let bytes = text.as_bytes();
        let mut out = String::with_capacity(text.len());
        let mut last = 0usize;
        for m in re.find_iter(text) {
            let start = m.start();
            let end = m.end();
            let left_ok = start == 0 || !is_word_byte(bytes[start - 1]);
            let right_ok = end >= bytes.len() || !is_word_byte(bytes[end]);
            if left_ok && right_ok {
                if let Some(orig) = self.map.get(m.as_str()) {
                    out.push_str(&text[last..start]);
                    out.push_str(orig);
                    last = end;
                }
            }
        }
        if last == 0 {
            return text.to_string();
        }
        out.push_str(&text[last..]);
        out
    }
}

/// Line-buffered streaming transformer that preserves SSE framing and bounds
/// carried partial-line bytes to [`MAX_CARRY_CHARS`].
#[derive(Debug, Default)]
pub struct StreamLineRestorer {
    carry: String,
    restorer: Option<ToolAliasRestorer>,
    rewrite_model_to: Option<String>,
}

impl StreamLineRestorer {
    /// Creates a new stream line restorer with optional alias map and/or target model rewrite.
    pub fn new(
        aliases: Option<&HashMap<String, String>>,
        rewrite_model_to: Option<String>,
    ) -> Self {
        Self {
            carry: String::new(),
            restorer: aliases.and_then(ToolAliasRestorer::from_aliases),
            rewrite_model_to: rewrite_model_to.filter(|s| !s.is_empty()),
        }
    }

    fn transform_segment(&self, line: &str) -> String {
        let mut s = if let Some(ref r) = self.restorer {
            r.restore(line)
        } else {
            line.to_string()
        };
        if let Some(ref model) = self.rewrite_model_to {
            s = rewrite_model_in_sse_line(&s, model);
        }
        s
    }

    /// Processes a newly received UTF-8 chunk and returns ready-to-emit output text.
    pub fn push_chunk(&mut self, chunk: &str) -> String {
        self.carry.push_str(chunk);
        if let Some(last_nl) = self.carry.rfind('\n') {
            let ready = self.carry[..=last_nl].to_string();
            let rest = self.carry[last_nl + 1..].to_string();
            self.carry = rest;
            let mut out = String::with_capacity(ready.len());
            for seg in ready.split_inclusive('\n') {
                out.push_str(&self.transform_segment(seg));
            }
            return out;
        }
        if self.carry.len() > MAX_CARRY_CHARS {
            let overflow = std::mem::take(&mut self.carry);
            return self.transform_segment(&overflow);
        }
        String::new()
    }

    /// Flushes any trailing buffered text at end of stream.
    pub fn flush(&mut self) -> String {
        if self.carry.is_empty() {
            return String::new();
        }
        let tail = std::mem::take(&mut self.carry);
        self.transform_segment(&tail)
    }
}

/// Builds a sanitized KiloCode fallback request body from the caller's original request JSON:
/// strips OpenCode-specific fields (`prompt_cache_key`, `__bansosToolAliases`), clamps
/// `max_tokens` / `max_completion_tokens` to `max_tokens_cap`, and forces `model = fallback_model`.
pub fn build_kilo_fallback_body(
    raw_body: &[u8],
    fallback_model: &str,
    max_tokens_cap: u64,
) -> Option<Value> {
    let mut parsed: Value = serde_json::from_slice(raw_body).ok()?;
    let obj = parsed.as_object_mut()?;
    obj.remove("prompt_cache_key");
    obj.remove("__bansosToolAliases");
    obj.insert("model".to_string(), Value::String(fallback_model.to_string()));
    for key in ["max_tokens", "max_completion_tokens"] {
        if let Some(val) = obj.get(key).and_then(Value::as_u64) {
            if val > max_tokens_cap {
                obj.insert(key.to_string(), Value::Number(max_tokens_cap.into()));
            }
        }
    }
    Some(parsed)
}

/// Rewrites top-level JSON `"model"` back to the caller-requested model ID.
pub fn rewrite_model_in_json(body: &str, requested_model: &str) -> String {
    if requested_model.is_empty() {
        return body.to_string();
    }
    let Ok(mut val) = serde_json::from_str::<Value>(body) else {
        return body.to_string();
    };
    let Some(obj) = val.as_object_mut() else {
        return body.to_string();
    };
    if obj.get("model").and_then(Value::as_str).is_none() {
        return body.to_string();
    }
    obj.insert(
        "model".to_string(),
        Value::String(requested_model.to_string()),
    );
    serde_json::to_string(&val).unwrap_or_else(|_| body.to_string())
}

/// Rewrites `data: {...}` SSE lines so `"model"` matches the caller's requested model ID.
pub fn rewrite_model_in_sse_line(line: &str, requested_model: &str) -> String {
    if requested_model.is_empty() {
        return line.to_string();
    }
    let trimmed_nl = line.strip_suffix('\n');
    let core = trimmed_nl.unwrap_or(line);
    let trimmed_cr = core.strip_suffix('\r');
    let clean = trimmed_cr.unwrap_or(core);
    let Some(payload) = clean.strip_prefix("data:") else {
        return line.to_string();
    };
    let data = payload.trim();
    if data.is_empty() || data == "[DONE]" {
        return line.to_string();
    }
    let rewritten = rewrite_model_in_json(data, requested_model);
    if rewritten == data {
        return line.to_string();
    }
    let mut out = format!("data: {rewritten}");
    if trimmed_cr.is_some() {
        out.push('\r');
    }
    if trimmed_nl.is_some() {
        out.push('\n');
    }
    out
}
