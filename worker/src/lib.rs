//! Pure-WASM Cloudflare Worker exposing `slack-mcp` over stateless Streamable HTTP.

use std::sync::Arc;

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use slack_mcp::config::AppConfig;
use slack_mcp::error::AppError;
use slack_mcp::http_backend::{HttpBackend, HttpRequest, HttpResponse};
use slack_mcp::mcp::params::*;
use slack_mcp::security::guard::{is_write_tool, require_tool_enabled};
use slack_mcp::slack::service::SlackService;
use worker::{Context, Env, Fetch, Headers, Method, Request, RequestInit, Response, Result};

const SERVER_NAME: &str = "slack-mcp";
const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
const DEFAULT_PROTOCOL_VERSION: &str = "2025-06-18";

#[derive(Clone, Default)]
struct WorkerHttpBackend;

#[async_trait]
impl HttpBackend for WorkerHttpBackend {
    async fn send(&self, request: HttpRequest) -> std::result::Result<HttpResponse, String> {
        let (sender, receiver) = futures::channel::oneshot::channel();
        wasm_bindgen_futures::spawn_local(async move {
            let result = Self::send_inner(request).await;
            let _ = sender.send(result);
        });
        receiver
            .await
            .map_err(|_| "Worker HTTP fetch task was cancelled".to_string())?
    }
}

impl WorkerHttpBackend {
    async fn send_inner(request: HttpRequest) -> std::result::Result<HttpResponse, String> {
        let worker_method = match request.method.as_str() {
            "GET" => Method::Get,
            "POST" => Method::Post,
            "PUT" => Method::Put,
            "PATCH" => Method::Patch,
            "DELETE" => Method::Delete,
            "HEAD" => Method::Head,
            other => return Err(format!("Unsupported HTTP method: {other}")),
        };

        let headers = Headers::new();
        headers
            .set("User-Agent", concat!("slack-mcp-worker/", env!("CARGO_PKG_VERSION")))
            .map_err(|e| format!("Failed to set User-Agent: {e}"))?;
        for (name, value) in &request.headers {
            headers
                .set(name, value)
                .map_err(|e| format!("Failed to set header {name}: {e}"))?;
        }

        let mut init = RequestInit::new();
        init.with_method(worker_method).with_headers(headers);
        if let Some(payload) = request.body {
            let js_array = worker::js_sys::Uint8Array::from(payload.as_slice());
            init.with_body(Some(js_array.into()));
        }

        let worker_req = Request::new_with_init(&request.url, &init)
            .map_err(|e| format!("Failed to build Worker request: {e}"))?;
        let mut response = Fetch::Request(worker_req)
            .send()
            .await
            .map_err(|e| format!("Worker fetch failed for {}: {e}", request.url))?;

        let status = response.status_code();
        let resp_headers: Vec<(String, String)> = response.headers().entries().collect();
        let body = response
            .bytes()
            .await
            .map_err(|e| format!("Failed to read Worker response body: {e}"))?;

        Ok(HttpResponse {
            status,
            headers: resp_headers,
            body,
        })
    }
}

fn env_var(env: &Env, key: &str) -> Option<String> {
    env.var(key)
        .ok()
        .map(|v| v.to_string().trim().to_string())
        .filter(|v| !v.is_empty())
}

fn build_service(env: &Env, request_bearer: Option<String>) -> SlackService {
    let config = Arc::new(AppConfig::from_worker_env(
        env_var(env, "SLACK_MCP_XOXP_TOKEN"),
        env_var(env, "SLACK_MCP_XOXB_TOKEN"),
        env_var(env, "SLACK_TOKEN"),
        request_bearer,
        env_var(env, "SLACK_API_BASE_URL"),
        env_var(env, "SLACK_MCP_ADD_MESSAGE_TOOL"),
        env_var(env, "SLACK_MCP_ALLOWED_CHANNELS"),
        env_var(env, "SLACK_MCP_ENABLED_TOOLS"),
    ));
    SlackService::with_backend(config, Arc::new(WorkerHttpBackend))
}

