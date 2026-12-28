<#
.SYNOPSIS
Prepara sin abrir GUI una corrida Windows aislada de captura retroactiva y
persistencia del catalogo.

.DESCRIPTION
1. Exige un RunRoot nuevo, fuera del repositorio y fuera de los perfiles
   reales %APPDATA%\com.trace.qa y %LOCALAPPDATA%\com.trace.qa.
2. Genera un tauri.qa.conf.json solo para la corrida con identifier propio y
   app.appDirectoriesOverride apuntando a <RunRoot>\app-data. Tauri resuelve
   app.path().app_data_dir() a esa carpeta, por lo que trace-catalog.sqlite3
   queda aislado en <RunRoot>\app-data\trace-catalog.sqlite3.
3. Compila TRACE con `tauri build --no-bundle --config <override>` usando un
   CARGO_TARGET_DIR dentro de RunRoot (no reemplaza el trace.exe del repo) y
   copia el binario a <RunRoot>\bin\trace-qa.exe.
4. Compila la app sintetica existente con tests\jump-repro\run-offline.ps1 y
   la copia a <RunRoot>\bin\TraceJumpReproSynthetic.exe. Ninguna app se lanza.

Ejemplo:
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\replay-catalog\prepare-windows-run.ps1 `
    -RunRoot C:\trace-replay-catalog-qa\run-01
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$RunRoot
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

function Test-IsSameOrChild {
    param([string]$Path, [string]$Parent)
    $normalizedPath = [IO.Path]::GetFullPath($Path).TrimEnd('\', '/')
    $normalizedParent = [IO.Path]::GetFullPath($Parent).TrimEnd('\', '/')
    if ($normalizedPath.Equals($normalizedParent, [StringComparison]::OrdinalIgnoreCase)) {
        return $true
    }
    $separator = [IO.Path]::DirectorySeparatorChar
    return $normalizedPath.StartsWith($normalizedParent + $separator, [StringComparison]::OrdinalIgnoreCase)
}

if ([string]::IsNullOrWhiteSpace($RunRoot) -or -not [IO.Path]::IsPathRooted($RunRoot)) {
    throw 'RunRoot debe ser una ruta absoluta nueva, por ejemplo C:\trace-replay-catalog-qa\run-01.'
}

$repoRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$runPath = [IO.Path]::GetFullPath($RunRoot)
$realProfile = Join-Path $env:APPDATA 'com.trace.qa'
$realLocalProfile = Join-Path $env:LOCALAPPDATA 'com.trace.qa'

if (Test-IsSameOrChild -Path $runPath -Parent $repoRoot) {
    throw 'RunRoot debe quedar fuera del repositorio para no versionar artefactos de prueba.'
}
if ((Test-IsSameOrChild -Path $runPath -Parent $realProfile) -or (Test-IsSameOrChild -Path $runPath -Parent $realLocalProfile)) {
    throw 'RunRoot no puede estar dentro del perfil real com.trace.qa.'
}

if (Test-Path -LiteralPath $runPath) {
    if (-not (Test-Path -LiteralPath $runPath -PathType Container)) {
        throw "RunRoot existe y no es un directorio: $runPath"
    }
    $existing = @(Get-ChildItem -LiteralPath $runPath -Force)
    if ($existing.Count -gt 0) {
        throw 'RunRoot debe estar vacio para una corrida limpia. Usa una ruta nueva.'
    }
} else {
    [void][IO.Directory]::CreateDirectory($runPath)
}

$binDir = Join-Path $runPath 'bin'
$resultsDir = Join-Path $runPath 'results'
$capturesDir = Join-Path $runPath 'trace-captures'
$appDataDir = Join-Path $runPath 'app-data'
$targetDir = Join-Path $runPath 'cargo-target'
foreach ($directory in @($binDir, $resultsDir, $capturesDir, $appDataDir)) {
    [void][IO.Directory]::CreateDirectory($directory)
}

$overridePath = Join-Path $runPath 'tauri.qa.conf.json'
$overrideConfig = [ordered]@{
    identifier = 'com.trace.qa.replay-catalog-qa'
    app = [ordered]@{
        appDirectoriesOverride = $appDataDir
    }
}
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[IO.File]::WriteAllText($overridePath, (($overrideConfig | ConvertTo-Json -Depth 6) + "`n"), $utf8NoBom)

