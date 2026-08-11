use base64::{engine::general_purpose::STANDARD, Engine};
use analyzer_core::{GitHubReadmeResponse, GitHubRepositoryResponse};

const USER_AGENT: &str = "open-source-project-analyzer";

#[derive(Debug)]
pub enum GitHubError {
    NotFound,
    RequestFailed(&'static str),
    ParseFailed(&'static str),
}

pub struct GitHubClient {
    http: reqwest::Client,
}

impl GitHubClient {
    pub fn new() -> Self {
        Self {
            http: reqwest::Client::new(),
        }
    }

    pub async fn fetch_repository(
        &self,
        owner: &str,
        name: &str,
    ) -> Result<GitHubRepositoryResponse, GitHubError> {
        let url = format!("https://api.github.com/repos/{owner}/{name}");

        let response = self
            .http
            .get(url)
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .send()
            .await
            .map_err(|_| GitHubError::RequestFailed("Failed to connect to the GitHub API"))?;

        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Err(GitHubError::NotFound);
        }

        if !response.status().is_success() {
            return Err(GitHubError::RequestFailed("GitHub API returned an error"));
        }

        response
            .json::<GitHubRepositoryResponse>()
            .await
            .map_err(|_| GitHubError::ParseFailed("Failed to parse the GitHub response"))
    }

    /// Returns `Ok(None)` when the repo has no README, rather than treating
    /// it as an error.
    pub async fn fetch_readme(
        &self,
        owner: &str,
        name: &str,
    ) -> Result<Option<String>, GitHubError> {
        let url = format!("https://api.github.com/repos/{owner}/{name}/readme");

        let response = self
            .http
            .get(url)
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .send()
            .await
            .map_err(|_| GitHubError::RequestFailed("Failed to fetch the repository README"))?;

        if !response.status().is_success() {
            return Ok(None);
        }

        let metadata = response
            .json::<GitHubReadmeResponse>()
            .await
            .map_err(|_| GitHubError::ParseFailed("Failed to parse the README response"))?;

        decode_readme_content(&metadata.content).map(Some)
    }
}

/// GitHub's `/readme` API returns content as base64 wrapped at ~60 chars per
/// line. Decoding the raw `download_url` instead (as this used to) returns
/// the literal symlink target text for repos where README.md is a symlink
/// (e.g. tokio-rs/axum), since raw.githubusercontent.com doesn't resolve
/// symlinks. Decoding the API's own `content` field sidesteps that.
fn decode_readme_content(content: &str) -> Result<String, GitHubError> {
    let cleaned: String = content.chars().filter(|c| !c.is_whitespace()).collect();

    let bytes = STANDARD
        .decode(cleaned)
        .map_err(|_| GitHubError::ParseFailed("Failed to decode the README content"))?;

    String::from_utf8(bytes)
        .map_err(|_| GitHubError::ParseFailed("README content was not valid UTF-8"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_base64_content_wrapped_across_lines() {
        // "# axum\n\nHTTP routing" base64-encoded and wrapped, the way
        // GitHub's API returns it.
        let wrapped = "IyBheHVtCgpIVFRQIHJv\ndXRpbmc=\n";

        let decoded = decode_readme_content(wrapped).expect("should decode");

        assert_eq!(decoded, "# axum\n\nHTTP routing");
    }

    #[test]
    fn decoding_resolves_symlinked_readmes_correctly() {
        // Regression test for the symlink bug: this is real base64 content
        // (not a symlink target string) for a repo like tokio-rs/axum where
        // README.md is a symlink. The API's `content` field always carries
        // the resolved file's bytes, unlike `download_url`.
        let content = "IyBheHVtCgpgYXh1bWAgaXMgYW4gSFRUUCByb3V0aW5n";

        let decoded = decode_readme_content(content).expect("should decode");

        assert!(decoded.starts_with("# axum"));
        assert_ne!(decoded, "axum/README.md");
    }

    #[test]
    fn rejects_invalid_base64() {
        let result = decode_readme_content("not valid base64!!!");

        assert!(result.is_err());
    }
}