fn schema<T: JsonSchema>() -> Value {
    serde_json::to_value(schemars::schema_for!(T)).unwrap_or_else(|_| json!({"type": "object"}))
}

fn tool_def(name: &str, description: &str, input_schema: Value) -> Value {
    let read_only = !is_write_tool(name);
    json!({
        "name": name,
        "description": description,
        "inputSchema": input_schema,
        "annotations": {
            "readOnlyHint": read_only,
            "destructiveHint": false,
            "idempotentHint": read_only,
            "openWorldHint": true
        }
    })
}

fn all_tools_list(config: &AppConfig) -> Vec<Value> {
    let all = vec![
        tool_def("channels_list", "List Slack channels (public, private, mpim, im) with optional filtering, pagination cursor, and unread counts.", schema::<ChannelsListParams>()),
        tool_def("conversations_history", "Fetch recent messages from a Slack channel or DM (accepts channel ID, #channel-name, or @username).", schema::<ConversationsHistoryParams>()),
        tool_def("conversations_replies", "Fetch replies in a Slack message thread by channel and parent thread_ts.", schema::<ConversationsRepliesParams>()),
        tool_def("conversations_search_messages", "Search messages across the Slack workspace with optional channel/user filters, sorting, and pagination.", schema::<ConversationsSearchMessagesParams>()),
        tool_def("conversations_unreads", "List Slack channels and DMs with unread messages, counts, and recent previews.", schema::<ConversationsUnreadsParams>()),
        tool_def("conversations_add_message", "Post a message or thread reply to a Slack channel or DM (write-guarded).", schema::<ConversationsAddMessageParams>()),
        tool_def("users_search", "Search or resolve Slack workspace users by username, display name, real name, email, or user ID.", schema::<UsersSearchParams>()),
        tool_def("usergroups_list", "List Slack user groups (@handles) in the workspace.", schema::<UsergroupsListParams>()),
        tool_def("usergroups_me", "List Slack user groups that the authenticated user belongs to.", schema::<UsergroupsMeParams>()),
        tool_def("auth_test", "Verify Slack authentication and return user, team, and workspace URL.", schema::<EmptyParams>()),
        tool_def("workspace_info", "Get Slack workspace/team metadata combined with authenticated identity info.", schema::<EmptyParams>()),
        tool_def("conversations_info", "Get detailed metadata for a Slack channel or DM.", schema::<ConversationsInfoParams>()),
        tool_def("pins_list", "List pinned items in a Slack channel.", schema::<PinsListParams>()),
        tool_def("files_list", "List files shared in the Slack workspace.", schema::<FilesListParams>()),
        tool_def("reactions_get", "Get emoji reactions on a specific Slack message.", schema::<ReactionsGetParams>()),
        tool_def("reactions_add", "Add an emoji reaction to a Slack message (write-guarded).", schema::<ReactionMutateParams>()),
        tool_def("reactions_remove", "Remove an emoji reaction from a Slack message (write-guarded).", schema::<ReactionMutateParams>()),
        tool_def("conversations_mark", "Mark a Slack channel or DM as read up to a given timestamp (write-guarded).", schema::<ConversationsMarkParams>()),
    ];

    all.into_iter()
        .filter(|t| {
            t.get("name")
                .and_then(Value::as_str)
                .is_some_and(|n| config.is_tool_enabled(n))
        })
        .collect()
}

fn parse_args<T: serde::de::DeserializeOwned + Default>(args: Value) -> std::result::Result<T, AppError> {
    if args.is_null() {
        return Ok(T::default());
    }
    serde_json::from_value(args).map_err(|e| AppError::Validation(format!("Invalid arguments: {e}")))
}

