//! Pointing the AI Assistant at a local model server: llama.cpp's `llama-server`, or any other
//! OpenAI-compatible chat-completions server, with or without an API key.
//!
//! The conversation the pane keeps is in the Claude form (content blocks, `tool_use`,
//! `tool_result`); [`messages`] and [`assistant_message`] carry it to and from the server's form,
//! so one conversation works against either API. The key, when the server has one, goes only over
//! HTTPS, or in plain HTTP to this computer or a private network.

use serde_json::{Value as Json, json};

/// A local model server the assistant answers from: its address and its API key, if it has one.
#[derive(Clone, Debug)]
pub struct Server {
    pub url: String,
    pub key: Option<String>,
}

impl Server {
    /// The header a request carries when the server has a key: a bearer token.
    pub fn auth(&self) -> Option<(&'static str, String)> {
        self.key.as_ref().filter(|k| !k.trim().is_empty()).map(|k| ("authorization", format!("Bearer {}", k.trim())))
    }
}

/// The chat-completions address under `base`: `https://` anywhere, plain `http://` only to this
/// computer or a private network (a server on the LAN). The host is all up to the path, and only a
/// port may follow it: `user@host` is refused, so `http://localhost:80@example.com` doesn't pass
/// for this computer. A `base` that already names the chat-completions path, or ends at `/v1`, is
/// kept as it is.
pub fn endpoint(base: &str) -> Result<String, String> {
    let bad =
        || tl!("The server's address must be an https:// address, or plain http to this computer or a private network; nothing was sent.").to_owned();
    let base = base.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err(bad());
    }
    let lower = base.to_ascii_lowercase();
    let plain_ok = if let Some(rest) = lower.strip_prefix("https://") {
        let authority = authority(rest);
        !authority.is_empty() && !authority.contains('@')
    } else if let Some(rest) = lower.strip_prefix("http://") {
        let authority = authority(rest);
        !authority.is_empty() && !authority.contains('@') && host_of(authority).is_some_and(local_or_private)
    } else {
        return Err(bad());
    };
    if !plain_ok {
        return Err(bad());
    }
    let url = if base.ends_with("/chat/completions") {
        base.to_string()
    } else if base.ends_with("/v1") {
        format!("{base}/chat/completions")
    } else {
        format!("{base}/v1/chat/completions")
    };
    Ok(url)
}

/// The part of a URL up to its path, query or fragment.
fn authority(s: &str) -> &str {
    s.split(['/', '?', '#']).next().unwrap_or_default()
}

/// The host of an authority, without its port; `None` when it holds no host (an IPv6 address
/// without its brackets, say).
fn host_of(authority: &str) -> Option<&str> {
    if let Some(rest) = authority.strip_prefix('[') {
        let end = rest.find(']')?;
        Some(&rest[..end])
    } else {
        Some(authority.split(':').next().unwrap_or_default())
    }
}

/// Whether plain HTTP to this host is allowed: this computer (localhost, 127.0.0.0/8, ::1), a
/// private network (10/8, 192.168/16, 172.16/12, IPv6 unique-local and link-local).
fn local_or_private(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    if h == "localhost" || h == "::1" || h.starts_with("fd") || h.starts_with("fe80") {
        return true;
    }
    let oct: Vec<u32> = h.split('.').filter_map(|p| p.parse().ok()).collect();
    if oct.len() == 4 {
        return match oct[0] {
            10 | 127 => true,
            172 => (16..=31).contains(&oct[1]),
            192 => oct[1] == 168,
            _ => false,
        };
    }
    false
}

/// The conversation as the server's messages: the system prompt first, then every history message
/// in its form. A message holding tool results becomes one `tool` message per result, and its text
/// (if any) a user message after them.
pub fn messages(system: &str, history: &[Json]) -> Vec<Json> {
    let mut out = vec![json!({"role": "system", "content": system})];
    for m in history {
        out.extend(message(m));
    }
    out
}

