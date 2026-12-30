//! Comprehensive integration tests for `slack-mcp` using a mocked `HttpBackend`.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde_json::{Value, json};
use slack_mcp::config::AppConfig;
use slack_mcp::error::AppError;
use slack_mcp::http_backend::{HttpBackend, HttpRequest, HttpResponse};
use slack_mcp::mcp::params::*;
use slack_mcp::mcp::server::SlackMcpServer;
use slack_mcp::security::guard::require_tool_enabled;
use slack_mcp::slack::service::SlackService;

type HandlerFn = Box<dyn Fn(&HttpRequest) -> HttpResponse + Send + Sync>;

struct MockHttpBackend {
    requests: Mutex<Vec<HttpRequest>>,
    responses: Mutex<VecDeque<HttpResponse>>,
    router: Option<HandlerFn>,
}

impl MockHttpBackend {
    fn from_router<F>(f: F) -> Arc<Self>
    where
        F: Fn(&HttpRequest) -> HttpResponse + Send + Sync + 'static,
    {
        Arc::new(Self {
            requests: Mutex::new(Vec::new()),
            responses: Mutex::new(VecDeque::new()),
            router: Some(Box::new(f)),
        })
    }

    fn from_queue(responses: Vec<HttpResponse>) -> Arc<Self> {
        Arc::new(Self {
            requests: Mutex::new(Vec::new()),
            responses: Mutex::new(responses.into()),
            router: None,
        })
    }

    fn recorded_requests(&self) -> Vec<HttpRequest> {
        self.requests.lock().unwrap().clone()
    }
}

#[async_trait]
impl HttpBackend for MockHttpBackend {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, String> {
        self.requests.lock().unwrap().push(request.clone());
        if let Some(resp) = self.responses.lock().unwrap().pop_front() {
            return Ok(resp);
        }
        if let Some(ref router) = self.router {
            return Ok(router(&request));
        }
        Err(format!("No mock response for {}", request.url))
    }
}

fn json_resp(status: u16, body: Value) -> HttpResponse {
    HttpResponse {
        status,
        headers: vec![("content-type".to_string(), "application/json".to_string())],
        body: serde_json::to_vec(&body).unwrap(),
    }
}

