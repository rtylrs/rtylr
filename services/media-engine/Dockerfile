# ── Build stage ───────────────────────────────────────────────────────────────
FROM debian:bookworm-slim AS builder

RUN apt-get update && apt-get install -y --no-install-recommends \
    cmake \
    build-essential \
    pkg-config \
    libvips-dev \
    ffmpeg \
    libavcodec-dev \
    libavformat-dev \
    libavutil-dev \
    libswscale-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /build

COPY services/media-engine/CMakeLists.txt .
COPY services/media-engine/src/ src/
COPY services/media-engine/include/ include/

RUN cmake -B build -DCMAKE_BUILD_TYPE=Release -DMEDIA_ENGINE_BENCH=OFF -DMEDIA_ENGINE_TESTS=OFF && \
    cmake --build build --parallel $(nproc)

# ── Runtime stage ─────────────────────────────────────────────────────────────
FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends \
    libvips42 \
    socat \
    ffmpeg \
    && rm -rf /var/lib/apt/lists/*

RUN useradd --uid 10001 --no-create-home --shell /usr/sbin/nologin app && \
    install -d -m 0700 -o app /run/media-engine

COPY --from=builder /build/build/media-engine /usr/local/bin/media-engine

# Mount the same private volume here in both containers. The API stages
# files under TMPDIR=/run/media-engine and connects to engine.sock.
VOLUME ["/run/media-engine"]
USER app
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["test", "-S", "/run/media-engine/engine.sock"]
ENTRYPOINT ["socat", "UNIX-LISTEN:/run/media-engine/engine.sock,unlink-early,mode=0600,fork,max-children=8", "EXEC:timeout 60 media-engine --serve"]
