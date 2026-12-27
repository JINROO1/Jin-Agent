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
    /// Real token usage reported by the provider.
    Usage {
        /// Prompt / input tokens processed.
        input_tokens: usize,
        /// Completion / output tokens generated.
        output_tokens: usize,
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
        let presets = config.all_providers();
        let mut providers: HashMap<String, Arc<dyn Provider>> = HashMap::new();
        for preset in &presets {
            let api_key = config.resolve_api_key(preset);
            let p: Arc<dyn Provider> = match preset.protocol {
                ProviderProtocol::Anthropic => Arc::new(AnthropicProvider { preset: preset.clone(), api_key }),
                ProviderProtocol::OpenAiCompat => Arc::new(OpenAiCompatProvider { preset: preset.clone(), api_key }),
                ProviderProtocol::Gemini => Arc::new(GeminiProvider { preset: preset.clone(), api_key }),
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

struct AnthropicProvider { preset: ProviderPreset, api_key: Option<String> }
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
        let mut body = json!({ "model": request.model, "max_tokens": 8192, "stream": true, "system": request.system_prompt, "messages": build_anthropic_messages(&request.messages, request.compat.supports_vision) });
        if !tools.is_empty() && request.compat.supports_tool_calls { body["tools"] = Value::Array(tools); }
        if request.compat.supports_thinking && request.thinking_level != ThinkingLevel::Off {
            let budget = match request.thinking_level { ThinkingLevel::Low => 1024, ThinkingLevel::Medium => 4096, ThinkingLevel::High => 10240, ThinkingLevel::Off => 0 };
            body["thinking"] = json!({ "type": "enabled", "budget_tokens": budget });
        } else {
            body["temperature"] = json!(request.temperature);
        }
        let url = format!("{}/v1/messages", self.preset.base_url.trim_end_matches('/'));
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(reqwest::header::CONTENT_TYPE, reqwest::header::HeaderValue::from_static("application/json"));
        headers.insert("anthropic-version", reqwest::header::HeaderValue::from_static("2023-06-01"));
        if let Ok(val) = reqwest::header::HeaderValue::from_str(&key) {
            headers.insert("x-api-key", val);
        }
        let payload = serde_json::to_vec(&body).map_err(|e| CoreError::Provider { provider: self.preset.id.clone(), message: e.to_string() })?;
        let resp = crate::bansos::send_request_with_fallback(&url, reqwest::Method::POST, &headers, Some(&payload), None, Some(20_000))
            .await
            .map_err(|message| CoreError::Provider { provider: self.preset.id.clone(), message })?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(CoreError::Provider { provider: self.preset.id.clone(), message: format!("HTTP {status}: {text}") });
        }
        let is_json_body = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|ct| ct.contains("application/json"));
        let (tx, rx) = mpsc::channel(256);
        let pid = self.preset.id.clone();
        if is_json_body {
            let text = resp.text().await.unwrap_or_default();
            tokio::spawn(async move {
                if let Err(e) = emit_anthropic_json_response(&text, &pid, &tx).await {
                    let _ = tx.send(Err(e)).await;
                    return;
                }
                let _ = tx.send(Ok(StreamChunk::Done)).await;
            });
            return Ok(rx);
        }
        tokio::spawn(async move {
            let mut stream = resp.bytes_stream();
            let mut line_buf = Utf8LineBuffer::default();
            let mut active_tool: Option<(String, String, String)> = None;
            let mut saw_sse = false;
            let mut raw_fallback = String::new();
            while let Some(item) = stream.next().await {
                let bytes = match item { Ok(b) => b, Err(e) => { let _ = tx.send(Err(CoreError::Provider { provider: pid.clone(), message: e.to_string() })).await; return; } };
                for line in line_buf.push(&bytes) {
                    if process_anthropic_line(&line, &pid, &mut active_tool, &mut saw_sse, &mut raw_fallback, &tx).await {
                        return;
                    }
                }
            }
            if let Some(tail) = line_buf.flush() {
                if process_anthropic_line(&tail, &pid, &mut active_tool, &mut saw_sse, &mut raw_fallback, &tx).await {
                    return;
                }
            }
            if !saw_sse && !raw_fallback.trim().is_empty() {
                if let Err(e) = emit_anthropic_json_response(&raw_fallback, &pid, &tx).await {
                    let _ = tx.send(Err(e)).await;
                    return;
                }
            }
            if let Some((id, name, args)) = active_tool.take() {
                if !name.is_empty() {
                    let _ = tx.send(Ok(StreamChunk::ToolCall { id, name, arguments: if args.is_empty() { "{}".to_string() } else { args } })).await;
                }
            }
            let _ = tx.send(Ok(StreamChunk::Done)).await;
        });
        Ok(rx)
    }
}

