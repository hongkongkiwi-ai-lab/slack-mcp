//! High-level Slack MCP service implementing all 18 tools, 2 resources,
//! `#channel-name` / `@username` resolution, message enrichment, and write-guards.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::config::AppConfig;
use crate::error::AppError;
use crate::http_backend::HttpBackend;
use crate::mcp::params::*;
use crate::security::guard::require_write_allowed;
use crate::slack::cache::SlackCache;
use crate::slack::client::SlackApiClient;
use crate::slack::models::{
    AuthTestInfo, EnrichedChannel, EnrichedMessage, EnrichedUser, SlackChannel, SlackMessage,
    SlackUser, SlackUsergroup,
};

/// High-level Slack service shared by native MCP server and Cloudflare Worker.
#[derive(Clone)]
pub struct SlackService {
    config: Arc<AppConfig>,
    api: SlackApiClient,
    cache: Arc<SlackCache>,
}

impl SlackService {
    /// Create a `SlackService` with a custom `HttpBackend` (native, WASM, or mock).
    pub fn with_backend(config: Arc<AppConfig>, backend: Arc<dyn HttpBackend>) -> Self {
        let cache = Arc::new(SlackCache::new(config.cache_ttl));
        let api = SlackApiClient::new(Arc::clone(&config), backend);
        Self { config, api, cache }
    }

    /// Create a `SlackService` using the native `ReqwestBackend`.
    #[cfg(feature = "native")]
    pub fn new(config: Arc<AppConfig>) -> Result<Self, AppError> {
        let backend = crate::http_backend::ReqwestBackend::new(config.proxy_url.as_deref())
            .map_err(AppError::Config)?;
        Ok(Self::with_backend(config, Arc::new(backend)))
    }

    /// Access the underlying configuration.
    pub fn config(&self) -> &AppConfig {
        &self.config
    }

    // -------------------------------------------------------------------------
    // Identity, caching, and #channel / @user resolution
    // -------------------------------------------------------------------------

    /// Fetch (and cache) `auth.test` workspace identity.
    pub async fn auth_test(&self) -> Result<AuthTestInfo, AppError> {
        if let Some(cached) = self.cache.get_auth() {
            return Ok(cached);
        }
        let resp = self.api.post_json("auth.test", &json!({})).await?;
        let info: AuthTestInfo = serde_json::from_value(resp)
            .map_err(|e| AppError::Internal(format!("Failed to decode auth.test: {e}")))?;
        self.cache.set_auth(info.clone());
        Ok(info)
    }

    /// Return the workspace slug (e.g. `yokedapp`) for resource URIs.
    pub async fn team_slug(&self) -> String {
        self.auth_test()
            .await
            .map(|a| a.team_slug())
            .unwrap_or_else(|_| "workspace".to_string())
    }

    /// Fetch (and cache) all workspace users via `users.list`.
    pub async fn all_users(&self) -> Result<Vec<SlackUser>, AppError> {
        if let Some(cached) = self.cache.get_users() {
            return Ok(cached);
        }
        let (items, _) = self
            .api
            .paginate_get("users.list", &[("limit", "200".to_string())], "members", 15)
            .await?;
        let users: Vec<SlackUser> = items
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect();
        self.cache.set_users(users.clone());
        Ok(users)
    }

    /// Fetch (and cache) all accessible channels across public, private, mpim, and im.
    pub async fn all_channels(&self) -> Result<Vec<SlackChannel>, AppError> {
        if let Some(cached) = self.cache.get_channels() {
            return Ok(cached);
        }
        let (items, _) = self
            .api
            .paginate_get(
                "conversations.list",
                &[
                    (
                        "types",
                        "public_channel,private_channel,mpim,im".to_string(),
                    ),
                    ("exclude_archived", "false".to_string()),
                    ("limit", "200".to_string()),
                ],
                "channels",
                15,
            )
            .await?;
        let channels: Vec<SlackChannel> = items
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect();
        self.cache.set_channels(channels.clone());
        Ok(channels)
    }

