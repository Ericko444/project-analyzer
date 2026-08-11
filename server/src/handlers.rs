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
    GitHubReadmeResponse,
    GitHubRepositoryResponse
};

type ApiError = (StatusCode, Json<ErrorResponse>);

pub async fn preview_repository(
    Json(payload): Json<RepositoryUrlRequest>,
) -> Result<Json<RepositoryPreviewResponse>, ApiError> {
    let parsed_url = Url::parse(&payload.url)
        .map_err(|_| bad_request("Invalid repository URL"))?;

    if parsed_url.host_str() != Some("github.com") {
        return Err(bad_request(
            "Only GitHub repository URLs are supported",
        ));
    }

    let segments: Vec<&str> = parsed_url
        .path_segments()
        .map(|segments| {
            segments
                .filter(|segment| !segment.is_empty())
                .collect()
        })
        .unwrap_or_default();

    if segments.len() < 2 {
        return Err(bad_request(
            "The URL must contain an owner and repository name",
        ));
    }

    let owner = segments[0].to_string();
    let name = segments[1]
        .trim_end_matches(".git")
        .to_string();

    let normalized_url =
        format!("https://github.com/{owner}/{name}");

    Ok(Json(RepositoryPreviewResponse {
        owner,
        name,
        normalized_url,
    }))
}

pub async fn fetch_repository(
    Json(payload): Json<RepositoryUrlRequest>,
) -> Result<Json<RepositoryFetchResponse>, ApiError> {
    let parsed_url = Url::parse(&payload.url)
        .map_err(|_| bad_request("Invalid repository URL"))?;

    if parsed_url.host_str() != Some("github.com") {
        return Err(bad_request(
            "Only GitHub repository URLs are supported",
        ));
    }

    let segments: Vec<&str> = parsed_url
        .path_segments()
        .map(|segments| {
            segments
                .filter(|segment| !segment.is_empty())
                .collect()
        })
        .unwrap_or_default();

    if segments.len() < 2 {
        return Err(bad_request(
            "The URL must contain an owner and repository name",
        ));
    }

    let owner = segments[0];
    let name = segments[1].trim_end_matches(".git");

    let client = reqwest::Client::new();

    let repository_url =
        format!("https://api.github.com/repos/{owner}/{name}");

    let repository_response = client
        .get(repository_url)
        .header(
            reqwest::header::USER_AGENT,
            "open-source-project-analyzer",
        )
        .send()
        .await
        .map_err(|_| {
            external_service_error(
                "Failed to connect to the GitHub API",
            )
        })?;

    if repository_response.status()
        == reqwest::StatusCode::NOT_FOUND
    {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: "GitHub repository not found".to_string(),
            }),
        ));
    }

    if !repository_response.status().is_success() {
        return Err(external_service_error(
            "GitHub API returned an error",
        ));
    }

    let repository = repository_response
        .json::<GitHubRepositoryResponse>()
        .await
        .map_err(|_| {
            external_service_error(
                "Failed to parse the GitHub response",
            )
        })?;

    let readme_url = format!(
        "https://api.github.com/repos/{owner}/{name}/readme"
    );

    let readme_response = client
        .get(readme_url)
        .header(
            reqwest::header::USER_AGENT,
            "open-source-project-analyzer",
        )
        .send()
        .await
        .map_err(|_| {
            external_service_error(
                "Failed to fetch the repository README",
            )
        })?;

    let readme = if readme_response.status().is_success() {
        let readme_metadata = readme_response
            .json::<GitHubReadmeResponse>()
            .await
            .map_err(|_| {
                external_service_error(
                    "Failed to parse the README response",
                )
            })?;

        client
            .get(readme_metadata.download_url)
            .send()
            .await
            .map_err(|_| {
                external_service_error(
                    "Failed to download the README",
                )
            })?
            .text()
            .await
            .map_err(|_| {
                external_service_error(
                    "Failed to read the README",
                )
            })?
    } else {
        String::new()
    };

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


fn bad_request(message: &str) -> ApiError {
    (
        StatusCode::BAD_REQUEST,
        Json(ErrorResponse {
            error: message.to_string(),
        }),
    )
}