fn default_workspace_router() -> Arc<MockHttpBackend> {
    MockHttpBackend::from_router(|req| {
        let path = req
            .url
            .strip_prefix("https://slack.com/api/")
            .unwrap_or(&req.url);
        let method = path.split('?').next().unwrap_or(path);
        match method {
            "auth.test" => json_resp(
                200,
                json!({
                    "ok": true,
                    "url": "https://yokedapp.slack.com/",
                    "team": "Yoked App",
                    "user": "andy",
                    "team_id": "T0ADQG784MS",
                    "user_id": "U0A0GUCC5ME",
                    "is_enterprise_install": false
                }),
            ),
            "team.info" => json_resp(
                200,
                json!({
                    "ok": true,
                    "team": { "id": "T0ADQG784MS", "name": "Yoked App", "domain": "yokedapp" }
                }),
            ),
            "users.list" => json_resp(
                200,
                json!({
                    "ok": true,
                    "members": [
                        {
                            "id": "U0A0GUCC5ME",
                            "name": "andy",
                            "real_name": "Andy",
                            "deleted": false,
                            "is_bot": false,
                            "is_admin": true,
                            "tz": "Asia/Hong_Kong",
                            "profile": { "display_name": "andy", "real_name": "Andy", "email": "andy@yokedapp.com" }
                        },
                        {
                            "id": "U0BOT123456",
                            "name": "yokedbot",
                            "real_name": "Yoked Bot",
                            "deleted": false,
                            "is_bot": true,
                            "profile": { "display_name": "yokedbot" }
                        }
                    ],
                    "response_metadata": { "next_cursor": "" }
                }),
            ),
            "conversations.list" | "users.conversations" => json_resp(
                200,
                json!({
                    "ok": true,
                    "channels": [
                        {
                            "id": "C001GENERAL",
                            "name": "general",
                            "is_channel": true,
                            "is_private": false,
                            "is_im": false,
                            "is_mpim": false,
                            "is_archived": false,
                            "is_member": true,
                            "num_members": 5,
                            "topic": { "value": "Company announcements" },
                            "purpose": { "value": "General chat" }
                        },
                        {
                            "id": "D001DMANDY1",
                            "name": "",
                            "is_im": true,
                            "user": "U0A0GUCC5ME",
                            "is_archived": false
                        }
                    ],
                    "response_metadata": { "next_cursor": "" }
                }),
            ),
            "conversations.info" => json_resp(
                200,
                json!({
                    "ok": true,
                    "channel": {
                        "id": "C001GENERAL",
                        "name": "general",
                        "is_channel": true,
                        "is_member": true,
                        "num_members": 5,
                        "unread_count": 2,
                        "unread_count_display": 2,
                        "last_read": "1700000000.000100"
                    }
                }),
            ),
            "conversations.history" => json_resp(
                200,
                json!({
                    "ok": true,
                    "messages": [
                        { "ts": "1700000002.000200", "user": "U0A0GUCC5ME", "text": "Hello world!", "reply_count": 1 },
                        { "ts": "1700000001.000100", "user": "U0BOT123456", "text": "Deploy succeeded" }
                    ],
                    "has_more": false,
                    "response_metadata": { "next_cursor": "" }
                }),
            ),
            "conversations.replies" => json_resp(
                200,
                json!({
                    "ok": true,
                    "messages": [
                        { "ts": "1700000002.000200", "thread_ts": "1700000002.000200", "user": "U0A0GUCC5ME", "text": "Root" },
                        { "ts": "1700000003.000300", "thread_ts": "1700000002.000200", "user": "U0BOT123456", "text": "Reply" }
                    ],
                    "has_more": false
                }),
            ),
            "search.messages" => json_resp(
                200,
                json!({
                    "ok": true,
                    "messages": {
                        "total": 1,
                        "paging": { "count": 20, "total": 1, "page": 1, "pages": 1 },
                        "matches": [
                            {
                                "ts": "1700000002.000200",
                                "user": "U0A0GUCC5ME",
                                "text": "Hello world!",
                                "channel": { "id": "C001GENERAL", "name": "general" },
                                "permalink": "https://yokedapp.slack.com/archives/C001GENERAL/p1700000002000200"
                            }
                        ]
                    }
                }),
            ),
            "chat.postMessage" => json_resp(
                200,
                json!({
                    "ok": true,
                    "channel": "C001GENERAL",
                    "ts": "1700000099.000900",
                    "message": { "text": "posted" }
                }),
            ),
            "usergroups.list" => json_resp(
                200,
                json!({
                    "ok": true,
                    "usergroups": [
                        { "id": "S001ENG", "name": "Engineering", "handle": "eng", "user_count": 2, "users": ["U0A0GUCC5ME"] },
                        { "id": "S002OPS", "name": "Ops", "handle": "ops", "user_count": 1, "users": ["U0BOT123456"] }
                    ]
                }),
            ),
            "pins.list" => json_resp(200, json!({ "ok": true, "items": [{ "type": "message" }] })),
            "files.list" => json_resp(
                200,
                json!({ "ok": true, "files": [{ "id": "F001", "name": "spec.pdf" }], "paging": { "total": 1 } }),
            ),
            "reactions.get" => json_resp(
                200,
                json!({ "ok": true, "message": { "ts": "1700000002.000200", "reactions": [{ "name": "thumbsup", "count": 1 }] } }),
            ),
            "reactions.add" | "reactions.remove" | "conversations.mark" => {
                json_resp(200, json!({ "ok": true }))
            }
            other => json_resp(
                404,
                json!({ "ok": false, "error": format!("unmocked:{other}") }),
            ),
        }
    })
}

fn make_config(pairs: &[(&str, &str)]) -> Arc<AppConfig> {
    let owned: Vec<(String, String)> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    Arc::new(AppConfig::from_pairs(&owned, None).unwrap())
}