/// One history message as the server's messages.
fn message(m: &Json) -> Vec<Json> {
    let role = m["role"].as_str().unwrap_or("user");
    let Some(content) = m["content"].as_array() else {
        // A message whose content is a plain string (an older conversation's, or a test's).
        return vec![json!({"role": role, "content": m["content"].as_str().unwrap_or_default()})];
    };
    if role == "assistant" {
        let text: String = content.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("");
        let mut msg = json!({"role": "assistant", "content": if text.is_empty() { Json::Null } else { Json::String(text) }});
        let calls: Vec<Json> = content
            .iter()
            .filter(|b| b["type"] == "tool_use")
            .map(|b| json!({"id": b["id"], "type": "function", "function": {"name": b["name"], "arguments": b["input"].to_string()}}))
            .collect();
        if !calls.is_empty() {
            msg["tool_calls"] = Json::Array(calls);
        }
        return vec![msg];
    }
    // A user message: tool results go as `tool` messages; the rest is one user message.
    let mut out = Vec::new();
    let mut rest = Vec::new();
    for b in content {
        if b["type"] == "tool_result" {
            out.push(json!({"role": "tool", "tool_call_id": b["tool_use_id"], "content": b["content"].as_str().unwrap_or_default()}));
        } else if let Some(b) = block(b) {
            rest.push(b);
        }
    }
    if !rest.is_empty() {
        out.push(json!({"role": "user", "content": Json::Array(rest)}));
    }
    out
}

/// One content block in the server's form: text as it is, a picture as a data URL, a document as a
/// note (this form carries pictures, not PDFs), anything else left out.
fn block(b: &Json) -> Option<Json> {
    match b["type"].as_str()? {
        "text" => Some(b.clone()),
        "image" => {
            let source = &b["source"];
            let (media, data) = (source["media_type"].as_str()?, source["data"].as_str()?);
            Some(json!({"type": "image_url", "image_url": {"url": format!("data:{media};base64,{data}")}}))
        }
        "document" => {
            let name = b["title"].as_str().unwrap_or("attachment");
            Some(
                json!({"type": "text", "text": format!("<attachment name=\"{name}\" note=\"The document could not be sent to this server; ask for its text with inspect_document if it is already open.\"></attachment>")}),
            )
        }
        _ => None,
    }
}

/// One answer's `message` back into the history's Claude form: its text, then its tool calls as
/// `tool_use` blocks (a call's arguments that don't parse go as an empty input, which the window
/// refuses and the model can retry).
pub fn assistant_message(msg: &Json) -> Vec<Json> {
    let mut blocks = Vec::new();
    if let Some(t) = msg["content"].as_str().filter(|t| !t.trim().is_empty()) {
        blocks.push(json!({"type": "text", "text": t}));
    }
    if let Some(calls) = msg["tool_calls"].as_array() {
        for c in calls {
            let input = c["function"]["arguments"]
                .as_str()
                .and_then(|a| serde_json::from_str::<Json>(a).ok())
                .filter(Json::is_object)
                .unwrap_or_else(|| json!({}));
            blocks.push(json!({"type": "tool_use", "id": c["id"], "name": c["function"]["name"], "input": input}));
        }
    }
    blocks
}

