use axum::{
    http::StatusCode,
    Json,
};
use url::Url;
use analyzer_core::{
    ErrorResponse,
    RepositoryUrlRequest,
    RepositoryPreviewResponse,
    RepositoryFetchResponse,
};
use crate::github::{GitHubApi, GitHubClient, GitHubError};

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