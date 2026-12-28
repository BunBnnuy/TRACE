<#
.SYNOPSIS
Verificador offline de un bundle retroactivo y del catalogo SQLite persistido.

.DESCRIPTION
Compila en modo offline, con target temporal, la herramienta
tests/replay-catalog/qa y comprueba:
- inventario, exportacion canonica, marcadores y contrato real de session.json;
- PNG, SHA-256, dimensiones, integridad e inventario exacto de screenshots/;
- base SQLite en solo lectura: esquema, migraciones, proyecto, referencia,
  resumenes, recuento, estado verified y private_root;
- con -RequireSyntheticFlow, los 4 clics izquierdos enlazados y los 4 controles
  UIA capturados de TraceJumpReproSynthetic.exe en orden.

Codigos de salida:
  0 = EXITO
  1 = FALLO de contrato, integridad o catalogo
  2 = INCONCLUSO / uso incorrecto (por ejemplo, falta bundle o base)

Ejemplo:
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\replay-catalog\verify-artifacts.ps1 `
    -BundlePath C:\trace-replay-catalog-qa\run-01\trace-captures\TRACE-... `
    -DatabasePath C:\trace-replay-catalog-qa\run-01\app-data\trace-catalog.sqlite3 `
    -RequireContract 0.3 -RequireSyntheticFlow
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$BundlePath,
    [Parameter(Mandatory = $true)]
    [string]$DatabasePath,
    [string]$ProjectName = 'QA sintetico replay catalogo',
    [ValidateSet('', '0.2', '0.3')]
    [string]$RequireContract = '',
    [switch]$RequireSyntheticFlow,
    [string]$TargetDirectory = ''
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

$repoRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$manifest = Join-Path $PSScriptRoot 'qa\Cargo.toml'
if (-not (Test-Path -LiteralPath $manifest -PathType Leaf)) {
    throw "No existe el manifiesto de la herramienta QA: $manifest"
}
if ([string]::IsNullOrWhiteSpace($TargetDirectory)) {
    $TargetDirectory = Join-Path $env:TEMP 'trace-replay-catalog-qa-target'
}
$targetPath = [IO.Path]::GetFullPath($TargetDirectory)
[void][IO.Directory]::CreateDirectory($targetPath)

$previousTarget = $env:CARGO_TARGET_DIR
$previousErrorPreference = $ErrorActionPreference
$env:CARGO_TARGET_DIR = $targetPath
try {
    $ErrorActionPreference = 'Continue'
    $buildOutput = & cargo build --offline --locked --manifest-path $manifest --quiet 2>&1
    $buildCode = $LASTEXITCODE
} finally {
    $ErrorActionPreference = $previousErrorPreference
    if ($null -eq $previousTarget) {
        Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
    } else {
        $env:CARGO_TARGET_DIR = $previousTarget
    }
}
if ($buildCode -ne 0) {
    $buildOutput | ForEach-Object { Write-Host $_ }
    throw "No se pudo compilar la herramienta QA offline (exit=$buildCode)."
}

$exe = Join-Path $targetPath 'debug\trace-replay-catalog-qa.exe'
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
    throw "No se encontro la herramienta QA compilada: $exe"
}

$toolArgs = @(
    'verify',
    '--bundle', [IO.Path]::GetFullPath($BundlePath),
    '--database', [IO.Path]::GetFullPath($DatabasePath),
    '--project-name', $ProjectName
)
if (-not [string]::IsNullOrWhiteSpace($RequireContract)) {
    $toolArgs += @('--require-contract', $RequireContract)
}
if ($RequireSyntheticFlow) {
    $toolArgs += '--require-synthetic-flow'
}

& $exe @toolArgs
exit $LASTEXITCODE
