import assert from "node:assert/strict";
import { test } from "node:test";
import type { AxiosInstance } from "axios";

import { ALL_TOOLS, HOSTED_TOOLS } from "../src/tools/index.js";
import type { Tool } from "../src/tools/types.js";
import { backendGetRoutes, matchesRoute } from "./backend-routes.js";

interface Call {
  method: string;
  url: URL;
}

async function run(
  tool: Tool,
  input: Record<string, unknown>,
  data: unknown = {},
) {
  const calls: Call[] = [];
  const record = (method: string) => async (url: string) => {
    calls.push({ method, url: new URL(url, "http://api.test") });
    return { data };
  };
  const api = {
    get: record("GET"),
    post: record("POST"),
    put: record("PUT"),
    patch: record("PATCH"),
    delete: record("DELETE"),
  } as unknown as AxiosInstance;
  const result = await tool.handler(input, api);
  return { calls, result };
}

function named(name: string): Tool {
  const tool = ALL_TOOLS.find((candidate) => candidate.name === name);
  assert.ok(tool, `${name} is registered`);
  return tool;
}

function sampleInput(tool: Tool): Record<string, unknown> {
  return Object.fromEntries(
    Object.entries(tool.inputSchema.properties).map(([key, prop]) => [
      key,
      prop.enum?.[0] ?? "7",
    ]),
  );
}

const routes = backendGetRoutes();

for (const tool of HOSTED_TOOLS) {
  test(`${tool.name} reads a route the backend serves`, async () => {
    const { calls } = await run(tool, sampleInput(tool));
    assert.ok(calls.length > 0);
    for (const { method, url } of calls) {
      assert.equal(method, "GET");
      assert.ok(
        routes.some((route) => matchesRoute(route, url.pathname)),
        `no backend route for GET ${url.pathname}`,
      );
    }
  });
}

test("the hosted tools leave out everything that writes or uses a local login", async () => {
  const hosted = new Set(HOSTED_TOOLS.map((tool) => tool.name));
  assert.ok(hosted.size > 40);
  assert.ok(!hosted.has("auth_status"));
  assert.ok(!hosted.has("auth_logout"));
  for (const tool of ALL_TOOLS) {
    if (tool.name.startsWith("auth_")) continue;
    const { calls } = await run(tool, sampleInput(tool), {
      automations: [{ id: "7" }],
    });
    const writes = calls.some((call) => call.method !== "GET");
    if (writes) assert.ok(!hosted.has(tool.name), `${tool.name} writes`);
  }
  assert.ok(!hosted.has("crm_toggle_automation"));
});

test("listing invoices sends the filters the API reads", async () => {
  const { calls } = await run(named("finance_list_invoices"), {
    status: "paid",
    search: "Acme",
    page: "2",
    page_size: "10",
  });
  assert.equal(
    calls[0].url.search,
    "?status=paid&search=Acme&page=2&page_size=10",
  );
});

test("profit and loss asks for one reporting period", async () => {
  const { calls } = await run(named("finance_profit_loss"), {
    period: "quarter",
    date: "2026-10-01",
  });
  assert.equal(calls[0].url.search, "?period=quarter&date=2026-10-01");
});

test("task comments come from the task detail", async () => {
  const { result } = await run(
    named("flow_list_comments"),
    { task_id: "7" },
    {
      task: { id: "7", title: "Private" },
      comments: [{ id: "1", content: "Hi" }],
    },
  );
  assert.deepEqual(JSON.parse(result.content[0].text), [
    { id: "1", content: "Hi" },
  ]);
});

test("one POS session is picked out of the session list", async () => {
  const { result } = await run(
    named("pos_get_session"),
    { session_id: "7" },
    { sessions: [{ id: "6" }, { id: "7", status: "open" }] },
  );
  assert.deepEqual(JSON.parse(result.content[0].text), {
    id: "7",
    status: "open",
  });
});

test("a missing menu item is reported as an error", async () => {
  const { result } = await run(
    named("pos_get_menu_item"),
    { item_id: "9" },
    { items: [{ id: "7" }] },
  );
  assert.equal(result.isError, true);
});
