use axum::{
    extract::State,
    http::StatusCode,
    Json,
};
use url::Url;
use analyzer_core::{
    ErrorResponse,
    RepositoryAnalysisResponse,
    RepositoryUrlRequest,
    RepositoryPreviewResponse,
    RepositoryFetchResponse,
};
use crate::db;
use crate::github::{GitHubApi, GitHubClient, GitHubError};
use crate::state::AppState;

type ApiError = (StatusCode, Json<ErrorResponse>);

/// Parses `owner`/`name` out of a GitHub repository URL. Shared by every
/// handler that accepts a `RepositoryUrlRequest` -- `preview_repository`,
/// `fetch_repository`, and (Task 11) `analyze_repository` all need the exact
/// same owner/name extraction, so this is the one place that logic lives.
fn parse_owner_and_name(url: &str) -> Result<(String, String), ApiError> {
    let parsed_url = Url::parse(url).map_err(|_| bad_request("Invalid repository URL"))?;

    if parsed_url.host_str() != Some("github.com") {
        return Err(bad_request("Only GitHub repository URLs are supported"));
    }

    let segments: Vec<&str> = parsed_url
        .path_segments()
        .map(|segments| segments.filter(|segment| !segment.is_empty()).collect())
        .unwrap_or_default();

    if segments.len() < 2 {
        return Err(bad_request(
            "The URL must contain an owner and repository name",
        ));
    }

    let owner = segments[0].to_string();
    let name = segments[1].trim_end_matches(".git").to_string();

    Ok((owner, name))
}

pub async fn preview_repository(
    Json(payload): Json<RepositoryUrlRequest>,
) -> Result<Json<RepositoryPreviewResponse>, ApiError> {
    let (owner, name) = parse_owner_and_name(&payload.url)?;

    let normalized_url = format!("https://github.com/{owner}/{name}");

    Ok(Json(RepositoryPreviewResponse {
        owner,
        name,
        normalized_url,
    }))
}

pub async fn fetch_repository(
    Json(payload): Json<RepositoryUrlRequest>,
) -> Result<Json<RepositoryFetchResponse>, ApiError> {
    let (owner, name) = parse_owner_and_name(&payload.url)?;
    let (owner, name) = (owner.as_str(), name.as_str());

    let client = GitHubClient::new();

    let repository = client
        .fetch_repository(owner, name)
        .await
        .map_err(github_error_to_api_error)?;

    let readme = client
        .fetch_readme(owner, name)
        .await
        .map_err(github_error_to_api_error)?
        .unwrap_or_default();

    let license = repository
        .license
        .map(|license| license.spdx_id);


    Ok(Json(RepositoryFetchResponse {
        github_id: repository.id,
        owner: repository.owner.login,
        name: repository.name,
        full_name: repository.full_name,
        description: repository.description,
        stars: repository.stargazers_count,
        forks: repository.forks_count,
        open_issues: repository.open_issues_count,
        subscribers: repository.subscribers_count,
        language: repository.language,
        license,
        archived: repository.archived,
        has_issues: repository.has_issues,
        url: repository.html_url,
        default_branch: repository.default_branch,
        topics: repository.topics,
        github_created_at: repository.created_at,
        github_updated_at: repository.updated_at,
        pushed_at: repository.pushed_at,
        readme,
    }))
}

/// `POST /api/repositories/analyze`. Serves a previously-analyzed repo
/// straight from Postgres -- no GitHub or LLM call -- per the "serve
/// cached, no re-fetch" default (see Architecture Decisions in
/// docs/specs/project-analyzer.md). The cache-miss path (fetch + score +
/// LLM narrative + persist) isn't implemented yet.
pub async fn analyze_repository(
    State(state): State<AppState>,
    Json(payload): Json<RepositoryUrlRequest>,
) -> Result<Json<RepositoryAnalysisResponse>, ApiError> {
    let (owner, name) = parse_owner_and_name(&payload.url)?;

    let existing = db::get_analysis_by_owner_repo(&state.pool, &owner, &name)
        .await
        .map_err(db_error_to_api_error)?;

    if let Some(row) = existing {
        return Ok(Json(db::to_analysis_response(row)));
    }

    Err(not_implemented(
        "Analyzing a new repository isn't implemented yet",
    ))
}

fn external_service_error(message: &str) -> ApiError {
    (
        StatusCode::BAD_GATEWAY,
        Json(ErrorResponse {
            error: message.to_string(),
        }),
    )
}

fn github_error_to_api_error(error: GitHubError) -> ApiError {
    match error {
        GitHubError::NotFound => (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: "GitHub repository not found".to_string(),
            }),
        ),
        GitHubError::RequestFailed(message) | GitHubError::ParseFailed(message) => {
            external_service_error(message)
        }
    }
}

/// Never leaks the underlying `sqlx::Error` (may contain connection
/// strings/query text) into the response body.
fn db_error_to_api_error(_error: sqlx::Error) -> ApiError {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(ErrorResponse {
            error: "Database error".to_string(),
        }),
    )
}

fn not_implemented(message: &str) -> ApiError {
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(ErrorResponse {
            error: message.to_string(),
        }),
    )
}

