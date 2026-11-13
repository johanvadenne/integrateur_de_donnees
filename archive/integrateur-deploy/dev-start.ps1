# Démarrage de la stack complète en local (sans Docker).
# Prérequis : PostgreSQL (service Windows), binaires Rust compilés
# (cargo build dans integrateur-api et integrateur-engine), npm install fait.
#
#   .\dev-start.ps1          # démarre tout
#   .\dev-start.ps1 -Stop    # arrête moteur + API + frontend

param([switch]$Stop)

$root = Split-Path $PSScriptRoot -Parent
$data = "$root\.local-data"
$logs = "$root\.local-logs"

if ($Stop) {
    Stop-Process -Name integrateur-engine -Force -Confirm:$false -ErrorAction SilentlyContinue
    Stop-Process -Name integrateur-api -Force -Confirm:$false -ErrorAction SilentlyContinue
    Get-CimInstance Win32_Process -Filter "Name = 'node.exe'" |
        Where-Object { $_.CommandLine -match 'vite' } |
        ForEach-Object { Stop-Process -Id $_.ProcessId -Force -Confirm:$false }
    Write-Output "Services arrêtés."
    return
}

New-Item -ItemType Directory -Force $data, $logs | Out-Null

# --- PostgreSQL (service Windows) ---
$pg = Get-Service -Name postgresql* -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $pg) { throw "PostgreSQL n'est pas installé (service postgresql-* introuvable)" }
if ($pg.Status -ne 'Running') { Start-Service $pg.Name }
Write-Output "PostgreSQL : $($pg.Name) ($($pg.Status))"

# --- Moteur WASM (gRPC :50051) ---
if (-not (Get-Process integrateur-engine -ErrorAction SilentlyContinue)) {
    $env:DATA_DIR = $data
    $env:ENGINE_JS_RUNTIME = "$root\integrateur-engine\assets\js_runtime.wasm"
    $env:ENGINE_PY_RUNTIME = "$root\integrateur-engine\assets\py_runtime.wasm"
    $env:RUST_LOG = 'info'
    # Recompile avant de lancer : cargo check/test ne regenerent PAS le binaire
    # de target/debug, on peut donc demarrer un executable vieux de plusieurs
    # semaines sans s'en apercevoir (constate le 30 aout 2026).
    Push-Location (Join-Path $root 'integrateur-engine')
    cargo build --quiet
    Pop-Location
    Start-Process -FilePath "$root\integrateur-engine\target\debug\integrateur-engine.exe" `
        -WindowStyle Hidden `
        -RedirectStandardError "$logs\engine.err.log" -RedirectStandardOutput "$logs\engine.out.log"
}
Write-Output "Moteur    : gRPC sur :50051"

# --- API (:8081 — 8080 est occupé sur cette machine) ---
if (-not (Get-Process integrateur-api -ErrorAction SilentlyContinue)) {
    $env:DATABASE_URL = 'postgresql://integrateur:integrateur@localhost:5432/integrateur'
    # ≥ 32 caractères (SA1 — API refuse les secrets trop courts / par défaut)
    $env:JWT_SECRET = 'dev-local-integrateur-jwt-secret-32b'
    $env:ENCRYPTION_KEY = '9f2c4a6e8b1d3f5a7c9e0b2d4f6a8c1e3b5d7f9a0c2e4b6d8f1a3c5e7b9d0f2a'
    $env:ENGINE_GRPC_URL = 'http://127.0.0.1:50051'
    Push-Location (Join-Path $root 'integrateur-api')
    cargo build --quiet
    Pop-Location
    $env:DATA_DIR = $data
    $env:API_PORT = '8081'
    $env:RUST_LOG = 'info,sqlx=warn'
    Start-Process -FilePath "$root\integrateur-api\target\debug\integrateur-api.exe" `
        -WorkingDirectory "$root\integrateur-api" -WindowStyle Hidden `
        -RedirectStandardError "$logs\api.err.log" -RedirectStandardOutput "$logs\api.out.log"
}
Start-Sleep -Seconds 2
try {
    $health = Invoke-RestMethod -Uri http://localhost:8081/api/health -TimeoutSec 10
    Write-Output "API       : http://localhost:8081 (db=$($health.database.connected) engine=$($health.engine.healthy))"
} catch {
    Write-Warning "API injoignable — voir $logs\api.err.log"
}

# --- Frontend (vite dev :5173) ---
# Ne pas confondre avec un Vite d'un autre projet (ex. Laccord) : on cherche
# explicitement le chemin de ce repo.
$viteRunning = Get-CimInstance Win32_Process -Filter "Name = 'node.exe'" |
    Where-Object { $_.CommandLine -match 'integrateur-frontend' -and $_.CommandLine -match 'vite' }
if (-not $viteRunning) {
    $env:VITE_API_BASE_URL = 'http://localhost:8081'
    Start-Process -FilePath "cmd.exe" `
        -ArgumentList '/c', "npm run dev -- --port 5173 --strictPort > $logs\front.log 2>&1" `
        -WorkingDirectory "$root\integrateur-frontend" -WindowStyle Hidden
    Start-Sleep -Seconds 3
}
try {
    $null = Invoke-WebRequest http://localhost:5173 -UseBasicParsing -TimeoutSec 5
    Write-Output "Frontend  : http://localhost:5173"
} catch {
    Write-Warning "Frontend injoignable — voir $logs\front.log"
}
Write-Output ""
Write-Output "Ouvrez http://localhost:5173 dans votre navigateur."
Write-Output "Logs      : .\dev-logs.ps1   (ou -Service api|engine|front)"
