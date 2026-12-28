# syntax=docker/dockerfile:1
# Hosted connector. Build from the repository root:
#   docker build -f clients/mcp/Dockerfile -t rtylr-mcp .

FROM node:22-bookworm-slim AS builder
WORKDIR /src/clients
RUN corepack enable
COPY clients/package.json clients/pnpm-lock.yaml clients/pnpm-workspace.yaml ./
COPY clients/mcp ./mcp
RUN pnpm install --frozen-lockfile --filter @rtylr/mcp \
    && pnpm --filter @rtylr/mcp build \
    && pnpm --filter @rtylr/mcp deploy --prod --legacy /app

FROM node:22-bookworm-slim
ENV NODE_ENV=production PORT=3000
WORKDIR /app
COPY --from=builder /app ./
USER node
EXPOSE 3000
HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 CMD ["node", "-e", "fetch('http://127.0.0.1:' + process.env.PORT + '/health').then(r => process.exit(r.ok ? 0 : 1), () => process.exit(1))"]
CMD ["node", "dist/index.js", "--hosted"]
