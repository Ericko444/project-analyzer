mod routes;
mod handlers;
mod github;
mod db;
mod llm;

use axum::{routing::get, Json, Router};
use serde::Serialize;
use crate::routes::repository_routes;

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
    })
}

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set (see .env.example)");

    // Not yet threaded into app state -- no handler reads from the DB until
    // the analyze/feed/detail endpoints land. Connecting here is deliberate:
    // fail fast at startup rather than on the first request that needs it.
    let _pool = db::create_pool(&database_url)
        .await
        .expect("Failed to connect to Postgres");

    let app = Router::new()
        .route("/health", get(health))
        .nest("/api/repositories", repository_routes());

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000")
        .await
        .unwrap();
    axum::serve(listener, app).await.unwrap();
}
