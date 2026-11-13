# --- Build ---
FROM rust:1-slim AS builder
WORKDIR /app
RUN rustup target add wasm32-wasip1
COPY Cargo.toml Cargo.lock* build.rs ./
COPY proto ./proto
# Pré-compilation des dépendances (cache Docker)
RUN mkdir src && echo "fn main() {}" > src/main.rs && cargo build --release && rm -rf src target/release/integrateur-engine* target/release/deps/integrateur_engine*
COPY src ./src
RUN cargo build --release
# Runtimes de scripts invités (Boa JS + RustPython → WASM), sandboxés par Wasmtime
COPY guests ./guests
RUN cargo build --release --target wasm32-wasip1 --manifest-path guests/js/Cargo.toml \
    && cargo build --release --target wasm32-wasip1 --manifest-path guests/py/Cargo.toml

# --- Runtime ---
FROM debian:bookworm-slim
COPY --from=builder /app/target/release/integrateur-engine /usr/local/bin/integrateur-engine
COPY --from=builder /app/guests/js/target/wasm32-wasip1/release/js-runtime.wasm /opt/integrateur/assets/js_runtime.wasm
COPY --from=builder /app/guests/py/target/wasm32-wasip1/release/py-runtime.wasm /opt/integrateur/assets/py_runtime.wasm
ENV ENGINE_HOST=0.0.0.0 ENGINE_PORT=50051 \
    ENGINE_JS_RUNTIME=/opt/integrateur/assets/js_runtime.wasm \
    ENGINE_PY_RUNTIME=/opt/integrateur/assets/py_runtime.wasm
EXPOSE 50051
CMD ["integrateur-engine"]
