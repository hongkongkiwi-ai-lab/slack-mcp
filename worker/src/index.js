// Reference JS Worker & testable stateless Streamable HTTP MCP handler for Slack.
// Production Cloudflare Workers deployments compile `worker/src/lib.rs` to WASM via `build.sh`.

const SERVER_NAME = "slack-mcp";
const SERVER_VERSION = "1.0.0";
const DEFAULT_PROTOCOL_VERSION = "2025-06-18";

const WRITE_TOOLS = new Set([
  "conversations_add_message",
  "reactions_add",
  "reactions_remove",
  "conversations_mark",
]);

export const TOOL_DEFINITIONS = [
  { name: "channels_list", description: "List Slack channels (public, private, mpim, im) with optional filtering, cursor, and unreads.", inputSchema: { type: "object", properties: { channel_types: { type: "string" }, filter: { type: "string" }, cursor: { type: "string" }, limit: { type: "integer" } } } },
  { name: "conversations_history", description: "Fetch recent messages from a Slack channel or DM.", inputSchema: { type: "object", required: ["channel_id"], properties: { channel_id: { type: "string" }, limit: { type: "integer" }, oldest: { type: "string" }, latest: { type: "string" }, cursor: { type: "string" } } } },
  { name: "conversations_replies", description: "Fetch replies in a Slack message thread.", inputSchema: { type: "object", required: ["channel_id", "thread_ts"], properties: { channel_id: { type: "string" }, thread_ts: { type: "string" }, limit: { type: "integer" } } } },
  { name: "conversations_search_messages", description: "Search messages across the Slack workspace.", inputSchema: { type: "object", required: ["query"], properties: { query: { type: "string" }, sort: { type: "string" }, sort_dir: { type: "string" }, count: { type: "integer" }, page: { type: "integer" } } } },
  { name: "conversations_unreads", description: "List Slack channels and DMs with unread messages.", inputSchema: { type: "object", properties: { channel_types: { type: "string" }, include_previews: { type: "boolean" }, limit: { type: "integer" } } } },
  { name: "conversations_add_message", description: "Post a message or thread reply (write-guarded).", inputSchema: { type: "object", required: ["channel_id", "text"], properties: { channel_id: { type: "string" }, text: { type: "string" }, thread_ts: { type: "string" }, reply_broadcast: { type: "boolean" } } } },
  { name: "users_search", description: "Search or resolve Slack workspace users.", inputSchema: { type: "object", properties: { query: { type: "string" }, limit: { type: "integer" } } } },
  { name: "usergroups_list", description: "List Slack user groups (@handles).", inputSchema: { type: "object", properties: { include_count: { type: "boolean" }, include_disabled: { type: "boolean" }, include_users: { type: "boolean" } } } },
  { name: "usergroups_me", description: "List Slack user groups the authenticated user belongs to.", inputSchema: { type: "object", properties: { include_disabled: { type: "boolean" } } } },
  { name: "auth_test", description: "Verify Slack authentication and return workspace identity.", inputSchema: { type: "object", properties: {} } },
  { name: "workspace_info", description: "Get Slack workspace/team metadata.", inputSchema: { type: "object", properties: {} } },
  { name: "conversations_info", description: "Get detailed metadata for a Slack channel or DM.", inputSchema: { type: "object", required: ["channel_id"], properties: { channel_id: { type: "string" } } } },
  { name: "pins_list", description: "List pinned items in a Slack channel.", inputSchema: { type: "object", required: ["channel_id"], properties: { channel_id: { type: "string" } } } },
  { name: "files_list", description: "List files shared in the Slack workspace.", inputSchema: { type: "object", properties: { channel_id: { type: "string" }, user: { type: "string" }, types: { type: "string" }, count: { type: "integer" }, page: { type: "integer" } } } },
  { name: "reactions_get", description: "Get emoji reactions on a message.", inputSchema: { type: "object", required: ["channel_id", "timestamp"], properties: { channel_id: { type: "string" }, timestamp: { type: "string" } } } },
  { name: "reactions_add", description: "Add an emoji reaction to a message (write-guarded).", inputSchema: { type: "object", required: ["channel_id", "timestamp", "name"], properties: { channel_id: { type: "string" }, timestamp: { type: "string" }, name: { type: "string" } } } },
  { name: "reactions_remove", description: "Remove an emoji reaction from a message (write-guarded).", inputSchema: { type: "object", required: ["channel_id", "timestamp", "name"], properties: { channel_id: { type: "string" }, timestamp: { type: "string" }, name: { type: "string" } } } },
  { name: "conversations_mark", description: "Mark a channel as read up to a timestamp (write-guarded).", inputSchema: { type: "object", required: ["channel_id", "ts"], properties: { channel_id: { type: "string" }, ts: { type: "string" } } } },
];

function constantTimeEquals(a, b) {
  const enc = new TextEncoder();
  const aBytes = enc.encode(a);
  const bBytes = enc.encode(b);
  if (aBytes.length !== bBytes.length) return false;
  let diff = 0;
  for (let i = 0; i < aBytes.length; i += 1) diff |= aBytes[i] ^ bBytes[i];
  return diff === 0;
}

export function redactSecrets(input) {
  return String(input || "")
    .replace(/\b(xox[pbarcde]|xapp)-[A-Za-z0-9._-]+/gi, "$1-[REDACTED]")
    .replace(/(Bearer\s+)[A-Za-z0-9._-]+/gi, "$1[REDACTED]");
}

