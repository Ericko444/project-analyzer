use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use chrono::{DateTime, Utc};
use url::Url;
use analyzer_core::{
    scoring,
    ErrorResponse,
    RepositoryAnalysisResponse,
    RepositorySnapshot,
    RepositorySummaryResponse,
    RepositoryUrlRequest,
    RepositoryPreviewResponse,
    RepositoryFetchResponse,
};
use crate::db::{self, NewAnalysis};
use crate::github::{GitHubApi, GitHubClient, GitHubError};
use crate::llm::LlmError;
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
/// docs/specs/project-analyzer.md). On a cache miss: fetch repo metadata +
/// README + CONTRIBUTING.md from GitHub, compute the deterministic score,
/// get the LLM narrative, persist, and return the freshly-inserted row.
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

    let repository = state
        .github
        .fetch_repository(&owner, &name)
        .await
        .map_err(github_error_to_api_error)?;

    let readme = state
        .github
        .fetch_readme(&owner, &name)
        .await
        .map_err(github_error_to_api_error)?
        .unwrap_or_default();

    let contributing = state
        .github
        .fetch_contributing(&owner, &name)
        .await
        .map_err(github_error_to_api_error)?;

    let pushed_at = parse_github_timestamp(&repository.pushed_at)?;
    let github_created_at = parse_github_timestamp(&repository.created_at)?;
    let github_updated_at = parse_github_timestamp(&repository.updated_at)?;
    let license = repository.license.map(|license| license.spdx_id);

    let snapshot = RepositorySnapshot {
        pushed_at,
        archived: repository.archived,
        has_issues: repository.has_issues,
        license_present: license.is_some(),
        stars: repository.stargazers_count,
        forks: repository.forks_count,
        subscribers: repository.subscribers_count,
    };
    let score = scoring::score(&snapshot, Utc::now());

    let narrative = state
        .llm
        .assess_contribution(&readme, contributing.as_deref())
        .await
        .map_err(llm_error_to_api_error)?;

    let inserted = db::insert_analysis(
        &state.pool,
        NewAnalysis {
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
            github_created_at,
            github_updated_at,
            pushed_at,
            readme,
            maintenance_score: Some(score.total as i16),
            contribution_assessment: Some(narrative),
        },
    )
    .await
    .map_err(db_error_to_api_error)?;

    Ok(Json(db::to_analysis_response(inserted)))
}

/// `GET /api/repositories`. Lists every persisted analysis, most recent
/// first, as summary records (no `readme`) for a feed list view. An empty
/// table returns an empty array, not an error.
pub async fn list_repositories(
    State(state): State<AppState>,
) -> Result<Json<Vec<RepositorySummaryResponse>>, ApiError> {
    let rows = db::list_analyses(&state.pool)
        .await
        .map_err(db_error_to_api_error)?;

    Ok(Json(rows.into_iter().map(db::to_summary_response).collect()))
}

/// `GET /api/repositories/{owner}/{name}`. Returns the full persisted
/// analysis for one repo -- same shape `POST /analyze` returns -- or a 404
/// if that repo has never been analyzed.
pub async fn get_repository_detail(
    State(state): State<AppState>,
    Path((owner, name)): Path<(String, String)>,
) -> Result<Json<RepositoryAnalysisResponse>, ApiError> {
    let row = db::get_analysis_by_owner_repo(&state.pool, &owner, &name)
        .await
        .map_err(db_error_to_api_error)?
        .ok_or_else(|| not_found("Repository has not been analyzed"))?;

    Ok(Json(db::to_analysis_response(row)))
}

fn not_found(message: &str) -> ApiError {
    (
        StatusCode::NOT_FOUND,
        Json(ErrorResponse {
            error: message.to_string(),
        }),
    )
}