async fn dispatch_tool(service: &SlackService, name: &str, args: Value) -> std::result::Result<Value, AppError> {
    require_tool_enabled(service.config(), name)?;
    match name {
        "channels_list" => service.channels_list(parse_args(args)?).await,
        "conversations_history" => service.conversations_history(parse_args(args)?).await,
        "conversations_replies" => service.conversations_replies(parse_args(args)?).await,
        "conversations_search_messages" => service.conversations_search_messages(parse_args(args)?).await,
        "conversations_unreads" => service.conversations_unreads(parse_args(args)?).await,
        "conversations_add_message" => service.conversations_add_message(parse_args(args)?).await,
        "users_search" => service.users_search(parse_args(args)?).await,
        "usergroups_list" => service.usergroups_list(parse_args(args)?).await,
        "usergroups_me" => service.usergroups_me(parse_args(args)?).await,
        "auth_test" => {
            let info = service.auth_test().await?;
            serde_json::to_value(info).map_err(|e| AppError::Internal(e.to_string()))
        }
        "workspace_info" => service.workspace_info().await,
        "conversations_info" => service.conversations_info(parse_args(args)?).await,
        "pins_list" => service.pins_list(parse_args(args)?).await,
        "files_list" => service.files_list(parse_args(args)?).await,
        "reactions_get" => service.reactions_get(parse_args(args)?).await,
        "reactions_add" => service.reactions_add(parse_args(args)?).await,
        "reactions_remove" => service.reactions_remove(parse_args(args)?).await,
        "conversations_mark" => service.conversations_mark(parse_args(args)?).await,
        other => Err(AppError::NotFound(format!("Unknown tool: {other}"))),
    }
}

#[derive(Deserialize)]
struct JsonRpcRequest {
    #[allow(dead_code)]
    jsonrpc: Option<String>,
    #[serde(default)]
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Option<Value>,
}

#[derive(Serialize)]
struct JsonRpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<Value>,
}

fn rpc_ok(id: Value, result: Value) -> JsonRpcResponse {
    JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: Some(result),
        error: None,
    }
}

