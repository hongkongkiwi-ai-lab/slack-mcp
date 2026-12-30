//! HTTP Bearer authentication middleware for native Streamable HTTP mode.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::http::header::AUTHORIZATION;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

/// Constant-time byte comparison to prevent timing side-channels on bearer tokens.
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Shared HTTP auth state.
#[derive(Clone)]
pub struct HttpAuthState {
    /// Optional static bearer token required on `/mcp`.
    pub bearer_token: Option<String>,
}

/// Axum middleware enforcing `Authorization: Bearer <token>` when `MCP_HTTP_BEARER_TOKEN` is set.
pub async fn http_auth_middleware(
    State(state): State<Arc<HttpAuthState>>,
    request: Request,
    next: Next,
) -> Response {
    let Some(expected) = &state.bearer_token else {
        return next.run(request).await;
    };

    let provided = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| {
            s.strip_prefix("Bearer ")
                .or_else(|| s.strip_prefix("bearer "))
        });

    match provided {
        Some(token) if ct_eq(token.as_bytes(), expected.as_bytes()) => next.run(request).await,
        _ => (
            StatusCode::UNAUTHORIZED,
            "Unauthorized: missing or invalid Bearer token",
        )
            .into_response(),
    }
}
