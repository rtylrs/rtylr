# syntax=docker/dockerfile:1

FROM node:22-bookworm-slim AS contracts
WORKDIR /src/voxie
COPY voxie/package.json voxie/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY voxie/onkt.toml voxie/Makefile ./
COPY voxie/api ./api
COPY voxie/scripts ./scripts
RUN npx --no-install onkt build

FROM rust:1.97-bookworm AS builder
ARG VERSION=dev
ARG COMMIT=unknown
ARG BUILD_TIME=unknown
ENV VERSION=${VERSION} COMMIT=${COMMIT} BUILD_TIME=${BUILD_TIME}
WORKDIR /src
COPY services/onion-rs ./services/onion-rs
COPY --from=contracts /src/voxie/gen ./voxie/gen
WORKDIR /src/services/onion-rs
RUN cargo build --locked --release -p onion-api

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    tzdata \
    wget \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system app \
    && useradd --uid 10001 --gid app --no-create-home app \
    && install -d -m 0700 -o app /run/media-engine

WORKDIR /app
COPY --from=builder /src/services/onion-rs/target/release/onion-api /app/api

ENV TMPDIR=/run/media-engine
ENV MEDIA_ENGINE_PATH=/run/media-engine/engine.sock
EXPOSE 9999

USER app
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["wget", "--spider", "--quiet", "http://127.0.0.1:9999/health"]
CMD ["/app/api"]
