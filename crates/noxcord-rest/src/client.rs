use crate::error::RestError;
use crate::ratelimit::{parse_retry_after, RateLimiter};
use base64::Engine as _;
use noxcord_model::SecretToken;
use noxcord_storage::ProxyConfig;
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, CONTENT_TYPE, USER_AGENT};
use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use tracing::{debug, warn};

const MAX_RATE_LIMIT_RETRIES: usize = 3;

#[derive(Debug, Clone)]
pub struct RestConfig {
    pub base_url: String,
    pub proxy: ProxyConfig,
    pub user_agent: String,
    pub locale: String,
}

impl Default for RestConfig {
    fn default() -> Self {
        Self {
            base_url: "https://discord.com/api/v10".to_string(),
            proxy: ProxyConfig::default(),
            user_agent: "NoxCord/0.1.0 (https://github.com/Nox1s/NoxCord)".to_string(),
            locale: "ru".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct RestClient {
    http: reqwest::Client,
    token: SecretToken,
    base_url: String,
    rate_limiter: Arc<RateLimiter>,
}

#[derive(Debug, Deserialize)]
struct DiscordErrorBody {
    #[serde(default)]
    code: Option<u64>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    retry_after: Option<f64>,
    #[serde(default)]
    global: Option<bool>,
}

impl RestClient {
    pub fn new(token: SecretToken, config: RestConfig) -> Result<Self, RestError> {
        let mut headers = HeaderMap::new();
        headers.insert(
            USER_AGENT,
            HeaderValue::from_str(&config.user_agent)
                .unwrap_or_else(|_| HeaderValue::from_static("NoxCord/0.1.0")),
        );
        headers.insert(
            "X-Discord-Locale",
            HeaderValue::from_str(&config.locale)
                .unwrap_or_else(|_| HeaderValue::from_static("ru")),
        );

        let super_props = serde_json::json!({
            "os": std::env::consts::OS,
            "browser": "NoxCord",
            "device": "",
            "system_locale": config.locale,
            "release_channel": "stable"
        });
        let encoded_props = base64::engine::general_purpose::STANDARD.encode(super_props.to_string());
        if let Ok(val) = HeaderValue::from_str(&encoded_props) {
            headers.insert("X-Super-Properties", val);
        }

        let mut builder = reqwest::Client::builder()
            .default_headers(headers)
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(15));

        if let Some(proxy_url) = config.proxy.active_url() {
            let proxy = reqwest::Proxy::all(proxy_url)
                .map_err(|e| RestError::InvalidProxy(e.to_string()))?;
            builder = builder.proxy(proxy);
        }

        let http = builder.build()?;

        Ok(Self {
            http,
            token,
            base_url: config.base_url.trim_end_matches('/').to_string(),
            rate_limiter: Arc::new(RateLimiter::new()),
        })
    }

    pub fn http_client(&self) -> &reqwest::Client {
        &self.http
    }

    pub(crate) async fn request_json<B, R>(
        &self,
        method: Method,
        route_key: &str,
        path: &str,
        body: Option<&B>,
    ) -> Result<R, RestError>
    where
        B: Serialize + ?Sized,
        R: DeserializeOwned,
    {
        let text = self.request_raw(method, route_key, path, body).await?;
        let parsed = serde_json::from_str::<R>(&text)?;
        Ok(parsed)
    }

    pub(crate) async fn request_empty<B>(
        &self,
        method: Method,
        route_key: &str,
        path: &str,
        body: Option<&B>,
    ) -> Result<(), RestError>
    where
        B: Serialize + ?Sized,
    {
        let _ = self.request_raw(method, route_key, path, body).await?;
        Ok(())
    }

    async fn request_raw<B>(
        &self,
        method: Method,
        route_key: &str,
        path: &str,
        body: Option<&B>,
    ) -> Result<String, RestError>
    where
        B: Serialize + ?Sized,
    {
        let url = format!("{}{}", self.base_url, path);

        for attempt in 0..=MAX_RATE_LIMIT_RETRIES {
            self.rate_limiter.wait_for_route(route_key).await;

            let mut req = self
                .http
                .request(method.clone(), &url)
                .header(AUTHORIZATION, self.token.expose());

            if let Some(payload) = body {
                req = req
                    .header(CONTENT_TYPE, "application/json")
                    .json(payload);
            }

            debug!(method = %method, route = route_key, "sending Discord REST request");
            let resp = req.send().await?;
            let status = resp.status();
            let headers = resp.headers().clone();

            self.rate_limiter.update_from_headers(route_key, &headers);

            if status.is_success() {
                return Ok(resp.text().await?);
            }

            let text = resp.text().await.unwrap_or_default();
            let parsed_err = serde_json::from_str::<DiscordErrorBody>(&text).ok();

            match status {
                StatusCode::UNAUTHORIZED => return Err(RestError::Unauthorized),
                StatusCode::FORBIDDEN => return Err(RestError::Forbidden),
                StatusCode::NOT_FOUND => return Err(RestError::NotFound),
                StatusCode::TOO_MANY_REQUESTS => {
                    let retry_after = parsed_err
                        .as_ref()
                        .and_then(|e| e.retry_after)
                        .or_else(|| parse_retry_after(&headers))
                        .unwrap_or(1.0);

                    let delay = Duration::from_secs_f64(retry_after.max(0.05));
                    if parsed_err.as_ref().and_then(|e| e.global).unwrap_or(false) {
                        self.rate_limiter.set_global_reset(delay);
                    } else {
                        self.rate_limiter.set_route_backoff(route_key, delay);
                    }

                    if attempt < MAX_RATE_LIMIT_RETRIES {
                        warn!(
                            route = route_key,
                            retry_after_secs = retry_after,
                            attempt = attempt + 1,
                            "received 429 Too Many Requests, backing off"
                        );
                        tokio::time::sleep(delay).await;
                        continue;
                    }
                    return Err(RestError::RateLimited {
                        retry_after_secs: retry_after,
                    });
                }
                _ => {
                    let (code, message) = match parsed_err {
                        Some(err) => (
                            err.code,
                            err.message.unwrap_or_else(|| status.to_string()),
                        ),
                        None => (None, if text.is_empty() { status.to_string() } else { text }),
                    };
                    return Err(RestError::ApiError {
                        status: status.as_u16(),
                        code,
                        message,
                    });
                }
            }
        }

        Err(RestError::RateLimited {
            retry_after_secs: 1.0,
        })
    }
}
