//! Configuration parsing for CLI, environment variables, and Cloudflare Workers.

use std::collections::BTreeSet;
use std::time::Duration;

#[cfg(feature = "native")]
use clap::{Parser, ValueEnum};

#[cfg(feature = "native")]
use crate::error::AppError;

/// Default Slack Web API base URL.
pub const DEFAULT_SLACK_API_BASE_URL: &str = "https://slack.com/api";
/// Default metadata cache TTL in seconds.
pub const DEFAULT_CACHE_TTL_SECS: u64 = 300;

/// Transport mode for the native binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "native", derive(ValueEnum))]
pub enum TransportMode {
    /// Standard input/output JSON-RPC transport.
    #[default]
    Stdio,
    /// Streamable HTTP MCP transport over Axum.
    Http,
}

/// CLI arguments for `slack-mcp` (drop-in compatible with `slack-mcp-server`).
#[cfg(feature = "native")]
#[derive(Debug, Clone, Parser)]
#[command(
    name = "slack-mcp",
    version,
    about = "Pure-Rust + WASM Model Context Protocol (MCP) server for Slack"
)]
pub struct CliArgs {
    /// Transport mode (`stdio` or `http`).
    #[arg(long, short = 't', env = "MCP_TRANSPORT", value_enum)]
    pub transport: Option<TransportMode>,

    /// Shorthand for `--transport stdio`.
    #[arg(long, conflicts_with = "http")]
    pub stdio: bool,

    /// Shorthand for `--transport http`.
    #[arg(long, conflicts_with = "stdio")]
    pub http: bool,

    /// Bind host for HTTP transport.
    #[arg(long, env = "MCP_HTTP_BIND_HOST")]
    pub host: Option<String>,

    /// Bind port for HTTP transport.
    #[arg(long, env = "MCP_HTTP_PORT")]
    pub port: Option<u16>,

    /// Comma-separated list of enabled MCP tool names (empty = all tools).
    #[arg(long = "enabled-tools", env = "SLACK_MCP_ENABLED_TOOLS")]
    pub enabled_tools: Option<String>,

    /// Enable write/mutating Slack tools (also controlled by `SLACK_MCP_ADD_MESSAGE_TOOL`).
    #[arg(long = "allow-writes")]
    pub allow_writes: bool,

    /// Optional comma-separated allowlist of channel IDs or #names for write tools.
    #[arg(long = "allowed-channels", env = "SLACK_MCP_ALLOWED_CHANNELS")]
    pub allowed_channels: Option<String>,

    /// Optional outbound HTTP/HTTPS/SOCKS proxy URL.
    #[arg(long, env = "HTTPS_PROXY")]
    pub proxy: Option<String>,
}

/// Runtime configuration shared across native and WASM targets.
#[derive(Debug, Clone)]
pub struct AppConfig {
    /// Slack OAuth token (`xoxp-...` user token, `xoxb-...` bot token, or `SLACK_TOKEN`).
    pub slack_token: Option<String>,
    /// Slack API base URL (default `https://slack.com/api`).
    pub api_base_url: String,
    /// Transport mode (native only).
    pub transport: TransportMode,
    /// HTTP bind host.
    pub http_bind_host: String,
    /// HTTP bind port.
    pub http_port: u16,
    /// Optional static Bearer token for authenticating MCP HTTP clients.
    pub http_bearer_token: Option<String>,
    /// Whether mutating tools are allowed.
    pub allow_writes: bool,
    /// Optional allowlist of channel IDs or `#names` permitted for write tools.
    pub allowed_channels: Option<BTreeSet<String>>,
    /// Optional allowlist of enabled MCP tool names (`None` = all tools enabled).
    pub enabled_tools: Option<BTreeSet<String>>,
    /// TTL for in-memory channel/user/team cache.
    pub cache_ttl: Duration,
    /// Optional outbound proxy URL.
    pub proxy_url: Option<String>,
}

