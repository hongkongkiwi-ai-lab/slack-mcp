//! CLI entrypoint for `slack-mcp`.

use std::sync::Arc;

use clap::Parser;
use tracing::error;
use tracing_subscriber::EnvFilter;

use slack_mcp::config::{AppConfig, CliArgs, TransportMode};
use slack_mcp::transport::{http, stdio};

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();

    let args = CliArgs::parse();
    let config = match AppConfig::from_env_and_args(&args) {
        Ok(cfg) => Arc::new(cfg),
        Err(e) => {
            error!("{}", e.redacted_message());
            std::process::exit(1);
        }
    };

    let result = match config.transport {
        TransportMode::Stdio => stdio::start_stdio(config).await,
        TransportMode::Http => http::start_http(config).await,
    };

    if let Err(e) = result {
        error!("{}", e.redacted_message());
        std::process::exit(1);
    }
}
