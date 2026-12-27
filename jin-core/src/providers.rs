//! LLM provider abstraction and real SSE streaming clients for Anthropic,
//! OpenAI/OpenAI-compatible (40+ providers), Google Gemini, and local-echo simulator.

use crate::config::{ModelCompatFlags, JinConfig, ProviderPreset, ProviderProtocol, ThinkingLevel};
use crate::error::CoreError;
use crate::session::{Message, Role};
use async_trait::async_trait;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::mpsc;

/// Tool schema descriptor sent to LLM providers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSchema {
    /// Tool name.
    pub name: String,
    /// Tool description.
    pub description: String,
    /// JSON Schema parameters.
    pub parameters: Value,
}

/// Request options passed to a provider streaming call.
#[derive(Debug, Clone)]
pub struct ChatRequest {
    /// Model identifier.
    pub model: String,
    /// System prompt.
    pub system_prompt: String,
    /// Conversation history.
    pub messages: Vec<Message>,
    /// Active tool schemas.
    pub tools: Vec<ToolSchema>,
    /// Temperature.
    pub temperature: f32,
    /// Thinking effort level.
    pub thinking_level: ThinkingLevel,
    /// Model compatibility flags.
    pub compat: ModelCompatFlags,
}

/// Incremental streaming chunk emitted by a provider.
#[derive(Debug, Clone)]
pub enum StreamChunk {
    /// Assistant text token delta.
    Text(String),
    /// Reasoning/thinking delta.
    Thinking(String),
    /// Completed tool call invocation.
    ToolCall {
        /// Call ID.
        id: String,
        /// Tool name.
        name: String,
        /// JSON arguments string.
        arguments: String,
    },
    /// Stream completed.
    Done,
}

/// Trait implemented by every LLM provider backend.
#[async_trait]
pub trait Provider: Send + Sync {
    /// Unique provider ID.
    fn id(&self) -> &str;
    /// Display name.
    fn display_name(&self) -> &str;
    /// Starts a streaming chat completion request.
    async fn stream_chat(&self, request: ChatRequest) -> Result<mpsc::Receiver<Result<StreamChunk, CoreError>>, CoreError>;
}

/// Registry holding all configured LLM providers (44+ built-ins + extensions).
pub struct ProviderRegistry {
    providers: HashMap<String, Arc<dyn Provider>>,
    presets: Vec<ProviderPreset>,
}

impl ProviderRegistry {
    /// Builds a registry from [`JinConfig`].
    pub fn from_config(config: &JinConfig) -> Self {
        let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(180)).build().unwrap_or_default();
        let presets = config.all_providers();
        let mut providers: HashMap<String, Arc<dyn Provider>> = HashMap::new();
        for preset in &presets {
            let api_key = config.resolve_api_key(preset);
            let p: Arc<dyn Provider> = match preset.protocol {
                ProviderProtocol::Anthropic => Arc::new(AnthropicProvider { preset: preset.clone(), api_key, client: client.clone() }),
                ProviderProtocol::OpenAiCompat => Arc::new(OpenAiCompatProvider { preset: preset.clone(), api_key, client: client.clone() }),
                ProviderProtocol::Gemini => Arc::new(GeminiProvider { preset: preset.clone(), api_key, client: client.clone() }),
                ProviderProtocol::LocalEcho => Arc::new(LocalEchoProvider { preset: preset.clone() }),
            };
            providers.insert(preset.id.clone(), p);
        }
        if !providers.contains_key("bansos") && crate::bansos::is_extension_installed() {
            let bansos_preset = ProviderPreset {
                id: "bansos".to_string(),
                display_name: "Bansos Free (OpenCode + KiloCode)".to_string(),
                protocol: ProviderProtocol::OpenAiCompat,
                base_url: format!("http://{}:{}/v1", crate::bansos::HOST, crate::bansos::configured_port()),
                default_model: crate::bansos::DEFAULT_KILO_FALLBACK_MODEL.to_string(),
                api_key_env: String::new(),
                compat: ModelCompatFlags {
                    supports_mid_convo_effort: false,
                    vllm_priority: None,
                    supports_thinking: true,
                    supports_vision: true,
                    supports_tool_calls: true,
                    max_context_tokens: 256_000,
                },
            };
            providers.insert(
                "bansos".to_string(),
                Arc::new(OpenAiCompatProvider {
                    preset: bansos_preset,
                    api_key: None,
                    client,
                }),
            );
        }
        Self { providers, presets }
    }
    /// Registers a custom provider implementation.
    pub fn register(&mut self, provider: Arc<dyn Provider>) {
        self.providers.insert(provider.id().to_string(), provider);
    }
    /// Looks up a provider by ID.
    pub fn get(&self, id: &str) -> Result<Arc<dyn Provider>, CoreError> {
        self.providers.get(id).cloned().ok_or_else(|| CoreError::Provider { provider: id.to_string(), message: "provider not found".to_string() })
    }
    /// Returns all presets.
    pub fn presets(&self) -> &[ProviderPreset] { &self.presets }
    /// Returns provider count.
    pub fn len(&self) -> usize { self.providers.len() }
    /// Returns true if empty.
    pub fn is_empty(&self) -> bool { self.providers.is_empty() }
}