impl AppConfig {
    /// Build configuration from environment variables and CLI arguments (native).
    #[cfg(feature = "native")]
    pub fn from_env_and_args(args: &CliArgs) -> Result<Self, AppError> {
        let pairs: Vec<(String, String)> = std::env::vars().collect();
        Self::from_pairs(&pairs, Some(args))
    }

    /// Build configuration from key-value pairs (used in tests and native startup).
    #[cfg(feature = "native")]
    pub fn from_pairs(
        pairs: &[(String, String)],
        args: Option<&CliArgs>,
    ) -> Result<Self, AppError> {
        let get = |key: &str| -> Option<String> {
            pairs
                .iter()
                .rev()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };

        let slack_token = get("SLACK_MCP_XOXP_TOKEN")
            .or_else(|| get("SLACK_MCP_XOXB_TOKEN"))
            .or_else(|| get("SLACK_TOKEN"));

        let api_base_url = get("SLACK_API_BASE_URL")
            .unwrap_or_else(|| DEFAULT_SLACK_API_BASE_URL.to_string())
            .trim_end_matches('/')
            .to_string();

        let transport = if args.is_some_and(|a| a.http) {
            TransportMode::Http
        } else if args.is_some_and(|a| a.stdio) {
            TransportMode::Stdio
        } else if let Some(t) = args.and_then(|a| a.transport) {
            t
        } else if let Some(raw) = get("MCP_TRANSPORT") {
            match raw.to_ascii_lowercase().as_str() {
                "http" | "streamable-http" => TransportMode::Http,
                "stdio" => TransportMode::Stdio,
                other => {
                    return Err(AppError::Config(format!(
                        "Invalid MCP_TRANSPORT '{other}': expected 'stdio' or 'http'"
                    )));
                }
            }
        } else {
            TransportMode::Stdio
        };

        let http_bind_host = args
            .and_then(|a| a.host.clone())
            .or_else(|| get("MCP_HTTP_BIND_HOST"))
            .unwrap_or_else(|| "127.0.0.1".to_string());

        let http_port = if let Some(p) = args.and_then(|a| a.port) {
            p
        } else if let Some(raw) = get("MCP_HTTP_PORT") {
            raw.parse::<u16>().map_err(|_| {
                AppError::Config(format!("Invalid MCP_HTTP_PORT '{raw}': expected u16"))
            })?
        } else {
            3000
        };

        let http_bearer_token = get("MCP_HTTP_BEARER_TOKEN").or_else(|| get("MCP_TOKEN"));

        // Write guard: SLACK_MCP_ADD_MESSAGE_TOOL supports "true", "1", or comma-separated channel IDs (matching korotovsky/slack-mcp-server)
        let add_msg_env = get("SLACK_MCP_ADD_MESSAGE_TOOL");
        let (env_allow_writes, env_channels_from_flag) =
            parse_add_message_tool_env(add_msg_env.as_deref());
        let allow_writes = args.is_some_and(|a| a.allow_writes) || env_allow_writes;

        let allowed_channels_raw = args
            .and_then(|a| a.allowed_channels.clone())
            .or_else(|| get("SLACK_MCP_ALLOWED_CHANNELS"));
        let allowed_channels = match (allowed_channels_raw, env_channels_from_flag) {
            (Some(raw), _) => parse_csv_set(&raw),
            (None, Some(set)) => Some(set),
            (None, None) => None,
        };

        let enabled_tools_raw = args
            .and_then(|a| a.enabled_tools.clone())
            .or_else(|| get("SLACK_MCP_ENABLED_TOOLS"));
        let enabled_tools = enabled_tools_raw.as_deref().and_then(parse_csv_set);

        let cache_ttl_secs = get("SLACK_MCP_CACHE_TTL_SECS")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(DEFAULT_CACHE_TTL_SECS);

        let proxy_url = args
            .and_then(|a| a.proxy.clone())
            .or_else(|| get("HTTPS_PROXY"))
            .or_else(|| get("HTTP_PROXY"));

        Ok(Self {
            slack_token,
            api_base_url,
            transport,
            http_bind_host,
            http_port,
            http_bearer_token,
            allow_writes,
            allowed_channels,
            enabled_tools,
            cache_ttl: Duration::from_secs(cache_ttl_secs),
            proxy_url,
        })
    }

