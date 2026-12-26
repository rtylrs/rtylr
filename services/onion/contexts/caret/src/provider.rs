//! Streams one model turn. All four providers speak OpenAI's chat-completions
//! format; Gemini does through its compatibility endpoint.

use std::time::Duration;

use onion_platform::config::{env_or_default, env_trimmed};
use serde_json::{json, Map, Value};

const TURN_TIMEOUT: Duration = Duration::from_secs(90);
const MAX_OUTPUT_TOKENS: i64 = 4096;
const MAX_LINE_BYTES: usize = 4 << 20;

#[derive(Clone, Debug)]
pub struct Provider {
    pub name: &'static str,
    pub model: &'static str,
    pub base_url: String,
    pub key: String,
}

impl Provider {
    pub fn sees_images(&self) -> bool {
        matches!(self.name, "gemini" | "openai")
    }
}

/// Configured providers in the order they are tried, the same order
/// `/ai/status` reports.
pub fn providers_from_env() -> Vec<Provider> {
    let mut found = Vec::new();
    let mut add = |name, env, base_url: String, models: &[&'static str]| {
        let key = env_trimmed(env);
        if !key.is_empty() {
            found.extend(models.iter().map(|model| Provider {
                name,
                model,
                base_url: base_url.trim_end_matches('/').to_string(),
                key: key.clone(),
            }));
        }
    };
    add(
        "opencode",
        "OPENCODE_API_KEY",
        "https://opencode.ai/zen/go/v1".into(),
        &["deepseek-v4.1-flash"],
    );
    add(
        "gemini",
        "GEMINI_API_KEY",
        "https://generativelanguage.googleapis.com/v1beta/openai".into(),
        &["gemini-3.8-flash", "gemini-3.7-flash"],
    );
    add(
        "deepseek",
        "DEEPSEEK_API_KEY",
        "https://api.deepseek.com".into(),
        &["deepseek-chat"],
    );
    add(
        "openai",
        "OPENAI_API_KEY",
        env_or_default("OPENAI_BASE_URL", "https://api.openai.com/v1"),
        &["gpt-4o-mini"],
    );
    let preferred = env_trimmed("AI_PRIMARY_PROVIDER");
    // Stable, so the rest keep their order.
    found.sort_by_key(|provider| provider.name != preferred);
    found
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
    /// Gemini's signature for the call, which it requires back unchanged.
    extra_content: Option<Value>,
}

#[derive(Debug, Default)]
pub struct Turn {
    pub text: String,
    pub calls: Vec<ToolCall>,
    pub tokens: i64,
    finished: bool,
}

impl Turn {
    pub fn message(&self) -> Value {
        let calls: Vec<Value> = self
            .calls
            .iter()
            .map(|call| {
                let mut value = json!({"id": call.id, "type": "function",
                    "function": {"name": call.name, "arguments": call.arguments}});
                if let Some(extra) = &call.extra_content {
                    value["extra_content"] = extra.clone();
                }
                value
            })
            .collect();
        json!({"role": "assistant", "content": self.text, "tool_calls": calls})
    }

    /// Applies one line of the stream and returns any new text.
    fn apply(&mut self, line: &str) -> Result<Option<String>, String> {
        let Some(data) = line.trim().strip_prefix("data:").map(str::trim) else {
            return Ok(None);
        };
        if data == "[DONE]" {
            self.finished = true;
            return Ok(None);
        }
        let chunk: Value =
            serde_json::from_str(data).map_err(|_| "unreadable stream chunk".to_string())?;
        if chunk.get("error").is_some_and(|error| !error.is_null()) {
            return Err("the provider reported an error".into());
        }
        if let Some(total) = chunk.pointer("/usage/total_tokens").and_then(Value::as_i64) {
            self.tokens = total;
        }
        let Some(choice) = chunk.pointer("/choices/0") else {
            return Ok(None);
        };
        if choice.get("finish_reason").is_some_and(Value::is_string) {
            self.finished = true;
        }
        for part in choice
            .pointer("/delta/tool_calls")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            self.apply_call(part);
        }
        let text = choice
            .pointer("/delta/content")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if text.is_empty() {
            return Ok(None);
        }
        self.text.push_str(text);
        Ok(Some(text.to_string()))
    }

    fn apply_call(&mut self, part: &Value) {
        let id = part.get("id").and_then(Value::as_str).unwrap_or_default();
        let slot = match part.get("index").and_then(Value::as_u64) {
            Some(index) => index as usize,
            // Without an index, a new id starts a new call.
            None if self.calls.is_empty()
                || self
                    .calls
                    .last()
                    .is_some_and(|c| !id.is_empty() && c.id != id) =>
            {
                self.calls.len()
            }
            None => self.calls.len() - 1,
        };
        if slot > 32 {
            return;
        }
        if self.calls.len() <= slot {
            self.calls.resize(slot + 1, ToolCall::default());
        }
        let call = &mut self.calls[slot];
        if !id.is_empty() {
            call.id = id.to_string();
        }
        if let Some(name) = part.pointer("/function/name").and_then(Value::as_str) {
            call.name.push_str(name);
        }
        if let Some(arguments) = part.pointer("/function/arguments").and_then(Value::as_str) {
            call.arguments.push_str(arguments);
        }
        if let Some(extra) = part.get("extra_content").filter(|extra| !extra.is_null()) {
            call.extra_content = Some(extra.clone());
        }
    }
}

