<#
.SYNOPSIS
Comprobaciones offline de TRACE-007 UIA sin escritorio, sin GUI, sin hooks y
sin ejecutar la ventana sintetica.

.DESCRIPTION
1. Analiza la sintaxis de todos los scripts .ps1 de tests/uia con el parser
   de PowerShell (no los ejecuta).
2. Compila tests/uia/synthetic-window.cs con csc.exe de .NET Framework 4.x en
   un directorio temporal y borra el ejecutable resultante sin lanzarlo.
3. Ejecuta el validador tests/uia/validate-uia-session.ps1 -SelfTest con JSON
   y bundles sinteticos positivos y negativos.

No abre ventanas, no usa UIA sobre el escritorio, no instala hooks, no mueve
el raton, no llama a SendInput y no necesita trace.exe empaquetado.

Ejemplo:
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\uia\run-offline-checks.ps1
#>
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'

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

$syntheticSource = Join-Path $PSScriptRoot 'synthetic-window.cs'
Write-Check (Test-Path -LiteralPath $syntheticSource -PathType Leaf) 'fixture C# presente'

$cscCandidates = @(
    (Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'),
    (Join-Path $env:WINDIR 'Microsoft.NET\Framework\v4.0.30319\csc.exe')
)
$csc = $cscCandidates | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
Write-Check ($null -ne $csc) 'compilador csc.exe de .NET Framework 4.x presente'

if ($null -ne $csc -and (Test-Path -LiteralPath $syntheticSource -PathType Leaf)) {
    $tempRoot = Join-Path $env:TEMP ('trace-uia-compile-check-' + [Guid]::NewGuid().ToString('N'))
    [void][IO.Directory]::CreateDirectory($tempRoot)
    $outputExe = Join-Path $tempRoot 'TraceUiaSynthetic.exe'
    try {
        $compileOutput = & $csc /nologo /target:winexe /out:$outputExe /r:System.Windows.Forms.dll /r:System.Drawing.dll $syntheticSource 2>&1
        $compileCode = $LASTEXITCODE
        $exists = Test-Path -LiteralPath $outputExe -PathType Leaf
        $detail = ''
        if ($compileCode -ne 0 -or -not $exists) {
            $detail = (($compileOutput | Out-String).Trim())
        }
        Write-Check ($compileCode -eq 0 -and $exists) 'compilacion de fixture C# TraceUiaSynthetic.exe (sin ejecutar)' $detail
    } finally {
        if (Test-Path -LiteralPath $tempRoot) {
            Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}

$validator = Join-Path $PSScriptRoot 'validate-uia-session.ps1'
if (Test-Path -LiteralPath $validator -PathType Leaf) {
    $previousPreference = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $validator -SelfTest
        $validatorCode = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousPreference
    }
    Write-Check ($validatorCode -eq 0) 'validador UIA: SelfTest con JSON/bundles sinteticos positivos y negativos'
} else {
    Write-Check $false 'validador UIA presente' $validator
}

Write-Host ''
Write-Host ("[RESULT] comprobaciones offline TRACE-007: {0} superadas, {1} fallidas" -f $script:Passed, $script:Failed)
if ($script:Failed -gt 0) {
    exit 1
}
exit 0
