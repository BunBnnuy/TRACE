<#
.SYNOPSIS
Ejecuta las pruebas offline de replay-catalog sin GUI, red ni datos reales.

.DESCRIPTION
1. Valida la sintaxis PowerShell de tests/replay-catalog.
2. Compila con Cargo --offline --locked la herramienta QA en un target temporal.
3. Ejecuta `selftest`: fixtures sinteticos con los crates reales
   (trace-replay-buffer y trace-catalog), casos positivos v0.2/v0.3 e
   inconclusos/negativos de captura, sesion, integridad y catalogo.

Ejemplo:
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\replay-catalog\run-offline-tests.ps1
#>
[CmdletBinding()]
param(
    [string]$TargetDirectory = ''
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

$script:Passed = 0
$script:Failed = 0

function Write-Check {
    param([bool]$Condition, [string]$Name, [string]$Detail = '')
    if ($Condition) {
        $script:Passed++
        Write-Host "[PASS] $Name"
    } else {
        $script:Failed++
        $suffix = if ([string]::IsNullOrEmpty($Detail)) { '' } else { " :: $Detail" }
        Write-Host "[FAIL] $Name$suffix"
    }
}

$repoRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$required = @(
    'README.md',
    'run-offline-tests.ps1',
    'verify-artifacts.ps1',
    'prepare-windows-run.ps1',
    'qa\Cargo.toml',
    'qa\Cargo.lock',
    'qa\src\main.rs',
    'qa\src\fixture.rs',
    'qa\src\verify.rs',
    'qa\src\selftest.rs'
)
foreach ($relative in $required) {
    $path = Join-Path $PSScriptRoot $relative
    Write-Check (Test-Path -LiteralPath $path -PathType Leaf) "archivo presente: $relative"
}

$scriptFiles = @(Get-ChildItem -LiteralPath $PSScriptRoot -File -Filter '*.ps1' | Sort-Object Name)
foreach ($file in $scriptFiles) {
    $tokens = $null
    $parseErrors = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile($file.FullName, [ref]$tokens, [ref]$parseErrors)
    $errors = @($parseErrors)
    $detail = ''
    if ($errors.Count -gt 0) {
        $detail = (($errors | ForEach-Object { "linea $($_.Extent.StartLineNumber): $($_.Message)" }) -join ' | ')
    }
    Write-Check ($errors.Count -eq 0) "sintaxis PowerShell: $($file.Name)" $detail
}

if ([string]::IsNullOrWhiteSpace($TargetDirectory)) {
    $TargetDirectory = Join-Path $env:TEMP 'trace-replay-catalog-qa-target'
}
$targetPath = [IO.Path]::GetFullPath($TargetDirectory)
[void][IO.Directory]::CreateDirectory($targetPath)
$manifest = Join-Path $PSScriptRoot 'qa\Cargo.toml'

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
Write-Check ($buildCode -eq 0) 'compilacion offline --locked de la herramienta QA' (($buildOutput | Select-Object -Last 8 | Out-String).Trim())

$exe = Join-Path $targetPath 'debug\trace-replay-catalog-qa.exe'
Write-Check (Test-Path -LiteralPath $exe -PathType Leaf) 'ejecutable QA presente'
if ($buildCode -eq 0 -and (Test-Path -LiteralPath $exe -PathType Leaf)) {
    $lines = @(& $exe selftest 2>&1)
    $selfCode = $LASTEXITCODE
    foreach ($line in $lines) {
        Write-Host $line
    }
    Write-Check ($selfCode -eq 0) 'selftest: positivos, inconclusos y negativos esperados' "exit=$selfCode"
}

Write-Host ''
Write-Host ("[RESULT] offline tests/replay-catalog: {0} superadas, {1} fallidas" -f $script:Passed, $script:Failed)
if ($script:Failed -gt 0) {
    exit 1
}
exit 0
