import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const CONTEXTS = join(
  dirname(fileURLToPath(import.meta.url)),
  "../../../services/onion/contexts",
);

const ROUTE =
  /\.route\(\s*"([^"]+)"\s*,((?:[^()]|\((?:[^()]|\([^()]*\))*\))*)\)/g;

/** GET routes the Rust backend registers, so tools cannot drift from the API. */
export function backendGetRoutes(): string[] {
  const routes: string[] = [];
  for (const file of readdirSync(CONTEXTS, { recursive: true })) {
    if (!String(file).endsWith(".rs")) continue;
    const source = readFileSync(join(CONTEXTS, String(file)), "utf8");
    for (const [, path, handlers] of source.matchAll(ROUTE)) {
      if (/\bget\(/.test(handlers)) routes.push(path);
    }
  }
  return routes;
}

export function matchesRoute(route: string, path: string): boolean {
  const expected = route.split("/");
  const actual = path.split("/");
  return (
    expected.length === actual.length &&
    expected.every((part, i) =>
      part.startsWith("{") ? actual[i] !== "" : part === actual[i],
    )
  );
}
