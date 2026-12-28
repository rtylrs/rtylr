import {
  createServer,
  type IncomingMessage,
  type Server,
  type ServerResponse,
} from "node:http";
import axios, { type AxiosInstance } from "axios";

import { readJsonBody, sendJsonError, serveMcpRequest } from "./http.js";
import { createRtylrMcpServer } from "./server.js";
import { HOSTED_TOOLS } from "./tools/index.js";

const CLIENT_ID = "rtylr-connector";
const SCOPES = [
  "flow:read",
  "crm:read",
  "finance:read",
  "erp:read",
  "pos:read",
];
const CLAUDE_ORIGINS = ["https://claude.ai", "https://claude.com"];
const METADATA_PATH = "/.well-known/oauth-protected-resource";
const API_TIMEOUT_MS = 30_000;

export interface HostedConfig {
  /** Canonical MCP endpoint, the `resource` clients ask tokens for. */
  resource: string;
  publicUrl: URL;
  apiUrl: string;
  /** Must equal the backend's PUBLIC_API_URL, which it publishes as its issuer. */
  issuer: string;
}

export function hostedConfig(
  env: Record<string, string | undefined>,
): HostedConfig {
  const raw = env.RTYLR_MCP_PUBLIC_URL;
  if (!raw) throw new Error("RTYLR_MCP_PUBLIC_URL is required in hosted mode");
  const publicUrl = new URL(raw);
  const local = ["localhost", "127.0.0.1"].includes(publicUrl.hostname);
  if (publicUrl.protocol !== "https:" && !local) {
    throw new Error("RTYLR_MCP_PUBLIC_URL must use https");
  }
  const apiUrl = trimSlash(env.RTYLR_API_URL ?? "https://api.voxire.com");
  return {
    resource: `${publicUrl.origin}/mcp`,
    publicUrl,
    apiUrl,
    issuer: trimSlash(env.RTYLR_OAUTH_ISSUER ?? apiUrl),
  };
}

export function createHostedServer(config: HostedConfig): Server {
  return createServer((req, res) => {
    handle(req, res, config).catch((error) => {
      process.stderr.write(
        `Error handling request: ${error instanceof Error ? error.message : String(error)}\n`,
      );
      sendJsonError(res, 500, "internal_error");
    });
  });
}

async function handle(
  req: IncomingMessage,
  res: ServerResponse,
  config: HostedConfig,
): Promise<void> {
  const path = req.url?.split("?", 1)[0] ?? "";

  if (req.method === "GET" && path === "/health") {
    sendJson(res, { status: "ok" });
    return;
  }
  if (
    req.method === "GET" &&
    (path === METADATA_PATH || path === `${METADATA_PATH}/mcp`)
  ) {
    sendJson(res, {
      resource: config.resource,
      resource_name: "rtylr",
      authorization_servers: [config.issuer],
      scopes_supported: SCOPES,
      bearer_methods_supported: ["header"],
    });
    return;
  }
  if (path !== "/mcp") {
    sendJsonError(res, 404, "not_found");
    return;
  }

  const token = /^Bearer +(\S+)$/i.exec(req.headers.authorization ?? "")?.[1];
  if (!token) {
    challenge(res, config);
    return;
  }
  const api = axios.create({
    baseURL: config.apiUrl,
    timeout: API_TIMEOUT_MS,
    headers: { Authorization: `Bearer ${token}` },
  });
  const verdict = await checkToken(api, token);
  if (verdict === "invalid") {
    challenge(res, config, "invalid_token");
    return;
  }
  if (verdict === "unavailable") {
    sendJsonError(res, 503, "temporarily_unavailable");
    return;
  }

  // Stateless: there is no session to stream from or delete.
  if (req.method !== "POST") {
    res.setHeader("Allow", "POST");
    sendJsonError(res, 405, "method_not_allowed");
    return;
  }
  const body = await readJsonBody(req, res);
  if (!body) return;

  await serveMcpRequest(
    req,
    res,
    createRtylrMcpServer(api, HOSTED_TOOLS),
    {
      hosts: [config.publicUrl.host],
      origins: [config.publicUrl.origin, ...CLAUDE_ORIGINS],
    },
    body.value,
  );
}

/** Asks the API on every request, so a revoked login stops working at once. */
async function checkToken(
  api: AxiosInstance,
  token: string,
): Promise<"valid" | "invalid" | "unavailable"> {
  try {
    await api.get("/common/oauth/v1/me");
  } catch (error) {
    const status = axios.isAxiosError(error)
      ? error.response?.status
      : undefined;
    return status === 401 || status === 403 ? "invalid" : "unavailable";
  }
  // The API has verified the signature. Tokens issued to the local client or to
  // a browser session can write, so they must not work here.
  return issuedTo(token) === CLIENT_ID ? "valid" : "invalid";
}

function issuedTo(token: string): unknown {
  try {
    const claims = Buffer.from(token.split(".")[1], "base64url").toString(
      "utf8",
    );
    return JSON.parse(claims).cid;
  } catch {
    return undefined;
  }
}

function challenge(
  res: ServerResponse,
  config: HostedConfig,
  error?: string,
): void {
  const parts = [
    ...(error ? [`error="${error}"`] : []),
    `resource_metadata="${config.publicUrl.origin}${METADATA_PATH}/mcp"`,
    `scope="${SCOPES.join(" ")}"`,
  ];
  res.setHeader("WWW-Authenticate", `Bearer ${parts.join(", ")}`);
  sendJsonError(res, 401, error ?? "unauthorized");
}

function sendJson(res: ServerResponse, value: unknown): void {
  res.writeHead(200, { "Content-Type": "application/json" });
  res.end(JSON.stringify(value));
}

function trimSlash(url: string): string {
  return url.replace(/\/+$/, "");
}