fn bad_request(message: &str) -> ApiError {
    (
        StatusCode::BAD_REQUEST,
        Json(ErrorResponse {
            error: message.to_string(),
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_owner_and_name_from_a_plain_url() {
        let (owner, name) = parse_owner_and_name("https://github.com/tokio-rs/axum").unwrap();

        assert_eq!(owner, "tokio-rs");
        assert_eq!(name, "axum");
    }

    #[test]
    fn strips_a_trailing_git_suffix() {
        let (owner, name) =
            parse_owner_and_name("https://github.com/tokio-rs/axum.git").unwrap();

        assert_eq!(name, "axum");
    }

    #[test]
    fn ignores_a_trailing_slash_and_extra_path_segments() {
        let (owner, name) =
            parse_owner_and_name("https://github.com/tokio-rs/axum/tree/main").unwrap();

        assert_eq!(owner, "tokio-rs");
        assert_eq!(name, "axum");
    }

    #[test]
    fn rejects_a_non_github_host() {
        let result = parse_owner_and_name("https://gitlab.com/tokio-rs/axum");

        let (status, _) = result.unwrap_err();
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[test]
    fn rejects_a_url_missing_the_repo_name() {
        let result = parse_owner_and_name("https://github.com/tokio-rs");

        let (status, _) = result.unwrap_err();
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[test]
    fn rejects_an_unparseable_url() {
        let result = parse_owner_and_name("not a url");

        let (status, _) = result.unwrap_err();
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
}

/// `analyze_repository`'s own tests, separate from `mod tests` above: these
/// need a real Postgres (via `sqlx::test`) and a full axum app to exercise
/// via `tower::ServiceExt::oneshot`, per the spec's testing strategy.
/// `PanicGitHub`/`PanicLlm` assert cache-hit never touches either client --
/// any call panics the test.
#[cfg(test)]
mod analyze_tests {
    use super::*;
    use crate::db::NewAnalysis;
    use crate::llm::{LlmClient, LlmError};
    use crate::routes::repository_routes;
    use analyzer_core::GitHubRepositoryResponse;
    use async_trait::async_trait;
    use axum::body::{to_bytes, Body};
    use axum::http::Request;
    use sqlx::PgPool;
    use std::sync::Arc;
    use tower::ServiceExt;

    struct PanicGitHub;

    #[async_trait]
    impl GitHubApi for PanicGitHub {
        async fn fetch_repository(
            &self,
            _owner: &str,
            _name: &str,
        ) -> Result<GitHubRepositoryResponse, GitHubError> {
            panic!("GitHub should not be called on a cache hit");
        }

        async fn fetch_readme(
            &self,
            _owner: &str,
            _name: &str,
        ) -> Result<Option<String>, GitHubError> {
            panic!("GitHub should not be called on a cache hit");
        }

        async fn fetch_contributing(
            &self,
            _owner: &str,
            _name: &str,
        ) -> Result<Option<String>, GitHubError> {
            panic!("GitHub should not be called on a cache hit");
        }
    }

    struct PanicLlm;

    #[async_trait]
    impl LlmClient for PanicLlm {
        async fn assess_contribution(
            &self,
            _readme: &str,
            _contributing: Option<&str>,
        ) -> Result<String, LlmError> {
            panic!("LLM should not be called on a cache hit");
        }
    }

    fn sample_new_analysis(owner: &str, name: &str) -> NewAnalysis {
        let now = chrono::Utc::now();
        NewAnalysis {
            github_id: 1,
            owner: owner.to_string(),
            name: name.to_string(),
            full_name: format!("{owner}/{name}"),
            description: Some("A test repo".to_string()),
            stars: 10,
            forks: 2,
            open_issues: 1,
            subscribers: 3,
            language: Some("Rust".to_string()),
            license: Some("MIT".to_string()),
            archived: false,
            has_issues: true,
            url: format!("https://github.com/{owner}/{name}"),
            default_branch: "main".to_string(),
            topics: vec!["rust".to_string()],
            github_created_at: now,
            github_updated_at: now,
            pushed_at: now,
            readme: "# Test".to_string(),
            maintenance_score: Some(75),
            contribution_assessment: Some("Worth contributing to.".to_string()),
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn returns_cached_analysis_without_calling_github_or_llm(pool: PgPool) {
        db::insert_analysis(&pool, sample_new_analysis("octocat", "hello-world"))
            .await
            .expect("seed insert should succeed");

        let state = AppState {
            pool,
            github: Arc::new(PanicGitHub),
            llm: Arc::new(PanicLlm),
        };

        let app = repository_routes().with_state(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/analyze")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"url":"https://github.com/octocat/hello-world"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let parsed: RepositoryAnalysisResponse = serde_json::from_slice(&body).unwrap();

        assert_eq!(parsed.full_name, "octocat/hello-world");
        assert_eq!(
            parsed.contribution_assessment.as_deref(),
            Some("Worth contributing to.")
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn returns_not_implemented_on_a_cache_miss(pool: PgPool) {
        let state = AppState {
            pool,
            github: Arc::new(PanicGitHub),
            llm: Arc::new(PanicLlm),
        };

        let app = repository_routes().with_state(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/analyze")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"url":"https://github.com/nobody/nothing"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::NOT_IMPLEMENTED);
    }
}