use thiserror::Error;

#[derive(Debug, Error)]
pub enum RestError {
    #[error("unauthorized: invalid or expired Discord token")]
    Unauthorized,
    #[error("forbidden: missing permissions")]
    Forbidden,
    #[error("resource not found")]
    NotFound,
    #[error("rate limited: retry after {retry_after_secs:.2}s")]
    RateLimited { retry_after_secs: f64 },
    #[error("invalid proxy configuration: {0}")]
    InvalidProxy(String),
    #[error("network error: {0}")]
    Network(#[from] reqwest::Error),
    #[error("deserialization error: {0}")]
    Deserialization(#[from] serde_json::Error),
    #[error("discord api error ({status}, code={code:?}): {message}")]
    ApiError {
        status: u16,
        code: Option<u64>,
        message: String,
    },
}
