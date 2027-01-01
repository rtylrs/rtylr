import assert from "node:assert/strict";
import { createServer, request, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import { after, before, beforeEach, test } from "node:test";

import { createHostedServer, hostedConfig } from "../src/hosted.js";

const CLIENT_ID = "rtylr-connector";

function token(user: string, cid: string | undefined = CLIENT_ID): string {
  const part = (value: unknown) =>
    Buffer.from(JSON.stringify(value)).toString("base64url");
  return `${part({ alg: "HS256" })}.${part({ user, cid })}.signature`;
}

const ALICE = token("alice");
const BOB = token("bob");
const OTHER_CLIENT = token("alice", "rtylr-mcp");
const SESSION = `${Buffer.from("{}").toString("base64url")}.${Buffer.from('{"user":"alice"}').toString("base64url")}.signature`;

let api: Server;
let mcp: Server;
let mcpPort: number;
let apiUrl: string;
let apiDown = false;
let seen: Array<{ path: string; authorization?: string }> = [];

const listen = (server: Server) =>
  new Promise<number>((resolve) =>
    server.listen(0, "127.0.0.1", () =>
      resolve((server.address() as AddressInfo).port),
    ),
  );

before(async () => {
  api = createServer((req, res) => {
    const { authorization } = req.headers;
    seen.push({ path: req.url ?? "", authorization });
    const known = [ALICE, BOB, OTHER_CLIENT, SESSION].some(
      (value) => authorization === `Bearer ${value}`,
    );
    res.setHeader("Content-Type", "application/json");
    if (apiDown) res.statusCode = 500;
    else if (!known) res.statusCode = 401;
    const claims = known
      ? JSON.parse(
          Buffer.from(authorization!.split(".")[1], "base64url").toString(),
        )
      : {};
    res.end(JSON.stringify({ owner: claims.user }));
  });
  apiUrl = `http://127.0.0.1:${await listen(api)}`;
  mcp = createHostedServer(
    hostedConfig({
      RTYLR_MCP_PUBLIC_URL: "https://mcp.example.test",
      RTYLR_API_URL: apiUrl,
    }),
  );
  mcpPort = await listen(mcp);
});

after(() => {
  api.close();
  mcp.close();
});

beforeEach(() => {
  seen = [];
  apiDown = false;
});

interface Reply {
  status: number;
  headers: Record<string, string | string[] | undefined>;
  body: any;
}

function send(
  method: string,
  path: string,
  headers: Record<string, string> = {},
  body?: string,
): Promise<Reply> {
  return new Promise((resolve, reject) => {
    const req = request(
      {
        host: "127.0.0.1",
        port: mcpPort,
        method,
        path,
        headers: { Host: "mcp.example.test", ...headers },
      },
      (res) => {
        let text = "";
        res.on("data", (chunk) => (text += chunk));
        res.on("end", () => {
          let parsed: unknown = text;
          try {
            parsed = JSON.parse(text);
          } catch {
            // Some replies are empty.
          }
          resolve({
            status: res.statusCode ?? 0,
            headers: res.headers,
            body: parsed,
          });
        });
      },
    );
    req.on("error", reject);
    req.end(body);
  });
}

function rpc(
  method: string,
  params: unknown,
  authorization?: string,
  extra: Record<string, string> = {},
): Promise<Reply> {
  return send(
    "POST",
    "/mcp",
    {
      "Content-Type": "application/json",
      Accept: "application/json, text/event-stream",
      ...(authorization ? { Authorization: authorization } : {}),
      ...extra,
    },
    JSON.stringify({ jsonrpc: "2.0", id: 1, method, params }),
  );
}

const callWorkspaces = (bearer: string) =>
  rpc(
    "tools/call",
    { name: "flow_list_workspaces", arguments: {} },
    `Bearer ${bearer}`,
  );

test("a call without a token is pointed at the login metadata", async () => {
  const reply = await rpc("tools/list", {});
  assert.equal(reply.status, 401);
  const challenge = String(reply.headers["www-authenticate"]);
  assert.match(
    challenge,
    /resource_metadata="https:\/\/mcp\.example\.test\/\.well-known\/oauth-protected-resource\/mcp"/,
  );
  assert.match(
    challenge,
    /scope="flow:read crm:read finance:read erp:read pos:read"/,
  );
  assert.equal(seen.length, 0);
});

test("the metadata names the resource, the login service and read-only scopes", async () => {
  for (const path of [
    "/.well-known/oauth-protected-resource",
    "/.well-known/oauth-protected-resource/mcp",
  ]) {
    const reply = await send("GET", path);
    assert.equal(reply.status, 200);
    assert.equal(reply.body.resource, "https://mcp.example.test/mcp");
    assert.deepEqual(reply.body.authorization_servers, [apiUrl]);
    assert.deepEqual(reply.body.scopes_supported, [
      "flow:read",
      "crm:read",
      "finance:read",
      "erp:read",
      "pos:read",
    ]);
  }
});

test("a rejected token gets invalid_token", async () => {
  const reply = await rpc("tools/list", {}, `Bearer ${token("mallory")}`);
  assert.equal(reply.status, 401);
  assert.match(
    String(reply.headers["www-authenticate"]),
    /error="invalid_token"/,
  );
});

test("valid tokens that were not issued to the connector are refused", async () => {
  for (const other of [OTHER_CLIENT, SESSION]) {
    const reply = await callWorkspaces(other);
    assert.equal(reply.status, 401);
    assert.ok(seen.every((call) => call.path === "/common/oauth/v1/me"));
  }
});

test("an API outage is not reported as a bad login", async () => {
  apiDown = true;
  const reply = await rpc("tools/list", {}, `Bearer ${ALICE}`);
  assert.equal(reply.status, 503);
  assert.equal(reply.headers["www-authenticate"], undefined);
});

test("only read tools are listed, marked read-only", async () => {
  const reply = await rpc("tools/list", {}, `Bearer ${ALICE}`);
  assert.equal(reply.status, 200);
  const tools: Array<{
    name: string;
    annotations?: { readOnlyHint?: boolean };
  }> = reply.body.result.tools;
  const names = tools.map((tool) => tool.name);
  assert.ok(names.includes("finance_list_invoices"));
  assert.ok(!names.includes("finance_delete_invoice"));
  assert.ok(!names.includes("auth_logout"));
  assert.ok(tools.every((tool) => tool.annotations?.readOnlyHint === true));
});

test("concurrent users each reach the API with their own token", async () => {
  const replies = await Promise.all(
    Array.from({ length: 20 }, (_, i) => callWorkspaces(i % 2 ? BOB : ALICE)),
  );
  replies.forEach((reply, i) => {
    assert.equal(reply.status, 200);
    const text = JSON.parse(reply.body.result.content[0].text);
    assert.equal(text.owner, i % 2 ? "bob" : "alice");
  });
});

test("unknown hosts and origins are refused, Claude's origin is accepted", async () => {
  const auth = `Bearer ${ALICE}`;
  assert.equal(
    (await rpc("tools/list", {}, auth, { Host: "evil.test" })).status,
    403,
  );
  assert.equal(
    (await rpc("tools/list", {}, auth, { Origin: "https://evil.test" })).status,
    403,
  );
  assert.equal(
    (await rpc("tools/list", {}, auth, { Origin: "https://claude.ai" })).status,
    200,
  );
});

test("bad and oversized bodies are refused", async () => {
  const headers = {
    "Content-Type": "application/json",
    Accept: "application/json, text/event-stream",
    Authorization: `Bearer ${ALICE}`,
  };
  assert.equal((await send("POST", "/mcp", headers, "{")).status, 400);
  assert.equal(
    (await send("POST", "/mcp", headers, "x".repeat(1024 * 1024 + 1))).status,
    413,
  );
});

test("health answers without a token", async () => {
  assert.equal((await send("GET", "/health")).status, 200);
  assert.equal((await send("GET", "/nope")).status, 404);
});

test("the public URL is required and must be https outside localhost", () => {
  assert.throws(() => hostedConfig({}), /RTYLR_MCP_PUBLIC_URL/);
  assert.throws(
    () => hostedConfig({ RTYLR_MCP_PUBLIC_URL: "http://mcp.example.test" }),
    /https/,
  );
  assert.equal(
    hostedConfig({ RTYLR_MCP_PUBLIC_URL: "http://localhost:3000" }).resource,
    "http://localhost:3000/mcp",
  );
});
