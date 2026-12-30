//! Structured application errors with automatic token/secret redaction.

#[cfg(feature = "native")]
use rmcp::model::{CallToolResult, Content};
#[cfg(feature = "native")]
use serde_json::Value;
use thiserror::Error;

use crate::security::redaction::redact;

/// Unified error type for `slack-mcp`.
#[derive(Debug, Error)]
pub enum AppError {
    /// Missing or invalid configuration.
    #[error("Configuration error: {0}")]
    Config(String),

    /// Input parameter validation error.
    #[error("Validation error: {0}")]
    Validation(String),

    /// Tool is disabled by `--enabled-tools` / `SLACK_MCP_ENABLED_TOOLS`.
    #[error("Tool disabled: {0}")]
    ToolDisabled(String),

    /// Write operation blocked by write-guard or channel allowlist.
    #[error("Write operation denied: {0}")]
    WriteDenied(String),

    /// Slack Web API returned `ok: false`.
    #[error("Slack API error ({method}): {error}")]
    SlackApi {
        /// Slack API method name (e.g. `conversations.history`).
        method: String,
        /// Slack error code (e.g. `channel_not_found`, `missing_scope`).
        error: String,
        /// Optional required OAuth scope returned by Slack.
        needed: Option<String>,
        /// Optional currently granted scopes returned by Slack.
        provided: Option<String>,
    },

    /// HTTP transport or non-2xx HTTP status error.
    #[error("HTTP error ({status_code}): {message}")]
    Http {
        /// HTTP status code (0 for transport/network failures).
        status_code: u16,
        /// Human-readable error message.
        message: String,
    },

    /// Requested channel, user, or resource was not found.
    #[error("Not found: {0}")]
    NotFound(String),

    /// Internal server error.
    #[error("Internal error: {0}")]
    Internal(String),
}

impl AppError {
    /// Stable machine-readable error code.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Config(_) => "config_error",
            Self::Validation(_) => "validation_error",
            Self::ToolDisabled(_) => "tool_disabled",
            Self::WriteDenied(_) => "write_denied",
            Self::SlackApi { .. } => "slack_api_error",
            Self::Http { .. } => "http_error",
            Self::NotFound(_) => "not_found",
            Self::Internal(_) => "internal_error",
        }
    }

    /// Detailed, secret-redacted error message safe for logs and MCP responses.
    pub fn redacted_message(&self) -> String {
        let raw = match self {
            Self::SlackApi {
                method,
                error,
                needed,
                provided,
            } => {
                let mut msg = format!("Slack API error ({method}): {error}");
                if let Some(n) = needed {
                    msg.push_str(&format!(" [needed: {n}]"));
                }
                if let Some(p) = provided {
                    msg.push_str(&format!(" [provided: {p}]"));
                }
                msg
            }
            other => other.to_string(),
        };
        redact(&raw)
    }

    /// Convert an error into a safe MCP tool error result.
    #[cfg(feature = "native")]
    pub fn to_tool_result(&self) -> CallToolResult {
        CallToolResult::error(vec![Content::text(self.redacted_message())])
    }
}

/// Convert a JSON value into a successful MCP tool result with pretty text + `structured_content`.
#[cfg(feature = "native")]
pub fn json_tool_result(value: &Value) -> CallToolResult {
    let text = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".to_string());
    let mut result = CallToolResult::success(vec![Content::text(text)]);
    result.structured_content = Some(value.clone());
    result
}
