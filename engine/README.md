# borderflow-engine (FT-05)

Service gRPC + sandbox Wasmtime pour scripts utilisateur (JS / Python).

## Dev local

```bash
# 1) Guests WASM (nécessite rustup target wasm32-wasip1)
./engine/guests/build.sh

# 2) Serveur
export ENGINE_AUTH_TOKEN=dev-engine-token
export ENGINE_ASSETS_DIR=engine/assets
cargo run -p borderflow-engine
```

API : `ENGINE_GRPC_URL=http://127.0.0.1:50051` + même `ENGINE_AUTH_TOKEN`.

## Proto

`proto/borderflow/engine/v1/engine.proto` — `HealthCheck`, `EvalUserCode`, `CancelEval`.
