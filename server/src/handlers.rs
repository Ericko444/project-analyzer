use axum::{
    http::StatusCode,
    Json,
};
use url::Url;

use analyzer_core::ErrorResponse;
use analyzer_core::RepositoryUrlRequest;
use analyzer_core::RepositoryPreviewResponse;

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

fn bad_request(message: &str) -> ApiError {
    (
        StatusCode::BAD_REQUEST,
        Json(ErrorResponse {
            error: message.to_string(),
        }),
    )
}