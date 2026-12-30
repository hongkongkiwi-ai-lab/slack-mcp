//! Native `rmcp` MCP server implementation for Slack (stdio & Streamable HTTP).

use std::sync::Arc;

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolRequestParams, CallToolResult, Implementation, ListResourceTemplatesResult,
    ListResourcesResult, ListToolsResult, PaginatedRequestParams, RawResource, RawResourceTemplate,
    ReadResourceRequestParams, ReadResourceResult, Resource, ResourceContents, ResourceTemplate,
    ServerCapabilities, ServerInfo, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler, tool, tool_router};

use crate::config::AppConfig;
use crate::error::{AppError, json_tool_result};
use crate::mcp::params::*;
use crate::security::guard::require_tool_enabled;
use crate::slack::service::SlackService;

/// Native MCP server exposing Slack tools and workspace resources.
#[derive(Clone)]
pub struct SlackMcpServer {
    config: Arc<AppConfig>,
    slack: SlackService,
    tool_router: ToolRouter<Self>,
}

impl SlackMcpServer {
    /// Create a new `SlackMcpServer` backed by `ReqwestBackend`.
    pub fn new(config: Arc<AppConfig>) -> Result<Self, AppError> {
        let slack = SlackService::new(Arc::clone(&config))?;
        Ok(Self::with_service(config, slack))
    }

    /// Create a `SlackMcpServer` with a pre-built `SlackService` (useful for tests).
    pub fn with_service(config: Arc<AppConfig>, slack: SlackService) -> Self {
        Self {
            config,
            slack,
            tool_router: Self::tool_router(),
        }
    }

    /// Return all enabled tool definitions (filtered by `--enabled-tools`).
    pub fn enabled_tool_definitions(&self) -> Vec<Tool> {
        self.tool_router
            .list_all()
            .into_iter()
            .filter(|t| self.config.is_tool_enabled(t.name.as_ref()))
            .collect()
    }

    fn check_enabled(&self, tool_name: &str) -> Result<(), AppError> {
        require_tool_enabled(&self.config, tool_name)
    }

    fn finish(res: Result<serde_json::Value, AppError>) -> CallToolResult {
        match res {
            Ok(v) => json_tool_result(&v),
            Err(e) => e.to_tool_result(),
        }
    }
}

#[tool_router]
impl SlackMcpServer {
    // -------------------------------------------------------------------------
    // Core 9 Parity Tools
    // -------------------------------------------------------------------------

