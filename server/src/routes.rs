use axum::{
    Router,
    routing::{post},
};

use crate::handlers::preview_repository;

pub fn repository_routes() -> Router {
    Router::new()
        .route("/preview", post(preview_repository))
}