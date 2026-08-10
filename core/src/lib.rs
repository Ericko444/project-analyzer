mod models;

pub use models::ErrorResponse;
pub use models::RepositoryPreviewResponse;
pub use models::RepositoryUrlRequest;

pub fn analyze() -> &'static str {
    "Hello, world!"
}