/// GitHub's REST API returns timestamps as RFC 3339 strings (e.g.
/// `"2024-01-01T00:00:00Z"`); the analyses table stores them as real
/// `TIMESTAMPTZ` columns, so they need parsing before `insert_analysis`.
fn parse_github_timestamp(value: &str) -> Result<DateTime<Utc>, ApiError> {
    DateTime::parse_from_rfc3339(value)
        .map(|parsed| parsed.with_timezone(&Utc))
        .map_err(|_| external_service_error("GitHub returned an unparseable timestamp"))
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

fn llm_error_to_api_error(error: LlmError) -> ApiError {
    match error {
        // Shouldn't happen in practice -- main.rs constructs the LLM client
        // at startup and fails fast on a bad config -- but AppState could in
        // principle be built with a client that later returns these, so
        // handle them rather than assume they're unreachable.
        LlmError::MissingApiKey | LlmError::UnknownProvider(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: "LLM provider is misconfigured".to_string(),
            }),
        ),
        LlmError::RequestFailed(message) | LlmError::ParseFailed(message) => {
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
    use analyzer_core::{GitHubLicense, GitHubOwner, GitHubRepositoryResponse};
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

    struct StubGitHub;

    #[async_trait]
    impl GitHubApi for StubGitHub {
        async fn fetch_repository(
            &self,
            owner: &str,
            name: &str,
        ) -> Result<GitHubRepositoryResponse, GitHubError> {
            Ok(GitHubRepositoryResponse {
                id: 42,
                name: name.to_string(),
                full_name: format!("{owner}/{name}"),
                owner: GitHubOwner {
                    login: owner.to_string(),
                },
                description: Some("A stub repo".to_string()),
                stargazers_count: 100,
                forks_count: 10,
                open_issues_count: 5,
                subscribers_count: 20,
                language: Some("Rust".to_string()),
                license: Some(GitHubLicense {
                    spdx_id: "MIT".to_string(),
                }),
                archived: false,
                has_issues: true,
                html_url: format!("https://github.com/{owner}/{name}"),
                default_branch: "main".to_string(),
                topics: vec!["rust".to_string()],
                created_at: "2020-01-01T00:00:00Z".to_string(),
                updated_at: "2024-01-01T00:00:00Z".to_string(),
                pushed_at: "2024-06-01T00:00:00Z".to_string(),
            })
        }

        async fn fetch_readme(
            &self,
            _owner: &str,
            _name: &str,
        ) -> Result<Option<String>, GitHubError> {
            Ok(Some("# Stub Readme".to_string()))
        }

        async fn fetch_contributing(
            &self,
            _owner: &str,
            _name: &str,
        ) -> Result<Option<String>, GitHubError> {
            Ok(None)
        }
    }

    struct StubLlm;

    #[async_trait]
    impl LlmClient for StubLlm {
        async fn assess_contribution(
            &self,
            _readme: &str,
            _contributing: Option<&str>,
        ) -> Result<String, LlmError> {
            Ok("Worth contributing to. Great docs.".to_string())
        }
    }

    struct NotFoundGitHub;

    #[async_trait]
    impl GitHubApi for NotFoundGitHub {
        async fn fetch_repository(
            &self,
            _owner: &str,
            _name: &str,
        ) -> Result<GitHubRepositoryResponse, GitHubError> {
            Err(GitHubError::NotFound)
        }

        async fn fetch_readme(
            &self,
            _owner: &str,
            _name: &str,
        ) -> Result<Option<String>, GitHubError> {
            panic!("fetch_readme should not run once fetch_repository already failed");
        }

        async fn fetch_contributing(
            &self,
            _owner: &str,
            _name: &str,
        ) -> Result<Option<String>, GitHubError> {
            panic!("fetch_contributing should not run once fetch_repository already failed");
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn analyzes_a_new_repository_fetches_scores_and_persists(pool: PgPool) {
        let state = AppState {
            pool: pool.clone(),
            github: Arc::new(StubGitHub),
            llm: Arc::new(StubLlm),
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
        assert_eq!(parsed.readme, "# Stub Readme");
        assert_eq!(
            parsed.contribution_assessment.as_deref(),
            Some("Worth contributing to. Great docs.")
        );
        assert!(parsed.score.total > 0);

        let persisted = db::get_analysis_by_owner_repo(&pool, "octocat", "hello-world")
            .await
            .unwrap()
            .expect("row should be persisted after a cache miss");
        assert_eq!(
            persisted.contribution_assessment.as_deref(),
            Some("Worth contributing to. Great docs.")
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn lists_persisted_analyses_most_recent_first_without_readme(pool: PgPool) {
        db::insert_analysis(&pool, sample_new_analysis("owner-a", "repo-a"))
            .await
            .expect("seed insert should succeed");
        db::insert_analysis(&pool, sample_new_analysis("owner-b", "repo-b"))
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
                    .method("GET")
                    .uri("/")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let parsed: Vec<analyzer_core::RepositorySummaryResponse> =
            serde_json::from_slice(&body).unwrap();

        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].full_name, "owner-b/repo-b");
        assert_eq!(parsed[1].full_name, "owner-a/repo-a");

        let raw: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(raw[0].get("readme").is_none());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn empty_database_returns_an_empty_feed(pool: PgPool) {
        let state = AppState {
            pool,
            github: Arc::new(PanicGitHub),
            llm: Arc::new(PanicLlm),
        };

        let app = repository_routes().with_state(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let parsed: Vec<analyzer_core::RepositorySummaryResponse> =
            serde_json::from_slice(&body).unwrap();

        assert!(parsed.is_empty());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn returns_the_full_record_for_a_known_repo(pool: PgPool) {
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
                    .method("GET")
                    .uri("/octocat/hello-world")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let parsed: RepositoryAnalysisResponse = serde_json::from_slice(&body).unwrap();

        assert_eq!(parsed.full_name, "octocat/hello-world");
        assert_eq!(parsed.readme, "# Test");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn returns_404_for_an_unknown_repo_in_the_detail_endpoint(pool: PgPool) {
        let state = AppState {
            pool,
            github: Arc::new(PanicGitHub),
            llm: Arc::new(PanicLlm),
        };

        let app = repository_routes().with_state(state);

        let response = app
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/nobody/nothing")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let parsed: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(parsed["error"].as_str().is_some_and(|error| !error.is_empty()));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn returns_404_when_the_github_repo_does_not_exist(pool: PgPool) {
        let state = AppState {
            pool,
            github: Arc::new(NotFoundGitHub),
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

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}