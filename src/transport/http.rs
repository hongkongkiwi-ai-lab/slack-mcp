//! Native Streamable HTTP MCP transport over Axum.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::get;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use serde_json::json;
use tokio::net::TcpListener;
use tracing::info;

use crate::config::AppConfig;
use crate::error::AppError;
use crate::mcp::server::SlackMcpServer;
use crate::security::auth::{HttpAuthState, http_auth_middleware};

const MAX_HTTP_BODY_BYTES: usize = 2 * 1024 * 1024;

/// Build the Axum router exposing `/health` and `/mcp`.
pub fn build_http_router(config: Arc<AppConfig>) -> Result<Router, AppError> {
    // Validate config / client upfront
    let _ = SlackMcpServer::new(Arc::clone(&config))?;

    let auth_state = Arc::new(HttpAuthState {
        bearer_token: config.http_bearer_token.clone(),
    });

    let server_config = Arc::clone(&config);
    let mcp_service = StreamableHttpService::new(
        move || {
            SlackMcpServer::new(Arc::clone(&server_config))
                .map_err(|e| std::io::Error::other(e.redacted_message()))
        },
        LocalSessionManager::default().into(),
        StreamableHttpServerConfig::default(),
    );

    let mcp_router =
        Router::new()
            .nest_service("/mcp", mcp_service)
            .layer(middleware::from_fn_with_state(
                auth_state,
                http_auth_middleware,
            ));

    let app = Router::new()
        .route(
            "/health",
            get(|| async {
                axum::Json(json!({
                    "status": "ok",
                    "server": "slack-mcp",
                    "version": env!("CARGO_PKG_VERSION"),
                }))
            }),
        )
        .merge(mcp_router)
        .layer(DefaultBodyLimit::max(MAX_HTTP_BODY_BYTES));

    Ok(app)
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sigterm) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sigterm.recv().await;
        } else {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => { info!("Received Ctrl+C, shutting down slack-mcp HTTP server"); }
        _ = terminate => { info!("Received SIGTERM, shutting down slack-mcp HTTP server"); }
    }
}

/// Bind and serve the Streamable HTTP MCP server.
pub async fn start_http(config: Arc<AppConfig>) -> Result<(), AppError> {
    let addr = format!("{}:{}", config.http_bind_host, config.http_port);
    let listener = TcpListener::bind(&addr)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to bind {addr}: {e}")))?;

    let app = build_http_router(Arc::clone(&config))?;
    info!(
        host = %config.http_bind_host,
        port = config.http_port,
        "slack-mcp HTTP server listening on /mcp"
    );

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    .map_err(|e| AppError::Internal(format!("HTTP server error: {e}")))?;

    Ok(())
}
