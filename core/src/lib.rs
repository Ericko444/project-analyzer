mod models;

pub use models::{
    ErrorResponse,
    RepositoryPreviewResponse,
    RepositoryUrlRequest,
    RepositoryFetchResponse,
    GitHubReadmeResponse,
    GitHubRepositoryResponse
};

pub fn analyze() -> &'static str {
    "Hello, world!"
}
