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