async fn process_anthropic_line(
    line: &str,
    pid: &str,
    active_tool: &mut Option<(String, String, String)>,
    saw_sse: &mut bool,
    raw_fallback: &mut String,
    tx: &mpsc::Sender<Result<StreamChunk, CoreError>>,
) -> bool {
    let Some(data) = line.strip_prefix("data:").map(str::trim_start) else {
        if !*saw_sse && !line.is_empty() {
            raw_fallback.push_str(line);
            raw_fallback.push('\n');
        }
        return false;
    };
    *saw_sse = true;
    if data == "[DONE]" {
        if let Some((id, name, args)) = active_tool.take() {
            if !name.is_empty() {
                let _ = tx.send(Ok(StreamChunk::ToolCall { id, name, arguments: if args.is_empty() { "{}".to_string() } else { args } })).await;
            }
        }
        let _ = tx.send(Ok(StreamChunk::Done)).await;
        return true;
    }
    if let Ok(val) = serde_json::from_str::<Value>(data) {
        if let Some(err) = val.get("error") {
            let msg = err.get("message").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| err.to_string());
            let _ = tx.send(Err(CoreError::Provider { provider: pid.to_string(), message: msg })).await;
            return true;
        }
        match val.get("type").and_then(|t| t.as_str()) {
            Some("content_block_start") => {
                let cb = &val["content_block"];
                if cb.get("type").and_then(|t| t.as_str()) == Some("tool_use") {
                    *active_tool = Some((cb["id"].as_str().unwrap_or_default().to_string(), cb["name"].as_str().unwrap_or_default().to_string(), String::new()));
                }
            }
            Some("content_block_delta") => {
                let delta = &val["delta"];
                match delta.get("type").and_then(|t| t.as_str()) {
                    Some("text_delta") => if let Some(t) = delta.get("text").and_then(|v| v.as_str()) { let _ = tx.send(Ok(StreamChunk::Text(t.to_string()))).await; }
                    Some("thinking_delta") => if let Some(t) = delta.get("thinking").and_then(|v| v.as_str()) { let _ = tx.send(Ok(StreamChunk::Thinking(t.to_string()))).await; }
                    Some("input_json_delta") => if let (Some(ref mut tool), Some(part)) = (active_tool.as_mut(), delta.get("partial_json").and_then(|v| v.as_str())) { tool.2.push_str(part); }
                    _ => {}
                }
            }
            Some("content_block_stop") => if let Some((id, name, args)) = active_tool.take() {
                if !name.is_empty() {
                    let _ = tx.send(Ok(StreamChunk::ToolCall { id, name, arguments: if args.is_empty() { "{}".to_string() } else { args } })).await;
                }
            }
            Some("message_start") => {
                if let Some(usage) = val.get("message").and_then(|m| m.get("usage")) {
                    let input = usage.get("input_tokens").and_then(Value::as_u64).unwrap_or(0)
                        + usage.get("cache_read_input_tokens").and_then(Value::as_u64).unwrap_or(0)
                        + usage.get("cache_creation_input_tokens").and_then(Value::as_u64).unwrap_or(0);
                    let output = usage.get("output_tokens").and_then(Value::as_u64).unwrap_or(0);
                    if input > 0 || output > 0 {
                        let _ = tx.send(Ok(StreamChunk::Usage { input_tokens: input as usize, output_tokens: output as usize })).await;
                    }
                }
            }
            Some("message_delta") => {
                if let Some(usage) = val.get("usage") {
                    let input = usage.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
                    let output = usage.get("output_tokens").and_then(Value::as_u64).unwrap_or(0);
                    if input > 0 || output > 0 {
                        let _ = tx.send(Ok(StreamChunk::Usage { input_tokens: input as usize, output_tokens: output as usize })).await;
                    }
                }
            }
            Some("message_stop") => {
                if let Some((id, name, args)) = active_tool.take() {
                    if !name.is_empty() {
                        let _ = tx.send(Ok(StreamChunk::ToolCall { id, name, arguments: if args.is_empty() { "{}".to_string() } else { args } })).await;
                    }
                }
                let _ = tx.send(Ok(StreamChunk::Done)).await;
                return true;
            }
            _ => {}
        }
    }
    false
}

async fn emit_anthropic_json_response(
    raw: &str,
    pid: &str,
    tx: &mpsc::Sender<Result<StreamChunk, CoreError>>,
) -> Result<(), CoreError> {
    let val: Value = serde_json::from_str(raw).map_err(|e| CoreError::Provider {
        provider: pid.to_string(),
        message: format!("invalid JSON response: {e}"),
    })?;
    if let Some(err) = val.get("error") {
        let msg = err.get("message").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| err.to_string());
        return Err(CoreError::Provider { provider: pid.to_string(), message: msg });
    }
    if let Some(blocks) = val.get("content").and_then(Value::as_array) {
        for block in blocks {
            match block.get("type").and_then(Value::as_str) {
                Some("thinking") => if let Some(t) = block.get("thinking").and_then(Value::as_str) { if !t.is_empty() { let _ = tx.send(Ok(StreamChunk::Thinking(t.to_string()))).await; } }
                Some("text") => if let Some(t) = block.get("text").and_then(Value::as_str) { if !t.is_empty() { let _ = tx.send(Ok(StreamChunk::Text(t.to_string()))).await; } }
                Some("tool_use") => {
                    let id = block.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
                    let name = block.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
                    let arguments = block.get("input").map(|v| v.to_string()).unwrap_or_else(|| "{}".to_string());
                    if !name.is_empty() {
                        let _ = tx.send(Ok(StreamChunk::ToolCall { id: if id.is_empty() { uuid::Uuid::new_v4().to_string() } else { id }, name, arguments })).await;
                    }
                }
                _ => {}
            }
        }
    }
    if let Some(usage) = val.get("usage") {
        let input = usage.get("input_tokens").and_then(Value::as_u64).unwrap_or(0)
            + usage.get("cache_read_input_tokens").and_then(Value::as_u64).unwrap_or(0)
            + usage.get("cache_creation_input_tokens").and_then(Value::as_u64).unwrap_or(0);
        let output = usage.get("output_tokens").and_then(Value::as_u64).unwrap_or(0);
        if input > 0 || output > 0 {
            let _ = tx.send(Ok(StreamChunk::Usage { input_tokens: input as usize, output_tokens: output as usize })).await;
        }
    }
    Ok(())
}

fn bansos_loopback_client() -> reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .no_proxy()
                .connect_timeout(std::time::Duration::from_secs(15))
                .timeout(std::time::Duration::from_secs(300))
                .build()
                .unwrap_or_default()
        })
        .clone()
}

