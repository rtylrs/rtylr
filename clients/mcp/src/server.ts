import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import type { AxiosInstance } from "axios";

import { createClient } from "./client.js";
import { ALL_TOOLS } from "./tools/index.js";
import { jsonSchemaToZodShape, type Tool } from "./tools/types.js";

function resolveVersion(): string {
  try {
    const pkgPath = join(
      dirname(fileURLToPath(import.meta.url)),
      "../package.json",
    );
    const pkg = JSON.parse(readFileSync(pkgPath, "utf8")) as {
      version?: string;
    };
    return pkg.version ?? "0.0.0";
  } catch {
    return "0.0.0";
  }
}

export function createRtylrMcpServer(
  api: AxiosInstance = createClient(),
  tools: Tool[] = ALL_TOOLS,
): McpServer {
  const server = new McpServer({
    name: "rtylr-mcp",
    version: resolveVersion(),
  });

  for (const tool of tools) {
    server.registerTool(
      tool.name,
      {
        description: tool.description,
        inputSchema: jsonSchemaToZodShape(tool.inputSchema) as any,
        annotations: { readOnlyHint: tool.readOnly === true },
      },
      (async (args: Record<string, unknown>) => {
        return tool.handler((args ?? {}) as Record<string, unknown>, api);
      }) as any,
    );
  }

  return server;
}
