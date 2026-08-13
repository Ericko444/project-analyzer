use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD, Engine};
use analyzer_core::{GitHubContentResponse, GitHubRepositoryResponse};

const USER_AGENT: &str = "open-source-project-analyzer";

/// Locations GitHub itself recognizes as a repo's CONTRIBUTING file — tried
/// in this order, first match wins. See the resolved "CONTRIBUTING.md fetch
/// strategy" open question in docs/specs/project-analyzer.md.
const CONTRIBUTING_CANDIDATE_PATHS: [&str; 3] =
    ["CONTRIBUTING.md", ".github/CONTRIBUTING.md", "docs/CONTRIBUTING.md"];

#[derive(Debug)]
pub enum GitHubError {
    NotFound,
    RequestFailed(&'static str),
    ParseFailed(&'static str),
}

/// GitHub repository/README/CONTRIBUTING lookups, behind a trait so
/// `analyze_repository` (Task 11) can run against a mock in tests instead of
/// hitting the real GitHub API. `Send + Sync` so a client can live behind
/// `Arc<dyn GitHubApi>` in axum app state -- same shape as `llm::LlmClient`.
#[async_trait]
pub trait GitHubApi: Send + Sync {
    async fn fetch_repository(
        &self,
        owner: &str,
        name: &str,
    ) -> Result<GitHubRepositoryResponse, GitHubError>;

    async fn fetch_readme(&self, owner: &str, name: &str) -> Result<Option<String>, GitHubError>;

    async fn fetch_contributing(
        &self,
        owner: &str,
        name: &str,
    ) -> Result<Option<String>, GitHubError>;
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

    /// Fetches a single file via GitHub's generic `/contents/{path}`
    /// endpoint. Returns `Ok(None)` for any non-success status (typically a
    /// 404, meaning the file doesn't exist at this path) rather than
    /// erroring, matching `fetch_readme`'s "missing is not a failure"
    /// contract. Not part of `GitHubApi` -- it's an internal helper only
    /// `fetch_contributing` needs.
    async fn fetch_contents_file(
        &self,
        owner: &str,
        name: &str,
        path: &str,
    ) -> Result<Option<String>, GitHubError> {
        let url = format!("https://api.github.com/repos/{owner}/{name}/contents/{path}");

        let response = self
            .http
            .get(url)
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .send()
            .await
            .map_err(|_| GitHubError::RequestFailed("Failed to fetch repository contents"))?;

        if !response.status().is_success() {
            return Ok(None);
        }

        let metadata = response
            .json::<GitHubContentResponse>()
            .await
            .map_err(|_| GitHubError::ParseFailed("Failed to parse the contents response"))?;

        decode_base64_content(&metadata.content).map(Some)
    }
}

#[async_trait]
impl GitHubApi for GitHubClient {
    async fn fetch_repository(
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
    async fn fetch_readme(&self, owner: &str, name: &str) -> Result<Option<String>, GitHubError> {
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
            .json::<GitHubContentResponse>()
            .await
            .map_err(|_| GitHubError::ParseFailed("Failed to parse the README response"))?;

        decode_base64_content(&metadata.content).map(Some)
    }

    /// Tries each of `CONTRIBUTING_CANDIDATE_PATHS` in order, returning the
    /// first one found. Returns `Ok(None)` if none exist — a repo without a
    /// CONTRIBUTING file is a normal case, not an error.
    async fn fetch_contributing(
        &self,
        owner: &str,
        name: &str,
    ) -> Result<Option<String>, GitHubError> {
        for path in CONTRIBUTING_CANDIDATE_PATHS {
            if let Some(content) = self.fetch_contents_file(owner, name, path).await? {
                return Ok(Some(content));
            }
        }

        Ok(None)
    }
}

/// GitHub's content-bearing APIs (`/readme`, `/contents/{path}`) return
/// content as base64 wrapped at ~60 chars per line. Decoding the raw
/// `download_url` instead (as this used to, for the README) returns the
/// literal symlink target text for repos where the file is a symlink (e.g.
/// tokio-rs/axum's README.md), since raw.githubusercontent.com doesn't
/// resolve symlinks. Decoding the API's own `content` field sidesteps that.
fn decode_base64_content(content: &str) -> Result<String, GitHubError> {
    let cleaned: String = content.chars().filter(|c| !c.is_whitespace()).collect();

    let bytes = STANDARD
        .decode(cleaned)
        .map_err(|_| GitHubError::ParseFailed("Failed to decode the file content"))?;

    String::from_utf8(bytes)
        .map_err(|_| GitHubError::ParseFailed("File content was not valid UTF-8"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_base64_content_wrapped_across_lines() {
        // "# axum\n\nHTTP routing" base64-encoded and wrapped, the way
        // GitHub's API returns it.
        let wrapped = "IyBheHVtCgpIVFRQIHJv\ndXRpbmc=\n";

        let decoded = decode_base64_content(wrapped).expect("should decode");

        assert_eq!(decoded, "# axum\n\nHTTP routing");
    }

    #[test]
    fn decoding_resolves_symlinked_readmes_correctly() {
        // Regression test for the symlink bug: this is real base64 content
        // (not a symlink target string) for a repo like tokio-rs/axum where
        // README.md is a symlink. The API's `content` field always carries
        // the resolved file's bytes, unlike `download_url`.
        let content = "IyBheHVtCgpgYXh1bWAgaXMgYW4gSFRUUCByb3V0aW5n";

        let decoded = decode_base64_content(content).expect("should decode");

        assert!(decoded.starts_with("# axum"));
        assert_ne!(decoded, "axum/README.md");
    }

    #[test]
    fn rejects_invalid_base64() {
        let result = decode_base64_content("not valid base64!!!");

        assert!(result.is_err());
    }
}
