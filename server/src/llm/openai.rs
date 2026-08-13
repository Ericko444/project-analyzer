use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use super::{build_prompt, LlmClient, LlmError, MAX_TOKENS};

const API_URL: &str = "https://api.openai.com/v1/chat/completions";
const DEFAULT_MODEL: &str = "gpt-4o-mini";

/// Reads its API key from `OPENAI_API_KEY` (required) and model from
/// `OPENAI_MODEL` (optional, defaults to `gpt-4o-mini`). Speaks the OpenAI
/// Chat Completions wire format, which most self-hosted/local model servers
/// (Ollama, vLLM, LM Studio) also implement -- so `API_URL` swapped for a
/// local endpoint would work here too, if that's ever needed.
pub struct OpenAiClient {
    http: reqwest::Client,
    api_key: String,
    model: String,
}

impl OpenAiClient {
    pub fn from_env() -> Result<Self, LlmError> {
        let api_key = std::env::var("OPENAI_API_KEY").map_err(|_| LlmError::MissingApiKey)?;
        let model = std::env::var("OPENAI_MODEL").unwrap_or_else(|_| DEFAULT_MODEL.to_string());

        Ok(Self {
            http: reqwest::Client::new(),
            api_key,
            model,
        })
    }
}

#[async_trait]
impl LlmClient for OpenAiClient {
    async fn assess_contribution(
        &self,
        readme: &str,
        contributing: Option<&str>,
    ) -> Result<String, LlmError> {
        let prompt = build_prompt(readme, contributing);

        let response = self
            .http
            .post(API_URL)
            .bearer_auth(&self.api_key)
            .json(&ChatRequest {
                model: &self.model,
                max_tokens: MAX_TOKENS,
                messages: vec![ChatMessage {
                    role: "user",
                    content: &prompt,
                }],
            })
            .send()
            .await
            .map_err(|_| LlmError::RequestFailed("Failed to connect to the OpenAI API"))?;

        if !response.status().is_success() {
            return Err(LlmError::RequestFailed("OpenAI API returned an error"));
        }

        let body = response
            .text()
            .await
            .map_err(|_| LlmError::RequestFailed("Failed to read the OpenAI API response"))?;

        parse_response(&body)
    }
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    max_tokens: u32,
    messages: Vec<ChatMessage<'a>>,
}

#[derive(Serialize)]
struct ChatMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Choice {
    message: ChoiceMessage,
}

#[derive(Deserialize)]
struct ChoiceMessage {
    content: Option<String>,
}

fn parse_response(body: &str) -> Result<String, LlmError> {
    let parsed: ChatResponse = serde_json::from_str(body)
        .map_err(|_| LlmError::ParseFailed("Failed to parse the OpenAI response"))?;

    parsed
        .choices
        .into_iter()
        .next()
        .and_then(|choice| choice.message.content)
        .ok_or(LlmError::ParseFailed(
            "OpenAI response contained no message content",
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hits the real OpenAI API. Excluded from the default `cargo test` run
    /// (and CI) per the spec's testing strategy -- run by hand with
    /// `cargo test -p server --bin server llm::openai -- --ignored --nocapture`
    /// after setting a real `OPENAI_API_KEY` (and optionally `OPENAI_MODEL`)
    /// in `.env`.
    #[tokio::test]
    #[ignore = "hits the real OpenAI API -- see doc comment"]
    async fn real_api_call_returns_a_narrative() {
        dotenvy::dotenv().ok();
        let client = OpenAiClient::from_env().expect("OPENAI_API_KEY must be set");

        let readme = "# Example Project\n\nA small Rust CLI tool with a README, a CONTRIBUTING \
            guide, and CI. Issues are triaged weekly; PRs need one approving review.";

        let narrative = client
            .assess_contribution(readme, None)
            .await
            .expect("real API call should succeed");

        println!("--- OpenAI narrative ---\n{narrative}\n---");
        assert!(!narrative.is_empty());
    }

    #[test]
    fn parses_text_from_a_realistic_openai_response() {
        let body = r#"{
            "id": "chatcmpl-01",
            "object": "chat.completion",
            "model": "gpt-4o-mini",
            "choices": [{
                "index": 0,
                "message": {"role": "assistant", "content": "Worth contributing to. It has clear docs."},
                "finish_reason": "stop"
            }]
        }"#;

        let result = parse_response(body).expect("should parse");

        assert_eq!(result, "Worth contributing to. It has clear docs.");
    }

    #[test]
    fn rejects_a_response_with_no_choices() {
        let body = r#"{"choices": []}"#;

        let result = parse_response(body);

        assert!(result.is_err());
    }

    #[test]
    fn rejects_malformed_json() {
        let result = parse_response("not json");

        assert!(result.is_err());
    }
}
