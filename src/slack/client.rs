//! Low-level Slack Web API HTTP client over `HttpBackend`.
//!
//! Handles Bearer auth, GET query encoding, POST JSON bodies, HTTP 429 `Retry-After`
//! backoff, structured Slack `ok: false` error mapping, and secret redaction.

use std::sync::Arc;
#[cfg(feature = "native")]
use std::time::Duration;

use serde_json::Value;
use tracing::{debug, warn};
use url::Url;

use crate::config::AppConfig;
use crate::error::AppError;
use crate::http_backend::{HttpBackend, HttpRequest};
use crate::security::redaction::redact;

/// Maximum automatic retries on HTTP 429 rate-limit responses.
const MAX_RATE_LIMIT_RETRIES: usize = 3;
/// Cap `Retry-After` sleep duration so a single tool call does not hang indefinitely.
const MAX_RETRY_AFTER_SECS: u64 = 15;

/// Typed Slack Web API client.
#[derive(Clone)]
pub struct SlackApiClient {
    config: Arc<AppConfig>,
    backend: Arc<dyn HttpBackend>,
}

impl SlackApiClient {
    /// Create a new client using the given config and HTTP backend.
    pub fn new(config: Arc<AppConfig>, backend: Arc<dyn HttpBackend>) -> Self {
        Self { config, backend }
    }

    /// Return the configured Slack token or a configuration error.
    fn token(&self) -> Result<&str, AppError> {
        self.config.slack_token.as_deref().ok_or_else(|| {
            AppError::Config(
                "No Slack token configured. Set SLACK_MCP_XOXP_TOKEN, SLACK_MCP_XOXB_TOKEN, \
                 or SLACK_TOKEN (or pass Authorization: Bearer in HTTP/Worker mode)."
                    .to_string(),
            )
        })
    }

    /// Execute a Slack Web API `GET` method with query parameters.
    pub async fn get(&self, method: &str, params: &[(&str, String)]) -> Result<Value, AppError> {
        let base = format!("{}/{}", self.config.api_base_url, method);
        let mut url = Url::parse(&base)
            .map_err(|e| AppError::Config(format!("Invalid Slack API URL '{base}': {e}")))?;
        {
            let mut pairs = url.query_pairs_mut();
            for (k, v) in params {
                if !v.is_empty() {
                    pairs.append_pair(k, v);
                }
            }
        }
        self.send_with_retry(method, "GET", url.to_string(), None)
            .await
    }

    /// Execute a Slack Web API `POST` method with a JSON body.
    pub async fn post_json(&self, method: &str, body: &Value) -> Result<Value, AppError> {
        let url = format!("{}/{}", self.config.api_base_url, method);
        let payload = serde_json::to_vec(body)
            .map_err(|e| AppError::Internal(format!("Failed to serialize request body: {e}")))?;
        self.send_with_retry(method, "POST", url, Some(payload))
            .await
    }

    async fn send_with_retry(
        &self,
        slack_method: &str,
        http_method: &str,
        url: String,
        body: Option<Vec<u8>>,
    ) -> Result<Value, AppError> {
        let token = self.token()?.to_string();

        for attempt in 0..=MAX_RATE_LIMIT_RETRIES {
            let mut headers = vec![
                ("Authorization".to_string(), format!("Bearer {token}")),
                ("Accept".to_string(), "application/json".to_string()),
            ];
            if body.is_some() {
                headers.push((
                    "Content-Type".to_string(),
                    "application/json; charset=utf-8".to_string(),
                ));
            }

            let req = HttpRequest {
                method: http_method.to_string(),
                url: url.clone(),
                headers,
                body: body.clone(),
            };

            debug!(method = slack_method, attempt, "Calling Slack Web API");
            let resp = self.backend.send(req).await.map_err(|e| AppError::Http {
                status_code: 0,
                message: redact(&e),
            })?;

            if resp.status == 429 && attempt < MAX_RATE_LIMIT_RETRIES {
                let wait_secs = resp
                    .header("retry-after")
                    .and_then(|v| v.trim().parse::<u64>().ok())
                    .unwrap_or(1)
                    .min(MAX_RETRY_AFTER_SECS);
                warn!(
                    method = slack_method,
                    attempt, wait_secs, "Slack API returned HTTP 429; backing off before retry"
                );
                sleep_secs(wait_secs).await;
                continue;
            }

            if !(200..300).contains(&resp.status) {
                let snippet = String::from_utf8_lossy(&resp.body);
                let snippet: String = snippet.chars().take(300).collect();
                return Err(AppError::Http {
                    status_code: resp.status,
                    message: redact(&format!(
                        "Slack API {slack_method} returned HTTP {}: {}",
                        resp.status, snippet
                    )),
                });
            }

            let value: Value = serde_json::from_slice(&resp.body).map_err(|e| AppError::Http {
                status_code: resp.status,
                message: redact(&format!(
                    "Failed to parse JSON from Slack API {slack_method}: {e}"
                )),
            })?;

            if value.get("ok").and_then(Value::as_bool) == Some(false) {
                let error = value
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown_error")
                    .to_string();
                let needed = value
                    .get("needed")
                    .and_then(Value::as_str)
                    .map(ToString::to_string);
                let provided = value
                    .get("provided")
                    .and_then(Value::as_str)
                    .map(ToString::to_string);
                return Err(AppError::SlackApi {
                    method: slack_method.to_string(),
                    error,
                    needed,
                    provided,
                });
            }

            return Ok(value);
        }

        Err(AppError::Http {
            status_code: 429,
            message: format!(
                "Slack API {slack_method} rate-limited after {MAX_RATE_LIMIT_RETRIES} retries"
            ),
        })
    }

    /// Paginate a cursor-based Slack GET endpoint, collecting items from `array_field`.
    /// Stops when `next_cursor` is empty or `max_pages` is reached.
    pub async fn paginate_get(
        &self,
        method: &str,
        base_params: &[(&str, String)],
        array_field: &str,
        max_pages: usize,
    ) -> Result<(Vec<Value>, Option<String>), AppError> {
        let mut all_items = Vec::new();
        let mut cursor = String::new();
        let mut last_next_cursor = None;

        for _ in 0..max_pages.max(1) {
            let mut params = base_params.to_vec();
            if !cursor.is_empty() {
                params.push(("cursor", cursor.clone()));
            }

            let resp = self.get(method, &params).await?;
            if let Some(arr) = resp.get(array_field).and_then(Value::as_array) {
                all_items.extend(arr.iter().cloned());
            }

            let next = resp
                .get("response_metadata")
                .and_then(|m| m.get("next_cursor"))
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");

            if next.is_empty() {
                last_next_cursor = None;
                break;
            }
            last_next_cursor = Some(next.to_string());
            cursor = next.to_string();
        }

        Ok((all_items, last_next_cursor))
    }
}

#[cfg(feature = "native")]
async fn sleep_secs(secs: u64) {
    if secs > 0 {
        tokio::time::sleep(Duration::from_secs(secs)).await;
    }
}

#[cfg(not(feature = "native"))]
async fn sleep_secs(_secs: u64) {
    // In WASM / Cloudflare Workers, avoid blocking the isolate; immediate retry or
    // caller-driven retry keeps the crate free of native timer dependencies.
}
