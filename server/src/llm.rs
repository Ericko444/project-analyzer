use serde::{Deserialize, Serialize};

const API_URL: &str = "https://api.anthropic.com/v1/messages";
const ANTHROPIC_VERSION: &str = "2023-06-01";
const DEFAULT_MODEL: &str = "claude-sonnet-5";
const MAX_TOKENS: u32 = 512;

const MAX_README_CHARS: usize = 8_000;
const MAX_CONTRIBUTING_CHARS: usize = 4_000;

const PROMPT_INSTRUCTIONS: &str = "You are assessing, for a developer looking for a project \
to contribute to, whether this open-source project is worth investing time in. Open with a \
single-sentence verdict, then write 2-4 short paragraphs covering onboarding friction and \
contributor-friendliness, based on the README and CONTRIBUTING.md (if provided) below. Plain \
prose only -- no headers, no bullet lists, no markdown formatting. Keep the whole response \
under about 200 words.";

#[derive(Debug)]
pub enum LlmError {
    MissingApiKey,
    RequestFailed(&'static str),
    ParseFailed(&'static str),
}

/// Reads its API key from `ANTHROPIC_API_KEY` (required) and model from
/// `ANTHROPIC_MODEL` (optional, defaults to `claude-sonnet-5`) so swapping
/// models is a config change, not a code change. See the resolved "LLM
/// prompt/output contract" open question in docs/specs/project-analyzer.md
/// for why the output is free-form prose rather than structured JSON.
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

    pub async fn assess_contribution(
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

fn build_prompt(readme: &str, contributing: Option<&str>) -> String {
    let readme = truncate(readme, MAX_README_CHARS);

    let contributing_block = match contributing {
        Some(text) => format!(
            "\n\nCONTRIBUTING.md:\n\n{}",
            truncate(text, MAX_CONTRIBUTING_CHARS)
        ),
        None => String::from("\n\n(This project has no CONTRIBUTING.md.)"),
    };

    format!("{PROMPT_INSTRUCTIONS}\n\nREADME:\n\n{readme}{contributing_block}")
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }

    let truncated: String = text.chars().take(max_chars).collect();
    format!("{truncated}\n\n[truncated]")
}

fn parse_response(body: &str) -> Result<String, LlmError> {
    let parsed: MessagesResponse = serde_json::from_str(body)
        .map_err(|_| LlmError::ParseFailed("Failed to parse the LLM response"))?;

    parsed
        .content
        .into_iter()
        .find(|block| block.block_type == "text")
        .and_then(|block| block.text)
        .ok_or(LlmError::ParseFailed(
            "LLM response contained no text content",
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_includes_readme_content() {
        let prompt = build_prompt("# My Project\n\nDoes things.", None);

        assert!(prompt.contains("# My Project"));
    }

    #[test]
    fn prompt_notes_a_missing_contributing_file() {
        let prompt = build_prompt("readme text", None);

        assert!(prompt.contains("no CONTRIBUTING.md"));
    }

    #[test]
    fn prompt_includes_contributing_content_when_present() {
        let prompt = build_prompt("readme text", Some("Please open a PR against `main`."));

        assert!(prompt.contains("Please open a PR against `main`."));
    }

    #[test]
    fn long_readme_is_truncated() {
        let long_readme = "a".repeat(MAX_README_CHARS + 1_000);

        let prompt = build_prompt(&long_readme, None);

        assert!(prompt.contains("[truncated]"));
        assert!(prompt.len() < long_readme.len());
    }

    #[test]
    fn short_readme_is_not_truncated() {
        let prompt = build_prompt("a short readme", None);

        assert!(!prompt.contains("[truncated]"));
    }

    #[test]
    fn long_contributing_file_is_truncated_independently_of_readme() {
        let long_contributing = "b".repeat(MAX_CONTRIBUTING_CHARS + 1_000);

        let prompt = build_prompt("a short readme", Some(&long_contributing));

        assert_eq!(prompt.matches("[truncated]").count(), 1);
        assert!(prompt.contains("a short readme\n\nCONTRIBUTING.md"));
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