struct OpenAiCompatProvider { preset: ProviderPreset, api_key: Option<String> }
#[async_trait]
impl Provider for OpenAiCompatProvider {
    fn id(&self) -> &str { &self.preset.id }
    fn display_name(&self) -> &str { &self.preset.display_name }
    async fn stream_chat(&self, request: ChatRequest) -> Result<mpsc::Receiver<Result<StreamChunk, CoreError>>, CoreError> {
        let requires_key = !self.preset.api_key_env.is_empty() && !matches!(self.preset.id.as_str(), "ollama" | "lmstudio" | "llamacpp" | "localai" | "vllm" | "bansos");
        if requires_key && self.api_key.is_none() {
            return Err(CoreError::Provider { provider: self.preset.id.clone(), message: format!("missing API key; set {} or run `jin login`", self.preset.api_key_env) });
        }
        let is_bansos = self.preset.id == "bansos";
        let effective_base_url = if is_bansos {
            let port = crate::bansos::shared_proxy().await.map_err(|e| CoreError::Provider {
                provider: self.preset.id.clone(),
                message: format!("failed to start jin-bansos local proxy: {e}"),
            })?;
            format!("http://{}:{port}/v1", crate::bansos::HOST)
        } else {
            self.preset.base_url.trim_end_matches('/').to_string()
        };
        let tools: Vec<Value> = request.tools.iter().map(|t| json!({ "type": "function", "function": { "name": t.name, "description": t.description, "parameters": t.parameters } })).collect();
        let mut body = json!({ "model": request.model, "messages": build_openai_messages(&request.system_prompt, &request.messages, request.compat.supports_vision), "stream": true, "temperature": request.temperature });
        if !tools.is_empty() && request.compat.supports_tool_calls { body["tools"] = Value::Array(tools); }
        if let Some(priority) = request.compat.vllm_priority { body["priority"] = json!(priority); }
        if request.compat.supports_mid_convo_effort && request.thinking_level != ThinkingLevel::Off { body["reasoning_effort"] = json!(request.thinking_level.to_string()); }
        let url = format!("{effective_base_url}/chat/completions");
        let resp = if is_bansos {
            let mut req_builder = bansos_loopback_client().post(&url).header("content-type", "application/json").json(&body);
            if let Some(key) = &self.api_key { req_builder = req_builder.bearer_auth(key); }
            req_builder.send().await.map_err(|e| CoreError::Provider { provider: self.preset.id.clone(), message: crate::bansos::format_reqwest_error(&e) })?
        } else {
            let mut headers = reqwest::header::HeaderMap::new();
            headers.insert(reqwest::header::CONTENT_TYPE, reqwest::header::HeaderValue::from_static("application/json"));
            if let Some(key) = &self.api_key {
                if let Ok(val) = reqwest::header::HeaderValue::from_str(&format!("Bearer {key}")) {
                    headers.insert(reqwest::header::AUTHORIZATION, val);
                }
            }
            let payload = serde_json::to_vec(&body).map_err(|e| CoreError::Provider { provider: self.preset.id.clone(), message: e.to_string() })?;
            crate::bansos::send_request_with_fallback(&url, reqwest::Method::POST, &headers, Some(&payload), None, Some(20_000))
                .await
                .map_err(|message| CoreError::Provider { provider: self.preset.id.clone(), message })?
        };
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(CoreError::Provider { provider: self.preset.id.clone(), message: format!("HTTP {status}: {text}") });
        }
        let is_json_body = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|ct| ct.contains("application/json"));
        let (tx, rx) = mpsc::channel(256);
        let pid = self.preset.id.clone();
        if is_json_body {
            let text = resp.text().await.unwrap_or_default();
            tokio::spawn(async move {
                if let Err(e) = emit_openai_json_response(&text, &pid, &tx).await {
                    let _ = tx.send(Err(e)).await;
                    return;
                }
                let _ = tx.send(Ok(StreamChunk::Done)).await;
            });
            return Ok(rx);
        }
        tokio::spawn(async move {
            let mut stream = resp.bytes_stream();
            let mut line_buf = Utf8LineBuffer::default();
            let mut partial_tools: HashMap<usize, (String, String, String)> = HashMap::new();
            let mut response_tools: HashMap<String, (String, String)> = HashMap::new();
            let mut saw_sse = false;
            let mut raw_fallback = String::new();
            while let Some(item) = stream.next().await {
                let bytes = match item { Ok(b) => b, Err(e) => { let _ = tx.send(Err(CoreError::Provider { provider: pid.clone(), message: e.to_string() })).await; return; } };
                for line in line_buf.push(&bytes) {
                    if process_openai_line(&line, &pid, &mut partial_tools, &mut response_tools, &mut saw_sse, &mut raw_fallback, &tx).await {
                        return;
                    }
                }
            }
            if let Some(tail) = line_buf.flush() {
                if process_openai_line(&tail, &pid, &mut partial_tools, &mut response_tools, &mut saw_sse, &mut raw_fallback, &tx).await {
                    return;
                }
            }
            if !saw_sse && !raw_fallback.trim().is_empty() {
                if let Err(e) = emit_openai_json_response(&raw_fallback, &pid, &tx).await {
                    let _ = tx.send(Err(e)).await;
                    return;
                }
            }
            flush_partial_tools(&mut partial_tools, &tx).await;
            flush_response_tools(&mut response_tools, &tx).await;
            let _ = tx.send(Ok(StreamChunk::Done)).await;
        });
        Ok(rx)
    }
}

fn extract_content_text(val: &Value) -> String {
    if let Some(s) = val.as_str() {
        return s.to_string();
    }
    if let Some(arr) = val.as_array() {
        let mut out = String::new();
        for part in arr {
            if let Some(t) = part.get("text").and_then(Value::as_str) {
                out.push_str(t);
            }
        }
        return out;
    }
    String::new()
}

