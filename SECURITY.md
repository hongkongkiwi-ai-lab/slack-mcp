# Security Policy

## Secret Handling & Redaction
- Slack tokens (`xoxp-*`, `xoxb-*`, `xoxc-*`, `xoxa-*`, `xapp-*`) and `Authorization: Bearer ...` headers are never logged and are automatically redacted from all error strings and MCP tool error responses.
- HTTP transport authentication uses constant-time comparison when `MCP_HTTP_BEARER_TOKEN` / `MCP_TOKEN` is configured.

## Write Safety
- All mutating tools (`conversations_add_message`, `reactions_add`, `reactions_remove`, `conversations_mark`) are **disabled by default**.
- Writes require explicitly setting `SLACK_MCP_ADD_MESSAGE_TOOL=true` or passing `--allow-writes`.
- Optional channel scoping (`SLACK_MCP_ALLOWED_CHANNELS`) restricts writes to an explicit allowlist of channel IDs or `#channel-names`.

## Reporting a Vulnerability
Please report security issues privately via GitHub Security Advisories on `hongkongkiwi-ai-lab/slack-mcp`.
