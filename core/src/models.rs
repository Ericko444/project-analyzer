use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
pub struct RepositoryUrlRequest {
    pub url: String,
}

#[derive(Debug, Serialize)]
pub struct RepositoryPreviewResponse {
    pub owner: String,
    pub name: String,
    pub normalized_url: String,
}

#[derive(Debug, Serialize)]
pub struct ErrorResponse {
    pub error: String,
}

#[derive(Debug, Deserialize)]
pub struct GitHubOwner {
    pub login: String,
}

#[derive(Debug, Deserialize)]
pub struct GitHubLicense {
    pub spdx_id: String,
}

#[derive(Debug, Deserialize)]
pub struct GitHubRepositoryResponse {
    pub id: i64,
    pub name: String,
    pub full_name: String,
    pub owner: GitHubOwner,
    pub description: Option<String>,
    pub stargazers_count: i64,
    pub forks_count: i64,
    pub open_issues_count: i64,
    pub subscribers_count: i64,
    pub language: Option<String>,
    pub license: Option<GitHubLicense>,
    pub archived: bool,
    pub has_issues: bool,
    pub html_url: String,
    pub default_branch: String,
    pub topics: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
    pub pushed_at: String,
}

/// Shape shared by GitHub's `/readme` endpoint and the generic
/// `/contents/{path}` endpoint (used for CONTRIBUTING.md) — both return a
/// base64-encoded `content` field alongside metadata this app doesn't need.
#[derive(Debug, Deserialize)]
pub struct GitHubContentResponse {
    pub content: String,
    pub encoding: String,
}

#[derive(Debug, Serialize)]
pub struct RepositoryFetchResponse {
    pub github_id: i64,
    pub owner: String,
    pub name: String,
    pub full_name: String,
    pub description: Option<String>,
    pub stars: i64,
    pub forks: i64,
    pub open_issues: i64,
    pub subscribers: i64,
    pub language: Option<String>,
    pub license: Option<String>,
    pub archived: bool,
    pub has_issues: bool,
    pub url: String,
    pub default_branch: String,
    pub topics: Vec<String>,
    pub github_created_at: String,
    pub github_updated_at: String,
    pub pushed_at: String,
    pub readme: String,
}

/// Input to `scoring::score`. Deliberately narrower than
/// `GitHubRepositoryResponse` — only the fields the formula actually reads,
/// and `pushed_at` as a real `DateTime` rather than GitHub's raw string, so
/// scoring never has to know about GitHub's wire format.
#[derive(Debug, Clone, PartialEq)]
pub struct RepositorySnapshot {
    pub pushed_at: DateTime<Utc>,
    pub archived: bool,
    pub has_issues: bool,
    pub license_present: bool,
    pub stars: i64,
    pub forks: i64,
    pub subscribers: i64,
}

/// Output of `scoring::score`. Keeps the per-component breakdown alongside
/// `total` so callers (API responses, tests) can show why a repo scored the
/// way it did, not just the final number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Score {
    pub total: u8,
    pub recency: u8,
    pub license: u8,
    pub issues: u8,
    pub popularity: u8,
    pub archived_capped: bool,
}

/// Response for `POST /api/repositories/analyze` (Task 11): repo metadata,
/// the full score breakdown, and the LLM narrative, all as persisted. `score`
/// is always present -- it's re-derived from the row's own raw metadata plus
/// `analyzed_at` as the scoring clock (see `db::to_analysis_response`), not
/// read from a stored breakdown, so a cache-hit response looks identical to
/// the one returned the moment the row was first inserted.
/// `contribution_assessment` stays `Option` to match the schema's nullable
/// column honestly, even though Task 11's own write path always populates it.
/// Response for `GET /api/repositories` (Task 12): one entry per persisted
/// analysis, most recent first. Same shape as `RepositoryAnalysisResponse`
/// minus `readme` -- a feed list renders many of these at once, and the raw
/// README text (often many KB of markdown) isn't needed until the reader
/// drills into a single repo's detail view.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepositorySummaryResponse {
    pub github_id: i64,
    pub owner: String,
    pub name: String,
    pub full_name: String,
    pub description: Option<String>,
    pub stars: i64,
    pub forks: i64,
    pub open_issues: i64,
    pub subscribers: i64,
    pub language: Option<String>,
    pub license: Option<String>,
    pub archived: bool,
    pub has_issues: bool,
    pub url: String,
    pub default_branch: String,
    pub topics: Vec<String>,
    pub github_created_at: DateTime<Utc>,
    pub github_updated_at: DateTime<Utc>,
    pub pushed_at: DateTime<Utc>,
    pub score: Score,
    pub contribution_assessment: Option<String>,
    pub analyzed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepositoryAnalysisResponse {
    pub github_id: i64,
    pub owner: String,
    pub name: String,
    pub full_name: String,
    pub description: Option<String>,
    pub stars: i64,
    pub forks: i64,
    pub open_issues: i64,
    pub subscribers: i64,
    pub language: Option<String>,
    pub license: Option<String>,
    pub archived: bool,
    pub has_issues: bool,
    pub url: String,
    pub default_branch: String,
    pub topics: Vec<String>,
    pub github_created_at: DateTime<Utc>,
    pub github_updated_at: DateTime<Utc>,
    pub pushed_at: DateTime<Utc>,
    pub readme: String,
    pub score: Score,
    pub contribution_assessment: Option<String>,
    pub analyzed_at: DateTime<Utc>,
}