    #[tool(
        name = "channels_list",
        description = "List Slack channels (public, private, mpim, im) with optional filtering, pagination cursor, and unread counts.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn channels_list(&self, Parameters(p): Parameters<ChannelsListParams>) -> CallToolResult {
        if let Err(e) = self.check_enabled("channels_list") {
            return e.to_tool_result();
        }
        Self::finish(self.slack.channels_list(p).await)
    }

    #[tool(
        name = "conversations_history",
        description = "Fetch recent messages from a Slack channel or DM (accepts channel ID, #channel-name, or @username) with resolved author names.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn conversations_history(
        &self,
        Parameters(p): Parameters<ConversationsHistoryParams>,
    ) -> CallToolResult {
        if let Err(e) = self.check_enabled("conversations_history") {
            return e.to_tool_result();
        }
        Self::finish(self.slack.conversations_history(p).await)
    }

    #[tool(
        name = "conversations_replies",
        description = "Fetch replies in a Slack message thread by channel (ID, #name, or @user) and parent thread_ts.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn conversations_replies(
        &self,
        Parameters(p): Parameters<ConversationsRepliesParams>,
    ) -> CallToolResult {
        if let Err(e) = self.check_enabled("conversations_replies") {
            return e.to_tool_result();
        }
        Self::finish(self.slack.conversations_replies(p).await)
    }

    #[tool(
        name = "conversations_search_messages",
        description = "Search messages across the Slack workspace using Slack query syntax, optional channel/user filters, sorting, and pagination.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn conversations_search_messages(
        &self,
        Parameters(p): Parameters<ConversationsSearchMessagesParams>,
    ) -> CallToolResult {
        if let Err(e) = self.check_enabled("conversations_search_messages") {
            return e.to_tool_result();
        }
        Self::finish(self.slack.conversations_search_messages(p).await)
    }

    #[tool(
        name = "conversations_unreads",
        description = "List Slack channels and DMs with unread messages, unread counts, and optional recent message previews.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn conversations_unreads(
        &self,
        Parameters(p): Parameters<ConversationsUnreadsParams>,
    ) -> CallToolResult {
        if let Err(e) = self.check_enabled("conversations_unreads") {
            return e.to_tool_result();
        }
        Self::finish(self.slack.conversations_unreads(p).await)
    }

    #[tool(
        name = "conversations_add_message",
        description = "Post a message or thread reply to a Slack channel or DM (write-guarded: requires SLACK_MCP_ADD_MESSAGE_TOOL=true or --allow-writes).",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn conversations_add_message(
        &self,
        Parameters(p): Parameters<ConversationsAddMessageParams>,
    ) -> CallToolResult {
        if let Err(e) = self.check_enabled("conversations_add_message") {
            return e.to_tool_result();
        }
        Self::finish(self.slack.conversations_add_message(p).await)
    }

    #[tool(
        name = "users_search",
        description = "Search or resolve Slack workspace users by username, display name, real name, email, or user ID.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn users_search(&self, Parameters(p): Parameters<UsersSearchParams>) -> CallToolResult {
        if let Err(e) = self.check_enabled("users_search") {
            return e.to_tool_result();
        }
        Self::finish(self.slack.users_search(p).await)
    }

    #[tool(
        name = "usergroups_list",
        description = "List Slack user groups (@handles) in the workspace with member counts and optional member IDs.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn usergroups_list(
        &self,
        Parameters(p): Parameters<UsergroupsListParams>,
    ) -> CallToolResult {
        if let Err(e) = self.check_enabled("usergroups_list") {
            return e.to_tool_result();
        }
        Self::finish(self.slack.usergroups_list(p).await)
    }

    #[tool(
        name = "usergroups_me",
        description = "List Slack user groups that the authenticated user belongs to.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn usergroups_me(&self, Parameters(p): Parameters<UsergroupsMeParams>) -> CallToolResult {
        if let Err(e) = self.check_enabled("usergroups_me") {
            return e.to_tool_result();
        }
        Self::finish(self.slack.usergroups_me(p).await)
    }

    // -------------------------------------------------------------------------
    // High-Value Additions
    // -------------------------------------------------------------------------

    #[tool(
        name = "auth_test",
        description = "Verify Slack authentication and return the authenticated user, team, and workspace URL.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn auth_test(&self, Parameters(_): Parameters<EmptyParams>) -> CallToolResult {
        if let Err(e) = self.check_enabled("auth_test") {
            return e.to_tool_result();
        }
        Self::finish(
            self.slack.auth_test().await.and_then(|v| {
                serde_json::to_value(v).map_err(|e| AppError::Internal(e.to_string()))
            }),
        )
    }

    #[tool(
        name = "workspace_info",
        description = "Get Slack workspace/team metadata combined with authenticated identity info.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn workspace_info(&self, Parameters(_): Parameters<EmptyParams>) -> CallToolResult {
        if let Err(e) = self.check_enabled("workspace_info") {
            return e.to_tool_result();
        }
        Self::finish(self.slack.workspace_info().await)
    }

    #[tool(
        name = "conversations_info",
        description = "Get detailed metadata for a Slack channel or DM (accepts channel ID, #channel-name, or @username).",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn conversations_info(
        &self,
        Parameters(p): Parameters<ConversationsInfoParams>,
    ) -> CallToolResult {
        if let Err(e) = self.check_enabled("conversations_info") {
            return e.to_tool_result();
        }
        Self::finish(self.slack.conversations_info(p).await)
    }

    #[tool(
        name = "pins_list",
        description = "List pinned items in a Slack channel (accepts channel ID or #channel-name).",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn pins_list(&self, Parameters(p): Parameters<PinsListParams>) -> CallToolResult {
        if let Err(e) = self.check_enabled("pins_list") {
            return e.to_tool_result();
        }
        Self::finish(self.slack.pins_list(p).await)
    }

    #[tool(
        name = "files_list",
        description = "List files shared in the Slack workspace, optionally filtered by channel, user, or file types.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn files_list(&self, Parameters(p): Parameters<FilesListParams>) -> CallToolResult {
        if let Err(e) = self.check_enabled("files_list") {
            return e.to_tool_result();
        }
        Self::finish(self.slack.files_list(p).await)
    }

    #[tool(
        name = "reactions_get",
        description = "Get emoji reactions on a specific Slack message.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn reactions_get(&self, Parameters(p): Parameters<ReactionsGetParams>) -> CallToolResult {
        if let Err(e) = self.check_enabled("reactions_get") {
            return e.to_tool_result();
        }
        Self::finish(self.slack.reactions_get(p).await)
    }

    #[tool(
        name = "reactions_add",
        description = "Add an emoji reaction to a Slack message (write-guarded).",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn reactions_add(
        &self,
        Parameters(p): Parameters<ReactionMutateParams>,
    ) -> CallToolResult {
        if let Err(e) = self.check_enabled("reactions_add") {
            return e.to_tool_result();
        }
        Self::finish(self.slack.reactions_add(p).await)
    }

    #[tool(
        name = "reactions_remove",
        description = "Remove an emoji reaction from a Slack message (write-guarded).",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn reactions_remove(
        &self,
        Parameters(p): Parameters<ReactionMutateParams>,
    ) -> CallToolResult {
        if let Err(e) = self.check_enabled("reactions_remove") {
            return e.to_tool_result();
        }
        Self::finish(self.slack.reactions_remove(p).await)
    }

    #[tool(
        name = "conversations_mark",
        description = "Mark a Slack channel or DM as read up to a given message timestamp (write-guarded).",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn conversations_mark(
        &self,
        Parameters(p): Parameters<ConversationsMarkParams>,
    ) -> CallToolResult {
        if let Err(e) = self.check_enabled("conversations_mark") {
            return e.to_tool_result();
        }
        Self::finish(self.slack.conversations_mark(p).await)
    }
}