struct LocalEchoProvider { preset: ProviderPreset }
#[async_trait]
impl Provider for LocalEchoProvider {
    fn id(&self) -> &str { &self.preset.id }
    fn display_name(&self) -> &str { &self.preset.display_name }
    async fn stream_chat(&self, request: ChatRequest) -> Result<mpsc::Receiver<Result<StreamChunk, CoreError>>, CoreError> {
        let (tx, rx) = mpsc::channel(64);
        let last_role = request.messages.last().map(|m| m.role);
        let last_text = request.messages.last().map(|m| m.content.clone()).unwrap_or_default();
        tokio::spawn(async move {
            let _ = tx.send(Ok(StreamChunk::Thinking("Local echo simulator evaluating prompt and available tools.".to_string()))).await;
            if last_role == Some(Role::User) && last_text.trim().starts_with("/tool-demo") {
                let _ = tx.send(Ok(StreamChunk::Text("Running `ls` via the built-in tool registry.\n".to_string()))).await;
                let _ = tx.send(Ok(StreamChunk::ToolCall { id: uuid::Uuid::new_v4().to_string(), name: "ls".to_string(), arguments: "{}".to_string() })).await;
                let _ = tx.send(Ok(StreamChunk::Done)).await;
                return;
            }
            let reply = if last_role == Some(Role::Tool) {
                format!("Tool execution completed. Output summary:\n{last_text}")
            } else {
                format!("[local-echo] Received: \"{}\". Active tools: {}.", last_text, request.tools.len())
            };
            for chunk in reply.split_inclusive(' ') {
                if tx.send(Ok(StreamChunk::Text(chunk.to_string()))).await.is_err() { return; }
            }
            let _ = tx.send(Ok(StreamChunk::Done)).await;
        });
        Ok(rx)
    }
}

