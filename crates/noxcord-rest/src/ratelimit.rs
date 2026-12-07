use dashmap::DashMap;
use reqwest::header::HeaderMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
struct BucketState {
    remaining: u32,
    reset_at: Instant,
}

/// Per-route and global Discord API rate limiter.
#[derive(Debug, Default)]
pub struct RateLimiter {
    routes: DashMap<String, BucketState>,
    global_reset_at: Mutex<Option<Instant>>,
}

impl RateLimiter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Waits if either the global rate limit or the route-specific bucket is exhausted.
    pub async fn wait_for_route(&self, route_key: &str) {
        let global_wait = {
            let guard = self
                .global_reset_at
                .lock()
                .expect("global rate limit mutex poisoned");
            guard.and_then(|reset| reset.checked_duration_since(Instant::now()))
        };
        if let Some(delay) = global_wait {
            tokio::time::sleep(delay).await;
        }

        let route_wait = self.routes.get(route_key).and_then(|bucket| {
            if bucket.remaining == 0 {
                bucket.reset_at.checked_duration_since(Instant::now())
            } else {
                None
            }
        });
        if let Some(delay) = route_wait {
            tokio::time::sleep(delay).await;
        }
    }

    /// Updates bucket state from Discord `X-RateLimit-*` response headers.
    pub fn update_from_headers(&self, route_key: &str, headers: &HeaderMap) {
        let remaining = headers
            .get("x-ratelimit-remaining")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u32>().ok());

        let reset_after = headers
            .get("x-ratelimit-reset-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<f64>().ok());

        if let (Some(rem), Some(secs)) = (remaining, reset_after) {
            let reset_at = Instant::now() + Duration::from_secs_f64(secs.max(0.0));
            self.routes.insert(
                route_key.to_string(),
                BucketState {
                    remaining: rem,
                    reset_at,
                },
            );
        }

        let is_global = headers
            .get("x-ratelimit-global")
            .and_then(|v| v.to_str().ok())
            .map(|v| v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

        if is_global {
            if let Some(retry_secs) = parse_retry_after(headers) {
                self.set_global_reset(Duration::from_secs_f64(retry_secs.max(0.0)));
            }
        }
    }

    pub fn set_global_reset(&self, duration: Duration) {
        let mut guard = self
            .global_reset_at
            .lock()
            .expect("global rate limit mutex poisoned");
        *guard = Some(Instant::now() + duration);
    }

    pub fn set_route_backoff(&self, route_key: &str, duration: Duration) {
        self.routes.insert(
            route_key.to_string(),
            BucketState {
                remaining: 0,
                reset_at: Instant::now() + duration,
            },
        );
    }
}

pub fn parse_retry_after(headers: &HeaderMap) -> Option<f64> {
    headers
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<f64>().ok())
}