impl ServerHandler for SlackMcpServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .build(),
        )
        .with_server_info(Implementation::new("slack-mcp", env!("CARGO_PKG_VERSION")))
        .with_instructions(
            "Pure-Rust + WASM Slack MCP server supporting channel browsing, history, threads, \
             search, unreads, user/usergroup lookup, write-guarded messaging/reactions, and \
             workspace resources.",
        )
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        Ok(ListToolsResult {
            tools: self.enabled_tool_definitions(),
            next_cursor: None,
            meta: None,
        })
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        let ctx = rmcp::handler::server::tool::ToolCallContext::new(self, request, context);
        self.tool_router.call(ctx).await
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, McpError> {
        let team = self.slack.team_slug().await;
        let channels = Resource::new(
            RawResource::new(format!("slack://{team}/channels"), "Workspace Channels")
                .with_description("All accessible Slack channels and DMs in the workspace")
                .with_mime_type("application/json"),
            None,
        );
        let users = Resource::new(
            RawResource::new(format!("slack://{team}/users"), "Workspace Users")
                .with_description("All Slack users in the workspace")
                .with_mime_type("application/json"),
            None,
        );
        Ok(ListResourcesResult::with_all_items(vec![channels, users]))
    }

    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, McpError> {
        let channels_tpl = ResourceTemplate::new(
            RawResourceTemplate::new("slack://{team}/channels", "Slack Workspace Channels")
                .with_description("All accessible Slack channels for a workspace")
                .with_mime_type("application/json"),
            None,
        );
        let users_tpl = ResourceTemplate::new(
            RawResourceTemplate::new("slack://{team}/users", "Slack Workspace Users")
                .with_description("All Slack users for a workspace")
                .with_mime_type("application/json"),
            None,
        );
        Ok(ListResourceTemplatesResult::with_all_items(vec![
            channels_tpl,
            users_tpl,
        ]))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResult, McpError> {
        let uri = request.uri.as_str();
        let path = uri
            .strip_prefix("slack://")
            .and_then(|rest| rest.split_once('/'))
            .map(|(_, tail)| tail);

        match path {
            Some("channels") => {
                let data = self
                    .slack
                    .resource_channels()
                    .await
                    .map_err(|e| McpError::internal_error(e.redacted_message(), None))?;
                let text = serde_json::to_string_pretty(&data)
                    .map_err(|e| McpError::internal_error(e.to_string(), None))?;
                Ok(ReadResourceResult::new(vec![
                    ResourceContents::text(text, uri).with_mime_type("application/json"),
                ]))
            }
            Some("users") => {
                let data = self
                    .slack
                    .resource_users()
                    .await
                    .map_err(|e| McpError::internal_error(e.redacted_message(), None))?;
                let text = serde_json::to_string_pretty(&data)
                    .map_err(|e| McpError::internal_error(e.to_string(), None))?;
                Ok(ReadResourceResult::new(vec![
                    ResourceContents::text(text, uri).with_mime_type("application/json"),
                ]))
            }
            _ => Err(McpError::resource_not_found(
                format!("Unknown Slack resource URI: {uri}"),
                None,
            )),
        }
    }
}
