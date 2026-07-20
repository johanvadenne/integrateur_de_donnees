# Suivi des logs de la stack locale en direct (Ctrl+C pour quitter).
#
#   .\dev-logs.ps1                  # tous les services, fusionnés
#   .\dev-logs.ps1 -Service api     # api | engine | front
#   .\dev-logs.ps1 -Tail 100        # nombre de lignes d'historique affichées

param(
    [ValidateSet('all', 'api', 'engine', 'front')]
    [string]$Service = 'all',
    [int]$Tail = 25
)

$root = Split-Path $PSScriptRoot -Parent
$logs = "$root\.local-logs"

# fichier → (étiquette, couleur)
$sources = @(
    @{ File = "$logs\api.err.log";    Label = 'api   '; Color = 'Cyan';    Service = 'api' },
    @{ File = "$logs\api.out.log";    Label = 'api   '; Color = 'Cyan';    Service = 'api' },
    @{ File = "$logs\engine.err.log"; Label = 'engine'; Color = 'Magenta'; Service = 'engine' },
    @{ File = "$logs\engine.out.log"; Label = 'engine'; Color = 'Magenta'; Service = 'engine' },
    @{ File = "$logs\front.log";      Label = 'front '; Color = 'Yellow';  Service = 'front' }
)
if ($Service -ne 'all') {
    $sources = $sources | Where-Object { $_.Service -eq $Service }
}

if (-not (Test-Path $logs)) {
    Write-Warning "Aucun dossier de logs ($logs) — lancez d'abord .\dev-start.ps1"
    return
}

# État des processus, pour contexte
$engineUp = [bool](Get-Process integrateur-engine -ErrorAction SilentlyContinue)
$apiUp = [bool](Get-Process integrateur-api -ErrorAction SilentlyContinue)
Write-Host "moteur: $(if ($engineUp) {'en cours'} else {'ARRÊTÉ'})  api: $(if ($apiUp) {'en cours'} else {'ARRÊTÉ'})" -ForegroundColor DarkGray
Write-Host "--- historique ($Tail lignes/fichier) puis suivi en direct — Ctrl+C pour quitter ---" -ForegroundColor DarkGray

$state = @{}
foreach ($source in $sources) {
    if (Test-Path $source.File) {
        Get-Content $source.File -Tail $Tail -Encoding UTF8 -ErrorAction SilentlyContinue | ForEach-Object {
            Write-Host "[$($source.Label)] " -ForegroundColor $source.Color -NoNewline
            Write-Host $_
        }
        $state[$source.File] = (Get-Item $source.File).Length
    } else {
        $state[$source.File] = 0
    }
}

while ($true) {
    Start-Sleep -Milliseconds 500
    foreach ($source in $sources) {
        $file = $source.File
        if (-not (Test-Path $file)) { continue }
        $length = (Get-Item $file).Length
        if ($length -lt $state[$file]) { $state[$file] = 0 }  # fichier recréé/tronqué
        if ($length -eq $state[$file]) { continue }

        # Lit uniquement le contenu ajouté depuis le dernier passage
        $stream = [IO.File]::Open($file, 'Open', 'Read', 'ReadWrite')
        try {
            $stream.Seek($state[$file], 'Begin') | Out-Null
            $reader = New-Object IO.StreamReader($stream, [Text.Encoding]::UTF8)
            $added = $reader.ReadToEnd()
        } finally {
            $stream.Close()
        }
        $state[$file] = $length

        foreach ($line in ($added -split "`r?`n")) {
            if (-not $line.Trim()) { continue }
            Write-Host "[$($source.Label)] " -ForegroundColor $source.Color -NoNewline
            if ($line -match 'ERROR|error\[|échec|panicked') {
                Write-Host $line -ForegroundColor Red
            } elseif ($line -match 'WARN') {
                Write-Host $line -ForegroundColor DarkYellow
            } else {
                Write-Host $line
            }
        }
    }
}