Write-Host '[INFO] Compilando TRACE aislado con CARGO_NET_OFFLINE=true (sin abrir GUI)...'
$previousTarget = $env:CARGO_TARGET_DIR
$previousOffline = $env:CARGO_NET_OFFLINE
$previousErrorPreference = $ErrorActionPreference
$env:CARGO_TARGET_DIR = $targetDir
$env:CARGO_NET_OFFLINE = 'true'
$buildCode = 1
$buildOutput = @()
try {
    Push-Location $repoRoot
    try {
        $ErrorActionPreference = 'Continue'
        $buildOutput = @(& npm.cmd run tauri build -- --no-bundle --config $overridePath 2>&1)
        $buildCode = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorPreference
        Pop-Location
    }
} finally {
    if ($null -eq $previousTarget) {
        Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
    } else {
        $env:CARGO_TARGET_DIR = $previousTarget
    }
    if ($null -eq $previousOffline) {
        Remove-Item Env:CARGO_NET_OFFLINE -ErrorAction SilentlyContinue
    } else {
        $env:CARGO_NET_OFFLINE = $previousOffline
    }
}
if ($buildCode -ne 0) {
    $buildOutput | Select-Object -Last 30 | ForEach-Object { Write-Host $_ }
    throw "Fallo la compilacion aislada de TRACE (exit=$buildCode)."
}

$builtTrace = Join-Path $targetDir 'release\trace.exe'
if (-not (Test-Path -LiteralPath $builtTrace -PathType Leaf)) {
    $candidate = Get-ChildItem -LiteralPath $targetDir -Recurse -File -Filter 'trace.exe' |
        Where-Object { $_.FullName -notmatch '\\deps\\|\\build\\' } |
        Select-Object -First 1
    if ($null -eq $candidate) {
        throw "No se encontro trace.exe compilado dentro de $targetDir"
    }
    $builtTrace = $candidate.FullName
}
$isolatedTrace = Join-Path $binDir 'trace-qa.exe'
Copy-Item -LiteralPath $builtTrace -Destination $isolatedTrace -Force

Write-Host '[INFO] Compilando app sintetica existente sin lanzarla...'
$jumpOffline = Join-Path $repoRoot 'tests\jump-repro\run-offline.ps1'
& powershell.exe -NoProfile -ExecutionPolicy Bypass -File $jumpOffline -AppOutputDirectory $binDir
if ($LASTEXITCODE -ne 0) {
    throw "Fallo run-offline.ps1 de jump-repro (exit=$LASTEXITCODE)."
}
$syntheticApp = Join-Path $binDir 'TraceJumpReproSynthetic.exe'
if (-not (Test-Path -LiteralPath $syntheticApp -PathType Leaf)) {
    throw 'No se genero TraceJumpReproSynthetic.exe en bin.'
}

$traceHash = (Get-FileHash -LiteralPath $isolatedTrace -Algorithm SHA256).Hash.ToLowerInvariant()
$info = [ordered]@{
    schema = 'trace-replay-catalog-run-info'
    prepared_at_utc = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.fffZ')
    run_root = $runPath
    trace_exe = $isolatedTrace
    trace_sha256 = $traceHash
    synthetic_exe = $syntheticApp
    app_data_dir = $appDataDir
    database = (Join-Path $appDataDir 'trace-catalog.sqlite3')
    captures_destination = $capturesDir
    results_dir = $resultsDir
    tauri_override_config = $overridePath
    project = [ordered]@{
        name = 'QA sintetico replay catalogo'
        description = 'Prueba local sin datos reales'
        environment = 'Windows QA sintetico'
        version = '1.0.0-sintetica'
    }
}
$infoPath = Join-Path $runPath 'run-info.json'
[IO.File]::WriteAllText($infoPath, (($info | ConvertTo-Json -Depth 6) + "`n"), $utf8NoBom)

# El target de compilacion es transitorio; bin\trace-qa.exe ya es autonomo.
if (Test-Path -LiteralPath $targetDir) {
    Remove-Item -LiteralPath $targetDir -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host ''
Write-Host '[OK] Preparacion offline completada; no se abrio ninguna GUI.'
Write-Host "  TRACE aislado : $isolatedTrace"
Write-Host "  App sintetica : $syntheticApp"
Write-Host "  Datos aislados: $appDataDir"
Write-Host "  Catalogo SQLite: $($info.database)"
Write-Host "  Bundles       : $capturesDir"
Write-Host "  Resultado app : $(Join-Path $resultsDir 'buggy.json')"
Write-Host "  Info corrida  : $infoPath"