fn extract_reasoning_text(obj: &Value) -> String {
    if let Some(r) = obj.get("reasoning_content").or_else(|| obj.get("reasoning")).and_then(Value::as_str) {
        if !r.is_empty() {
            return r.to_string();
        }
    }
    if let Some(arr) = obj.get("reasoning_details").and_then(Value::as_array) {
        let mut out = String::new();
        for item in arr {
            if let Some(t) = item.get("text").or_else(|| item.get("summary")).and_then(Value::as_str) {
                out.push_str(t);
            }
        }
        return out;
    }
    String::new()
}

async fn process_openai_line(
    line: &str,
    pid: &str,
    partial_tools: &mut HashMap<usize, (String, String, String)>,
    response_tools: &mut HashMap<String, (String, String)>,
    saw_sse: &mut bool,
    raw_fallback: &mut String,
    tx: &mpsc::Sender<Result<StreamChunk, CoreError>>,
) -> bool {
    let Some(data) = line.strip_prefix("data:").map(str::trim_start) else {
        if !*saw_sse && !line.is_empty() {
            raw_fallback.push_str(line);
            raw_fallback.push('\n');
        }
        return false;
    };
    *saw_sse = true;
    if data == "[DONE]" {
        flush_partial_tools(partial_tools, tx).await;
        flush_response_tools(response_tools, tx).await;
        let _ = tx.send(Ok(StreamChunk::Done)).await;
        return true;
    }
    let Ok(val) = serde_json::from_str::<Value>(data) else {
        return false;
    };
    if let Some(err) = val.get("error") {
        if !err.is_null() {
            let msg = err.get("message").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| err.to_string());
            let _ = tx.send(Err(CoreError::Provider { provider: pid.to_string(), message: msg })).await;
            return true;
        }
    }
    // OpenAI Responses API SSE events (e.g. Muse models via jin-bansos).
    if let Some(evt_type) = val.get("type").and_then(Value::as_str) {
        match evt_type {
            "response.output_text.delta" => {
                if let Some(d) = val.get("delta").and_then(Value::as_str) {
                    if !d.is_empty() { let _ = tx.send(Ok(StreamChunk::Text(d.to_string()))).await; }
                }
                return false;
            }
            "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
                if let Some(d) = val.get("delta").and_then(Value::as_str) {
                    if !d.is_empty() { let _ = tx.send(Ok(StreamChunk::Thinking(d.to_string()))).await; }
                }
                return false;
            }
            "response.output_item.added" => {
                if let Some(item) = val.get("item") {
                    if item.get("type").and_then(Value::as_str) == Some("function_call") {
                        let id = item.get("call_id").or_else(|| item.get("id")).and_then(Value::as_str).unwrap_or_default().to_string();
                        let name = item.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
                        let args = item.get("arguments").and_then(Value::as_str).unwrap_or_default().to_string();
                        if !id.is_empty() {
                            response_tools.insert(id, (name, args));
                        }
                    }
                }
                return false;
            }
            "response.function_call_arguments.delta" => {
                let id = val.get("item_id").or_else(|| val.get("call_id")).and_then(Value::as_str).unwrap_or_default().to_string();
                let delta = val.get("delta").and_then(Value::as_str).unwrap_or_default();
                if !id.is_empty() && !delta.is_empty() {
                    let entry = response_tools.entry(id).or_insert_with(|| (String::new(), String::new()));
                    entry.1.push_str(delta);
                }
                return false;
            }
            "response.function_call_arguments.done" => {
                let id = val.get("item_id").or_else(|| val.get("call_id")).and_then(Value::as_str).unwrap_or_default().to_string();
                if let Some((mut name, mut args)) = response_tools.remove(&id) {
                    if name.is_empty() {
                        name = val.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
                    }
                    if let Some(done_args) = val.get("arguments").and_then(Value::as_str) {
                        if !done_args.is_empty() { args = done_args.to_string(); }
                    }
                    if !name.is_empty() {
                        let _ = tx.send(Ok(StreamChunk::ToolCall { id: if id.is_empty() { uuid::Uuid::new_v4().to_string() } else { id }, name, arguments: if args.is_empty() { "{}".to_string() } else { args } })).await;
                    }
                }
                return false;
            }
            "response.completed" => {
                if let Some(usage) = val.get("response").and_then(|r| r.get("usage")) {
                    let input = usage.get("input_tokens").or_else(|| usage.get("prompt_tokens")).and_then(Value::as_u64).unwrap_or(0);
                    let output = usage.get("output_tokens").or_else(|| usage.get("completion_tokens")).and_then(Value::as_u64).unwrap_or(0);
                    if input > 0 || output > 0 {
                        let _ = tx.send(Ok(StreamChunk::Usage { input_tokens: input as usize, output_tokens: output as usize })).await;
                    }
                }
                flush_response_tools(response_tools, tx).await;
                let _ = tx.send(Ok(StreamChunk::Done)).await;
                return true;
            }
            "response.failed" => {
                let msg = val.get("response").and_then(|r| r.get("error")).map(|e| e.to_string()).unwrap_or_else(|| "response failed".to_string());
                let _ = tx.send(Err(CoreError::Provider { provider: pid.to_string(), message: msg })).await;
                return true;
            }
            _ => {}
        }
    }
    if let Some(choice) = val.get("choices").and_then(|c| c.get(0)) {
        if let Some(delta) = choice.get("delta") {
            let reasoning = extract_reasoning_text(delta);
            if !reasoning.is_empty() { let _ = tx.send(Ok(StreamChunk::Thinking(reasoning))).await; }
            if let Some(content_val) = delta.get("content") {
                let text = extract_content_text(content_val);
                if !text.is_empty() { let _ = tx.send(Ok(StreamChunk::Text(text))).await; }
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
        } else if let Some(msg) = choice.get("message") {
            let reasoning = extract_reasoning_text(msg);
            if !reasoning.is_empty() { let _ = tx.send(Ok(StreamChunk::Thinking(reasoning))).await; }
            if let Some(content_val) = msg.get("content") {
                let text = extract_content_text(content_val);
                if !text.is_empty() { let _ = tx.send(Ok(StreamChunk::Text(text))).await; }
            }
            if let Some(tcs) = msg.get("tool_calls").and_then(|v| v.as_array()) {
                for tc in tcs {
                    let id = tc.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
                    let name = tc.get("function").and_then(|f| f.get("name")).and_then(Value::as_str).unwrap_or_default().to_string();
                    let args = tc.get("function").and_then(|f| f.get("arguments")).and_then(Value::as_str).unwrap_or("{}").to_string();
                    if !name.is_empty() {
                        let _ = tx.send(Ok(StreamChunk::ToolCall { id, name, arguments: if args.is_empty() { "{}".to_string() } else { args } })).await;
                    }
                }
            }
        }
    }
    if let Some(usage) = val.get("usage") {
        let input = usage.get("prompt_tokens").or_else(|| usage.get("input_tokens")).and_then(Value::as_u64).unwrap_or(0);
        let output = usage.get("completion_tokens").or_else(|| usage.get("output_tokens")).and_then(Value::as_u64).unwrap_or(0);
        if input > 0 || output > 0 {
            let _ = tx.send(Ok(StreamChunk::Usage { input_tokens: input as usize, output_tokens: output as usize })).await;
        }
    }
    false
}

