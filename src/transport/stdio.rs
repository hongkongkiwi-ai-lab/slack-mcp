//! Native `stdio` JSON-RPC MCP transport.

use std::sync::Arc;

use rmcp::ServiceExt;
use tracing::info;

use crate::config::AppConfig;
use crate::error::AppError;
use crate::mcp::server::SlackMcpServer;

/// Start the MCP server on `stdin`/`stdout`.
pub async fn start_stdio(config: Arc<AppConfig>) -> Result<(), AppError> {
    let server = SlackMcpServer::new(config)?;
    info!("slack-mcp starting over stdio");
    let service = server
        .serve(rmcp::transport::stdio())
        .await
        .map_err(|e| AppError::Internal(format!("Failed to start stdio MCP server: {e}")))?;
    service
        .waiting()
        .await
        .map_err(|e| AppError::Internal(format!("Stdio MCP server stopped with error: {e}")))?;
    Ok(())
}