    /// Resolve a channel input (`C...`, `G...`, `D...`, `#general`, `general`, or `@alice`)
    /// into `(channel_id, Option<friendly_name>)`.
    pub async fn resolve_channel(&self, raw: &str) -> Result<(String, Option<String>), AppError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(AppError::Validation(
                "channel_id must not be empty".to_string(),
            ));
        }

        // Direct Slack channel ID
        if is_slack_channel_id(trimmed) {
            let name = self.lookup_channel_name(trimmed).await;
            return Ok((trimmed.to_string(), name));
        }

        // `@username` -> resolve user ID -> find or open DM channel
        if let Some(handle) = trimmed.strip_prefix('@') {
            let user_id = self.resolve_user_id(handle).await?;
            let channels = self.all_channels().await.unwrap_or_default();
            if let Some(dm) = channels
                .iter()
                .find(|c| c.is_im && c.user.as_deref() == Some(user_id.as_str()))
            {
                return Ok((dm.id.clone(), Some(format!("@{handle}"))));
            }
            // Fallback: open DM via conversations.open
            let resp = self
                .api
                .post_json("conversations.open", &json!({ "users": user_id }))
                .await?;
            if let Some(id) = resp
                .get("channel")
                .and_then(|c| c.get("id"))
                .and_then(Value::as_str)
            {
                return Ok((id.to_string(), Some(format!("@{handle}"))));
            }
            return Err(AppError::NotFound(format!(
                "Could not open DM channel for user '{trimmed}'"
            )));
        }

        // `#channel-name` or bare `channel-name`
        let target = trimmed.trim_start_matches('#');
        let channels = self.all_channels().await?;
        if let Some(ch) = channels.iter().find(|c| {
            c.name.eq_ignore_ascii_case(target)
                || c.name_normalized
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(target))
        }) {
            return Ok((ch.id.clone(), Some(format!("#{}", ch.name))));
        }

        Err(AppError::NotFound(format!(
            "Channel '{raw}' not found in workspace"
        )))
    }

    /// Resolve `@username`, display name, email, or `U...` ID to a Slack user ID.
    pub async fn resolve_user_id(&self, raw: &str) -> Result<String, AppError> {
        let trimmed = raw.trim().trim_start_matches('@');
        if trimmed.is_empty() {
            return Err(AppError::Validation("user must not be empty".to_string()));
        }
        if is_slack_user_id(trimmed) {
            return Ok(trimmed.to_string());
        }
        let users = self.all_users().await?;
        if let Some(u) = users.iter().find(|u| {
            u.name.eq_ignore_ascii_case(trimmed)
                || u.profile.display_name.eq_ignore_ascii_case(trimmed)
                || u.real_name.eq_ignore_ascii_case(trimmed)
                || u.profile
                    .email
                    .as_deref()
                    .is_some_and(|e| e.eq_ignore_ascii_case(trimmed))
        }) {
            return Ok(u.id.clone());
        }
        Err(AppError::NotFound(format!("User '{raw}' not found")))
    }

    async fn lookup_channel_name(&self, channel_id: &str) -> Option<String> {
        let channels = self.all_channels().await.ok()?;
        let ch = channels.iter().find(|c| c.id == channel_id)?;
        if !ch.name.is_empty() {
            Some(format!("#{}", ch.name))
        } else if ch.is_im
            && let Some(uid) = &ch.user
        {
            let users = self.all_users().await.ok().unwrap_or_default();
            users
                .iter()
                .find(|u| u.id == *uid)
                .map(|u| format!("@{}", u.name))
                .or_else(|| Some(format!("dm:{uid}")))
        } else {
            None
        }
    }

    async fn user_map(&self) -> HashMap<String, String> {
        if self.cache.get_users().is_none() {
            let _ = self.all_users().await;
        }
        self.cache.user_name_map()
    }

    fn enrich_channel(ch: &SlackChannel, users: &HashMap<String, String>) -> EnrichedChannel {
        let name = if !ch.name.is_empty() {
            ch.name.clone()
        } else if ch.is_im
            && let Some(uid) = &ch.user
        {
            users
                .get(uid)
                .cloned()
                .unwrap_or_else(|| format!("dm:{uid}"))
        } else {
            ch.id.clone()
        };

        let topic = ch
            .topic
            .as_ref()
            .map(|t| t.value.trim().to_string())
            .filter(|s| !s.is_empty());
        let purpose = ch
            .purpose
            .as_ref()
            .map(|p| p.value.trim().to_string())
            .filter(|s| !s.is_empty());

        EnrichedChannel {
            id: ch.id.clone(),
            name,
            channel_type: ch.channel_type().to_string(),
            is_archived: ch.is_archived,
            is_member: ch.is_member,
            topic,
            purpose,
            num_members: ch.num_members,
            dm_user_id: ch.user.clone(),
            unread_count: ch.unread_count_display.or(ch.unread_count),
            last_read: ch.last_read.clone(),
        }
    }

    fn enrich_message(
        msg: SlackMessage,
        channel_id: Option<String>,
        channel_name: Option<String>,
        users: &HashMap<String, String>,
    ) -> EnrichedMessage {
        let user_name = msg
            .user
            .as_deref()
            .and_then(|uid| users.get(uid).cloned())
            .or_else(|| msg.username.clone())
            .or_else(|| msg.bot_id.as_ref().map(|b| format!("bot:{b}")));

        EnrichedMessage {
            ts: msg.ts,
            channel_id,
            channel_name,
            user_id: msg.user,
            user_name,
            text: msg.text,
            thread_ts: msg.thread_ts,
            reply_count: msg.reply_count,
            subtype: msg.subtype,
            reactions: msg.reactions,
            permalink: msg.permalink,
        }
    }

    // -------------------------------------------------------------------------
    // Core 9 Parity Tools
    // -------------------------------------------------------------------------

    /// 1. `channels_list`
    pub async fn channels_list(&self, p: ChannelsListParams) -> Result<Value, AppError> {
        let types = p
            .channel_types
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("public_channel,private_channel")
            .to_string();
        let limit = p.limit.unwrap_or(100).clamp(1, 1000);
        let include_archived = p.include_archived.unwrap_or(false);
        let include_unreads = p.include_unreads.unwrap_or(false);

        let mut params = vec![
            ("types", types),
            ("exclude_archived", (!include_archived).to_string()),
            ("limit", limit.to_string()),
        ];
        if let Some(cursor) = p.cursor.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("cursor", cursor.to_string()));
        }

        let resp = self.api.get("conversations.list", &params).await?;
        let mut raw_channels: Vec<SlackChannel> = resp
            .get("channels")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| serde_json::from_value(v.clone()).ok())
                    .collect()
            })
            .unwrap_or_default();

        let next_cursor = resp
            .get("response_metadata")
            .and_then(|m| m.get("next_cursor"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        if let Some(filter) = p.filter.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let needle = filter.to_ascii_lowercase();
            raw_channels.retain(|c| {
                c.name.to_ascii_lowercase().contains(&needle)
                    || c.id.to_ascii_lowercase().contains(&needle)
                    || c.topic
                        .as_ref()
                        .is_some_and(|t| t.value.to_ascii_lowercase().contains(&needle))
                    || c.purpose
                        .as_ref()
                        .is_some_and(|pu| pu.value.to_ascii_lowercase().contains(&needle))
            });
        }

        if include_unreads {
            for ch in raw_channels.iter_mut().take(25) {
                if let Ok(info) = self
                    .api
                    .get("conversations.info", &[("channel", ch.id.clone())])
                    .await
                    && let Some(c) = info.get("channel")
                    && let Ok(detailed) = serde_json::from_value::<SlackChannel>(c.clone())
                {
                    ch.unread_count = detailed.unread_count;
                    ch.unread_count_display = detailed.unread_count_display;
                    ch.last_read = detailed.last_read;
                }
            }
        }

        let users = self.user_map().await;
        let enriched: Vec<EnrichedChannel> = raw_channels
            .iter()
            .map(|c| Self::enrich_channel(c, &users))
            .collect();

        Ok(json!({
            "channels": enriched,
            "count": enriched.len(),
            "next_cursor": next_cursor,
        }))
    }

    /// 2. `conversations_history`
    pub async fn conversations_history(
        &self,
        p: ConversationsHistoryParams,
    ) -> Result<Value, AppError> {
        let (channel_id, channel_name) = self.resolve_channel(&p.channel_id).await?;
        let limit = p.limit.unwrap_or(25).clamp(1, 200);

        let mut params = vec![
            ("channel", channel_id.clone()),
            ("limit", limit.to_string()),
        ];
        if let Some(oldest) = p.oldest.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("oldest", oldest.to_string()));
        }
        if let Some(latest) = p.latest.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("latest", latest.to_string()));
        }
        if let Some(cursor) = p.cursor.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("cursor", cursor.to_string()));
        }
        if let Some(inclusive) = p.inclusive {
            params.push(("inclusive", inclusive.to_string()));
        }

        let resp = self.api.get("conversations.history", &params).await?;
        let has_more = resp
            .get("has_more")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let next_cursor = resp
            .get("response_metadata")
            .and_then(|m| m.get("next_cursor"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        let users = self.user_map().await;
        let messages: Vec<EnrichedMessage> = resp
            .get("messages")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| serde_json::from_value::<SlackMessage>(v.clone()).ok())
                    .map(|m| {
                        Self::enrich_message(
                            m,
                            Some(channel_id.clone()),
                            channel_name.clone(),
                            &users,
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();

        Ok(json!({
            "channel_id": channel_id,
            "channel_name": channel_name,
            "messages": messages,
            "count": messages.len(),
            "has_more": has_more,
            "next_cursor": next_cursor,
        }))
    }

    /// 3. `conversations_replies`
    pub async fn conversations_replies(
        &self,
        p: ConversationsRepliesParams,
    ) -> Result<Value, AppError> {
        let (channel_id, channel_name) = self.resolve_channel(&p.channel_id).await?;
        let thread_ts = p.thread_ts.trim();
        if thread_ts.is_empty() {
            return Err(AppError::Validation(
                "thread_ts must not be empty".to_string(),
            ));
        }
        let limit = p.limit.unwrap_or(50).clamp(1, 200);

        let mut params = vec![
            ("channel", channel_id.clone()),
            ("ts", thread_ts.to_string()),
            ("limit", limit.to_string()),
        ];
        if let Some(oldest) = p.oldest.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("oldest", oldest.to_string()));
        }
        if let Some(latest) = p.latest.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("latest", latest.to_string()));
        }
        if let Some(cursor) = p.cursor.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("cursor", cursor.to_string()));
        }

        let resp = self.api.get("conversations.replies", &params).await?;
        let has_more = resp
            .get("has_more")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let next_cursor = resp
            .get("response_metadata")
            .and_then(|m| m.get("next_cursor"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        let users = self.user_map().await;
        let messages: Vec<EnrichedMessage> = resp
            .get("messages")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| serde_json::from_value::<SlackMessage>(v.clone()).ok())
                    .map(|m| {
                        Self::enrich_message(
                            m,
                            Some(channel_id.clone()),
                            channel_name.clone(),
                            &users,
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();

        Ok(json!({
            "channel_id": channel_id,
            "channel_name": channel_name,
            "thread_ts": thread_ts,
            "messages": messages,
            "count": messages.len(),
            "has_more": has_more,
            "next_cursor": next_cursor,
        }))
    }

    /// 4. `conversations_search_messages`
    pub async fn conversations_search_messages(
        &self,
        p: ConversationsSearchMessagesParams,
    ) -> Result<Value, AppError> {
        let mut query = p.query.trim().to_string();
        if query.is_empty() {
            return Err(AppError::Validation("query must not be empty".to_string()));
        }

        if let Some(ch) = p
            .channel
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let token = if ch.starts_with('#') || ch.starts_with('<') {
                ch.to_string()
            } else if is_slack_channel_id(ch) {
                if let Some(name) = self.lookup_channel_name(ch).await {
                    name
                } else {
                    format!("<#{ch}>")
                }
            } else {
                format!("#{ch}")
            };
            query.push_str(&format!(" in:{token}"));
        }

        if let Some(user) = p
            .from_user
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let handle = user.trim_start_matches('@');
            query.push_str(&format!(" from:@{handle}"));
        }

        let sort = p
            .sort
            .as_deref()
            .filter(|s| matches!(*s, "score" | "timestamp"))
            .unwrap_or("timestamp");
        let sort_dir = p
            .sort_dir
            .as_deref()
            .filter(|s| matches!(*s, "asc" | "desc"))
            .unwrap_or("desc");
        let count = p.count.unwrap_or(20).clamp(1, 100);
        let page = p.page.unwrap_or(1).max(1);

        let resp = self
            .api
            .get(
                "search.messages",
                &[
                    ("query", query.clone()),
                    ("sort", sort.to_string()),
                    ("sort_dir", sort_dir.to_string()),
                    ("count", count.to_string()),
                    ("page", page.to_string()),
                ],
            )
            .await?;

        let users = self.user_map().await;
        let messages_block = resp.get("messages").cloned().unwrap_or(Value::Null);
        let total = messages_block
            .get("total")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let paging = messages_block.get("paging").cloned().unwrap_or(Value::Null);

        let matches: Vec<EnrichedMessage> = messages_block
            .get("matches")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .map(|m| {
                        let ch_id = m
                            .get("channel")
                            .and_then(|c| c.get("id"))
                            .and_then(Value::as_str)
                            .map(ToString::to_string);
                        let ch_name = m
                            .get("channel")
                            .and_then(|c| c.get("name"))
                            .and_then(Value::as_str)
                            .map(|n| format!("#{n}"));
                        let parsed: SlackMessage =
                            serde_json::from_value(m.clone()).unwrap_or_default();
                        Self::enrich_message(parsed, ch_id, ch_name, &users)
                    })
                    .collect()
            })
            .unwrap_or_default();

        Ok(json!({
            "query": query,
            "total": total,
            "paging": paging,
            "matches": matches,
            "count": matches.len(),
        }))
    }

    /// 5. `conversations_unreads`
    pub async fn conversations_unreads(
        &self,
        p: ConversationsUnreadsParams,
    ) -> Result<Value, AppError> {
        let types = p
            .channel_types
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("public_channel,private_channel,mpim,im");
        let include_previews = p.include_previews.unwrap_or(true);
        let limit = p.limit.unwrap_or(40).clamp(1, 100) as usize;

        let (items, _) = self
            .api
            .paginate_get(
                "users.conversations",
                &[
                    ("types", types.to_string()),
                    ("exclude_archived", "true".to_string()),
                    ("limit", "100".to_string()),
                ],
                "channels",
                3,
            )
            .await?;

        let channels: Vec<SlackChannel> = items
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .take(limit)
            .collect();

        let users = self.user_map().await;
        let mut unread_channels = Vec::new();
        let mut total_unread: u64 = 0;

        for ch in &channels {
            let info = match self
                .api
                .get("conversations.info", &[("channel", ch.id.clone())])
                .await
            {
                Ok(v) => v,
                Err(_) => continue,
            };

            let detailed: SlackChannel = match info
                .get("channel")
                .cloned()
                .and_then(|c| serde_json::from_value(c).ok())
            {
                Some(c) => c,
                None => continue,
            };

            let unread = detailed
                .unread_count_display
                .or(detailed.unread_count)
                .unwrap_or(0);
            if unread == 0 {
                continue;
            }

            total_unread = total_unread.saturating_add(unread);
            let enriched = Self::enrich_channel(&detailed, &users);

            let previews = if include_previews {
                let mut h_params = vec![
                    ("channel", detailed.id.clone()),
                    ("limit", unread.min(3).to_string()),
                ];
                if let Some(last_read) = detailed.last_read.as_deref().filter(|s| !s.is_empty()) {
                    h_params.push(("oldest", last_read.to_string()));
                }
                self.api
                    .get("conversations.history", &h_params)
                    .await
                    .ok()
                    .and_then(|r| r.get("messages").cloned())
                    .and_then(|v| v.as_array().cloned())
                    .map(|arr| {
                        arr.into_iter()
                            .filter_map(|v| serde_json::from_value::<SlackMessage>(v).ok())
                            .map(|m| {
                                Self::enrich_message(
                                    m,
                                    Some(detailed.id.clone()),
                                    Some(enriched.name.clone()),
                                    &users,
                                )
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            } else {
                Vec::new()
            };

            unread_channels.push(json!({
                "channel": enriched,
                "unread_count": unread,
                "previews": previews,
            }));
        }

        Ok(json!({
            "inspected_channels": channels.len(),
            "unread_channel_count": unread_channels.len(),
            "total_unread_messages": total_unread,
            "unreads": unread_channels,
        }))
    }

    /// 6. `conversations_add_message` (write-guarded)
    pub async fn conversations_add_message(
        &self,
        p: ConversationsAddMessageParams,
    ) -> Result<Value, AppError> {
        let text = p.text.trim();
        if text.is_empty() {
            return Err(AppError::Validation("text must not be empty".to_string()));
        }

        let (channel_id, channel_name) = self.resolve_channel(&p.channel_id).await?;
        require_write_allowed(
            &self.config,
            "conversations_add_message",
            &channel_id,
            channel_name.as_deref(),
        )?;

        let mut body = json!({
            "channel": channel_id,
            "text": text,
            "mrkdwn": p.mrkdwn.unwrap_or(true),
        });
        if let Some(thread_ts) = p
            .thread_ts
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            body["thread_ts"] = Value::String(thread_ts.to_string());
            if p.reply_broadcast.unwrap_or(false) {
                body["reply_broadcast"] = Value::Bool(true);
            }
        }

        let resp = self.api.post_json("chat.postMessage", &body).await?;
        Ok(json!({
            "ok": true,
            "channel_id": resp.get("channel").and_then(Value::as_str).unwrap_or(&channel_id),
            "channel_name": channel_name,
            "ts": resp.get("ts").cloned().unwrap_or(Value::Null),
            "message": resp.get("message").cloned().unwrap_or(Value::Null),
        }))
    }

    /// 7. `users_search`
    pub async fn users_search(&self, p: UsersSearchParams) -> Result<Value, AppError> {
        let users = self.all_users().await?;
        let query = p
            .query
            .as_deref()
            .map(str::trim)
            .map(|s| s.trim_start_matches('@').to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        let include_bots = p.include_bots.unwrap_or(false);
        let include_deleted = p.include_deleted.unwrap_or(false);
        let limit = p.limit.unwrap_or(25).clamp(1, 200) as usize;

        let matched: Vec<EnrichedUser> = users
            .into_iter()
            .filter(|u| include_bots || !u.is_bot)
            .filter(|u| include_deleted || !u.deleted)
            .filter(|u| {
                let Some(q) = &query else { return true };
                u.id.to_ascii_lowercase().contains(q)
                    || u.name.to_ascii_lowercase().contains(q)
                    || u.real_name.to_ascii_lowercase().contains(q)
                    || u.profile.display_name.to_ascii_lowercase().contains(q)
                    || u.profile.real_name.to_ascii_lowercase().contains(q)
                    || u.profile
                        .email
                        .as_deref()
                        .is_some_and(|e| e.to_ascii_lowercase().contains(q))
            })
            .take(limit)
            .map(|u| EnrichedUser {
                display_name: u.best_display_name(),
                id: u.id,
                username: u.name,
                real_name: u.real_name,
                email: u.profile.email,
                title: u.profile.title.filter(|t| !t.trim().is_empty()),
                tz: u.tz,
                is_bot: u.is_bot,
                deleted: u.deleted,
            })
            .collect();

        Ok(json!({
            "users": matched,
            "count": matched.len(),
        }))
    }

    /// 8. `usergroups_list`
    pub async fn usergroups_list(&self, p: UsergroupsListParams) -> Result<Value, AppError> {
        let resp = self
            .api
            .get(
                "usergroups.list",
                &[
                    ("include_count", p.include_count.unwrap_or(true).to_string()),
                    (
                        "include_disabled",
                        p.include_disabled.unwrap_or(false).to_string(),
                    ),
                    ("include_users", p.include_users.unwrap_or(true).to_string()),
                ],
            )
            .await?;

        let usergroups: Vec<SlackUsergroup> = resp
            .get("usergroups")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| serde_json::from_value(v.clone()).ok())
                    .collect()
            })
            .unwrap_or_default();

        Ok(json!({
            "usergroups": usergroups,
            "count": usergroups.len(),
        }))
    }

    /// 9. `usergroups_me`
    pub async fn usergroups_me(&self, p: UsergroupsMeParams) -> Result<Value, AppError> {
        let me = self.auth_test().await?;
        let resp = self
            .api
            .get(
                "usergroups.list",
                &[
                    ("include_count", "true".to_string()),
                    (
                        "include_disabled",
                        p.include_disabled.unwrap_or(false).to_string(),
                    ),
                    ("include_users", "true".to_string()),
                ],
            )
            .await?;

        let mine: Vec<SlackUsergroup> = resp
            .get("usergroups")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| serde_json::from_value::<SlackUsergroup>(v.clone()).ok())
                    .filter(|ug| ug.users.iter().any(|uid| uid == &me.user_id))
                    .collect()
            })
            .unwrap_or_default();

        Ok(json!({
            "user_id": me.user_id,
            "user": me.user,
            "usergroups": mine,
            "count": mine.len(),
        }))
    }

    // -------------------------------------------------------------------------
    // High-Value Additions
    // -------------------------------------------------------------------------

    /// 10. `workspace_info`
    pub async fn workspace_info(&self) -> Result<Value, AppError> {
        let auth = self.auth_test().await?;
        let team = self
            .api
            .get("team.info", &[])
            .await
            .ok()
            .and_then(|v| v.get("team").cloned());
        Ok(json!({
            "auth": auth,
            "team": team,
        }))
    }

    /// 11. `conversations_info`
    pub async fn conversations_info(&self, p: ConversationsInfoParams) -> Result<Value, AppError> {
        let (channel_id, _) = self.resolve_channel(&p.channel_id).await?;
        let resp = self
            .api
            .get(
                "conversations.info",
                &[
                    ("channel", channel_id),
                    (
                        "include_num_members",
                        p.include_num_members.unwrap_or(true).to_string(),
                    ),
                ],
            )
            .await?;
        let channel: SlackChannel = resp
            .get("channel")
            .cloned()
            .ok_or_else(|| {
                AppError::Internal("Missing 'channel' in conversations.info".to_string())
            })
            .and_then(|v| {
                serde_json::from_value(v)
                    .map_err(|e| AppError::Internal(format!("Decode conversations.info: {e}")))
            })?;
        let users = self.user_map().await;
        Ok(json!({
            "channel": Self::enrich_channel(&channel, &users),
        }))
    }

    /// 12. `pins_list`
    pub async fn pins_list(&self, p: PinsListParams) -> Result<Value, AppError> {
        let (channel_id, channel_name) = self.resolve_channel(&p.channel_id).await?;
        let resp = self
            .api
            .get("pins.list", &[("channel", channel_id.clone())])
            .await?;
        let items = resp
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        Ok(json!({
            "channel_id": channel_id,
            "channel_name": channel_name,
            "items": items,
            "count": items.len(),
        }))
    }

    /// 13. `files_list`
    pub async fn files_list(&self, p: FilesListParams) -> Result<Value, AppError> {
        let mut params = vec![
            ("count", p.count.unwrap_or(20).clamp(1, 100).to_string()),
            ("page", p.page.unwrap_or(1).max(1).to_string()),
        ];
        if let Some(ch) = p
            .channel_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let (cid, _) = self.resolve_channel(ch).await?;
            params.push(("channel", cid));
        }
        if let Some(u) = p.user.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let uid = self.resolve_user_id(u).await?;
            params.push(("user", uid));
        }
        if let Some(t) = p.types.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("types", t.to_string()));
        }

        let resp = self.api.get("files.list", &params).await?;
        let files = resp
            .get("files")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let paging = resp.get("paging").cloned().unwrap_or(Value::Null);
        Ok(json!({
            "files": files,
            "count": files.len(),
            "paging": paging,
        }))
    }

    /// 14. `reactions_get`
    pub async fn reactions_get(&self, p: ReactionsGetParams) -> Result<Value, AppError> {
        let (channel_id, channel_name) = self.resolve_channel(&p.channel_id).await?;
        let ts = p.timestamp.trim();
        if ts.is_empty() {
            return Err(AppError::Validation(
                "timestamp must not be empty".to_string(),
            ));
        }
        let resp = self
            .api
            .get(
                "reactions.get",
                &[
                    ("channel", channel_id.clone()),
                    ("timestamp", ts.to_string()),
                    ("full", "true".to_string()),
                ],
            )
            .await?;
        Ok(json!({
            "channel_id": channel_id,
            "channel_name": channel_name,
            "timestamp": ts,
            "message": resp.get("message").cloned().unwrap_or(Value::Null),
        }))
    }

    /// 15. `reactions_add` (write-guarded)
    pub async fn reactions_add(&self, p: ReactionMutateParams) -> Result<Value, AppError> {
        let (channel_id, channel_name) = self.resolve_channel(&p.channel_id).await?;
        require_write_allowed(
            &self.config,
            "reactions_add",
            &channel_id,
            channel_name.as_deref(),
        )?;
        let emoji = p.name.trim().trim_matches(':');
        if emoji.is_empty() {
            return Err(AppError::Validation(
                "emoji name must not be empty".to_string(),
            ));
        }
        self.api
            .post_json(
                "reactions.add",
                &json!({
                    "channel": channel_id,
                    "timestamp": p.timestamp.trim(),
                    "name": emoji,
                }),
            )
            .await?;
        Ok(json!({
            "ok": true,
            "channel_id": channel_id,
            "timestamp": p.timestamp.trim(),
            "name": emoji,
        }))
    }

    /// 16. `reactions_remove` (write-guarded)
    pub async fn reactions_remove(&self, p: ReactionMutateParams) -> Result<Value, AppError> {
        let (channel_id, channel_name) = self.resolve_channel(&p.channel_id).await?;
        require_write_allowed(
            &self.config,
            "reactions_remove",
            &channel_id,
            channel_name.as_deref(),
        )?;
        let emoji = p.name.trim().trim_matches(':');
        if emoji.is_empty() {
            return Err(AppError::Validation(
                "emoji name must not be empty".to_string(),
            ));
        }
        self.api
            .post_json(
                "reactions.remove",
                &json!({
                    "channel": channel_id,
                    "timestamp": p.timestamp.trim(),
                    "name": emoji,
                }),
            )
            .await?;
        Ok(json!({
            "ok": true,
            "channel_id": channel_id,
            "timestamp": p.timestamp.trim(),
            "name": emoji,
        }))
    }

    /// 17. `conversations_mark` (write-guarded)
    pub async fn conversations_mark(&self, p: ConversationsMarkParams) -> Result<Value, AppError> {
        let (channel_id, channel_name) = self.resolve_channel(&p.channel_id).await?;
        require_write_allowed(
            &self.config,
            "conversations_mark",
            &channel_id,
            channel_name.as_deref(),
        )?;
        let ts = p.ts.trim();
        if ts.is_empty() {
            return Err(AppError::Validation("ts must not be empty".to_string()));
        }
        self.api
            .post_json(
                "conversations.mark",
                &json!({
                    "channel": channel_id,
                    "ts": ts,
                }),
            )
            .await?;
        Ok(json!({
            "ok": true,
            "channel_id": channel_id,
            "ts": ts,
        }))
    }

    // -------------------------------------------------------------------------
    // MCP Resources: slack://{team}/channels & slack://{team}/users
    // -------------------------------------------------------------------------

    /// Render the `slack://{team}/channels` resource as JSON.
    pub async fn resource_channels(&self) -> Result<Value, AppError> {
        let channels = self.all_channels().await?;
        let users = self.user_map().await;
        let enriched: Vec<EnrichedChannel> = channels
            .iter()
            .map(|c| Self::enrich_channel(c, &users))
            .collect();
        Ok(json!({
            "channels": enriched,
            "count": enriched.len(),
        }))
    }

    /// Render the `slack://{team}/users` resource as JSON.
    pub async fn resource_users(&self) -> Result<Value, AppError> {
        let users = self.all_users().await?;
        let enriched: Vec<EnrichedUser> = users
            .into_iter()
            .map(|u| EnrichedUser {
                display_name: u.best_display_name(),
                id: u.id,
                username: u.name,
                real_name: u.real_name,
                email: u.profile.email,
                title: u.profile.title.filter(|t| !t.trim().is_empty()),
                tz: u.tz,
                is_bot: u.is_bot,
                deleted: u.deleted,
            })
            .collect();
        Ok(json!({
            "users": enriched,
            "count": enriched.len(),
        }))
    }
}

fn is_slack_channel_id(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 9
        && matches!(bytes[0], b'C' | b'G' | b'D')
        && bytes[1..]
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

fn is_slack_user_id(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 9
        && matches!(bytes[0], b'U' | b'W')
        && bytes[1..]
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}