/// The tools in the server's form: each one's `input_schema` as its `parameters`.
pub fn tools(tools: &Json) -> Vec<Json> {
    tools
        .as_array()
        .map(|ts| {
            ts.iter()
                .map(|t| json!({"type": "function", "function": {"name": t["name"], "description": t["description"], "parameters": t["input_schema"]}}))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The address is completed to the chat-completions path, whatever it ended at.
    #[test]
    fn the_address_grows_its_path() {
        assert_eq!(endpoint("http://127.0.0.1:8080").unwrap(), "http://127.0.0.1:8080/v1/chat/completions");
        assert_eq!(endpoint("http://localhost:8080/v1/").unwrap(), "http://localhost:8080/v1/chat/completions");
        assert_eq!(endpoint("https://example.com/openai/v1").unwrap(), "https://example.com/openai/v1/chat/completions");
        assert_eq!(endpoint("https://example.com/v1/chat/completions").unwrap(), "https://example.com/v1/chat/completions");
    }

    /// Plain HTTP goes to this computer or a private network, HTTPS anywhere; anything else is
    /// refused, and the `user@host` trick doesn't pass for a local address.
    #[test]
    fn plain_http_stays_local() {
        assert!(endpoint("http://localhost:8080").is_ok());
        assert!(endpoint("http://127.0.0.1:8080").is_ok());
        assert!(endpoint("http://[::1]:8080").is_ok());
        assert!(endpoint("http://192.168.1.50:8080").is_ok());
        assert!(endpoint("http://10.0.0.7").is_ok());
        assert!(endpoint("http://172.20.3.4").is_ok());
        assert!(endpoint("https://models.example.com").is_ok());
        assert!(endpoint("http://example.com").is_err());
        assert!(endpoint("http://8.8.8.8").is_err());
        assert!(endpoint("http://172.32.0.1").is_err());
        assert!(endpoint("ftp://127.0.0.1").is_err());
        assert!(endpoint("http://localhost:80@example.com").is_err());
        assert!(endpoint("http://127.0.0.1@example.com/").is_err());
        assert!(endpoint("  ").is_err());
    }

    /// The history crosses to the server's form and back: text, a picture, a tool call and its
    /// result keep their place, and a call's arguments come back as an object.
    #[test]
    fn the_conversation_keeps_its_shape() {
        let history = vec![
            json!({"role": "user", "content": [{"type": "text", "text": "hi"}, {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "AA=="}}]}),
            json!({"role": "assistant", "content": [
                {"type": "text", "text": "looking"},
                {"type": "tool_use", "id": "t1", "name": "run_command", "input": {"command": "text.insert"}}
            ]}),
            json!({"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t1", "content": "ok"}]}),
        ];
        let msgs = messages("sys", &history);
        assert_eq!(msgs[0], json!({"role": "system", "content": "sys"}));
        assert_eq!(msgs[1]["role"], "user");
        assert_eq!(msgs[1]["content"][1]["image_url"]["url"], "data:image/png;base64,AA==");
        assert_eq!(msgs[2]["role"], "assistant");
        assert_eq!(msgs[2]["content"], "looking");
        assert_eq!(msgs[2]["tool_calls"][0]["function"], json!({"name": "run_command", "arguments": "{\"command\":\"text.insert\"}"}));
        assert_eq!(msgs[3], json!({"role": "tool", "tool_call_id": "t1", "content": "ok"}));
        // Back: an answer with text and a call becomes the history's blocks.
        let answer = json!({"role": "assistant", "content": "done", "tool_calls": [
            {"id": "t2", "type": "function", "function": {"name": "inspect_document", "arguments": "{\"text\":false}"}}
        ]});
        assert_eq!(
            assistant_message(&answer),
            vec![
                json!({"type": "text", "text": "done"}),
                json!({"type": "tool_use", "id": "t2", "name": "inspect_document", "input": {"text": false}})
            ]
        );
        // Arguments that don't parse stay an empty input, which the window refuses.
        let broken = json!({"tool_calls": [{"id": "t3", "function": {"name": "run_command", "arguments": "not json"}}]});
        assert_eq!(assistant_message(&broken)[0]["input"], json!({}));
    }

    /// The tools cross to the server's form with their schemas as parameters.
    #[test]
    fn the_tools_keep_their_schemas() {
        let ts = tools(&json!([{"name": "run_command", "description": "Runs one command.", "input_schema": {"type": "object"}}]));
        assert_eq!(ts[0]["function"]["parameters"], json!({"type": "object"}));
        assert_eq!(ts[0]["type"], "function");
    }
}
