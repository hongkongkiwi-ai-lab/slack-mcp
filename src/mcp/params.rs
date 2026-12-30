//! Strongly-typed MCP tool parameter structs with JSON Schema generation.

use schemars::JsonSchema;
use serde::Deserialize;

/// Parameters for `channels_list`.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct ChannelsListParams {
    /// Comma-separated channel types: `public_channel`, `private_channel`, `mpim`, `im`
    /// (default: `public_channel,private_channel`).
    #[serde(default, alias = "types")]
    pub channel_types: Option<String>,
    /// Optional case-insensitive filter matched against channel name, topic, or purpose.
    #[serde(default)]
    pub filter: Option<String>,
    /// Pagination cursor returned by a previous call.
    #[serde(default)]
    pub cursor: Option<String>,
    /// Maximum number of channels to return (1-1000, default: 100).
    #[serde(default)]
    pub limit: Option<u32>,
    /// Include archived channels (default: false).
    #[serde(default)]
    pub include_archived: Option<bool>,
    /// Fetch per-channel unread counts via `conversations.info` (default: false; capped at 25 channels).
    #[serde(default)]
    pub include_unreads: Option<bool>,
}

/// Parameters for `conversations_history`.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct ConversationsHistoryParams {
    /// Channel ID (`C...`, `G...`, `D...`), `#channel-name`, or `@username` (for DM).
    #[serde(alias = "channel")]
    pub channel_id: String,
    /// Number of messages to return (1-200, default: 25).
    #[serde(default)]
    pub limit: Option<u32>,
    /// Start of time range (Slack timestamp or relative like `1d`, `7d`, `2h`).
    #[serde(default)]
    pub oldest: Option<String>,
    /// End of time range (Slack timestamp).
    #[serde(default)]
    pub latest: Option<String>,
    /// Pagination cursor returned by a previous call.
    #[serde(default)]
    pub cursor: Option<String>,
    /// Include messages with exact `oldest`/`latest` timestamps (default: false).
    #[serde(default)]
    pub inclusive: Option<bool>,
}

/// Parameters for `conversations_replies`.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct ConversationsRepliesParams {
    /// Channel ID (`C...`, `G...`, `D...`), `#channel-name`, or `@username`.
    #[serde(alias = "channel")]
    pub channel_id: String,
    /// Parent message timestamp (`ts`) of the thread.
    #[serde(alias = "ts")]
    pub thread_ts: String,
    /// Maximum number of replies to return (1-200, default: 50).
    #[serde(default)]
    pub limit: Option<u32>,
    /// Start of time range (Slack timestamp).
    #[serde(default)]
    pub oldest: Option<String>,
    /// End of time range (Slack timestamp).
    #[serde(default)]
    pub latest: Option<String>,
    /// Pagination cursor returned by a previous call.
    #[serde(default)]
    pub cursor: Option<String>,
}

/// Parameters for `conversations_search_messages`.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct ConversationsSearchMessagesParams {
    /// Slack search query (supports Slack modifiers like `in:#general`, `from:@alice`, `has:link`).
    #[serde(alias = "search_query")]
    pub query: String,
    /// Optional channel filter (ID or `#channel-name`) appended as `in:...`.
    #[serde(default, alias = "filter_in_channel")]
    pub channel: Option<String>,
    /// Optional author filter (`@username` or user ID) appended as `from:...`.
    #[serde(default, alias = "filter_users_from")]
    pub from_user: Option<String>,
    /// Sort order: `score` or `timestamp` (default: `timestamp`).
    #[serde(default)]
    pub sort: Option<String>,
    /// Sort direction: `asc` or `desc` (default: `desc`).
    #[serde(default)]
    pub sort_dir: Option<String>,
    /// Results per page (1-100, default: 20).
    #[serde(default, alias = "limit")]
    pub count: Option<u32>,
    /// Page number (1-indexed, default: 1).
    #[serde(default)]
    pub page: Option<u32>,
}

/// Parameters for `conversations_unreads`.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct ConversationsUnreadsParams {
    /// Comma-separated channel types to inspect (default: `public_channel,private_channel,mpim,im`).
    #[serde(default, alias = "types")]
    pub channel_types: Option<String>,
    /// Include up to 3 recent unread message previews per unread channel (default: true).
    #[serde(default)]
    pub include_previews: Option<bool>,
    /// Maximum number of member channels to inspect for unreads (default: 40, max: 100).
    #[serde(default)]
    pub limit: Option<u32>,
}