async fn emit_openai_json_response(
    raw: &str,
    pid: &str,
    tx: &mpsc::Sender<Result<StreamChunk, CoreError>>,
) -> Result<(), CoreError> {
    let val: Value = serde_json::from_str(raw).map_err(|e| CoreError::Provider {
        provider: pid.to_string(),
        message: format!("invalid JSON response: {e}"),
    })?;
    if let Some(err) = val.get("error") {
        if !err.is_null() {
            let msg = err.get("message").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| err.to_string());
            return Err(CoreError::Provider { provider: pid.to_string(), message: msg });
        }
    }
    if let Some(msg) = val.get("choices").and_then(|c| c.get(0)).and_then(|c| c.get("message")) {
        let reasoning = extract_reasoning_text(msg);
        if !reasoning.is_empty() { let _ = tx.send(Ok(StreamChunk::Thinking(reasoning))).await; }
        if let Some(content_val) = msg.get("content") {
            let text = extract_content_text(content_val);
            if !text.is_empty() { let _ = tx.send(Ok(StreamChunk::Text(text))).await; }
        }
        if let Some(tcs) = msg.get("tool_calls").and_then(Value::as_array) {
            for tc in tcs {
                let id = tc.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
                let name = tc.get("function").and_then(|f| f.get("name")).and_then(Value::as_str).unwrap_or_default().to_string();
                let args = tc.get("function").and_then(|f| f.get("arguments")).and_then(Value::as_str).unwrap_or("{}").to_string();
                if !name.is_empty() {
                    let _ = tx.send(Ok(StreamChunk::ToolCall { id, name, arguments: if args.is_empty() { "{}".to_string() } else { args } })).await;
                }
            }
        }
    } else if let Some(outputs) = val.get("output").and_then(Value::as_array) {
        // OpenAI Responses API non-streaming fallback.
        for item in outputs {
            match item.get("type").and_then(Value::as_str) {
                Some("message") => {
                    if let Some(parts) = item.get("content").and_then(Value::as_array) {
                        for p in parts {
                            if let Some(t) = p.get("text").and_then(Value::as_str) {
                                if !t.is_empty() { let _ = tx.send(Ok(StreamChunk::Text(t.to_string()))).await; }
                            }
                        }
                    }
                }
                Some("function_call") => {
                    let id = item.get("call_id").or_else(|| item.get("id")).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
                    let name = item.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
                    let args = item.get("arguments").and_then(Value::as_str).unwrap_or("{}").to_string();
                    if !name.is_empty() {
                        let _ = tx.send(Ok(StreamChunk::ToolCall { id, name, arguments: if args.is_empty() { "{}".to_string() } else { args } })).await;
                    }
                }
                _ => {}
            }
        }
    }
    if let Some(usage) = val.get("usage") {
        let input = usage.get("prompt_tokens").or_else(|| usage.get("input_tokens")).and_then(Value::as_u64).unwrap_or(0);
        let output = usage.get("completion_tokens").or_else(|| usage.get("output_tokens")).and_then(Value::as_u64).unwrap_or(0);
        if input > 0 || output > 0 {
            let _ = tx.send(Ok(StreamChunk::Usage { input_tokens: input as usize, output_tokens: output as usize })).await;
        }
    }
    Ok(())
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

async fn flush_response_tools(tools: &mut HashMap<String, (String, String)>, tx: &mpsc::Sender<Result<StreamChunk, CoreError>>) {
    for (id, (name, args)) in tools.drain() {
        if !name.is_empty() {
            let _ = tx.send(Ok(StreamChunk::ToolCall { id: if id.is_empty() { uuid::Uuid::new_v4().to_string() } else { id }, name, arguments: if args.is_empty() { "{}".to_string() } else { args } })).await;
        }
    }
}

