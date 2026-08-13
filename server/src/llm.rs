mod anthropic;
mod openai;

pub use anthropic::AnthropicClient;
pub use openai::OpenAiClient;

use async_trait::async_trait;

pub const MAX_TOKENS: u32 = 512;
pub const MAX_README_CHARS: usize = 8_000;
pub const MAX_CONTRIBUTING_CHARS: usize = 4_000;

pub const PROMPT_INSTRUCTIONS: &str = "You are assessing, for a developer looking for a project \
to contribute to, whether this open-source project is worth investing time in. Open with a \
single-sentence verdict, then write 2-4 short paragraphs covering onboarding friction and \
contributor-friendliness, based on the README and CONTRIBUTING.md (if provided) below. Plain \
prose only -- no headers, no bullet lists, no markdown formatting. Keep the whole response \
under about 200 words.";

#[derive(Debug)]
pub enum LlmError {
    MissingApiKey,
    UnknownProvider(String),
    RequestFailed(&'static str),
    ParseFailed(&'static str),
}

/// A contribution-assessment narrative generator. One implementation per LLM
/// provider (`anthropic`, `openai`, ...); all of them share the same prompt
/// construction (`build_prompt`) and differ only in wire format. `Send + Sync`
/// so a client can live behind `Arc<dyn LlmClient>` in axum app state.
#[async_trait]
pub trait LlmClient: Send + Sync {
    async fn assess_contribution(
        &self,
        readme: &str,
        contributing: Option<&str>,
    ) -> Result<String, LlmError>;
}

/// Reads `LLM_PROVIDER` (default `anthropic`) and constructs the matching
/// client, which in turn reads its own provider-specific API key/model env
/// vars. This is the "config change, not a code change" seam for swapping
/// providers entirely -- see the resolved "LLM prompt/output contract" open
/// question in docs/specs/project-analyzer.md.
pub fn client_from_env() -> Result<Box<dyn LlmClient>, LlmError> {
    let provider = std::env::var("LLM_PROVIDER").unwrap_or_else(|_| "anthropic".to_string());

    match provider.as_str() {
        "anthropic" => Ok(Box::new(AnthropicClient::from_env()?)),
        "openai" => Ok(Box::new(OpenAiClient::from_env()?)),
        other => Err(LlmError::UnknownProvider(other.to_string())),
    }
}

/// Builds the shared prompt text. Provider-agnostic by design: every
/// implementation sends this exact string as the user message, so the
/// contribution-assessment behavior doesn't drift between providers.
pub(crate) fn build_prompt(readme: &str, contributing: Option<&str>) -> String {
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

pub(crate) fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }

    let truncated: String = text.chars().take(max_chars).collect();
    format!("{truncated}\n\n[truncated]")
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
}
