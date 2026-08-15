mod routes;
mod handlers;
mod github;
mod db;
mod llm;
mod state;

use std::sync::Arc;

use axum::{routing::get, Json, Router};
use serde::Serialize;
use crate::github::GitHubClient;
use crate::routes::repository_routes;
use crate::state::AppState;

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

    // Fail fast at startup rather than on the first request that needs it --
    // same reasoning as the DB pool below: the analyze pipeline is this
    // app's core feature, not an optional add-on, so a missing/invalid LLM
    // provider config should surface immediately, not on someone's first
    // POST /analyze.
    let llm = llm::client_from_env().expect(
        "Failed to construct the LLM client (see .env.example for LLM_PROVIDER / \
         ANTHROPIC_API_KEY / OPENAI_API_KEY)",
    );

    let pool = db::create_pool(&database_url)
        .await
        .expect("Failed to connect to Postgres");

    sqlx::migrate!()
        .run(&pool)
        .await
        .expect("Failed to run database migrations");

    let state = AppState {
        pool,
        github: Arc::new(GitHubClient::new()),
        llm: Arc::from(llm),
    };

    let app = Router::new()
        .route("/health", get(health))
        .nest("/api/repositories", repository_routes())
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000")
        .await
        .unwrap();
    axum::serve(listener, app).await.unwrap();
}
