use axum::{
    Router,
    routing::{post},
};

use crate::handlers::{analyze_repository, fetch_repository, preview_repository};
use crate::state::AppState;

pub fn repository_routes() -> Router<AppState> {
    Router::new()
        .route("/preview", post(preview_repository))
        .route("/fetch", post(fetch_repository))
        .route("/analyze", post(analyze_repository))
}