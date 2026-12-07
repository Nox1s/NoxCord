use thiserror::Error;

#[derive(Debug, Error)]
pub enum GatewayError {
    #[error("websocket error: {0}")]
    WebSocket(#[from] tokio_tungstenite::tungstenite::Error),
    #[error("invalid gateway url: {0}")]
    InvalidUrl(#[from] url::ParseError),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("proxy error: {0}")]
    Proxy(String),
    #[error("zlib decompression error: {0}")]
    Zlib(String),
    #[error("authentication failed (fatal gateway close code {0})")]
    AuthenticationFailed(u16),
    #[error("unexpected close: {0}")]
    Closed(String),
}
