use std::sync::Arc;

use sqlx::PgPool;

use crate::github::GitHubApi;
use crate::llm::LlmClient;

/// Shared axum app state. `github`/`llm` are trait objects so integration
/// tests can substitute mocks instead of hitting real APIs -- see
/// `GitHubApi` and `LlmClient`.
#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub github: Arc<dyn GitHubApi>,
    pub llm: Arc<dyn LlmClient>,
}