struct GeminiProvider { preset: ProviderPreset, api_key: Option<String> }
#[async_trait]
impl Provider for GeminiProvider {
    fn id(&self) -> &str { &self.preset.id }
    fn display_name(&self) -> &str { &self.preset.display_name }
    async fn stream_chat(&self, request: ChatRequest) -> Result<mpsc::Receiver<Result<StreamChunk, CoreError>>, CoreError> {
        let key = self.api_key.clone().ok_or_else(|| CoreError::Provider {
            provider: self.preset.id.clone(),
            message: format!("missing API key; set {} or run `jin login`", self.preset.api_key_env),
        })?;
        let contents = build_gemini_contents(&request.messages, request.compat.supports_vision);
        let mut body = json!({ "systemInstruction": { "parts": [{ "text": request.system_prompt }] }, "contents": contents, "generationConfig": { "temperature": request.temperature } });
        if !request.tools.is_empty() && request.compat.supports_tool_calls {
            let decls: Vec<Value> = request.tools.iter().map(|t| json!({ "name": t.name, "description": t.description, "parameters": t.parameters })).collect();
            body["tools"] = json!([{ "functionDeclarations": decls }]);
        }
        let url = format!("{}/models/{}:streamGenerateContent?alt=sse", self.preset.base_url.trim_end_matches('/'), request.model);
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(reqwest::header::CONTENT_TYPE, reqwest::header::HeaderValue::from_static("application/json"));
        if let Ok(val) = reqwest::header::HeaderValue::from_str(&key) {
            headers.insert("x-goog-api-key", val);
        }
        let payload = serde_json::to_vec(&body).map_err(|e| CoreError::Provider { provider: self.preset.id.clone(), message: e.to_string() })?;
        let resp = crate::bansos::send_request_with_fallback(&url, reqwest::Method::POST, &headers, Some(&payload), None, Some(20_000))
            .await
            .map_err(|message| CoreError::Provider { provider: self.preset.id.clone(), message })?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(CoreError::Provider { provider: self.preset.id.clone(), message: format!("HTTP {status}: {text}") });
        }
        let is_json_body = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|ct| ct.contains("application/json"));
        let (tx, rx) = mpsc::channel(256);
        let pid = self.preset.id.clone();
        if is_json_body {
            let text = resp.text().await.unwrap_or_default();
            tokio::spawn(async move {
                if let Err(e) = emit_gemini_json_payload(&text, &pid, &tx).await {
                    let _ = tx.send(Err(e)).await;
                    return;
                }
                let _ = tx.send(Ok(StreamChunk::Done)).await;
            });
            return Ok(rx);
        }
        tokio::spawn(async move {
            let mut stream = resp.bytes_stream();
            let mut line_buf = Utf8LineBuffer::default();
            let mut saw_sse = false;
            let mut raw_fallback = String::new();
            while let Some(item) = stream.next().await {
                let bytes = match item { Ok(b) => b, Err(e) => { let _ = tx.send(Err(CoreError::Provider { provider: pid.clone(), message: e.to_string() })).await; return; } };
                for line in line_buf.push(&bytes) {
                    if let Some(data) = line.strip_prefix("data:").map(str::trim_start) {
                        saw_sse = true;
                        if let Err(e) = emit_gemini_json_payload(data, &pid, &tx).await {
                            let _ = tx.send(Err(e)).await;
                            return;
                        }
                    } else if !saw_sse && !line.is_empty() {
                        raw_fallback.push_str(&line);
                        raw_fallback.push('\n');
                    }
                }
            }
            if let Some(tail) = line_buf.flush() {
                if let Some(data) = tail.strip_prefix("data:").map(str::trim_start) {
                    saw_sse = true;
                    if let Err(e) = emit_gemini_json_payload(data, &pid, &tx).await {
                        let _ = tx.send(Err(e)).await;
                        return;
                    }
                } else if !saw_sse && !tail.is_empty() {
                    raw_fallback.push_str(&tail);
                }
            }
            if !saw_sse && !raw_fallback.trim().is_empty() {
                if let Err(e) = emit_gemini_json_payload(&raw_fallback, &pid, &tx).await {
                    let _ = tx.send(Err(e)).await;
                    return;
                }
            }
            let _ = tx.send(Ok(StreamChunk::Done)).await;
        });
        Ok(rx)
    }
}

async fn emit_gemini_json_payload(
    data: &str,
    pid: &str,
    tx: &mpsc::Sender<Result<StreamChunk, CoreError>>,
) -> Result<(), CoreError> {
    let Ok(val) = serde_json::from_str::<Value>(data) else {
        return Ok(());
    };
    if let Some(err) = val.get("error") {
        let msg = err.get("message").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| err.to_string());
        return Err(CoreError::Provider { provider: pid.to_string(), message: msg });
    }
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
    if let Some(usage) = val.get("usageMetadata") {
        let input = usage.get("promptTokenCount").and_then(Value::as_u64).unwrap_or(0);
        let output = usage.get("candidatesTokenCount").and_then(Value::as_u64).unwrap_or(0);
        if input > 0 || output > 0 {
            let _ = tx.send(Ok(StreamChunk::Usage { input_tokens: input as usize, output_tokens: output as usize })).await;
        }
    }
    Ok(())
}

/// Incremental UTF-8 safe SSE line buffer preventing corruption of multi-byte characters split across TCP chunks
/// and ensuring trailing lines without a newline are emitted on EOF via [`Self::flush`].
#[derive(Default)]
struct Utf8LineBuffer {
    raw: Vec<u8>,
    text: String,
}

impl Utf8LineBuffer {
    fn drain_valid_utf8(&mut self, flush_tail: bool) {
        loop {
            match std::str::from_utf8(&self.raw) {
                Ok(s) => {
                    self.text.push_str(s);
                    self.raw.clear();
                    break;
                }
                Err(e) => {
                    let valid = e.valid_up_to();
                    if valid > 0 {
                        if let Ok(s) = std::str::from_utf8(&self.raw[..valid]) {
                            self.text.push_str(s);
                        }
                        self.raw.drain(..valid);
                        continue;
                    }
                    if let Some(bad_len) = e.error_len() {
                        self.text.push('\u{FFFD}');
                        self.raw.drain(..bad_len);
                        continue;
                    }
                    if flush_tail && !self.raw.is_empty() {
                        self.text.push_str(&String::from_utf8_lossy(&self.raw));
                        self.raw.clear();
                    }
                    break;
                }
            }
        }
    }

    fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.raw.extend_from_slice(bytes);
        self.drain_valid_utf8(false);
        let mut lines = Vec::new();
        while let Some(nl) = self.text.find('\n') {
            lines.push(self.text[..nl].trim().to_string());
            self.text.drain(..=nl);
        }
        lines
    }

    fn flush(&mut self) -> Option<String> {
        self.drain_valid_utf8(true);
        let tail = std::mem::take(&mut self.text);
        let trimmed = tail.trim();
        if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
    }
}

fn build_gemini_contents(messages: &[Message], supports_vision: bool) -> Vec<Value> {
    let mut out = Vec::new();
    for m in messages {
        match m.role {
            Role::User | Role::System => {
                if m.attachments.is_empty() {
                    out.push(json!({ "role": "user", "parts": [{ "text": m.content }] }));
                } else if supports_vision {
                    let mut parts = vec![json!({ "text": m.content })];
                    for att in &m.attachments {
                        parts.push(json!({
                            "inlineData": { "mimeType": att.mime, "data": att.base64 }
                        }));
                    }
                    out.push(json!({ "role": "user", "parts": parts }));
                } else {
                    let names: Vec<&str> = m.attachments.iter().map(|a| a.path.as_str()).collect();
                    out.push(json!({
                        "role": "user",
                        "parts": [{ "text": format!("{}\n[Image attachments omitted; active model lacks vision: {}]", m.content, names.join(", ")) }]
                    }));
                }
            }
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

fn build_openai_messages(system_prompt: &str, messages: &[Message], supports_vision: bool) -> Vec<Value> {
    let mut out = vec![json!({ "role": "system", "content": system_prompt })];
    for m in messages {
        match m.role {
            Role::User => {
                if m.attachments.is_empty() {
                    out.push(json!({ "role": "user", "content": m.content }));
                } else if supports_vision {
                    let mut parts = vec![json!({ "type": "text", "text": m.content })];
                    for att in &m.attachments {
                        parts.push(json!({
                            "type": "image_url",
                            "image_url": { "url": format!("data:{};base64,{}", att.mime, att.base64) }
                        }));
                    }
                    out.push(json!({ "role": "user", "content": parts }));
                } else {
                    let names: Vec<&str> = m.attachments.iter().map(|a| a.path.as_str()).collect();
                    out.push(json!({
                        "role": "user",
                        "content": format!("{}\n[Image attachments omitted; active model lacks vision: {}]", m.content, names.join(", "))
                    }));
                }
            }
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

fn build_anthropic_messages(messages: &[Message], supports_vision: bool) -> Vec<Value> {
    let mut out = Vec::new();
    for m in messages {
        match m.role {
            Role::User | Role::System => {
                if m.attachments.is_empty() {
                    out.push(json!({ "role": "user", "content": m.content }));
                } else if supports_vision {
                    let mut parts = vec![json!({ "type": "text", "text": m.content })];
                    for att in &m.attachments {
                        parts.push(json!({
                            "type": "image",
                            "source": { "type": "base64", "media_type": att.mime, "data": att.base64 }
                        }));
                    }
                    out.push(json!({ "role": "user", "content": parts }));
                } else {
                    let names: Vec<&str> = m.attachments.iter().map(|a| a.path.as_str()).collect();
                    out.push(json!({
                        "role": "user",
                        "content": format!("{}\n[Image attachments omitted; active model lacks vision: {}]", m.content, names.join(", "))
                    }));
                }
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_line_buffer_flushes_tail_and_recovers_invalid_bytes() {
        let mut buf = Utf8LineBuffer::default();
        // Multi-byte UTF-8 split across chunks + invalid byte 0xFF + trailing line without '\n'.
        let part1 = b"data: {\"text\":\"hol";
        let part2 = "á\"}\nline2".as_bytes();
        assert!(buf.push(part1).is_empty());
        let lines = buf.push(part2);
        assert_eq!(lines, vec!["data: {\"text\":\"holá\"}"]);
        assert_eq!(buf.flush().as_deref(), Some("line2"));

        let mut bad = Utf8LineBuffer::default();
        let bad_lines = bad.push(&[b'a', 0xFF, b'b', b'\n']);
        assert_eq!(bad_lines, vec!["a\u{FFFD}b"]);
        assert_eq!(bad.flush(), None);
    }

    #[tokio::test]
    async fn openai_responses_sse_and_json_fallback_emit_all_output() {
        let (tx, mut rx) = mpsc::channel(32);
        let mut partial_tools = HashMap::new();
        let mut response_tools = HashMap::new();
        let mut saw_sse = false;
        let mut raw_fallback = String::new();

        process_openai_line(
            r#"data: {"type":"response.reasoning_summary_text.delta","delta":"step 1"}"#,
            "bansos",
            &mut partial_tools,
            &mut response_tools,
            &mut saw_sse,
            &mut raw_fallback,
            &tx,
        )
        .await;
        process_openai_line(
            r#"data: {"type":"response.output_text.delta","delta":"hello "}"#,
            "bansos",
            &mut partial_tools,
            &mut response_tools,
            &mut saw_sse,
            &mut raw_fallback,
            &tx,
        )
        .await;
        process_openai_line(
            r#"data: {"type":"response.output_text.delta","delta":"world"}"#,
            "bansos",
            &mut partial_tools,
            &mut response_tools,
            &mut saw_sse,
            &mut raw_fallback,
            &tx,
        )
        .await;
        process_openai_line(
            r#"data: {"type":"response.completed"}"#,
            "bansos",
            &mut partial_tools,
            &mut response_tools,
            &mut saw_sse,
            &mut raw_fallback,
            &tx,
        )
        .await;
        drop(tx);

        let mut thinking = String::new();
        let mut text = String::new();
        let mut saw_done = false;
        while let Some(item) = rx.recv().await {
            match item.expect("chunk ok") {
                StreamChunk::Thinking(s) => thinking.push_str(&s),
                StreamChunk::Text(s) => text.push_str(&s),
                StreamChunk::Done => saw_done = true,
                _ => {}
            }
        }
        assert_eq!(thinking, "step 1");
        assert_eq!(text, "hello world");
        assert!(saw_done);

        let (tx2, mut rx2) = mpsc::channel(8);
        let raw_json = r#"{"choices":[{"message":{"reasoning_content":"why","content":[{"type":"text","text":"ans"}]}}]}"#;
        emit_openai_json_response(raw_json, "bansos", &tx2)
            .await
            .expect("json fallback ok");
        drop(tx2);
        assert!(matches!(rx2.recv().await, Some(Ok(StreamChunk::Thinking(s))) if s == "why"));
        assert!(matches!(rx2.recv().await, Some(Ok(StreamChunk::Text(s))) if s == "ans"));
    }

    #[tokio::test]
    async fn stream_usage_parsing_for_anthropic_openai_and_gemini() {
        // Anthropic message_start (with cache tokens) + message_delta.
        let (atx, mut arx) = mpsc::channel(8);
        let mut active_tool = None;
        let mut saw_sse = false;
        let mut raw = String::new();
        process_anthropic_line(
            r#"data: {"type":"message_start","message":{"usage":{"input_tokens":100,"cache_read_input_tokens":40,"output_tokens":0}}}"#,
            "anthropic",
            &mut active_tool,
            &mut saw_sse,
            &mut raw,
            &atx,
        )
        .await;
        process_anthropic_line(
            r#"data: {"type":"message_delta","usage":{"input_tokens":140,"output_tokens":55}}"#,
            "anthropic",
            &mut active_tool,
            &mut saw_sse,
            &mut raw,
            &atx,
        )
        .await;
        drop(atx);
        assert!(matches!(arx.recv().await, Some(Ok(StreamChunk::Usage { input_tokens: 140, output_tokens: 0 }))));
        assert!(matches!(arx.recv().await, Some(Ok(StreamChunk::Usage { input_tokens: 140, output_tokens: 55 }))));

        // OpenAI Chat JSON usage fallback + Responses response.completed usage.
        let (otx, mut orx) = mpsc::channel(8);
        emit_openai_json_response(
            r#"{"choices":[{"message":{"content":"ok"}}],"usage":{"prompt_tokens":210,"completion_tokens":33}}"#,
            "openai",
            &otx,
        )
        .await
        .expect("openai json");
        drop(otx);
        let _ = orx.recv().await; // Text("ok")
        assert!(matches!(orx.recv().await, Some(Ok(StreamChunk::Usage { input_tokens: 210, output_tokens: 33 }))));

        let (rtx, mut rrx) = mpsc::channel(8);
        let mut pt = HashMap::new();
        let mut rt = HashMap::new();
        let mut rsaw = false;
        let mut rraw = String::new();
        process_openai_line(
            r#"data: {"type":"response.completed","response":{"usage":{"input_tokens":300,"output_tokens":44}}}"#,
            "openai",
            &mut pt,
            &mut rt,
            &mut rsaw,
            &mut rraw,
            &rtx,
        )
        .await;
        drop(rtx);
        assert!(matches!(rrx.recv().await, Some(Ok(StreamChunk::Usage { input_tokens: 300, output_tokens: 44 }))));

        // Gemini usageMetadata.
        let (gtx, mut grx) = mpsc::channel(8);
        emit_gemini_json_payload(
            r#"{"candidates":[{"content":{"parts":[{"text":"hi"}]}}],"usageMetadata":{"promptTokenCount":500,"candidatesTokenCount":60}}"#,
            "gemini",
            &gtx,
        )
        .await
        .expect("gemini json");
        drop(gtx);
        let _ = grx.recv().await; // Text("hi")
        assert!(matches!(grx.recv().await, Some(Ok(StreamChunk::Usage { input_tokens: 500, output_tokens: 60 }))));
    }

    #[test]
    fn multimodal_vision_builders_encode_and_fallback_cleanly() {
        let mut msg = Message {
            id: "m1".into(),
            role: Role::User,
            content: "Describe this UI".into(),
            thinking: None,
            tool_calls: Vec::new(),
            tool_name: None,
            tool_call_id: None,
            tool_success: None,
            compacted: false,
            pinned: false,
            attachments: vec![crate::session::ImageAttachment {
                path: "shot.png".into(),
                mime: "image/png".into(),
                base64: "AAAA".into(),
                bytes: 3,
            }],
            timestamp: chrono::Utc::now(),
        };

        let oai = build_openai_messages("sys", std::slice::from_ref(&msg), true);
        assert_eq!(oai[1]["content"][1]["type"], "image_url");
        assert_eq!(oai[1]["content"][1]["image_url"]["url"], "data:image/png;base64,AAAA");
        let oai_fb = build_openai_messages("sys", std::slice::from_ref(&msg), false);
        assert!(oai_fb[1]["content"].as_str().is_some_and(|s| s.contains("shot.png")));

        let ant = build_anthropic_messages(std::slice::from_ref(&msg), true);
        assert_eq!(ant[0]["content"][1]["type"], "image");
        assert_eq!(ant[0]["content"][1]["source"]["media_type"], "image/png");
        let ant_fb = build_anthropic_messages(std::slice::from_ref(&msg), false);
        assert!(ant_fb[0]["content"].as_str().is_some_and(|s| s.contains("shot.png")));

        let gem = build_gemini_contents(std::slice::from_ref(&msg), true);
        assert_eq!(gem[0]["parts"][1]["inlineData"]["mimeType"], "image/png");
        assert_eq!(gem[0]["parts"][1]["inlineData"]["data"], "AAAA");
        msg.attachments.clear();
        let gem_plain = build_gemini_contents(&[msg], false);
        assert_eq!(gem_plain[0]["parts"][0]["text"], "Describe this UI");
    }
}
