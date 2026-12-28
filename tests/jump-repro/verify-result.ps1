<#
.SYNOPSIS
Verificador objetivo e independiente del resultado JSON de la app sintetica.

.DESCRIPTION
Lee el archivo escrito por TraceJumpReproSynthetic.exe al pulsar
"Registrar comprobacion" y comprueba el contrato completo sin usar la
respuesta de un agente de IA.

Codigos de salida:
  0 = EXITO: el artefacto cumple exactamente el resultado esperado para el modo.
  1 = FALLO: el artefacto existe, pero contradice el contrato o el resultado.
  2 = INCONCLUSO: falta el artefacto o no se puede leer.

Ejemplo:
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\jump-repro\verify-result.ps1 -ResultPath C:\corrida\results\buggy.json -Mode buggy
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$ResultPath,
    [Parameter(Mandatory = $true)]
    [ValidateSet('buggy', 'fixed')]
    [string]$Mode
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

function Write-Verdict {
    param([string]$Verdict, [string]$Message)
    Write-Host "[$Verdict] $Message"
}

if (-not (Test-Path -LiteralPath $ResultPath -PathType Leaf)) {
    Write-Verdict 'INCONCLUSO' "no existe el artefacto de resultado: $ResultPath"
    exit 2
}

try {
    $raw = [IO.File]::ReadAllText($ResultPath, [Text.Encoding]::UTF8)
} catch {
    Write-Verdict 'INCONCLUSO' "no se pudo leer el artefacto de resultado ($($_.Exception.GetType().Name))."
    exit 2
}

try {
    $doc = $raw | ConvertFrom-Json
} catch {
    Write-Verdict 'FALLO' 'el artefacto existe pero no es JSON valido.'
    exit 1
}

$failures = New-Object System.Collections.Generic.List[string]

function Add-Failure {
    param([string]$Message)
    [void]$failures.Add($Message)
}

function Test-IsObject {
    param($Value)
    return ($null -ne $Value -and $Value -is [System.Management.Automation.PSCustomObject])
}

function Get-ExactPropertySet {
    param($Object, [string]$Label, [string[]]$Expected)
    if (-not (Test-IsObject $Object)) {
        Add-Failure "${Label}: se esperaba un objeto JSON."
        return $false
    }
    $actual = @($Object.PSObject.Properties | ForEach-Object { $_.Name } | Sort-Object)
    $wanted = @($Expected | Sort-Object)
    if (($actual -join '|') -ne ($wanted -join '|')) {
        Add-Failure "${Label}: propiedades inesperadas (esperadas: $($wanted -join ', '); recibidas: $($actual -join ', '))."
        return $false
    }
    return $true
}

function Test-ExactString {
    param($Value, [string]$Expected, [string]$Label)
    if (-not ($Value -is [string]) -or $Value -cne $Expected) {
        Add-Failure "${Label}: se esperaba la cadena exacta '$Expected'."
    }
}

function Test-ExactBool {
    param($Value, [bool]$Expected, [string]$Label)
    if (-not ($Value -is [bool]) -or $Value -ne $Expected) {
        Add-Failure "${Label}: se esperaba el booleano $Expected."
    }
}

function Test-ExactNumber {
    param($Value, [int]$Expected, [string]$Label)
    $isNumber = ($Value -is [int] -or $Value -is [long] -or $Value -is [int16] -or $Value -is [byte] -or $Value -is [decimal] -or $Value -is [double])
    if (-not $isNumber -or [double]$Value -ne [double]$Expected) {
        Add-Failure "${Label}: se esperaba el numero $Expected."
    }
}

$topFieldsValid = Get-ExactPropertySet $doc 'raiz' @(
    'schema',
    'schema_version',
    'mode',
    'window_title',
    'clicked_controls',
    'requirements',
    'requirements_met',
    'confirm_enabled',
    'confirmed',
    'confirm_count'
)

if ($topFieldsValid) {
    Test-ExactString $doc.schema 'trace-jump-repro-result' 'schema'
    Test-ExactNumber $doc.schema_version 1 'schema_version'
    Test-ExactString $doc.mode $Mode 'mode'
    Test-ExactString $doc.window_title 'TRACE-JUMP-REPRO-SOLICITUD' 'window_title'

    $expectedSequence = @(
        'TraceJump.AttachReceipt',
        'TraceJump.ReviewAddress',
        'TraceJump.AcceptTerms',
        'TraceJump.RecordCheck'
    )
    $actualSequence = @()
    if ($doc.clicked_controls -is [System.Array]) {
        $actualSequence = @($doc.clicked_controls | ForEach-Object { [string]$_ })
        $allStrings = $true
        foreach ($item in @($doc.clicked_controls)) {
            if (-not ($item -is [string])) {
                $allStrings = $false
            }
        }
        if (-not $allStrings) {
            Add-Failure 'clicked_controls: todos los elementos deben ser cadenas.'
        }
    } else {
        Add-Failure 'clicked_controls: se esperaba un arreglo JSON.'
    }
    if (($actualSequence -join ',') -ne ($expectedSequence -join ',')) {
        Add-Failure "clicked_controls: secuencia incorrecta (recibida: $($actualSequence -join ','))."
    }

    if (Get-ExactPropertySet $doc.requirements 'requirements' @(
        'address_reviewed',
        'terms_accepted',
        'receipt_attached'
    )) {
        Test-ExactBool $doc.requirements.address_reviewed $true 'requirements.address_reviewed'
        Test-ExactBool $doc.requirements.terms_accepted $true 'requirements.terms_accepted'
        Test-ExactBool $doc.requirements.receipt_attached $true 'requirements.receipt_attached'
    }

    Test-ExactBool $doc.requirements_met $true 'requirements_met'
    $expectedConfirmEnabled = ($Mode -eq 'fixed')
    Test-ExactBool $doc.confirm_enabled $expectedConfirmEnabled 'confirm_enabled'
    Test-ExactBool $doc.confirmed $false 'confirmed'
    Test-ExactNumber $doc.confirm_count 0 'confirm_count'
}

if ($failures.Count -gt 0) {
    Write-Verdict 'FALLO' ("resultado objetivo no cumple para modo {0}: {1}" -f $Mode, ($failures -join ' | '))
    exit 1
}

$expectedText = if ($Mode -eq 'fixed') { 'true' } else { 'false' }
Write-Verdict 'EXITO' ("resultado objetivo valido: modo {0}, requisitos completos, confirm_enabled={1}, secuencia exacta." -f $Mode, $expectedText)
exit 0
