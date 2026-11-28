# ORIGIN — one container: Rust server, C++ core, embedded client.
#
# Build:  docker build -t origin .
# Run:    docker run -p 8080:8080 -v origin-data:/data origin
#
# /data holds the datastore (checksummed append-only log) and community state.
# Mount a volume there or the store is lost when the container is replaced.

FROM rust:1-slim-bookworm AS build
RUN apt-get update \
    && apt-get install -y --no-install-recommends g++ make ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app

# The Rust build script compiles the C++ core and the server embeds the client,
# so all three trees are needed at compile time.
COPY server/rust/Cargo.toml server/rust/Cargo.lock ./server/rust/
COPY server/rust/build.rs ./server/rust/
COPY server/rust/src ./server/rust/src
COPY server/cpp ./server/cpp
COPY web ./web
COPY bench/refs/photo-1025.jpg ./bench/refs/photo-1025.jpg

WORKDIR /app/server/rust
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends libstdc++6 ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -r -u 10001 -m origin
WORKDIR /app
COPY --from=build /app/server/rust/target/release/origin-server /app/origin-server

RUN mkdir -p /data && chown -R origin /data
USER origin
ENV ORIGIN_STATE=/data/store.json \
    PORT=8080
VOLUME ["/data"]
EXPOSE 8080
# No HEALTHCHECK: the slim runtime image has no HTTP client to probe with.
# Point the host's health check at GET /api/health instead.
CMD ["/app/origin-server"]
