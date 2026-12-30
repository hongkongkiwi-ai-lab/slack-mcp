---
name: slack-mcp
description: Pure-Rust + WASM Model Context Protocol (MCP) server for Slack (stdio, Streamable HTTP, and Cloudflare Workers).
---

# Slack MCP Server (`slack-mcp`)

## When to use
Use `slack-mcp` to browse Slack channels, read channel history and threads, search workspace messages, check unread conversations, look up users and user groups, inspect pins/files/reactions, or post messages/reactions (when write access is enabled).

## Tools (18)
### Core Tools
- `channels_list` — List public/private/IM/MPIM channels with optional filter, pagination, and unread counts.
- `conversations_history` — Read recent messages from a channel or DM (accepts channel ID, `#channel-name`, or `@username`).
- `conversations_replies` — Read thread replies by `channel_id` and `thread_ts`.
- `conversations_search_messages` — Search messages across the workspace with optional `in_channel` and `from_user` filters.
- `conversations_unreads` — List channels/DMs with unread messages and optional message previews.
- `conversations_add_message` — Post a message or thread reply (write-guarded).
- `users_search` — Search/resolve users by username, display name, real name, email, or user ID.
- `usergroups_list` — List Slack user groups (`@handles`).
- `usergroups_me` — List user groups the authenticated user belongs to.

### Additional Tools
- `auth_test`, `workspace_info`, `conversations_info`, `pins_list`, `files_list`, `reactions_get`
- Write-guarded: `reactions_add`, `reactions_remove`, `conversations_mark`

## MCP Resources
- `slack://{team}/channels`
- `slack://{team}/users`

## Configuration
- `SLACK_MCP_XOXP_TOKEN` (user token) or `SLACK_MCP_XOXB_TOKEN` (bot token) or `SLACK_TOKEN`
- `SLACK_MCP_ADD_MESSAGE_TOOL=true` (or `--allow-writes`) to enable write tools
- `SLACK_MCP_ALLOWED_CHANNELS` (optional comma-separated allowlist for writes)
- `SLACK_MCP_ENABLED_TOOLS` (or `--enabled-tools`) to restrict exposed tools
