import type { IncomingMessage, ServerResponse } from "node:http";
import type { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { StreamableHTTPServerTransport } from "@modelcontextprotocol/sdk/server/streamableHttp.js";

const MAX_HTTP_BODY_BYTES = 1024 * 1024;

export type BodyReadResult =
  { ok: true; bytes: Buffer } | { ok: false; tooLarge: true };

export function sendJsonError(
  res: ServerResponse,
  status: number,
  error: string,
): void {
  if (res.headersSent) {
    res.end();
    return;
  }
  res.writeHead(status, { "Content-Type": "application/json" });
  res.end(JSON.stringify({ error }));
}

function sendParseError(res: ServerResponse): void {
  if (res.headersSent) {
    res.end();
    return;
  }
  res.writeHead(400, { "Content-Type": "application/json" });
  res.end(
    JSON.stringify({
      jsonrpc: "2.0",
      error: { code: -32700, message: "Parse error: Invalid JSON" },
      id: null,
    }),
  );
}

function sendPayloadTooLarge(res: ServerResponse): void {
  if (res.headersSent) {
    res.end();
    return;
  }
  res.writeHead(413, {
    "Content-Type": "application/json",
    Connection: "close",
  });
  res.end(JSON.stringify({ error: "payload_too_large" }));
}

function readRequestBody(
  req: IncomingMessage,
  res: ServerResponse,
): Promise<BodyReadResult> {
  const declaredLength = req.headers["content-length"];
  const rawLength = Array.isArray(declaredLength)
    ? declaredLength[0]
    : declaredLength;
  if (rawLength !== undefined) {
    const length = Number(rawLength);
    if (Number.isFinite(length) && length > MAX_HTTP_BODY_BYTES) {
      req.resume();
      sendPayloadTooLarge(res);
      return Promise.resolve({ ok: false, tooLarge: true });
    }
  }

  return new Promise<BodyReadResult>((resolve, reject) => {
    const chunks: Buffer[] = [];
    let total = 0;
    let settled = false;

    const rejectTooLarge = (): void => {
      if (settled) return;
      settled = true;
      chunks.length = 0;
      req.resume();
      sendPayloadTooLarge(res);
      resolve({ ok: false, tooLarge: true });
    };

    req.on("data", (chunk: Buffer | string) => {
      if (settled) return;
      const bytes = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk);
      total += bytes.length;
      if (total > MAX_HTTP_BODY_BYTES) {
        rejectTooLarge();
        return;
      }
      chunks.push(bytes);
    });

    req.once("end", () => {
      if (settled) return;
      settled = true;
      resolve({ ok: true, bytes: Buffer.concat(chunks) });
    });

    req.once("error", (error) => {
      if (settled) return;
      settled = true;
      reject(error);
    });
  });
}

/** Reads a JSON body, answering the request itself and returning null when it cannot. */
export async function readJsonBody(
  req: IncomingMessage,
  res: ServerResponse,
): Promise<{ value: unknown } | null> {
  let body: BodyReadResult;
  try {
    body = await readRequestBody(req, res);
  } catch (error) {
    process.stderr.write(
      `Error reading request: ${error instanceof Error ? error.message : String(error)}\n`,
    );
    sendParseError(res);
    return null;
  }
  if (!body.ok) return null;

  try {
    return { value: JSON.parse(body.bytes.toString("utf8")) };
  } catch {
    sendParseError(res);
    return null;
  }
}

/** Serves one stateless MCP request with a server of its own. */
export async function serveMcpRequest(
  req: IncomingMessage,
  res: ServerResponse,
  requestServer: McpServer,
  allowed: { hosts: string[]; origins: string[] },
  parsedBody: unknown,
): Promise<void> {
  const transport = new StreamableHTTPServerTransport({
    sessionIdGenerator: undefined,
    enableJsonResponse: true,
    enableDnsRebindingProtection: true,
    allowedHosts: allowed.hosts,
    allowedOrigins: allowed.origins,
  });
  let cleanedUp = false;
  const cleanup = async (): Promise<void> => {
    if (cleanedUp) return;
    cleanedUp = true;
    try {
      await requestServer.close();
    } catch {
      // The request may have failed before the server finished connecting.
    }
    try {
      await transport.close();
    } catch {
      // The transport may already have closed itself.
    }
  };
  const cleanupOnResponse = (): void => {
    void cleanup();
  };
  res.once("finish", cleanupOnResponse);
  res.once("close", cleanupOnResponse);

  try {
    await requestServer.connect(transport);
    if (req.method === "POST") {
      await transport.handleRequest(req, res, parsedBody);
    } else {
      await transport.handleRequest(req, res);
    }
    if (req.method !== "GET") await cleanup();
  } catch (err) {
    process.stderr.write(
      `Error handling request: ${err instanceof Error ? err.message : String(err)}\n`,
    );
    if (!res.headersSent) {
      res.writeHead(500, { "Content-Type": "application/json" });
      res.end(JSON.stringify({ error: "internal_error" }));
    } else {
      res.end();
    }
    await cleanup();
  }
}
