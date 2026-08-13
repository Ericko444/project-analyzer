use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use super::{build_prompt, LlmClient, LlmError, MAX_TOKENS};

const API_URL: &str = "https://api.anthropic.com/v1/messages";
const ANTHROPIC_VERSION: &str = "2023-06-01";
const DEFAULT_MODEL: &str = "claude-sonnet-5";

/// Reads its API key from `ANTHROPIC_API_KEY` (required) and model from
/// `ANTHROPIC_MODEL` (optional, defaults to `claude-sonnet-5`).
pub struct AnthropicClient {
    http: reqwest::Client,
    api_key: String,
    model: String,
}

impl AnthropicClient {
    pub fn from_env() -> Result<Self, LlmError> {
        let api_key = std::env::var("ANTHROPIC_API_KEY").map_err(|_| LlmError::MissingApiKey)?;
        let model = std::env::var("ANTHROPIC_MODEL").unwrap_or_else(|_| DEFAULT_MODEL.to_string());

        Ok(Self {
            http: reqwest::Client::new(),
            api_key,
            model,
        })
    }
}

#[async_trait]
impl LlmClient for AnthropicClient {
    async fn assess_contribution(
        &self,
        readme: &str,
        contributing: Option<&str>,
    ) -> Result<String, LlmError> {
        let prompt = build_prompt(readme, contributing);

        let response = self
            .http
            .post(API_URL)
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .json(&MessagesRequest {
                model: &self.model,
                max_tokens: MAX_TOKENS,
                messages: vec![Message {
                    role: "user",
                    content: &prompt,
                }],
            })
            .send()
            .await
            .map_err(|_| LlmError::RequestFailed("Failed to connect to the Anthropic API"))?;

        if !response.status().is_success() {
            return Err(LlmError::RequestFailed("Anthropic API returned an error"));
        }

        let body = response
            .text()
            .await
            .map_err(|_| LlmError::RequestFailed("Failed to read the Anthropic API response"))?;

        parse_response(&body)
    }
}

#[derive(Serialize)]
struct MessagesRequest<'a> {
    model: &'a str,
    max_tokens: u32,
    messages: Vec<Message<'a>>,
}

#[derive(Serialize)]
struct Message<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Deserialize)]
struct MessagesResponse {
    content: Vec<ContentBlock>,
}

#[derive(Deserialize)]
struct ContentBlock {
    #[serde(rename = "type")]
    block_type: String,
    text: Option<String>,
}

/// Looks for a `"text"`-typed content block rather than assuming
/// `content[0]` -- Anthropic's `content` array can in principle hold
/// non-text blocks (e.g. tool-use), so this doesn't silently break the day a
/// response includes something unexpected in front of the text block.
fn parse_response(body: &str) -> Result<String, LlmError> {
    let parsed: MessagesResponse = serde_json::from_str(body)
        .map_err(|_| LlmError::ParseFailed("Failed to parse the Anthropic response"))?;

    parsed
        .content
        .into_iter()
        .find(|block| block.block_type == "text")
        .and_then(|block| block.text)
        .ok_or(LlmError::ParseFailed(
            "Anthropic response contained no text content",
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hits the real Anthropic API. Excluded from the default `cargo test`
    /// run (and CI) per the spec's testing strategy -- run by hand with
    /// `cargo test -p server --bin server llm::anthropic -- --ignored --nocapture`
    /// after setting a real `ANTHROPIC_API_KEY` (and optionally
    /// `ANTHROPIC_MODEL`) in `.env`.
    #[tokio::test]
    #[ignore = "hits the real Anthropic API -- see doc comment"]
    async fn real_api_call_returns_a_narrative() {
        dotenvy::dotenv().ok();
        let client = AnthropicClient::from_env().expect("ANTHROPIC_API_KEY must be set");

        let readme = "# Example Project\n\nA small Rust CLI tool with a README, a CONTRIBUTING \
            guide, and CI. Issues are triaged weekly; PRs need one approving review.";

        let narrative = client
            .assess_contribution(readme, None)
            .await
            .expect("real API call should succeed");

        println!("--- Anthropic narrative ---\n{narrative}\n---");
        assert!(!narrative.is_empty());
    }

    #[test]
    fn parses_text_from_a_realistic_anthropic_response() {
        let body = r#"{
            "id": "msg_01",
            "type": "message",
            "role": "assistant",
            "content": [{"type": "text", "text": "Worth contributing to. It has clear docs."}],
            "model": "claude-sonnet-5",
            "stop_reason": "end_turn"
        }"#;

        let result = parse_response(body).expect("should parse");

        assert_eq!(result, "Worth contributing to. It has clear docs.");
    }

    #[test]
    fn rejects_a_response_with_no_text_content_block() {
        let body = r#"{"content": []}"#;

        let result = parse_response(body);

        assert!(result.is_err());
    }

    #[test]
    fn rejects_malformed_json() {
        let result = parse_response("not json");

        assert!(result.is_err());
    }
}
