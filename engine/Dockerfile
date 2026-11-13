# BorderFlow engine (FT-05) — build guests WASM puis le serveur gRPC.
FROM rust:1.85-bookworm AS guests
RUN rustup target add wasm32-wasip1
WORKDIR /src
COPY engine/guests /src/guests
RUN cd /src/guests/js \
 && cargo build --release --target wasm32-wasip1 \
 && cd /src/guests/py \
 && cargo build --release --target wasm32-wasip1 \
 && mkdir -p /out \
 && cp /src/guests/js/target/wasm32-wasip1/release/js_runtime.wasm /out/js_runtime.wasm \
 && (cp /src/guests/py/target/wasm32-wasip1/release/py_runtime.wasm /out/py_runtime.wasm \
     || cp /src/guests/py/target/wasm32-wasip1/release/py-runtime.wasm /out/py_runtime.wasm)

FROM rust:1.85-bookworm AS engine-build
WORKDIR /src
COPY Cargo.toml ./
COPY proto ./proto
COPY engine ./engine
COPY api/Cargo.toml ./api/Cargo.toml
# Minimal stub so workspace resolves without full api sources
RUN mkdir -p api/src && echo 'fn main(){}' > api/src/main.rs
RUN cargo build -p borderflow-engine --release

FROM debian:bookworm-slim
RUN useradd -r -u 10001 borderflow \
 && apt-get update && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=engine-build /src/target/release/borderflow-engine /app/borderflow-engine
COPY --from=guests /out /app/assets
ENV ENGINE_GRPC_ADDR=0.0.0.0:50051 \
    ENGINE_ASSETS_DIR=/app/assets
# ENGINE_AUTH_TOKEN requis au runtime (compose / k8s) — pas de défaut image.
USER borderflow
EXPOSE 50051
CMD ["/app/borderflow-engine"]
