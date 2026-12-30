# `slack-mcp-worker` — Pure-WASM Cloudflare Worker

Exposes `slack-mcp` over stateless Streamable HTTP (`POST /mcp` and `GET /health`) on Cloudflare Workers, compiled directly from Rust (`worker/src/lib.rs`) to `wasm32-unknown-unknown`.

## Secrets & Environment Variables

Set via `wrangler secret put`:
- `SLACK_MCP_XOXP_TOKEN` (user token, enables `search.messages` and full channel/DM visibility) or `SLACK_MCP_XOXB_TOKEN` / `SLACK_TOKEN`
- `MCP_TOKEN` (optional static Bearer token required on `POST /mcp`)

Optional `wrangler.toml` `[vars]`:
- `SLACK_API_BASE_URL` (default: `https://slack.com/api`)
- `SLACK_MCP_ADD_MESSAGE_TOOL` (`false` by default; set to `true` to enable write tools)
- `SLACK_MCP_ALLOWED_CHANNELS` (optional comma-separated channel ID/#name allowlist for writes)
- `SLACK_MCP_ENABLED_TOOLS` (optional comma-separated tool allowlist)

## Development & Verification

```bash
# Run Worker JS/protocol unit tests
npm test

# Build WASM bundle (requires worker-build)
./build.sh

# Dry-run deploy
npm run deploy:dry-run
```
