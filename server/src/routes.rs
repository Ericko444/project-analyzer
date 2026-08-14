use axum::{
    Router,
    routing::{get, post},
};

use crate::handlers::{
    analyze_repository, fetch_repository, list_repositories, preview_repository,
};
use crate::state::AppState;

pub fn repository_routes() -> Router<AppState> {
    Router::new()
        .route("/preview", post(preview_repository))
        .route("/fetch", post(fetch_repository))
        .route("/analyze", post(analyze_repository))
        .route("/", get(list_repositories))
}