#[tokio::test]
async fn all_read_tools_and_resources_work_with_enrichment() {
    let cfg = make_config(&[("SLACK_MCP_XOXP_TOKEN", "xoxp-test-secret-123")]);
    let backend = default_workspace_router();
    let svc = SlackService::with_backend(cfg, backend);

    // 1. channels_list with filter
    let ch = svc
        .channels_list(ChannelsListParams {
            filter: Some("gen".to_string()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(ch["count"], 1);
    assert_eq!(ch["channels"][0]["id"], "C001GENERAL");

    // 2. conversations_history resolving #general -> C001GENERAL + author enrichment
    let hist = svc
        .conversations_history(ConversationsHistoryParams {
            channel_id: "#general".to_string(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(hist["channel_id"], "C001GENERAL");
    assert_eq!(hist["messages"][0]["user_name"], "@andy");

    // 3. conversations_replies resolving @andy -> DM D001DMANDY1
    let replies = svc
        .conversations_replies(ConversationsRepliesParams {
            channel_id: "@andy".to_string(),
            thread_ts: "1700000002.000200".to_string(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(replies["channel_id"], "D001DMANDY1");
    assert_eq!(replies["count"], 2);

    // 4. conversations_search_messages
    let search = svc
        .conversations_search_messages(ConversationsSearchMessagesParams {
            query: "Hello".to_string(),
            channel: Some("#general".to_string()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(search["total"], 1);
    assert_eq!(search["query"], "Hello in:#general");

    // 5. conversations_unreads
    let unreads = svc
        .conversations_unreads(ConversationsUnreadsParams::default())
        .await
        .unwrap();
    assert_eq!(unreads["unread_channel_count"], 2);

    // 6. users_search
    let users = svc
        .users_search(UsersSearchParams {
            query: Some("andy".to_string()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(users["count"], 1);
    assert_eq!(users["users"][0]["id"], "U0A0GUCC5ME");

    // 7. usergroups_list & 8. usergroups_me
    let groups = svc
        .usergroups_list(UsergroupsListParams::default())
        .await
        .unwrap();
    assert_eq!(groups["count"], 2);
    let my_groups = svc
        .usergroups_me(UsergroupsMeParams::default())
        .await
        .unwrap();
    assert_eq!(my_groups["count"], 1);
    assert_eq!(my_groups["usergroups"][0]["handle"], "eng");

    // 9. auth_test & 10. workspace_info & 11. conversations_info
    assert_eq!(svc.team_slug().await, "yokedapp");
    let ws = svc.workspace_info().await.unwrap();
    assert_eq!(ws["team"]["domain"], "yokedapp");
    let info = svc
        .conversations_info(ConversationsInfoParams {
            channel_id: "#general".to_string(),
            include_num_members: Some(true),
        })
        .await
        .unwrap();
    assert_eq!(info["channel"]["id"], "C001GENERAL");

    // 12. pins_list, 13. files_list, 14. reactions_get
    let pins = svc
        .pins_list(PinsListParams {
            channel_id: "#general".to_string(),
        })
        .await
        .unwrap();
    assert_eq!(pins["count"], 1);
    let files = svc.files_list(FilesListParams::default()).await.unwrap();
    assert_eq!(files["count"], 1);
    let rxn = svc
        .reactions_get(ReactionsGetParams {
            channel_id: "#general".to_string(),
            timestamp: "1700000002.000200".to_string(),
        })
        .await
        .unwrap();
    assert_eq!(rxn["channel_id"], "C001GENERAL");

    // 15. MCP Resources
    let res_ch = svc.resource_channels().await.unwrap();
    assert_eq!(res_ch["count"], 2);
    let res_u = svc.resource_users().await.unwrap();
    assert_eq!(res_u["count"], 2);
}

#[tokio::test]
async fn write_guard_and_channel_allowlist_enforce_safety() {
    let backend = default_workspace_router();

    // Default: writes disabled
    let cfg_ro = make_config(&[("SLACK_MCP_XOXP_TOKEN", "xoxp-test-secret")]);
    let svc_ro = SlackService::with_backend(cfg_ro, backend.clone());
    let err = svc_ro
        .conversations_add_message(ConversationsAddMessageParams {
            channel_id: "#general".to_string(),
            text: "hi".to_string(),
            ..Default::default()
        })
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::WriteDenied(_)));

    // Allowlist: only #general allowed
    let cfg_allow = make_config(&[
        ("SLACK_MCP_XOXP_TOKEN", "xoxp-test-secret"),
        ("SLACK_MCP_ADD_MESSAGE_TOOL", "true"),
        ("SLACK_MCP_ALLOWED_CHANNELS", "#general"),
    ]);
    let svc_allow = SlackService::with_backend(cfg_allow, backend);

    let ok = svc_allow
        .conversations_add_message(ConversationsAddMessageParams {
            channel_id: "#general".to_string(),
            text: "allowed".to_string(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(ok["ok"], true);
    assert_eq!(ok["ts"], "1700000099.000900");

    // reactions_add, reactions_remove, conversations_mark also allowed on #general
    svc_allow
        .reactions_add(ReactionMutateParams {
            channel_id: "#general".to_string(),
            timestamp: "1700000002.000200".to_string(),
            name: ":thumbsup:".to_string(),
        })
        .await
        .unwrap();
    svc_allow
        .reactions_remove(ReactionMutateParams {
            channel_id: "#general".to_string(),
            timestamp: "1700000002.000200".to_string(),
            name: "thumbsup".to_string(),
        })
        .await
        .unwrap();
    svc_allow
        .conversations_mark(ConversationsMarkParams {
            channel_id: "#general".to_string(),
            ts: "1700000002.000200".to_string(),
        })
        .await
        .unwrap();

    // Blocked on non-allowlisted DM
    let blocked = svc_allow
        .conversations_add_message(ConversationsAddMessageParams {
            channel_id: "@andy".to_string(),
            text: "blocked".to_string(),
            ..Default::default()
        })
        .await
        .unwrap_err();
    assert!(matches!(blocked, AppError::WriteDenied(_)));
}

#[tokio::test]
async fn retry_after_429_and_cursor_pagination_work() {
    let backend = MockHttpBackend::from_queue(vec![
        HttpResponse {
            status: 429,
            headers: vec![("Retry-After".to_string(), "0".to_string())],
            body: b"rate limited".to_vec(),
        },
        json_resp(
            200,
            json!({
                "ok": true,
                "members": [{ "id": "U1", "name": "alice", "profile": {} }],
                "response_metadata": { "next_cursor": "cursor_page_2" }
            }),
        ),
        json_resp(
            200,
            json!({
                "ok": true,
                "members": [{ "id": "U2", "name": "bob", "profile": {} }],
                "response_metadata": { "next_cursor": "" }
            }),
        ),
    ]);

    let cfg = make_config(&[("SLACK_MCP_XOXP_TOKEN", "xoxp-retry-test")]);
    let svc = SlackService::with_backend(cfg, backend.clone());

    let res = svc
        .users_search(UsersSearchParams::default())
        .await
        .unwrap();
    assert_eq!(res["count"], 2);
    assert_eq!(backend.recorded_requests().len(), 3);
    assert!(
        backend.recorded_requests()[2]
            .url
            .contains("cursor=cursor_page_2")
    );
}

#[tokio::test]
async fn enabled_tools_filter_and_error_redaction_work() {
    let cfg = make_config(&[
        ("SLACK_MCP_XOXP_TOKEN", "xoxp-super-secret-999"),
        ("SLACK_MCP_ENABLED_TOOLS", "channels_list,users_search"),
    ]);
    assert!(require_tool_enabled(&cfg, "channels_list").is_ok());
    assert!(matches!(
        require_tool_enabled(&cfg, "conversations_add_message"),
        Err(AppError::ToolDisabled(_))
    ));

    let server = SlackMcpServer::with_service(
        cfg.clone(),
        SlackService::with_backend(cfg, default_workspace_router()),
    );
    let tools = server.enabled_tool_definitions();
    let names: Vec<&str> = tools.iter().map(|t| t.name.as_ref()).collect();
    assert_eq!(names, vec!["channels_list", "users_search"]);

    let err = AppError::Http {
        status_code: 401,
        message: "Failed with Bearer xoxp-super-secret-999".to_string(),
    };
    assert!(!err.redacted_message().contains("super-secret-999"));
}