    /// Build configuration from Cloudflare Worker environment bindings and optional per-request Bearer token.
    #[allow(clippy::too_many_arguments)]
    pub fn from_worker_env(
        xoxp_token: Option<String>,
        xoxb_token: Option<String>,
        slack_token: Option<String>,
        request_bearer: Option<String>,
        api_base_url: Option<String>,
        add_message_tool: Option<String>,
        allowed_channels: Option<String>,
        enabled_tools: Option<String>,
    ) -> Self {
        let token = request_bearer
            .or(xoxp_token)
            .or(xoxb_token)
            .or(slack_token)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let base = api_base_url
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_SLACK_API_BASE_URL.to_string());

        let (allow_writes, channels_from_flag) =
            parse_add_message_tool_env(add_message_tool.as_deref());
        let allowed_channels = match (
            allowed_channels.as_deref().and_then(parse_csv_set),
            channels_from_flag,
        ) {
            (Some(set), _) => Some(set),
            (None, Some(set)) => Some(set),
            (None, None) => None,
        };

        let enabled_tools = enabled_tools.as_deref().and_then(parse_csv_set);

        Self {
            slack_token: token,
            api_base_url: base,
            transport: TransportMode::Http,
            http_bind_host: "0.0.0.0".to_string(),
            http_port: 3000,
            http_bearer_token: None,
            allow_writes,
            allowed_channels,
            enabled_tools,
            cache_ttl: Duration::from_secs(DEFAULT_CACHE_TTL_SECS),
            proxy_url: None,
        }
    }

    /// Returns `true` if `tool_name` is allowed by the configured `--enabled-tools` filter.
    pub fn is_tool_enabled(&self, tool_name: &str) -> bool {
        match &self.enabled_tools {
            None => true,
            Some(set) => set.contains(tool_name),
        }
    }

    /// Return a cloned config with a per-request Slack token override.
    pub fn with_slack_token(&self, token: String) -> Self {
        let mut cloned = self.clone();
        cloned.slack_token = Some(token);
        cloned
    }
}

fn parse_csv_set(raw: &str) -> Option<BTreeSet<String>> {
    let set: BTreeSet<String> = raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect();
    if set.is_empty() { None } else { Some(set) }
}

/// Parses `SLACK_MCP_ADD_MESSAGE_TOOL`:
/// - `false` / `0` / empty / unset -> `(false, None)`
/// - `true` / `1` -> `(true, None)`
/// - comma-separated channel IDs/names -> `(true, Some(set))`
fn parse_add_message_tool_env(raw: Option<&str>) -> (bool, Option<BTreeSet<String>>) {
    let Some(val) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return (false, None);
    };
    match val.to_ascii_lowercase().as_str() {
        "false" | "0" | "no" | "off" => (false, None),
        "true" | "1" | "yes" | "on" => (true, None),
        _ => match parse_csv_set(val) {
            Some(set) => (true, Some(set)),
            None => (false, None),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_add_message_tool_variants() {
        assert_eq!(parse_add_message_tool_env(None), (false, None));
        assert_eq!(parse_add_message_tool_env(Some("false")), (false, None));
        assert_eq!(parse_add_message_tool_env(Some("true")), (true, None));
        let (allowed, set) = parse_add_message_tool_env(Some("C123,#general"));
        assert!(allowed);
        let set = set.unwrap();
        assert!(set.contains("C123"));
        assert!(set.contains("#general"));
    }
}
