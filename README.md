# `slack-mcp`

Production-grade, **pure-Rust + WASM** Model Context Protocol (MCP) server for Slack.
Supports **stdio**, **Streamable HTTP** (Axum), and **Cloudflare Workers** (`wasm32-unknown-unknown`).

## Features
- **Pure Rust (`edition = "2024"`)** with dual feature flags:
  - `native` (default): `rmcp` stdio + `axum` Streamable HTTP, `reqwest` (rustls), `tokio`, `clap`, `tracing`
  - `wasm`: zero native/tokio-net dependencies, compiles cleanly to `wasm32-unknown-unknown`
- **Cloudflare Workers (`worker/`)**: stateless Streamable HTTP MCP endpoint (`/mcp` + `/health`) compiled from Rust via `worker-build`.
- **Typed Slack Web API client**: cursor pagination, automatic HTTP 429 `Retry-After` backoff, structured Slack error mapping (`ok: false`, `error`, `needed`, `provided`), and strict secret redaction (`xox*`, `xapp-*`, `Bearer ...`).
- **In-memory TTL cache**: resolves `#channel-name` and `@username` automatically to Slack IDs and enriches messages with readable author and channel names.
- **Write safety**: mutating tools (`conversations_add_message`, `reactions_add`, `reactions_remove`, `conversations_mark`) are disabled by default unless `SLACK_MCP_ADD_MESSAGE_TOOL=true` (or `--allow-writes`) is set, with optional channel allowlisting via `SLACK_MCP_ALLOWED_CHANNELS`.

## MCP Tools (18)

| Tool | Description | Write-guarded |
| --- | --- | --- |
| `channels_list` | List channels (`public_channel,private_channel,mpim,im`) with filter, cursor, unread counts | No |
| `conversations_history` | Fetch channel/DM messages (`C...`, `#channel`, or `@user`) | No |
| `conversations_replies` | Fetch thread replies by `channel_id` and `thread_ts` | No |
| `conversations_search_messages` | Search messages with query, `in_channel`, `from_user`, sort, pagination | No |
| `conversations_unreads` | List channels/DMs with unread messages and recent previews | No |
| `conversations_add_message` | Post a message or thread reply | **Yes** |
| `users_search` | Search/resolve workspace users by username, display name, real name, email, or ID | No |
| `usergroups_list` | List Slack user groups (`@handles`) | No |
| `usergroups_me` | List user groups the authenticated user belongs to | No |
| `auth_test` | Verify Slack auth and return user, team, and workspace URL | No |
| `workspace_info` | Workspace/team metadata + authenticated identity | No |
| `conversations_info` | Detailed channel/DM metadata | No |
| `pins_list` | List pinned items in a channel | No |
| `files_list` | List files shared in the workspace | No |
| `reactions_get` | Get emoji reactions on a message | No |
| `reactions_add` | Add an emoji reaction | **Yes** |
| `reactions_remove` | Remove an emoji reaction | **Yes** |
| `conversations_mark` | Mark a channel/DM read up to a timestamp | **Yes** |

## MCP Resources
- `slack://{team}/channels` — All accessible channels and DMs (JSON)
- `slack://{team}/users` — All workspace users (JSON)

## Quick Start

```bash
# Build & install to ~/.local/bin/slack-mcp
just install

# Run stdio MCP server
SLACK_MCP_XOXP_TOKEN=xoxp-... slack-mcp --transport stdio

# Run Streamable HTTP MCP server
SLACK_MCP_XOXP_TOKEN=xoxp-... slack-mcp --transport http --host 127.0.0.1 --port 3000
```

## Configuration

| Environment Variable | CLI Flag | Default | Description |
| --- | --- | --- | --- |
| `SLACK_MCP_XOXP_TOKEN` | — | — | Slack user token (recommended; enables `search.messages` and full channel/DM access) |
| `SLACK_MCP_XOXB_TOKEN` | — | — | Slack bot token |
| `SLACK_TOKEN` | — | — | Generic Slack token fallback |
| `SLACK_API_BASE_URL` | — | `https://slack.com/api` | Slack Web API base URL |
| `SLACK_MCP_ADD_MESSAGE_TOOL` | `--allow-writes` | `false` | Set `true` to enable mutating tools |
| `SLACK_MCP_ALLOWED_CHANNELS` | `--allowed-channels` | *(all)* | Comma-separated channel IDs or `#names` allowed for writes |
| `SLACK_MCP_ENABLED_TOOLS` | `--enabled-tools` | *(all 18)* | Comma-separated list of enabled tools |
| `SLACK_MCP_CACHE_TTL_SECS` | — | `300` | In-memory cache TTL in seconds |
| `MCP_TRANSPORT` | `--transport` | `stdio` | `stdio` or `http` |
| `MCP_HTTP_BIND_HOST` | `--host` | `127.0.0.1` | HTTP bind host |
| `MCP_HTTP_PORT` | `--port` | `3000` | HTTP bind port |
| `MCP_HTTP_BEARER_TOKEN` | — | — | Optional static Bearer token for `/mcp` |
| `HTTPS_PROXY` | `--proxy` | — | Optional outbound HTTP/HTTPS/SOCKS proxy |

## Verification

```bash
just check
```