struct AnthropicProvider { preset: ProviderPreset, api_key: Option<String>, client: reqwest::Client }
#[async_trait]
impl Provider for AnthropicProvider {
    fn id(&self) -> &str { &self.preset.id }
    fn display_name(&self) -> &str { &self.preset.display_name }
    async fn stream_chat(&self, request: ChatRequest) -> Result<mpsc::Receiver<Result<StreamChunk, CoreError>>, CoreError> {
        let key = self.api_key.clone().ok_or_else(|| CoreError::Provider {
            provider: self.preset.id.clone(),
            message: format!("missing API key; set {} or run `jin login`", self.preset.api_key_env),
        })?;
        let tools: Vec<Value> = request.tools.iter().map(|t| json!({ "name": t.name, "description": t.description, "input_schema": t.parameters })).collect();
        let mut body = json!({ "model": request.model, "max_tokens": 8192, "stream": true, "system": request.system_prompt, "messages": build_anthropic_messages(&request.messages) });
        if !tools.is_empty() && request.compat.supports_tool_calls { body["tools"] = Value::Array(tools); }
        if request.compat.supports_thinking && request.thinking_level != ThinkingLevel::Off {
            let budget = match request.thinking_level { ThinkingLevel::Low => 1024, ThinkingLevel::Medium => 4096, ThinkingLevel::High => 10240, ThinkingLevel::Off => 0 };
            body["thinking"] = json!({ "type": "enabled", "budget_tokens": budget });
        } else {
            body["temperature"] = json!(request.temperature);
        }
        let url = format!("{}/v1/messages", self.preset.base_url.trim_end_matches('/'));
        let resp = self.client.post(&url).header("x-api-key", key).header("anthropic-version", "2023-06-01").header("content-type", "application/json").json(&body).send().await.map_err(|e| CoreError::Provider { provider: self.preset.id.clone(), message: e.to_string() })?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(CoreError::Provider { provider: self.preset.id.clone(), message: format!("HTTP {status}: {text}") });
        }
        let (tx, rx) = mpsc::channel(128);
        let pid = self.preset.id.clone();
        tokio::spawn(async move {
            let mut stream = resp.bytes_stream();
            let mut line_buf = Utf8LineBuffer::default();
            let mut active_tool: Option<(String, String, String)> = None;
            while let Some(item) = stream.next().await {
                let bytes = match item { Ok(b) => b, Err(e) => { let _ = tx.send(Err(CoreError::Provider { provider: pid.clone(), message: e.to_string() })).await; return; } };
                for line in line_buf.push(&bytes) {
                    if let Some(data) = line.strip_prefix("data:").map(str::trim_start) {
                        if let Ok(val) = serde_json::from_str::<Value>(data) {
                            match val.get("type").and_then(|t| t.as_str()) {
                                Some("content_block_start") => {
                                    let cb = &val["content_block"];
                                    if cb.get("type").and_then(|t| t.as_str()) == Some("tool_use") {
                                        active_tool = Some((cb["id"].as_str().unwrap_or_default().to_string(), cb["name"].as_str().unwrap_or_default().to_string(), String::new()));
                                    }
                                }
                                Some("content_block_delta") => {
                                    let delta = &val["delta"];
                                    match delta.get("type").and_then(|t| t.as_str()) {
                                        Some("text_delta") => if let Some(t) = delta.get("text").and_then(|v| v.as_str()) { let _ = tx.send(Ok(StreamChunk::Text(t.to_string()))).await; }
                                        Some("thinking_delta") => if let Some(t) = delta.get("thinking").and_then(|v| v.as_str()) { let _ = tx.send(Ok(StreamChunk::Thinking(t.to_string()))).await; }
                                        Some("input_json_delta") => if let (Some(ref mut tool), Some(part)) = (&mut active_tool, delta.get("partial_json").and_then(|v| v.as_str())) { tool.2.push_str(part); }
                                        _ => {}
                                    }
                                }
                                Some("content_block_stop") => if let Some((id, name, args)) = active_tool.take() {
                                    let _ = tx.send(Ok(StreamChunk::ToolCall { id, name, arguments: if args.is_empty() { "{}".to_string() } else { args } })).await;
                                }
                                Some("message_stop") => { let _ = tx.send(Ok(StreamChunk::Done)).await; return; }
                                _ => {}
                            }
                        }
                    }
                }
            }
            let _ = tx.send(Ok(StreamChunk::Done)).await;
        });
        Ok(rx)
    }
}

