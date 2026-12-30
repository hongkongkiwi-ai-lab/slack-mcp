//! Typed Slack Web API models and enriched MCP output payloads.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Standard Slack `response_metadata` pagination block.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResponseMetadata {
    /// Cursor for fetching the next page, if non-empty.
    #[serde(default)]
    pub next_cursor: String,
}

/// `auth.test` response payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthTestInfo {
    /// Workspace URL (e.g. `https://yokedapp.slack.com/`).
    #[serde(default)]
    pub url: String,
    /// Workspace display name.
    #[serde(default)]
    pub team: String,
    /// Authenticated username.
    #[serde(default)]
    pub user: String,
    /// Team ID (`T...`).
    #[serde(default)]
    pub team_id: String,
    /// User ID (`U...`).
    #[serde(default)]
    pub user_id: String,
    /// Bot ID if using a bot token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot_id: Option<String>,
    /// Whether this is an Enterprise Grid installation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_enterprise_install: Option<bool>,
}

impl AuthTestInfo {
    /// Extract the workspace slug (e.g. `yokedapp` from `https://yokedapp.slack.com/`).
    pub fn team_slug(&self) -> String {
        if let Some(host) = self
            .url
            .trim()
            .strip_prefix("https://")
            .or_else(|| self.url.trim().strip_prefix("http://"))
            .and_then(|rest| rest.split('/').next())
            && let Some(slug) = host.strip_suffix(".slack.com")
            && !slug.is_empty()
        {
            return slug.to_string();
        }
        if !self.team.is_empty() {
            return self
                .team
                .to_ascii_lowercase()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
        }
        if !self.team_id.is_empty() {
            return self.team_id.clone();
        }
        "workspace".to_string()
    }
}

/// Channel topic or purpose text object.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChannelTextField {
    /// Text value.
    #[serde(default)]
    pub value: String,
}

/// Raw Slack channel / conversation object.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SlackChannel {
    /// Channel ID (`C...`, `G...`, `D...`).
    pub id: String,
    /// Channel name (empty for direct messages).
    #[serde(default)]
    pub name: String,
    /// Normalized channel name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_normalized: Option<String>,
    /// True for public channels.
    #[serde(default)]
    pub is_channel: bool,
    /// True for private groups/channels.
    #[serde(default)]
    pub is_private: bool,
    /// True for 1:1 direct messages.
    #[serde(default)]
    pub is_im: bool,
    /// True for multi-party direct messages.
    #[serde(default)]
    pub is_mpim: bool,
    /// True if archived.
    #[serde(default)]
    pub is_archived: bool,
    /// True if authenticated user is a member.
    #[serde(default)]
    pub is_member: bool,
    /// Peer user ID for `is_im` channels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// Member count if provided by Slack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub num_members: Option<u64>,
    /// Channel topic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic: Option<ChannelTextField>,
    /// Channel purpose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<ChannelTextField>,
    /// Unread count (when returned by `conversations.info`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread_count: Option<u64>,
    /// Display unread count (when returned by `conversations.info`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread_count_display: Option<u64>,
    /// Last read message timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_read: Option<String>,
}

impl SlackChannel {
    /// Human-friendly channel kind (`public_channel`, `private_channel`, `mpim`, `im`).
    pub fn channel_type(&self) -> &'static str {
        if self.is_im {
            "im"
        } else if self.is_mpim {
            "mpim"
        } else if self.is_private {
            "private_channel"
        } else {
            "public_channel"
        }
    }
}

/// Enriched channel summary returned by `channels_list` and resources.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrichedChannel {
    /// Channel ID.
    pub id: String,
    /// Channel name (or `@username` for DMs when resolved).
    pub name: String,
    /// Channel type (`public_channel`, `private_channel`, `mpim`, `im`).
    pub channel_type: String,
    /// Whether the channel is archived.
    pub is_archived: bool,
    /// Whether the authenticated user is a member.
    pub is_member: bool,
    /// Topic string, if non-empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topic: Option<String>,
    /// Purpose string, if non-empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    /// Member count, if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub num_members: Option<u64>,
    /// Peer user ID for DMs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dm_user_id: Option<String>,
    /// Unread message count (when requested/available).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unread_count: Option<u64>,
    /// Last read timestamp, if available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_read: Option<String>,
}

