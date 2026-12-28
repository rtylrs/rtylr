#!/usr/bin/env node
import {
  createServer as createHttpServer,
  type IncomingMessage,
  type ServerResponse,
} from "node:http";
import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";

import { createHostedServer, hostedConfig } from "./hosted.js";
import { readJsonBody, sendJsonError, serveMcpRequest } from "./http.js";
import { createRtylrMcpServer } from "./server.js";

export { createRtylrMcpServer };

export function parsePort(value: string | undefined): number | null {
  if (!value || !/^\d+$/.test(value)) return null;
  const port = Number(value);
  if (!Number.isInteger(port) || port < 1 || port > 65535) {
    return null;
  }
  return port;
}

function extractPort(args: string[]): number {
  for (let i = 0; i < args.length; i++) {
    const arg = args[i];
    if (arg.startsWith("--port=")) {
      const port = parsePort(arg.slice("--port=".length));
      if (port === null) {
        process.stderr.write(`Invalid port: ${arg}\n`);
        process.exit(2);
      }
      return port;
    }
    if (arg === "--port") {
      const port = parsePort(args[i + 1]);
      if (port === null) {
        process.stderr.write(`Invalid port: ${args[i + 1] ?? ""}\n`);
        process.exit(2);
      }
      return port;
    }
  }
  return 3000;
}

async function handleHttpRequest(
  req: IncomingMessage,
  res: ServerResponse,
  port: number,
): Promise<void> {
  const pathname = req.url?.split("?", 1)[0] ?? "";
  if (pathname !== "/mcp") {
    sendJsonError(res, 404, "not_found");
    return;
  }

  let parsedBody: unknown;
  if (req.method === "POST") {
    const body = await readJsonBody(req, res);
    if (!body) return;
    parsedBody = body.value;
  }

  const allowed = {
    hosts: [`127.0.0.1:${port}`, `localhost:${port}`],
    origins: [`http://127.0.0.1:${port}`, `http://localhost:${port}`],
  };
  await serveMcpRequest(req, res, createRtylrMcpServer(), allowed, parsedBody);
}

async function main(): Promise<void> {
  const args = process.argv.slice(2);

  if (args.includes("--hosted")) {
    const config = hostedConfig(process.env);
    const port = parsePort(process.env.PORT) ?? extractPort(args);
    const server = createHostedServer(config);
    server.listen(port, "0.0.0.0", () => {
      process.stderr.write(
        `rtylr connector serving ${config.resource} on port ${port}\n`,
      );
    });
    process.once("SIGTERM", () => server.close());
    return;
  }

  const isHttp =
    args.includes("--http") ||
    args.some((a) => a === "--port" || a.startsWith("--port="));

  if (isHttp) {
    const port = extractPort(args);

    const httpServer = createHttpServer((req, res) => {
      void handleHttpRequest(req, res, port).catch((err) => {
        process.stderr.write(
          `Error handling request: ${err instanceof Error ? err.message : String(err)}\n`,
        );
        if (!res.headersSent) {
          res.writeHead(500, { "Content-Type": "application/json" });
          res.end(JSON.stringify({ error: "internal_error" }));
        } else {
          res.end();
        }
      });
    });

    httpServer.on("error", (err) => {
      const msg =
        err instanceof Error && "code" in err && err.code === "EADDRINUSE"
          ? `Port ${port} is already in use`
          : err instanceof Error
            ? err.message
            : String(err);
      process.stderr.write(`Fatal: ${msg}\n`);
      process.exit(1);
    });

    httpServer.listen(port, "127.0.0.1", () => {
      process.stderr.write(
        `rtylr-mcp HTTP server listening statelessly on http://127.0.0.1:${port}/mcp\n`,
      );
    });
  } else {
    const server = createRtylrMcpServer();
    const transport = new StdioServerTransport();
    await server.connect(transport);
  }
}

main().catch((err) => {
  process.stderr.write(
    `Fatal: ${err instanceof Error ? err.message : String(err)}\n`,
  );
  process.exit(1);
});
