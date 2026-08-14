mod models;
pub mod scoring;

pub use models::{
    ErrorResponse, GitHubContentResponse, GitHubLicense, GitHubOwner, GitHubRepositoryResponse,
    RepositoryAnalysisResponse, RepositoryFetchResponse, RepositoryPreviewResponse,
    RepositorySnapshot, RepositorySummaryResponse, RepositoryUrlRequest, Score,
};

pub fn analyze() -> &'static str {
    "Hello, world!"
}