/// Parameters for `conversations_add_message` (write-guarded).
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct ConversationsAddMessageParams {
    /// Destination channel ID (`C...`, `G...`, `D...`), `#channel-name`, or `@username`.
    #[serde(alias = "channel")]
    pub channel_id: String,
    /// Message text (mrkdwn supported). Also accepts `payload` for drop-in compatibility.
    #[serde(alias = "payload")]
    pub text: String,
    /// Optional parent `thread_ts` to post as a thread reply.
    #[serde(default)]
    pub thread_ts: Option<String>,
    /// If replying in a thread, also broadcast reply to the channel (default: false).
    #[serde(default)]
    pub reply_broadcast: Option<bool>,
    /// Enable Slack mrkdwn parsing (default: true).
    #[serde(default)]
    pub mrkdwn: Option<bool>,
}

/// Parameters for `users_search`.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct UsersSearchParams {
    /// Search query matched against username, display name, real name, email, or user ID.
    /// Leave empty to list users.
    #[serde(default)]
    pub query: Option<String>,
    /// Maximum number of matching users to return (1-200, default: 25).
    #[serde(default)]
    pub limit: Option<u32>,
    /// Include bot users (default: false).
    #[serde(default)]
    pub include_bots: Option<bool>,
    /// Include deactivated users (default: false).
    #[serde(default)]
    pub include_deleted: Option<bool>,
}

/// Parameters for `usergroups_list`.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct UsergroupsListParams {
    /// Include member counts (default: true).
    #[serde(default)]
    pub include_count: Option<bool>,
    /// Include disabled usergroups (default: false).
    #[serde(default)]
    pub include_disabled: Option<bool>,
    /// Include list of member user IDs (default: true).
    #[serde(default)]
    pub include_users: Option<bool>,
}

/// Parameters for `usergroups_me` (no required arguments).
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct UsergroupsMeParams {
    /// Include disabled usergroups (default: false).
    #[serde(default)]
    pub include_disabled: Option<bool>,
}

/// Empty parameter struct for parameterless tools (`auth_test`, `workspace_info`).
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct EmptyParams {}

/// Parameters for `conversations_info`.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct ConversationsInfoParams {
    /// Channel ID (`C...`, `G...`, `D...`), `#channel-name`, or `@username`.
    #[serde(alias = "channel")]
    pub channel_id: String,
    /// Include member count (default: true).
    #[serde(default)]
    pub include_num_members: Option<bool>,
}

/// Parameters for `pins_list`.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct PinsListParams {
    /// Channel ID (`C...`, `G...`, `D...`), `#channel-name`, or `@username`.
    #[serde(alias = "channel")]
    pub channel_id: String,
}

/// Parameters for `files_list`.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct FilesListParams {
    /// Optional channel filter (ID or `#channel-name`).
    #[serde(default, alias = "channel")]
    pub channel_id: Option<String>,
    /// Optional user filter (`@username` or user ID).
    #[serde(default)]
    pub user: Option<String>,
    /// Comma-separated file types (`all`, `spaces`, `snippets`, `images`, `gdocs`, `zips`, `pdfs`).
    #[serde(default)]
    pub types: Option<String>,
    /// Number of files per page (1-100, default: 20).
    #[serde(default, alias = "limit")]
    pub count: Option<u32>,
    /// Page number (1-indexed, default: 1).
    #[serde(default)]
    pub page: Option<u32>,
}

/// Parameters for `reactions_get`.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct ReactionsGetParams {
    /// Channel ID (`C...`, `G...`, `D...`), `#channel-name`, or `@username`.
    #[serde(alias = "channel")]
    pub channel_id: String,
    /// Message timestamp (`ts`).
    #[serde(alias = "ts")]
    pub timestamp: String,
}

/// Parameters for `reactions_add` and `reactions_remove` (write-guarded).
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct ReactionMutateParams {
    /// Channel ID (`C...`, `G...`, `D...`), `#channel-name`, or `@username`.
    #[serde(alias = "channel")]
    pub channel_id: String,
    /// Message timestamp (`ts`).
    #[serde(alias = "ts")]
    pub timestamp: String,
    /// Emoji name without colons (e.g. `thumbsup`, `white_check_mark`).
    #[serde(alias = "emoji")]
    pub name: String,
}

/// Parameters for `conversations_mark` (write-guarded).
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct ConversationsMarkParams {
    /// Channel ID (`C...`, `G...`, `D...`), `#channel-name`, or `@username`.
    #[serde(alias = "channel")]
    pub channel_id: String,
    /// Message timestamp (`ts`) to mark as read up to.
    #[serde(alias = "timestamp")]
    pub ts: String,
}
