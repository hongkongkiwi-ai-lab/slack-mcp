import test from "node:test";
import assert from "node:assert/strict";
import { createHandler, TOOL_DEFINITIONS, redactSecrets } from "./src/index.js";

function makeRequest(path, { method = "POST", body, headers = {} } = {}) {
  return new Request(`https://worker.example${path}`, {
    method,
    headers: {
      ...(body !== undefined ? { "content-type": "application/json" } : {}),
      ...headers,
    },
    body: body !== undefined ? (typeof body === "string" ? body : JSON.stringify(body)) : undefined,
  });
}

test("GET /health returns ok", async () => {
  const handler = createHandler();
  const res = await handler.fetch(makeRequest("/health", { method: "GET" }), {});
  assert.equal(res.status, 200);
  const json = await res.json();
  assert.equal(json.status, "ok");
  assert.equal(json.server, "slack-mcp");
});

test("POST /mcp enforces optional MCP_TOKEN bearer auth", async () => {
  const handler = createHandler();
  const env = { MCP_TOKEN: "secret-mcp-token", SLACK_MCP_XOXP_TOKEN: "xoxp-test-token" };
  const missing = await handler.fetch(
    makeRequest("/mcp", { body: { jsonrpc: "2.0", id: 1, method: "ping" } }),
    env
  );
  assert.equal(missing.status, 401);

  const valid = await handler.fetch(
    makeRequest("/mcp", {
      body: { jsonrpc: "2.0", id: 1, method: "ping" },
      headers: { authorization: "Bearer secret-mcp-token" },
    }),
    env
  );
  assert.equal(valid.status, 200);
  const body = await valid.json();
  assert.deepEqual(body, { jsonrpc: "2.0", id: 1, result: {} });
});

test("initialize and notifications/initialized", async () => {
  const handler = createHandler();
  const initRes = await handler.fetch(
    makeRequest("/mcp", {
      body: { jsonrpc: "2.0", id: 1, method: "initialize", params: { protocolVersion: "2025-03-26" } },
    }),
    {}
  );
  assert.equal(initRes.status, 200);
  const initJson = await initRes.json();
  assert.equal(initJson.result.protocolVersion, "2025-03-26");
  assert.equal(initJson.result.serverInfo.name, "slack-mcp");

  const notifRes = await handler.fetch(
    makeRequest("/mcp", { body: { jsonrpc: "2.0", method: "notifications/initialized" } }),
    {}
  );
  assert.equal(notifRes.status, 202);
});

test("tools/list exposes all 18 Slack MCP tools and respects SLACK_MCP_ENABLED_TOOLS", async () => {
  const handler = createHandler();
  const allRes = await handler.fetch(
    makeRequest("/mcp", { body: { jsonrpc: "2.0", id: 2, method: "tools/list" } }),
    {}
  );
  const allJson = await allRes.json();
  assert.equal(allJson.result.tools.length, TOOL_DEFINITIONS.length);
  assert.equal(TOOL_DEFINITIONS.length, 18);

  const filteredRes = await handler.fetch(
    makeRequest("/mcp", { body: { jsonrpc: "2.0", id: 3, method: "tools/list" } }),
    { SLACK_MCP_ENABLED_TOOLS: "channels_list,users_search" }
  );
  const filteredJson = await filteredRes.json();
  assert.deepEqual(
    filteredJson.result.tools.map((t) => t.name),
    ["channels_list", "users_search"]
  );
});

test("write-guard blocks conversations_add_message by default and auth_test calls Slack API", async () => {
  const calls = [];
  const mockFetch = async (url, init) => {
    calls.push({ url, method: init.method, auth: init.headers.Authorization });
    return new Response(
      JSON.stringify({ ok: true, team: "Yoked App", user: "andy", team_id: "T0ADQG784MS", user_id: "U0A0GUCC5ME" }),
      { status: 200, headers: { "content-type": "application/json" } }
    );
  };
  const handler = createHandler(mockFetch);
  const env = { SLACK_MCP_XOXP_TOKEN: "xoxp-mock-secret" };

  const blocked = await handler.fetch(
    makeRequest("/mcp", {
      body: {
        jsonrpc: "2.0",
        id: 4,
        method: "tools/call",
        params: { name: "conversations_add_message", arguments: { channel_id: "C123", text: "hi" } },
      },
    }),
    env
  );
  const blockedJson = await blocked.json();
  assert.equal(blockedJson.result.isError, true);
  assert.match(blockedJson.result.content[0].text, /Write operation denied/);

  const okRes = await handler.fetch(
    makeRequest("/mcp", {
      body: { jsonrpc: "2.0", id: 5, method: "tools/call", params: { name: "auth_test", arguments: {} } },
    }),
    env
  );
  const okJson = await okRes.json();
  assert.equal(okJson.result.isError, false);
  assert.equal(okJson.result.structuredContent.team, "Yoked App");
  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, "https://slack.com/api/auth.test");
});

test("redactSecrets strips Slack tokens and Bearer headers", () => {
  const out = redactSecrets("Authorization: Bearer xoxp-123-abc failed with xoxb-999-xyz");
  assert.ok(!out.includes("123-abc"));
  assert.ok(!out.includes("999-xyz"));
});
