use axum::{
    Router,
    routing::{post},
};

use crate::handlers::{fetch_repository, preview_repository};

pub fn repository_routes() -> Router {
    Router::new()
        .route("/preview", post(preview_repository))
        .route("/fetch", post(fetch_repository))
}