fn request_body(provider: &Provider, messages: &[Value], tools: &[Value]) -> Value {
    let messages: Vec<Value> = messages
        .iter()
        .map(|message| {
            let mut message = message.clone();
            if provider.name != "gemini" {
                for call in message
                    .get_mut("tool_calls")
                    .and_then(Value::as_array_mut)
                    .into_iter()
                    .flatten()
                {
                    call.as_object_mut()
                        .map(|call| call.remove("extra_content"));
                }
            }
            message
        })
        .collect();
    let mut body = Map::new();
    body.insert("model".into(), json!(provider.model));
    body.insert("messages".into(), json!(messages));
    body.insert("max_tokens".into(), json!(MAX_OUTPUT_TOKENS));
    body.insert("stream".into(), json!(true));
    body.insert("stream_options".into(), json!({"include_usage": true}));
    if !tools.is_empty() {
        body.insert("tools".into(), json!(tools));
    }
    match provider.name {
        "opencode" => {
            body.insert("thinking".into(), json!({"type": "disabled"}));
        }
        "gemini" => {
            body.insert("reasoning_effort".into(), json!("low"));
        }
        _ => {}
    }
    Value::Object(body)
}

/// Runs one turn, passing text on as it arrives. Error text never includes the
/// provider's response, which can repeat the request.
pub async fn stream_turn(
    http: &reqwest::Client,
    provider: &Provider,
    conversation: &str,
    messages: &[Value],
    tools: &[Value],
    mut on_text: impl FnMut(&str),
) -> Result<Turn, String> {
    let mut request = http
        .post(format!("{}/chat/completions", provider.base_url))
        .bearer_auth(&provider.key)
        .timeout(TURN_TIMEOUT)
        .json(&request_body(provider, messages, tools));
    if provider.name == "opencode" {
        request = request
            .header("user-agent", "rtylr-caret/1.0")
            .header("x-opencode-session", conversation);
    }
    let describe = |error: reqwest::Error| {
        if error.is_timeout() {
            "the provider timed out".to_string()
        } else {
            "the provider connection failed".to_string()
        }
    };
    let mut response = request.send().await.map_err(describe)?;
    if !response.status().is_success() {
        return Err(format!("the provider answered {}", response.status()));
    }
    let mut turn = Turn::default();
    let mut buffer: Vec<u8> = Vec::new();
    while let Some(bytes) = response.chunk().await.map_err(describe)? {
        buffer.extend_from_slice(&bytes);
        while let Some(end) = buffer.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = buffer.drain(..=end).collect();
            if let Some(text) = turn.apply(&String::from_utf8_lossy(&line))? {
                on_text(&text);
            }
        }
        if buffer.len() > MAX_LINE_BYTES {
            return Err("the provider sent an oversized chunk".into());
        }
    }
    if let Some(text) = turn.apply(&String::from_utf8_lossy(&buffer))? {
        on_text(&text);
    }
    if !turn.finished {
        return Err("the provider stopped before finishing".into());
    }
    turn.calls.retain(|call| !call.name.is_empty());
    for (index, call) in turn.calls.iter_mut().enumerate() {
        if call.id.is_empty() {
            call.id = format!("call_{index}");
        }
    }
    Ok(turn)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(name: &'static str) -> Provider {
        Provider {
            name,
            model: "m",
            base_url: String::new(),
            key: String::new(),
        }
    }

    #[test]
    fn a_call_split_across_chunks_is_joined() {
        let mut turn = Turn::default();
        for line in [
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","function":{"name":"x","arguments":"{\"li"}}]}}]}"#,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"mit\":1}"}}]},"finish_reason":"tool_calls"}]}"#,
            r#"data: {"choices":[],"usage":{"total_tokens":42}}"#,
            "data: [DONE]",
            ": ping",
        ] {
            assert_eq!(turn.apply(line), Ok(None));
        }
        assert_eq!(turn.calls[0].arguments, r#"{"limit":1}"#);
        assert_eq!(turn.tokens, 42);
        assert!(turn.finished);
    }

    #[test]
    fn calls_without_an_index_stay_separate() {
        let mut turn = Turn::default();
        for id in ["a", "b"] {
            turn.apply(&format!(
                r#"data: {{"choices":[{{"delta":{{"tool_calls":[{{"id":"{id}","function":{{"name":"{id}","arguments":"{{}}"}}}}]}}}}]}}"#
            ))
            .unwrap();
        }
        assert_eq!(turn.calls.len(), 2);
        assert_eq!(turn.calls[1].name, "b");
    }

    #[test]
    fn gemini_gets_its_signature_back_and_others_do_not() {
        let mut turn = Turn::default();
        turn.apply(r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","function":{"name":"x","arguments":"{}"},"extra_content":{"google":{"thought_signature":"s"}}}]}}]}"#)
            .unwrap();
        let messages = [turn.message()];
        let sent = |name| request_body(&provider(name), &messages, &[]).to_string();
        assert!(sent("gemini").contains("thought_signature"));
        assert!(!sent("deepseek").contains("thought_signature"));
    }

    #[test]
    fn a_provider_error_inside_the_stream_fails_the_turn() {
        assert!(Turn::default()
            .apply(r#"data: {"error":{"message":"secret prompt"}}"#)
            .is_err_and(|error| !error.contains("secret")));
    }
}