struct OpenAiCompatProvider { preset: ProviderPreset, api_key: Option<String>, client: reqwest::Client }
#[async_trait]
impl Provider for OpenAiCompatProvider {
    fn id(&self) -> &str { &self.preset.id }
    fn display_name(&self) -> &str { &self.preset.display_name }
    async fn stream_chat(&self, request: ChatRequest) -> Result<mpsc::Receiver<Result<StreamChunk, CoreError>>, CoreError> {
        let requires_key = !self.preset.api_key_env.is_empty() && !matches!(self.preset.id.as_str(), "ollama" | "lmstudio" | "llamacpp" | "localai" | "vllm" | "bansos");
        if requires_key && self.api_key.is_none() {
            return Err(CoreError::Provider { provider: self.preset.id.clone(), message: format!("missing API key; set {} or run `jin login`", self.preset.api_key_env) });
        }
        let effective_base_url = if self.preset.id == "bansos" {
            let port = crate::bansos::shared_proxy().await.map_err(|e| CoreError::Provider {
                provider: self.preset.id.clone(),
                message: format!("failed to start jin-bansos local proxy: {e}"),
            })?;
            format!("http://{}:{port}/v1", crate::bansos::HOST)
        } else {
            self.preset.base_url.trim_end_matches('/').to_string()
        };
        let tools: Vec<Value> = request.tools.iter().map(|t| json!({ "type": "function", "function": { "name": t.name, "description": t.description, "parameters": t.parameters } })).collect();
        let mut body = json!({ "model": request.model, "messages": build_openai_messages(&request.system_prompt, &request.messages), "stream": true, "temperature": request.temperature });
        if !tools.is_empty() && request.compat.supports_tool_calls { body["tools"] = Value::Array(tools); }
        if let Some(priority) = request.compat.vllm_priority { body["priority"] = json!(priority); }
        if request.compat.supports_mid_convo_effort && request.thinking_level != ThinkingLevel::Off { body["reasoning_effort"] = json!(request.thinking_level.to_string()); }
        let url = format!("{effective_base_url}/chat/completions");
        let mut req_builder = self.client.post(&url).header("content-type", "application/json").json(&body);
        if let Some(key) = &self.api_key { req_builder = req_builder.bearer_auth(key); }
        let resp = req_builder.send().await.map_err(|e| CoreError::Provider { provider: self.preset.id.clone(), message: e.to_string() })?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(CoreError::Provider { provider: self.preset.id.clone(), message: format!("HTTP {status}: {text}") });
        }
        let (tx, rx) = mpsc::channel(128);
        let pid = self.preset.id.clone();
        tokio::spawn(async move {
            let mut stream = resp.bytes_stream();
            let mut line_buf = Utf8LineBuffer::default();
            let mut partial_tools: HashMap<usize, (String, String, String)> = HashMap::new();
            while let Some(item) = stream.next().await {
                let bytes = match item { Ok(b) => b, Err(e) => { let _ = tx.send(Err(CoreError::Provider { provider: pid.clone(), message: e.to_string() })).await; return; } };
                for line in line_buf.push(&bytes) {
                    let Some(data) = line.strip_prefix("data:").map(str::trim_start) else { continue; };
                    if data == "[DONE]" { flush_partial_tools(&mut partial_tools, &tx).await; let _ = tx.send(Ok(StreamChunk::Done)).await; return; }
                    if let Ok(val) = serde_json::from_str::<Value>(data) {
                        if let Some(delta) = val.get("choices").and_then(|c| c.get(0)).and_then(|c| c.get("delta")) {
                            if let Some(r) = delta.get("reasoning_content").or_else(|| delta.get("reasoning")).and_then(|v| v.as_str()) {
                                if !r.is_empty() { let _ = tx.send(Ok(StreamChunk::Thinking(r.to_string()))).await; }
                            }
                            if let Some(c) = delta.get("content").and_then(|v| v.as_str()) {
                                if !c.is_empty() { let _ = tx.send(Ok(StreamChunk::Text(c.to_string()))).await; }
                            }
                            if let Some(tcs) = delta.get("tool_calls").and_then(|v| v.as_array()) {
                                for tc in tcs {
                                    let idx = tc.get("index").and_then(|i| i.as_u64()).unwrap_or(0) as usize;
                                    let entry = partial_tools.entry(idx).or_insert_with(|| (uuid::Uuid::new_v4().to_string(), String::new(), String::new()));
                                    if let Some(id) = tc.get("id").and_then(|v| v.as_str()) { if !id.is_empty() { entry.0 = id.to_string(); } }
                                    if let Some(func) = tc.get("function") {
                                        if let Some(name) = func.get("name").and_then(|v| v.as_str()) { entry.1.push_str(name); }
                                        if let Some(args) = func.get("arguments").and_then(|v| v.as_str()) { entry.2.push_str(args); }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            flush_partial_tools(&mut partial_tools, &tx).await;
            let _ = tx.send(Ok(StreamChunk::Done)).await;
        });
        Ok(rx)
    }
}

async fn flush_partial_tools(partial: &mut HashMap<usize, (String, String, String)>, tx: &mpsc::Sender<Result<StreamChunk, CoreError>>) {
    let mut keys: Vec<usize> = partial.keys().copied().collect();
    keys.sort_unstable();
    for k in keys {
        if let Some((id, name, args)) = partial.remove(&k) {
            if !name.is_empty() {
                let _ = tx.send(Ok(StreamChunk::ToolCall { id, name, arguments: if args.is_empty() { "{}".to_string() } else { args } })).await;
            }
        }
    }
}

struct GeminiProvider { preset: ProviderPreset, api_key: Option<String>, client: reqwest::Client }
#[async_trait]
impl Provider for GeminiProvider {
    fn id(&self) -> &str { &self.preset.id }
    fn display_name(&self) -> &str { &self.preset.display_name }
    async fn stream_chat(&self, request: ChatRequest) -> Result<mpsc::Receiver<Result<StreamChunk, CoreError>>, CoreError> {
        let key = self.api_key.clone().ok_or_else(|| CoreError::Provider {
            provider: self.preset.id.clone(),
            message: format!("missing API key; set {} or run `jin login`", self.preset.api_key_env),
        })?;
        let contents = build_gemini_contents(&request.messages);
        let mut body = json!({ "systemInstruction": { "parts": [{ "text": request.system_prompt }] }, "contents": contents, "generationConfig": { "temperature": request.temperature } });
        if !request.tools.is_empty() && request.compat.supports_tool_calls {
            let decls: Vec<Value> = request.tools.iter().map(|t| json!({ "name": t.name, "description": t.description, "parameters": t.parameters })).collect();
            body["tools"] = json!([{ "functionDeclarations": decls }]);
        }
        let url = format!("{}/models/{}:streamGenerateContent?alt=sse", self.preset.base_url.trim_end_matches('/'), request.model);
        let resp = self.client.post(&url).header("x-goog-api-key", key).header("content-type", "application/json").json(&body).send().await.map_err(|e| CoreError::Provider { provider: self.preset.id.clone(), message: e.to_string() })?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(CoreError::Provider { provider: self.preset.id.clone(), message: format!("HTTP {status}: {text}") });
        }
        let (tx, rx) = mpsc::channel(128);
        let pid = self.preset.id.clone();
        tokio::spawn(async move {
            let mut stream = resp.bytes_stream();
            let mut line_buf = Utf8LineBuffer::default();
            while let Some(item) = stream.next().await {
                let bytes = match item { Ok(b) => b, Err(e) => { let _ = tx.send(Err(CoreError::Provider { provider: pid.clone(), message: e.to_string() })).await; return; } };
                for line in line_buf.push(&bytes) {
                    let Some(data) = line.strip_prefix("data:").map(str::trim_start) else { continue; };
                    if let Ok(val) = serde_json::from_str::<Value>(data) {
                        if let Some(parts) = val.get("candidates").and_then(|c| c.get(0)).and_then(|c| c.get("content")).and_then(|c| c.get("parts")).and_then(|p| p.as_array()) {
                            for part in parts {
                                let is_thought = part.get("thought").and_then(|v| v.as_bool()).unwrap_or(false);
                                if let Some(text) = part.get("text").and_then(|v| v.as_str()) {
                                    let _ = tx.send(Ok(if is_thought { StreamChunk::Thinking(text.to_string()) } else { StreamChunk::Text(text.to_string()) })).await;
                                }
                                if let Some(fc) = part.get("functionCall") {
                                    let name = fc["name"].as_str().unwrap_or_default().to_string();
                                    let arguments = fc.get("args").map(|a| a.to_string()).unwrap_or_else(|| "{}".to_string());
                                    if !name.is_empty() { let _ = tx.send(Ok(StreamChunk::ToolCall { id: uuid::Uuid::new_v4().to_string(), name, arguments })).await; }
                                }
                            }
                        }
                    }
                }
            }
            let _ = tx.send(Ok(StreamChunk::Done)).await;
        });
        Ok(rx)
    }
}

/// Incremental UTF-8 safe SSE line buffer preventing corruption of multi-byte characters split across TCP chunks.
#[derive(Default)]
struct Utf8LineBuffer {
    raw: Vec<u8>,
    text: String,
}

impl Utf8LineBuffer {
    fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.raw.extend_from_slice(bytes);
        let valid_len = match std::str::from_utf8(&self.raw) {
            Ok(_) => self.raw.len(),
            Err(e) => e.valid_up_to(),
        };
        if valid_len > 0 {
            if let Ok(s) = std::str::from_utf8(&self.raw[..valid_len]) {
                self.text.push_str(s);
            }
            self.raw.drain(..valid_len);
        } else if self.raw.len() > 8 {
            self.text.push_str(&String::from_utf8_lossy(&self.raw));
            self.raw.clear();
        }
        let mut lines = Vec::new();
        while let Some(nl) = self.text.find('\n') {
            lines.push(self.text[..nl].trim().to_string());
            self.text.drain(..=nl);
        }
        lines
    }
}

fn build_gemini_contents(messages: &[Message]) -> Vec<Value> {
    let mut out = Vec::new();
    for m in messages {
        match m.role {
            Role::User | Role::System => out.push(json!({ "role": "user", "parts": [{ "text": m.content }] })),
            Role::Assistant => {
                let mut parts = Vec::new();
                if !m.content.is_empty() {
                    parts.push(json!({ "text": m.content }));
                }
                for tc in &m.tool_calls {
                    let args: Value = serde_json::from_str(&tc.arguments).unwrap_or_else(|_| json!({}));
                    parts.push(json!({ "functionCall": { "name": tc.name, "args": args } }));
                }
                if parts.is_empty() {
                    parts.push(json!({ "text": "" }));
                }
                out.push(json!({ "role": "model", "parts": parts }));
            }
            Role::Tool => {
                let name = m.tool_name.clone().unwrap_or_else(|| "tool".to_string());
                out.push(json!({
                    "role": "user",
                    "parts": [{
                        "functionResponse": {
                            "name": name,
                            "response": { "output": m.content, "success": m.tool_success.unwrap_or(true) }
                        }
                    }]
                }));
            }
        }
    }
    out
}

fn build_openai_messages(system_prompt: &str, messages: &[Message]) -> Vec<Value> {
    let mut out = vec![json!({ "role": "system", "content": system_prompt })];
    for m in messages {
        match m.role {
            Role::User => out.push(json!({ "role": "user", "content": m.content })),
            Role::System => out.push(json!({ "role": "system", "content": m.content })),
            Role::Assistant => {
                let mut obj = json!({ "role": "assistant", "content": m.content });
                if !m.tool_calls.is_empty() {
                    obj["tool_calls"] = Value::Array(m.tool_calls.iter().map(|tc| json!({ "id": tc.id, "type": "function", "function": { "name": tc.name, "arguments": tc.arguments } })).collect());
                }
                out.push(obj);
            }
            Role::Tool => out.push(json!({ "role": "tool", "tool_call_id": m.tool_call_id.clone().unwrap_or_default(), "content": m.content })),
        }
    }
    out
}

fn build_anthropic_messages(messages: &[Message]) -> Vec<Value> {
    let mut out = Vec::new();
    for m in messages {
        match m.role {
            Role::User | Role::System => out.push(json!({ "role": "user", "content": m.content })),
            Role::Assistant => {
                let mut blocks = Vec::new();
                if !m.content.is_empty() { blocks.push(json!({ "type": "text", "text": m.content })); }
                for tc in &m.tool_calls {
                    let input: Value = serde_json::from_str(&tc.arguments).unwrap_or(json!({}));
                    blocks.push(json!({ "type": "tool_use", "id": tc.id, "name": tc.name, "input": input }));
                }
                if blocks.is_empty() { blocks.push(json!({ "type": "text", "text": "" })); }
                out.push(json!({ "role": "assistant", "content": blocks }));
            }
            Role::Tool => out.push(json!({ "role": "user", "content": [{ "type": "tool_result", "tool_use_id": m.tool_call_id.clone().unwrap_or_default(), "content": m.content, "is_error": !m.tool_success.unwrap_or(true) }] })),
        }
    }
    out
}