fn rpc_err(id: Value, code: i32, message: impl Into<String>) -> JsonRpcResponse {
    JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: None,
        error: Some(json!({ "code": code, "message": message.into() })),
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[worker::event(fetch)]
pub async fn main(mut req: Request, env: Env, _ctx: Context) -> Result<Response> {
    let path = req.path();
    if req.method() == Method::Get && path == "/health" {
        return Response::from_json(&json!({
            "status": "ok",
            "server": SERVER_NAME,
            "version": SERVER_VERSION,
            "runtime": "cloudflare-workers-wasm"
        }));
    }

    if path != "/mcp" {
        return Response::error("Not Found", 404);
    }

    if req.method() == Method::Options {
        let headers = Headers::new();
        let _ = headers.set("access-control-allow-origin", "*");
        let _ = headers.set("access-control-allow-methods", "POST, OPTIONS");
        let _ = headers.set("access-control-allow-headers", "content-type, authorization");
        return Ok(Response::empty()?.with_status(204).with_headers(headers));
    }

    if req.method() != Method::Post {
        return Response::error("Method Not Allowed", 405);
    }

    let auth_header = req.headers().get("authorization").ok().flatten();
    let bearer = auth_header.as_deref().and_then(|s| {
        s.strip_prefix("Bearer ")
            .or_else(|| s.strip_prefix("bearer "))
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(ToString::to_string)
    });

    // Optional static Worker gate token (`MCP_TOKEN` / `MCP_HTTP_BEARER_TOKEN`)
    if let Some(expected) = env_var(&env, "MCP_TOKEN").or_else(|| env_var(&env, "MCP_HTTP_BEARER_TOKEN")) {
        let authorized = bearer
            .as_deref()
            .is_some_and(|tok| constant_time_eq(tok.as_bytes(), expected.as_bytes()));
        if !authorized {
            return Response::error("Unauthorized", 401);
        }
    }

    // Per-request Slack token override if caller passed a Slack xox* token directly
    let per_request_slack_token = bearer.filter(|t| {
        t.starts_with("xoxp-") || t.starts_with("xoxb-") || t.starts_with("xoxc-") || t.starts_with("xoxa-")
    });

    let body_text = req.text().await?;
    let rpc: JsonRpcRequest = match serde_json::from_str(&body_text) {
        Ok(r) => r,
        Err(e) => {
            return Response::from_json(&rpc_err(Value::Null, -32700, format!("Parse error: {e}")));
        }
    };

    // Notifications (no id) return 202 Accepted
    if rpc.method.starts_with("notifications/") && rpc.id.is_none() {
        return Ok(Response::empty()?.with_status(202));
    }

    let id = rpc.id.unwrap_or(Value::Null);
    let service = build_service(&env, per_request_slack_token);

    let response = match rpc.method.as_str() {
        "initialize" => {
            let requested_version = rpc
                .params
                .as_ref()
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_PROTOCOL_VERSION);
            rpc_ok(
                id,
                json!({
                    "protocolVersion": requested_version,
                    "capabilities": {
                        "tools": { "listChanged": false },
                        "resources": { "subscribe": false, "listChanged": false }
                    },
                    "serverInfo": {
                        "name": SERVER_NAME,
                        "version": SERVER_VERSION
                    }
                }),
            )
        }
        "ping" => rpc_ok(id, json!({})),
        "tools/list" => rpc_ok(id, json!({ "tools": all_tools_list(service.config()) })),
        "tools/call" => {
            let params = rpc.params.unwrap_or_else(|| json!({}));
            let tool_name = params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match dispatch_tool(&service, tool_name, args).await {
                Ok(data) => {
                    let text = serde_json::to_string_pretty(&data).unwrap_or_else(|_| "{}".to_string());
                    rpc_ok(
                        id,
                        json!({
                            "content": [{ "type": "text", "text": text }],
                            "structuredContent": data,
                            "isError": false
                        }),
                    )
                }
                Err(err) => rpc_ok(
                    id,
                    json!({
                        "content": [{ "type": "text", "text": err.redacted_message() }],
                        "isError": true
                    }),
                ),
            }
        }
        "resources/list" => {
            let team = service.team_slug().await;
            rpc_ok(
                id,
                json!({
                    "resources": [
                        {
                            "uri": format!("slack://{team}/channels"),
                            "name": "Workspace Channels",
                            "description": "All accessible Slack channels and DMs in the workspace",
                            "mimeType": "application/json"
                        },
                        {
                            "uri": format!("slack://{team}/users"),
                            "name": "Workspace Users",
                            "description": "All Slack users in the workspace",
                            "mimeType": "application/json"
                        }
                    ]
                }),
            )
        }
        "resources/templates/list" => rpc_ok(
            id,
            json!({
                "resourceTemplates": [
                    {
                        "uriTemplate": "slack://{team}/channels",
                        "name": "Slack Workspace Channels",
                        "mimeType": "application/json"
                    },
                    {
                        "uriTemplate": "slack://{team}/users",
                        "name": "Slack Workspace Users",
                        "mimeType": "application/json"
                    }
                ]
            }),
        ),
        "resources/read" => {
            let uri = rpc
                .params
                .as_ref()
                .and_then(|p| p.get("uri"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let tail = uri
                .strip_prefix("slack://")
                .and_then(|rest| rest.split_once('/'))
                .map(|(_, t)| t);
            let res = match tail {
                Some("channels") => service.resource_channels().await,
                Some("users") => service.resource_users().await,
                _ => Err(AppError::NotFound(format!("Unknown resource URI: {uri}"))),
            };
            match res {
                Ok(data) => {
                    let text = serde_json::to_string_pretty(&data).unwrap_or_else(|_| "{}".to_string());
                    rpc_ok(
                        id,
                        json!({
                            "contents": [{
                                "uri": uri,
                                "mimeType": "application/json",
                                "text": text
                            }]
                        }),
                    )
                }
                Err(err) => rpc_err(id, -32002, err.redacted_message()),
            }
        }
        other => rpc_err(id, -32601, format!("Method not found: {other}")),
    };

    Response::from_json(&response)
}
