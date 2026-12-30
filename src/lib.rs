//! Pure-Rust + WASM Model Context Protocol (MCP) server for Slack.
//!
//! Supports `stdio` and Streamable HTTP transports on native platforms, plus
//! `wasm32-unknown-unknown` for Cloudflare Workers.

pub mod config;
pub mod error;
pub mod http_backend;
pub mod mcp;
pub mod security;
pub mod slack;
#[cfg(feature = "native")]
pub mod transport;