function jsonResponse(body, status = 200) {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

function parseCsvSet(raw) {
  const items = String(raw || "")
    .split(",")
    .map((s) => s.trim())
    .filter(Boolean);
  return items.length > 0 ? new Set(items) : null;
}

function isWriteAllowed(env, channelId) {
  const raw = String(env.SLACK_MCP_ADD_MESSAGE_TOOL || "").trim().toLowerCase();
  if (!raw || raw === "false" || raw === "0" || raw === "no" || raw === "off") return false;
  const allowlist = parseCsvSet(env.SLACK_MCP_ALLOWED_CHANNELS);
  if (allowlist && !allowlist.has(channelId)) return false;
  return true;
}

export function createHandler(fetchImpl = fetch) {
  return {
    async fetch(request, env = {}) {
      const url = new URL(request.url);
      if (request.method === "GET" && url.pathname === "/health") {
        return jsonResponse({ status: "ok", server: SERVER_NAME, version: SERVER_VERSION });
      }
      if (url.pathname !== "/mcp") {
        return new Response("Not Found", { status: 404 });
      }
      if (request.method !== "POST") {
        return new Response("Method Not Allowed", { status: 405 });
      }

      const authHeader = request.headers.get("authorization") || "";
      const bearer =
        authHeader.startsWith("Bearer ") || authHeader.startsWith("bearer ")
          ? authHeader.slice(7).trim()
          : "";

      const expected = String(env.MCP_TOKEN || env.MCP_HTTP_BEARER_TOKEN || "").trim();
      if (expected && !constantTimeEquals(bearer, expected)) {
        return new Response("Unauthorized", { status: 401 });
      }

      let rpc;
      try {
        rpc = await request.json();
      } catch (e) {
        return jsonResponse({ jsonrpc: "2.0", id: null, error: { code: -32700, message: `Parse error: ${e.message}` } });
      }

      if (rpc.method?.startsWith("notifications/") && rpc.id === undefined) {
        return new Response(null, { status: 202 });
      }

      const id = rpc.id ?? null;
      const enabledSet = parseCsvSet(env.SLACK_MCP_ENABLED_TOOLS);
      const visibleTools = enabledSet
        ? TOOL_DEFINITIONS.filter((t) => enabledSet.has(t.name))
        : TOOL_DEFINITIONS;

      if (rpc.method === "initialize") {
        return jsonResponse({
          jsonrpc: "2.0",
          id,
          result: {
            protocolVersion: rpc.params?.protocolVersion || DEFAULT_PROTOCOL_VERSION,
            capabilities: { tools: { listChanged: false }, resources: { listChanged: false } },
            serverInfo: { name: SERVER_NAME, version: SERVER_VERSION },
          },
        });
      }

      if (rpc.method === "ping") {
        return jsonResponse({ jsonrpc: "2.0", id, result: {} });
      }

      if (rpc.method === "tools/list") {
        return jsonResponse({ jsonrpc: "2.0", id, result: { tools: visibleTools } });
      }

      if (rpc.method === "tools/call") {
        const name = rpc.params?.name || "";
        const args = rpc.params?.arguments || {};

        if (enabledSet && !enabledSet.has(name)) {
          return jsonResponse({
            jsonrpc: "2.0",
            id,
            result: { content: [{ type: "text", text: `Tool disabled: ${name}` }], isError: true },
          });
        }

        if (WRITE_TOOLS.has(name) && !isWriteAllowed(env, args.channel_id || args.channel || "")) {
          return jsonResponse({
            jsonrpc: "2.0",
            id,
            result: {
              content: [{ type: "text", text: `Write operation denied for tool '${name}'` }],
              isError: true,
            },
          });
        }

        const slackToken =
          (bearer.startsWith("xox") ? bearer : "") ||
          env.SLACK_MCP_XOXP_TOKEN ||
          env.SLACK_MCP_XOXB_TOKEN ||
          env.SLACK_TOKEN ||
          "";

        const base = String(env.SLACK_API_BASE_URL || "https://slack.com/api").replace(/\/+$/, "");

        if (name === "auth_test") {
          const resp = await fetchImpl(`${base}/auth.test`, {
            method: "POST",
            headers: {
              Authorization: `Bearer ${slackToken}`,
              "Content-Type": "application/json",
            },
            body: "{}",
          });
          const data = await resp.json();
          if (data.ok === false) {
            return jsonResponse({
              jsonrpc: "2.0",
              id,
              result: {
                content: [{ type: "text", text: redactSecrets(`Slack API error (auth.test): ${data.error}`) }],
                isError: true,
              },
            });
          }
          return jsonResponse({
            jsonrpc: "2.0",
            id,
            result: {
              content: [{ type: "text", text: JSON.stringify(data, null, 2) }],
              structuredContent: data,
              isError: false,
            },
          });
        }

        return jsonResponse({
          jsonrpc: "2.0",
          id,
          result: { content: [{ type: "text", text: `Unsupported tool in JS shim: ${name}` }], isError: true },
        });
      }

      return jsonResponse({
        jsonrpc: "2.0",
        id,
        error: { code: -32601, message: `Method not found: ${rpc.method}` },
      });
    },
  };
}

export default createHandler();