/// Slack user profile fields.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SlackUserProfile {
    /// Display name chosen by user.
    #[serde(default)]
    pub display_name: String,
    /// Real name.
    #[serde(default)]
    pub real_name: String,
    /// Email address (if `users:read.email` scope is granted).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// Job title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Status text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_text: Option<String>,
}

/// Raw Slack user object.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SlackUser {
    /// User ID (`U...` or `W...`).
    pub id: String,
    /// Slack handle/username.
    #[serde(default)]
    pub name: String,
    /// Real name.
    #[serde(default)]
    pub real_name: String,
    /// True if deactivated.
    #[serde(default)]
    pub deleted: bool,
    /// True if bot user.
    #[serde(default)]
    pub is_bot: bool,
    /// True if workspace admin.
    #[serde(default)]
    pub is_admin: bool,
    /// User timezone identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tz: Option<String>,
    /// User profile.
    #[serde(default)]
    pub profile: SlackUserProfile,
}

impl SlackUser {
    /// Best human-readable display name for this user.
    pub fn best_display_name(&self) -> String {
        if !self.profile.display_name.trim().is_empty() {
            self.profile.display_name.trim().to_string()
        } else if !self.real_name.trim().is_empty() {
            self.real_name.trim().to_string()
        } else if !self.profile.real_name.trim().is_empty() {
            self.profile.real_name.trim().to_string()
        } else if !self.name.trim().is_empty() {
            self.name.trim().to_string()
        } else {
            self.id.clone()
        }
    }
}

/// Enriched user summary returned by `users_search` and resources.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrichedUser {
    /// User ID.
    pub id: String,
    /// Username handle.
    pub username: String,
    /// Display name.
    pub display_name: String,
    /// Real name.
    pub real_name: String,
    /// Email address if available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// Job title if available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Timezone if available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tz: Option<String>,
    /// Whether this user is a bot.
    pub is_bot: bool,
    /// Whether this user is deactivated.
    pub deleted: bool,
}

/// Raw Slack message reaction.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlackReaction {
    /// Emoji name without colons.
    pub name: String,
    /// Number of users who reacted.
    #[serde(default)]
    pub count: u64,
    /// User IDs who reacted.
    #[serde(default)]
    pub users: Vec<String>,
}

/// Raw Slack message object.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SlackMessage {
    /// Message timestamp (unique ID within channel).
    #[serde(default)]
    pub ts: String,
    /// Author user ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// Bot ID if posted by a bot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot_id: Option<String>,
    /// Bot/webhook username override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// Message text (mrkdwn).
    #[serde(default)]
    pub text: String,
    /// Parent thread timestamp if part of a thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_ts: Option<String>,
    /// Number of replies in thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_count: Option<u64>,
    /// Number of unique reply authors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_users_count: Option<u64>,
    /// Latest reply timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_reply: Option<String>,
    /// Message subtype (e.g. `channel_join`, `bot_message`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtype: Option<String>,
    /// Reactions attached to the message.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<SlackReaction>,
    /// Permalink (present in `search.messages`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permalink: Option<String>,
}

/// Enriched message with resolved author and channel names.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrichedMessage {
    /// Message timestamp.
    pub ts: String,
    /// Channel ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<String>,
    /// Resolved channel name (e.g. `#general` or `@alice`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_name: Option<String>,
    /// Author user ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    /// Resolved author username or display name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_name: Option<String>,
    /// Message text.
    pub text: String,
    /// Parent thread timestamp if threaded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_ts: Option<String>,
    /// Reply count if parent of a thread.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_count: Option<u64>,
    /// Message subtype if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtype: Option<String>,
    /// Reactions if any.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<SlackReaction>,
    /// Permalink if available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permalink: Option<String>,
}

/// Slack usergroup (`usergroups.list`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SlackUsergroup {
    /// Usergroup ID (`S...`).
    pub id: String,
    /// Display name.
    #[serde(default)]
    pub name: String,
    /// Mention handle (without `@`).
    #[serde(default)]
    pub handle: String,
    /// Description.
    #[serde(default)]
    pub description: String,
    /// Member count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_count: Option<u64>,
    /// Member user IDs (when `include_users=true`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub users: Vec<String>,
    /// Disabled timestamp (0 when active).
    #[serde(default)]
    pub date_delete: u64,
    /// Associated channels/groups preferences.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefs: Option<Value>,
}
