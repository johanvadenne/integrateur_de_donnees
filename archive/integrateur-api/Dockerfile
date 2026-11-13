# --- Build ---
FROM rust:1-slim AS builder
WORKDIR /app
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config libssl-dev && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock* build.rs ./
COPY proto ./proto
# Pré-compilation des dépendances (cache Docker)
RUN mkdir src && echo "fn main() {}" > src/main.rs && cargo build --release && rm -rf src target/release/integrateur-api* target/release/deps/integrateur_api*
COPY src ./src
COPY migrations ./migrations
RUN cargo build --release

# --- Runtime ---
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/integrateur-api /usr/local/bin/integrateur-api
COPY --from=builder /app/migrations /migrations
ENV API_HOST=0.0.0.0 API_PORT=8080
EXPOSE 8080
CMD ["integrateur-api"]
